//! Following a long task from outside: how far it is, and a say in whether it goes on.

use std::path::Path;

use crate::error::Result;

/// Asked again and again while something long is done, also in the middle of a big file, with how many bytes were gone
/// through since it was asked last. It may take as long as it likes to answer, which is a pause. Answering an error,
/// such as [`crate::Error::Cancelled`], stops the task.
pub type Check<'a> = &'a dyn Fn(u64) -> Result<()>;

/// Follows a task that tells what it does as `T`. A closure is one that only listens.
pub trait Watch<T> {
    fn step(&mut self, what: T);

    /// See [`Check`]. What was done until now is taken back when it answers an error.
    fn check(&self) -> Result<()> {
        Ok(())
    }

    /// How far it is, in bytes of the files it is about. Told often, also in the middle of a big file.
    fn at(&self, _done: u64, _total: u64) {}

    /// Asked once, right before what was done becomes final: from then on the task is not stopped any more.
    fn settle(&mut self) -> Result<()> {
        self.check()
    }
}

impl<T, F: FnMut(T)> Watch<T> for F {
    fn step(&mut self, what: T) {
        self(what);
    }
}

/// Passes on what a task tells in other words.
pub(crate) struct Told<'a, T, F> {
    pub(crate) to: &'a mut dyn Watch<T>,
    pub(crate) how: F,
}

impl<S, T, F: Fn(S) -> T> Watch<S> for Told<'_, T, F> {
    fn step(&mut self, what: S) {
        self.to.step((self.how)(what));
    }

    fn check(&self) -> Result<()> {
        self.to.check()
    }

    fn at(&self, done: u64, total: u64) {
        self.to.at(done, total);
    }

    fn settle(&mut self) -> Result<()> {
        self.to.settle()
    }
}

/// Like [`std::fs::copy`], but it asks as it goes. What it leaves behind when it is stopped is for the caller to delete.
#[cfg(not(windows))]
pub(crate) fn copy_file(from: &Path, to: &Path, check: Check) -> Result<()> {
    use std::fs;

    let mut source = fs::File::open(from)?;
    let mut copy = fs::File::create(to)?;
    copy_bytes(&mut source, &mut copy, check)?;
    Ok(copy.set_permissions(source.metadata()?.permissions())?)
}

/// Like [`std::fs::copy`], but it asks as it goes. The system does the copy, as it does there, because it brings along what
/// is not content: the dates, and the mark of a file that came from the internet.
#[cfg(windows)]
pub(crate) fn copy_file(from: &Path, to: &Path, check: Check) -> Result<()> {
    #![allow(unsafe_code)]
    use std::ffi::c_void;

    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::Storage::FileSystem::CopyFileExW;

    use crate::error::Error;

    const CONTINUE: u32 = 0;
    const CANCEL: u32 = 1;

    struct Asking<'a> {
        check: Check<'a>,
        copied: u64,
        stopped: Option<Error>,
    }

    /// Called by the system after every piece, on the thread that asked for the copy.
    unsafe extern "system" fn piece_done(_: i64, copied: i64, _: i64, _: i64, _: u32, _: u32, _: HANDLE, _: HANDLE, asking: *const c_void) -> u32 {
        // SAFETY: it is the `Asking` below, which outlives the copy, and nothing else uses it meanwhile.
        let asking = unsafe { &mut *asking.cast_mut().cast::<Asking>() };
        let copied = u64::try_from(copied).unwrap_or(0);
        let piece = copied.saturating_sub(std::mem::replace(&mut asking.copied, copied));
        match (asking.check)(piece) {
            Ok(()) => CONTINUE,
            Err(err) => {
                asking.stopped = Some(err);
                CANCEL
            }
        }
    }

    let (from, to) = (wide(from)?, wide(to)?);
    let mut asking = Asking { check, copied: 0, stopped: None };
    // SAFETY: both paths end in a zero and, like `asking`, live until the call returns.
    let copied = unsafe { CopyFileExW(from.as_ptr(), to.as_ptr(), Some(piece_done), (&raw mut asking).cast(), std::ptr::null_mut(), 0) };
    if copied != 0 {
        return Ok(());
    }
    let error = std::io::Error::last_os_error();
    Err(asking.stopped.unwrap_or_else(|| error.into()))
}

/// The form that has no limit of 260 characters, which the functions of `std::fs` use too.
#[cfg(windows)]
pub(crate) fn wide(path: &Path) -> std::io::Result<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;

    let path = std::path::absolute(path)?;
    let plain: Vec<u16> = path.as_os_str().encode_wide().collect();
    let starts = |with: &str| plain.starts_with(&with.encode_utf16().collect::<Vec<_>>());
    let (prefix, rest) = if starts(r"\\?\") || starts(r"\\.\") {
        ("", &plain[..])
    } else if starts(r"\\") {
        (r"\\?\UNC\", &plain[2..])
    } else {
        (r"\\?\", &plain[..])
    };
    Ok(prefix.encode_utf16().chain(rest.iter().copied()).chain([0]).collect())
}

/// Copies what is left of `from`, asking as it goes.
pub(crate) fn copy_bytes(from: &mut dyn std::io::Read, to: &mut dyn std::io::Write, check: Check) -> Result<()> {
    crate::sealed::pump(from, check, |piece| Ok(to.write_all(piece)?)).map(drop)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::fs;

    use super::*;
    use crate::error::Error;

    #[test]
    fn a_copy_that_is_stopped_says_why_and_one_that_is_not_is_whole() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("a.bin"), dir.path().join("b.bin"));
        let content: Vec<u8> = (0..9_000_000u32).map(|n| n as u8).collect();
        fs::write(&from, &content).unwrap();
        let asked = Cell::new(0);
        let stopped = copy_file(&from, &to, &|_| {
            asked.set(asked.get() + 1);
            if asked.get() == 3 { Err(Error::Cancelled) } else { Ok(()) }
        });
        assert!(matches!(stopped, Err(Error::Cancelled)));
        assert_eq!(asked.get(), 3, "it stops there, in the middle of the file");
        let told = Cell::new(0);
        copy_file(&from, &to, &|bytes| {
            told.set(told.get() + bytes);
            Ok(())
        })
        .unwrap();
        assert_eq!(fs::read(&to).unwrap(), content);
        assert_eq!(told.get(), content.len() as u64, "every byte is told, and once");
        assert!(matches!(copy_file(&dir.path().join("gone"), &to, &|_| Ok(())), Err(Error::Io(std::io::ErrorKind::NotFound))));
    }
}
