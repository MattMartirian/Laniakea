//! Keeping keys off the disk while they are in memory (docs/process-isolation.md, part 2).
//!
//! The system writes memory to the disk by itself in two cases: to the paging file when it needs room, and to a crash dump.
//! [`LockedMemory`] is the guardian's allocator: everything it allocates stays in RAM and is wiped when it is freed, so it
//! does not depend on each key, password or cipher being treated apart. [`lock_stack`] does the same for a thread's stack,
//! where they pass on their way. [`no_dumps`] turns the dumps off.
//!
//! Hibernation writes all the memory of the computer, locked or not. That is why the zones lock before it sleeps.

#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout};
use std::hint::black_box;
use std::ptr::null_mut;
use std::sync::{Mutex, MutexGuard, PoisonError};

use zeroize::Zeroize;

/// The smallest block, as a power of two: 16 bytes.
const MIN_SHIFT: u32 = 4;
/// Blocks up to 2 MiB, enough for a piece of a file, are kept to be used again: asking the system for pages each time made
/// encrypting a third slower. A bigger one has its own pages, and gives them back.
const MAX_SHIFT: u32 = 21;
const CLASSES: usize = (MAX_SHIFT - MIN_SHIFT + 1) as usize;
/// What is asked of the system at a time, to be split into blocks. Those that are bigger are asked for one by one.
const CHUNK: usize = 1024 * 1024;
/// The least a page takes in any system: nothing is aligned to more.
const PAGE: usize = 4096;
/// How much of a stack is locked. The guardian's calls are far from that deep.
const STACK: usize = 256 * 1024;

/// An allocator whose memory never goes to the paging file. If the system refuses to lock some, it is used all the same:
/// the alternative is a library that cannot be opened.
pub struct LockedMemory(Mutex<Pool>);

struct Pool {
    /// The free blocks of each size. Each one holds the address of the next.
    free: [*mut u8; CLASSES],
    /// What is left of the last chunk.
    next: *mut u8,
    left: usize,
}

// SAFETY: the pointers are to memory that no thread owns, and are only followed with the lock held.
unsafe impl Send for Pool {}

/// The size of block for a layout, or `None` for one that takes pages of its own.
fn class_of(layout: Layout) -> Option<usize> {
    let size = layout.size().max(layout.align()).checked_next_power_of_two()?;
    (size <= 1 << MAX_SHIFT && layout.align() <= PAGE).then(|| size.trailing_zeros().max(MIN_SHIFT).saturating_sub(MIN_SHIFT) as usize)
}

impl LockedMemory {
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Self {
        LockedMemory(Mutex::new(Pool { free: [null_mut(); CLASSES], next: null_mut(), left: 0 }))
    }

    fn pool(&self) -> MutexGuard<'_, Pool> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Pool {
    fn take(&mut self, class: usize) -> *mut u8 {
        let head = self.free[class];
        if !head.is_null() {
            // SAFETY: a free block holds the address of the next one, and is aligned to its size, 16 at least.
            self.free[class] = unsafe { head.cast::<*mut u8>().read() };
            return head;
        }
        let size = 1usize << (class as u32 + MIN_SHIFT);
        if size > CHUNK {
            return os::map(size);
        }
        let mut skip = self.next.align_offset(size.min(PAGE));
        if self.next.is_null() || skip.saturating_add(size) > self.left {
            let chunk = os::map(CHUNK);
            if chunk.is_null() {
                return chunk;
            }
            // What was left of the last one is not worth keeping track of.
            (self.next, self.left) = (chunk, CHUNK);
            skip = 0;
        }
        // SAFETY: it was just checked that the block is within the chunk; a new one always has room for the biggest.
        let block = unsafe { self.next.add(skip) };
        self.next = unsafe { block.add(size) };
        self.left -= skip + size;
        block
    }
}

// SAFETY: blocks are as big as asked and aligned to their size, or to a page if they are bigger, which is the most that is
// given. One is only given again after it was freed. `realloc` is the one by default, which goes through `dealloc`, so what
// is left behind is wiped too.
unsafe impl GlobalAlloc for LockedMemory {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        match class_of(layout) {
            Some(class) => self.pool().take(class),
            None if layout.align() > PAGE => null_mut(),
            None => os::map(layout.size()),
        }
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        match class_of(layout) {
            Some(class) => {
                // SAFETY: the block is `layout.size()` long and nobody else uses it any more.
                unsafe { block.write_bytes(0, layout.size()) };
                // Or the compiler could leave the wiping out, since nobody reads it. (`zeroize` goes byte by byte.)
                black_box(block);
                let mut pool = self.pool();
                // SAFETY: as above, and blocks have room for an address and are aligned for it.
                unsafe { block.cast::<*mut u8>().write(pool.free[class]) };
                pool.free[class] = block;
            }
            // The system wipes pages before giving them to anyone.
            None => os::unmap(block, layout.size()),
        }
    }
}

