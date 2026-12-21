//! Laniakea desktop app: starts the local service and shows its UI in a
//! WebView2 window, without a browser bar (GDD 6.1).
//!
//! The window may only show pages of our own service, and only those pages
//! get the one native feature the UI needs: the file and folder dialogs.

// No console window behind the app in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::ipc::CapabilityBuilder;
use tauri::{Manager, Url, WebviewUrl, WebviewWindowBuilder};

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let running = tauri::async_runtime::block_on(laniakea_service::start(
                laniakea_service::Options::for_current_user(),
            ))?;
            let origin = format!("http://{}", running.addr);

            app.add_capability(
                CapabilityBuilder::new("service-ui")
                    .remote(format!("{origin}/*"))
                    .window("main")
                    .permission("dialog:allow-open")
                    // Files dropped on the window arrive as events.
                    .permission("core:event:allow-listen")
                    .permission("core:event:allow-unlisten"),
            )?;

            let launch: Url = running.launch_url.parse()?;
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
