//! Laniakea desktop app: starts the local service and shows its UI in a
//! WebView2 window, without a browser bar (GDD 6.1).
//!
//! The window may only show pages of our own service (or, in debug builds
//! started with `npm run desktop`, of the local Vite dev server), and only
//! those pages get the native features the UI needs: file and folder dialogs
//! and dropped files.

// No console window behind the app in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod leaving;
#[cfg(feature = "portable")]
mod portable;

use std::time::Duration;

use tauri::ipc::CapabilityBuilder;
use tauri::window::Color;
use tauri::{Emitter, Manager, Url, WebviewUrl, WebviewWindowBuilder};

/// In debug builds, `npm run desktop` sets this to the Vite dev server, which
/// serves the UI with hot reload and passes API calls on to the service.
const DEV_URL: &str = "LANIAKEA_DEV_URL";

/// The default theme's background, until the page says which one is in use.
const START_BACKGROUND: Color = Color(0x11, 0x13, 0x18, 0xff);

/// How long the window waits for its page before it shows whatever there is.
const SHOW_ANYWAY: Duration = Duration::from_secs(6);

/// Where the window opens: the service's launch URL, or the same path on the
/// dev server in debug builds started by `npm run desktop`.
fn launch_url(service_launch: &str) -> Result<Url, Box<dyn std::error::Error>> {
    let mut launch: Url = service_launch.parse()?;
    if cfg!(debug_assertions)
        && let Ok(dev) = std::env::var(DEV_URL)
    {
        let dev: Url = dev.parse()?;
        if dev.host_str() != Some("127.0.0.1") && dev.host_str() != Some("localhost") {
            return Err("the dev URL must be on loopback".into());
        }
        launch.set_host(dev.host_str())?;
        launch.set_port(dev.port()).map_err(|()| "dev URL port")?;
    }
    Ok(launch)
}

/// Locks the protected zones when the computer sleeps, its screen locks or the session ends, and tells the page so it
/// clears what it was showing.
#[cfg(windows)]
fn lock_when_left(app: tauri::AppHandle, auto_lock: laniakea_service::AutoLock) {
    use laniakea_service::Leaving;

    let auto_lock = std::sync::Arc::new(auto_lock);
    leaving::listen(move |what| {
        let (app, auto_lock) = (app.clone(), auto_lock.clone());
        let act = move || {
            if auto_lock.on(what) {
                let _ = app.emit("zones-locked", ());
            }
        };
        // It may wait for a transfer, and meanwhile the computer can still go to sleep or its user come back.
        if what == Leaving::ScreenLocked {
            std::thread::spawn(act);
        } else {
            act();
        }
    });
}

#[cfg(not(feature = "portable"))]
fn options() -> laniakea_service::Options {
    laniakea_service::Options::for_current_user()
}

/// The portable program does not start without its folder: it has nowhere else to keep things.
#[cfg(feature = "portable")]
fn options() -> laniakea_service::Options {
    portable::options().unwrap_or_else(|why| {
        portable::say(why);
        std::process::exit(1)
    })
}

fn main() {
    laniakea_service::keep_memory_off_disk();
    let options = options();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            let profile = options.window_profile();
            let running = tauri::async_runtime::block_on(laniakea_service::start(options))?;
            if std::env::var_os(DEV_URL).is_some() && running.addr.port() != laniakea_service::PREFERRED_PORT {
                eprintln!("Port {} is taken (another Laniakea?): the dev server cannot reach this service.", laniakea_service::PREFERRED_PORT);
            }
            let launch = launch_url(&running.launch_url)?;
            let origin = launch.origin().ascii_serialization();

            app.add_capability(
                CapabilityBuilder::new("service-ui")
                    .remote(format!("{origin}/*"))
                    .window("main")
                    .permission("dialog:allow-open")
                    // Where a backup goes.
                    .permission("dialog:allow-save")
                    // Files dropped on the window arrive as events.
                    .permission("core:event:allow-listen")
                    .permission("core:event:allow-unlisten")
                    // The page shows the window once its start screen is there,
                    // on the background of the theme.
                    .permission("core:window:allow-show")
                    .permission("core:window:allow-set-background-color")
                    .permission("core:webview:allow-set-webview-background-color")
                    // The app draws its own title bar and drives the window from
                    // its buttons.
                    // The window icon follows the theme.
                    .permission("core:window:allow-set-icon")
                    .permission("core:window:allow-start-dragging")
                    .permission("core:window:allow-minimize")
                    .permission("core:window:allow-toggle-maximize")
                    // Double-click on a drag region.
                    .permission("core:window:allow-internal-toggle-maximize")
                    .permission("core:window:allow-is-maximized")
                    .permission("core:window:allow-close"),
            )?;

            let allowed = launch.origin();
            let mut window = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(launch))
                .title("Laniakea")
                .inner_size(1280.0, 820.0)
                .min_inner_size(720.0, 480.0)
                .center()
                // The page draws the title bar, from the very first frame.
                .decorations(false)
                // Hidden until the start screen asks for it (ui/public/start.js), so nothing
                // half made is ever seen.
                .visible(false)
                .background_color(START_BACKGROUND)
                // Links elsewhere never open inside the app window.
                .on_navigation(move |url| url.origin() == allowed);
            if let Some(profile) = profile {
                window = window.data_directory(profile);
            }
            let window = window.build()?;
            let page = app.handle().clone();
            running.auto_lock.when_idle(move || drop(page.emit("zones-locked", ())));
            #[cfg(windows)]
            lock_when_left(app.handle().clone(), running.auto_lock);
            // A page that never gets that far must not leave the app running unseen.
            std::thread::spawn(move || {
                std::thread::sleep(SHOW_ANYWAY);
                let _ = window.show();
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("failed to start Laniakea");
}
