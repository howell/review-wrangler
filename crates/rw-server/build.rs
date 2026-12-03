//! Rebuilds this crate when the web app's build output changes, so the binary
//! never embeds a stale app. `web/dist/` always exists (it holds a committed
//! `.gitignore`); the app itself is built into `web/dist/app/`.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../web/dist");
}
