//! What only the portable program does: finding its folder, and saying why it cannot start.

use laniakea_service::Options;

/// The folder where the program is, with the two programs it needs beside it. Run from inside the zip, Windows takes out
/// only this one, to a temporary folder that is later deleted: a library must not be made there.
pub fn options() -> Result<Options, &'static str> {
    const NOT_EXTRACTED: &str = "Extract the whole zip into a folder first, and run laniakea.exe from there.";
    let program = std::env::current_exe().map_err(|_| NOT_EXTRACTED)?;
    let beside = program.parent().ok_or(NOT_EXTRACTED)?;
    let whole = ["laniakea-guardian", "laniakea-worker"].iter().all(|name| beside.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)).is_file());
    if !whole {
        return Err(NOT_EXTRACTED);
    }
    Options::portable(beside)
        .map_err(|_| "Laniakea cannot write in the folder where it is, and the portable version keeps everything there. Move it to another folder.")
}

/// There is no window yet to show it in.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn say(why: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};

    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (text, title) = (wide(why), wide("Laniakea"));
    // SAFETY: both texts end in a zero and live until the call returns.
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
}

#[cfg(not(windows))]
pub fn say(why: &str) {
    eprintln!("{why}");
}
