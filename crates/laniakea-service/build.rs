//! The UI (`ui/dist`) is made by npm, not by Cargo, and a clean checkout has none. `assets.rs` needs the folder to
//! exist even to compile, so checks and tests get an empty one. A release build ships what is in it, so there a
//! missing UI is an error, not an app that opens on a blank window.

use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=../../ui/dist/index.html");
    let dist = Path::new(&std::env::var_os("CARGO_MANIFEST_DIR").expect("set by Cargo")).join("../../ui/dist");
    if !dist.is_dir() {
        std::fs::create_dir_all(&dist).expect("ui/dist can be made");
    }
    if std::env::var("PROFILE").as_deref() == Ok("release") && !dist.join("index.html").is_file() {
        panic!("the UI is not built: run `npm ci` and `npm run build` in ui/ before a release build");
    }
}
