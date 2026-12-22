//! Keeping a worker small: what the operating system lets it do.
//!
//! Windows: every worker gets its own job object that caps its memory, allows
//! no other process, denies access to the desktop, clipboard, other windows and
//! system settings, and kills the worker when the service lets go of it or exits
//! (so none is ever left behind). Other systems: nothing yet; seccomp is planned
//! (docs/process-isolation.md).

use std::process::Child;

/// Held for as long as the worker lives; dropping it ends the worker's confinement
/// (and, on Windows, the worker itself).
pub struct Confinement(#[allow(dead_code)] imp::Held);

/// Puts a freshly started worker under the limits. Errors are reported so the
/// caller can refuse to use a worker that could not be confined.
pub fn confine(child: &Child) -> std::io::Result<Confinement> {
    imp::confine(child).map(Confinement)
}

/// The most memory one worker process may commit.
pub const MEMORY_LIMIT: usize = 2 * 1024 * 1024 * 1024;

#[cfg(windows)]
mod imp {
    #![allow(unsafe_code)]

    use std::io;
    use std::mem::{size_of, zeroed};
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOB_OBJECT_UILIMIT_DESKTOP, JOB_OBJECT_UILIMIT_DISPLAYSETTINGS,
        JOB_OBJECT_UILIMIT_EXITWINDOWS, JOB_OBJECT_UILIMIT_GLOBALATOMS, JOB_OBJECT_UILIMIT_HANDLES,
        JOB_OBJECT_UILIMIT_READCLIPBOARD, JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS, JOB_OBJECT_UILIMIT_WRITECLIPBOARD,
        JOBOBJECT_BASIC_UI_RESTRICTIONS, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicUIRestrictions,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };

    /// The worker's job. Closing the handle (on drop, or when the process exits) kills the worker.
    pub struct Held(HANDLE);
    // SAFETY: a job handle is just a kernel object reference, usable from any thread.
    unsafe impl Send for Held {}
    unsafe impl Sync for Held {}
    impl Drop for Held {
        fn drop(&mut self) {
            // SAFETY: the handle is ours and closed once.
            unsafe { CloseHandle(self.0) };
        }
    }

    fn new_job() -> io::Result<Held> {
        unsafe {
            let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = Held(handle);
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
            limits.BasicLimitInformation.LimitFlags =
                JOB_OBJECT_LIMIT_ACTIVE_PROCESS | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_PROCESS_MEMORY;
            // The worker itself, and no other process.
            limits.BasicLimitInformation.ActiveProcessLimit = 1;
            limits.ProcessMemoryLimit = super::MEMORY_LIMIT;
            if SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                &limits as *const _ as *const _,
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            let ui = JOBOBJECT_BASIC_UI_RESTRICTIONS {
                UIRestrictionsClass: JOB_OBJECT_UILIMIT_DESKTOP
                    | JOB_OBJECT_UILIMIT_DISPLAYSETTINGS
                    | JOB_OBJECT_UILIMIT_EXITWINDOWS
                    | JOB_OBJECT_UILIMIT_GLOBALATOMS
                    | JOB_OBJECT_UILIMIT_HANDLES
                    | JOB_OBJECT_UILIMIT_READCLIPBOARD
                    | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS
                    | JOB_OBJECT_UILIMIT_WRITECLIPBOARD,
            };
            if SetInformationJobObject(
                handle,
                JobObjectBasicUIRestrictions,
                &ui as *const _ as *const _,
                size_of::<JOBOBJECT_BASIC_UI_RESTRICTIONS>() as u32,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(job)
        }
    }

    pub fn confine(child: &Child) -> io::Result<Held> {
        let job = new_job()?;
        // SAFETY: both handles are valid; the child handle stays open while `child` lives.
        if unsafe { AssignProcessToJobObject(job.0, child.as_raw_handle() as HANDLE) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(job)
    }
}

#[cfg(not(windows))]
mod imp {
    pub struct Held;

    pub fn confine(_child: &std::process::Child) -> std::io::Result<Held> {
        Ok(Held)
    }
}
