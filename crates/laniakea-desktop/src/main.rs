//! Laniakea desktop app: starts the local service and shows its UI in a
//! WebView2 window, without a browser bar (GDD 6.1).
//!
//! The window may only show pages of our own service (or, in debug builds
//! started with `npm run desktop`, of the local Vite dev server), and only
//! those pages get the native features the UI needs: file and folder dialogs
//! and dropped files.

// No console window behind the app in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::ipc::CapabilityBuilder;
use tauri::{Manager, Url, WebviewUrl, WebviewWindowBuilder};

/// In debug builds, `npm run desktop` sets this to the Vite dev server, which
/// serves the UI with hot reload and passes API calls on to the service.
const DEV_URL: &str = "LANIAKEA_DEV_URL";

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

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let running = tauri::async_runtime::block_on(laniakea_service::start(laniakea_service::Options::for_current_user()))?;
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
                    // Layouts that draw their own title bar hide the native one
                    // and drive the window from their buttons.
                    .permission("core:window:allow-set-decorations")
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
            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(launch))
                .title("Laniakea")
                .inner_size(1280.0, 820.0)
                .min_inner_size(720.0, 480.0)
                .center()
                // Links elsewhere never open inside the app window.
                .on_navigation(move |url| url.origin() == allowed)
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("failed to start Laniakea");
}
