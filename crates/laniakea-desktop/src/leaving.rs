//! Hears from Windows that the computer goes to sleep, its screen locks or the session ends.
//!
//! Windows tells windows, so there is one that is never shown. It has its own thread: Windows waits a moment for the
//! answer before it sleeps or ends the session, and that is when the zones lock.
#![allow(unsafe_code)]

use std::ptr;
use std::sync::OnceLock;
use std::thread;

use laniakea_service::Leaving;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Power::RegisterSuspendResumeNotification;
use windows_sys::Win32::System::RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DEVICE_NOTIFY_WINDOW_HANDLE, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, PBT_APMSUSPEND, RegisterClassW, WM_ENDSESSION,
    WM_POWERBROADCAST, WM_WTSSESSION_CHANGE, WNDCLASSW, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};
use windows_sys::core::w;

type Listener = Box<dyn Fn(Leaving) + Send + Sync>;

static LISTENER: OnceLock<Listener> = OnceLock::new();

/// Calls `listener` each time, until the app closes. Only the first call counts.
pub fn listen(listener: impl Fn(Leaving) + Send + Sync + 'static) {
    if LISTENER.set(Box::new(listener)).is_ok() {
        thread::spawn(run);
    }
}

fn run() {
    // SAFETY: plain Win32 calls with valid pointers. The class name is a static string, the window belongs to this
    // thread and lives as long as its message loop.
    unsafe {
        let class = w!("LaniakeaLeaving");
        let instance = GetModuleHandleW(ptr::null());
        let window = WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: instance, lpszClassName: class, ..Default::default() };
        if RegisterClassW(&window) == 0 {
            return;
        }
        // Not a message-only window: those are not told that the session ends.
        let window = CreateWindowExW(0, class, class, 0, 0, 0, 0, 0, ptr::null_mut(), ptr::null_mut(), instance, ptr::null());
        if window.is_null() {
            return;
        }
        WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION);
        // Computers with modern standby only tell the ones that ask.
        RegisterSuspendResumeNotification(window, DEVICE_NOTIFY_WINDOW_HANDLE);
        let mut message = MSG::default();
        while GetMessageW(&mut message, ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&message);
        }
    }
}

fn meaning(message: u32, detail: WPARAM) -> Option<Leaving> {
    let detail = u32::try_from(detail).ok()?;
    match (message, detail) {
        (WM_POWERBROADCAST, PBT_APMSUSPEND) => Some(Leaving::Sleep),
        (WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK) => Some(Leaving::ScreenLocked),
        (WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK) => Some(Leaving::ScreenUnlocked),
        // Zero means that somebody stopped it.
        (WM_ENDSESSION, 1..) => Some(Leaving::SessionEnd),
        _ => None,
    }
}

unsafe extern "system" fn on_message(window: HWND, message: u32, detail: WPARAM, extra: LPARAM) -> LRESULT {
    if let (Some(what), Some(listener)) = (meaning(message, detail), LISTENER.get()) {
        // A panic must not cross into Windows.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| listener(what)));
    }
    // SAFETY: the arguments are the ones Windows gave.
    unsafe { DefWindowProcW(window, message, detail, extra) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_leaving_and_coming_back_mean_something() {
        assert_eq!(meaning(WM_POWERBROADCAST, PBT_APMSUSPEND as WPARAM), Some(Leaving::Sleep));
        assert_eq!(meaning(WM_POWERBROADCAST, 7), None, "waking up");
        assert_eq!(meaning(WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK as WPARAM), Some(Leaving::ScreenLocked));
        assert_eq!(meaning(WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK as WPARAM), Some(Leaving::ScreenUnlocked));
        assert_eq!(meaning(WM_ENDSESSION, 0), None, "called off");
        assert_eq!(meaning(WM_ENDSESSION, 1), Some(Leaving::SessionEnd));
    }

    #[test]
    fn the_hidden_window_hears_what_windows_says() {
        use std::sync::mpsc;
        use std::time::{Duration, Instant};
        use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId, SendMessageW};

        // The one of this process: a Laniakea that is running has its own.
        fn own_window() -> Option<HWND> {
            let mut found = ptr::null_mut();
            loop {
                let mut process = 0;
                // SAFETY: a static class name, and a window handle that Windows checks.
                unsafe {
                    found = FindWindowExW(ptr::null_mut(), found, w!("LaniakeaLeaving"), ptr::null());
                    GetWindowThreadProcessId(found, &mut process);
                }
                if found.is_null() || process == std::process::id() {
                    return (!found.is_null()).then_some(found);
                }
            }
        }

        let (tx, rx) = mpsc::channel();
        listen(move |what| tx.send(what).unwrap());
        let started = Instant::now();
        let window = loop {
            if let Some(found) = own_window() {
                break found;
            }
            assert!(started.elapsed() < Duration::from_secs(10), "the window was not made");
            thread::sleep(Duration::from_millis(20));
        };
        // SAFETY: a window that lives as long as the test, and a message that carries no pointer.
        unsafe { SendMessageW(window, WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK as WPARAM, 0) };
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), Leaving::ScreenLocked);
    }
}