/// Locks the part of this thread's stack that the calls made after this one will use.
#[inline(never)]
pub fn lock_stack() {
    let mut below = [0u8; STACK];
    // So all of it is there: the system adds pages to a stack as they are touched.
    black_box(&mut below).fill(1);
    os::lock(below.as_mut_ptr(), STACK);
    black_box(&mut below).zeroize();
}

/// Asks the system not to write the memory of this process to the disk if it crashes. On Windows, the processes it starts
/// inherit it.
pub fn no_dumps() {
    os::no_dumps();
}

/// Makes room for the memory that SQLCipher locks, where it keeps the keys of the open indexes. For the processes that do
/// not use [`LockedMemory`]: without this it depends on how much Windows allows by default.
pub fn allow_locks() {
    os::allow_locks();
}

#[cfg(windows)]
mod os {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::sync::{Mutex, PoisonError};

    use windows_sys::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SetErrorMode};
    use windows_sys::Win32::System::ErrorReporting::{WER_FAULT_REPORTING_FLAG_NOHEAP, WerRegisterExcludedMemoryBlock, WerSetFlags};
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, SetProcessWorkingSetSizeEx, VirtualAlloc, VirtualFree, VirtualLock,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    /// How much more than what is locked is asked for: the rest of the process needs some, and it saves asking each time.
    const ROOM: usize = 16 * 1024 * 1024;

    /// How much is locked, and how much Windows was told that this process needs in RAM, which is the most it can lock.
    struct Quota {
        locked: usize,
        asked: usize,
    }

    static QUOTA: Mutex<Quota> = Mutex::new(Quota { locked: 0, asked: 0 });

    impl Quota {
        fn change(&mut self, locked: usize) {
            self.locked = locked;
            // Asked back when it is much more than what is needed: it is RAM that the rest of the computer cannot count on.
            if locked + ROOM / 2 > self.asked || self.asked > locked + 4 * ROOM {
                let asked = locked + ROOM;
                // SAFETY: a call about this process that takes no pointers.
                if unsafe { SetProcessWorkingSetSizeEx(GetCurrentProcess(), asked, asked + 4 * ROOM, 0) } != 0 {
                    self.asked = asked;
                }
            }
        }
    }

    fn quota(change: impl FnOnce(usize) -> usize) {
        let mut quota = QUOTA.lock().unwrap_or_else(PoisonError::into_inner);
        let locked = change(quota.locked);
        quota.change(locked);
    }

    pub fn map(len: usize) -> *mut u8 {
        // SAFETY: asks for new pages, wherever they fit.
        let pages = unsafe { VirtualAlloc(null(), len, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) }.cast::<u8>();
        if pages.is_null() {
            return null_mut();
        }
        lock(pages, len);
        if len <= 1 << super::MAX_SHIFT {
            // For the crashes that Windows reports whatever it was told, such as a process that ends itself.
            // SAFETY: the pages are never given back.
            unsafe { WerRegisterExcludedMemoryBlock(pages.cast(), len as u32) };
        }
        pages
    }

    pub fn unmap(pages: *mut u8, len: usize) {
        // SAFETY: they come whole from `map`, and nobody uses them any more. This unlocks them too.
        unsafe { VirtualFree(pages.cast::<c_void>(), 0, MEM_RELEASE) };
        quota(|locked| locked.saturating_sub(len));
    }

    pub fn lock(start: *mut u8, len: usize) {
        quota(|locked| locked + len);
        // SAFETY: it only changes where the pages may be, and fails if they are not there.
        unsafe { VirtualLock(start.cast::<c_void>(), len) };
    }

    pub fn no_dumps() {
        // SAFETY: calls about this process that take no pointers. The first one also skips Windows Error Reporting.
        unsafe {
            SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
            WerSetFlags(WER_FAULT_REPORTING_FLAG_NOHEAP);
        }
    }

    pub fn allow_locks() {
        quota(|locked| locked);
    }
}

#[cfg(unix)]
mod os {
    use std::ptr::null_mut;

    pub fn map(len: usize) -> *mut u8 {
        // SAFETY: asks for new pages, wherever they fit.
        let pages = unsafe { libc::mmap(null_mut(), len, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_PRIVATE | libc::MAP_ANONYMOUS, -1, 0) };
        if pages == libc::MAP_FAILED {
            return null_mut();
        }
        lock(pages.cast(), len);
        pages.cast()
    }

    pub fn unmap(pages: *mut u8, len: usize) {
        // SAFETY: they come whole from `map`, and nobody uses them any more.
        unsafe { libc::munmap(pages.cast(), len) };
    }

    /// Many systems let a user lock only a few MiB. The keys come first and fit.
    pub fn lock(start: *mut u8, len: usize) {
        // SAFETY: it only changes where the pages may be, and fails if they are not there.
        unsafe { libc::mlock(start.cast(), len) };
    }

