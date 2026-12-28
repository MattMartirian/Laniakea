//! Runs the service on its own, without the desktop window (development and
//! future headless use). Prints the launch URL to open once in a browser.

#[tokio::main]
async fn main() -> std::io::Result<()> {
    laniakea_service::keep_memory_off_disk();
    let running = laniakea_service::start(laniakea_service::Options::for_current_user()).await?;
    println!("Laniakea service on {}", running.addr);
    println!("Open once: {}", running.launch_url);
    tokio::signal::ctrl_c().await?;
    running.cancel_jobs();
    Ok(())
}