    pub fn no_dumps() {
        // SAFETY: a call about this process that takes no pointers.
        #[cfg(target_os = "linux")]
        unsafe {
            libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0)
        };
    }

    pub fn allow_locks() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All the unit tests of the crate run on it, as the process does.
    #[global_allocator]
    static MEMORY: LockedMemory = LockedMemory::new();

    /// Whether the page at an address is locked, as the system tells it.
    #[cfg(windows)]
    fn is_locked(address: *const u8) -> bool {
        use windows_sys::Win32::System::ProcessStatus::{K32QueryWorkingSetEx, PSAPI_WORKING_SET_EX_INFORMATION};
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        // SAFETY: the structure is plain data, and its size is the one given.
        unsafe {
            let mut page: PSAPI_WORKING_SET_EX_INFORMATION = std::mem::zeroed();
            page.VirtualAddress = address.cast_mut().cast();
            let size = size_of::<PSAPI_WORKING_SET_EX_INFORMATION>() as u32;
            assert_ne!(K32QueryWorkingSetEx(GetCurrentProcess(), (&raw mut page).cast(), size), 0);
            // Bit 0 is that the page is in RAM, and bit 22 that it is locked there.
            let flags = page.VirtualAttributes.Flags;
            flags & 1 == 1 && flags >> 22 & 1 == 1
        }
    }

    #[cfg(target_os = "linux")]
    fn is_locked(address: *const u8) -> bool {
        let maps = std::fs::read_to_string("/proc/self/smaps").unwrap();
        let mut inside = false;
        for line in maps.lines() {
            let range = line.split(' ').next().and_then(|range| range.split_once('-'));
            if let Some((from, to)) = range.and_then(|(from, to)| Some((usize::from_str_radix(from, 16).ok()?, usize::from_str_radix(to, 16).ok()?))) {
                inside = (from..to).contains(&address.addr());
            } else if inside && line.starts_with("VmFlags:") {
                return line.split(' ').any(|flag| flag == "lo");
            }
        }
        false
    }

    #[test]
    fn what_is_allocated_is_locked_small_or_big() {
        for len in [1, 32, 4096, 65552, 1024 * 1024] {
            let bytes = vec![7u8; len];
            assert!(is_locked(bytes.as_ptr()) && is_locked(&raw const bytes[len - 1]), "{len}");
        }
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "only Windows lets any user lock this much")]
    fn the_memory_for_a_password_is_locked_and_then_the_rest_still_is() {
        // As much as Argon2id takes for a new password.
        let big = vec![7u8; 256 * 1024 * 1024];
        assert!(is_locked(big.as_ptr()) && is_locked(&raw const big[big.len() - 1]));
        drop(big);
        assert!(is_locked(Box::new(7u8).as_ref()));
        let again = vec![7u8; 3 * 1024 * 1024];
        assert!(is_locked(&raw const again[again.len() - 1]));
    }

    #[test]
    fn the_stack_of_a_thread_is_locked() {
        std::thread::spawn(|| {
            lock_stack();
            deeper(10);
        })
        .join()
        .unwrap();

        #[inline(never)]
        fn deeper(left: u32) {
            let here = black_box([left as u8; 4 * 1024]);
            assert!(is_locked(here.as_ptr()), "{left}");
            if left > 0 {
                deeper(left - 1);
            }
        }
    }

    #[test]
    fn a_block_is_wiped_when_it_is_freed() {
        // One of its own, so no other test takes the block in between.
        let memory = LockedMemory::new();
        for size in [16, 100, 4096, 100_000] {
            let layout = Layout::from_size_align(size, 1).unwrap();
            // SAFETY: each block is used while it is allocated, and what is read after was written by `dealloc`.
            unsafe {
                let first = memory.alloc(layout);
                first.write_bytes(0xAB, size);
                memory.dealloc(first, layout);
                let again = memory.alloc(layout);
                assert_eq!(first, again);
                assert!(!std::slice::from_raw_parts(again, size).contains(&0xAB), "{size}");
            }
        }
    }

    #[test]
    fn blocks_in_use_never_overlap_and_are_aligned() {
        let memory = LockedMemory::new();
        let mut live: Vec<(*mut u8, Layout, u8)> = Vec::new();
        for round in 0..4000usize {
            let size = [1, 17, 64, 300, 5000, 65552, 131_072, 200_000][round * 7 % 8] + round % 13;
            let layout = Layout::from_size_align(size, 1 << (round % 9)).unwrap();
            // SAFETY: each block is written only while it is allocated, and as long as it is.
            unsafe {
                let block = memory.alloc(layout);
                assert!(!block.is_null() && block.addr().is_multiple_of(layout.align()));
                block.write_bytes(round as u8, size);
                live.push((block, layout, round as u8));
                if live.len() > 12 {
                    let (block, layout, mark) = live.swap_remove(round * 31 % live.len());
                    assert!(std::slice::from_raw_parts(block, layout.size()).iter().all(|byte| *byte == mark));
                    memory.dealloc(block, layout);
                }
            }
        }
    }
}
