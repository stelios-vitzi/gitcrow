#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
fn main() {
    if vijigit_lib::credentials::handle_helper() || vijigit_lib::askpass::handle_helper() {
        return;
    }
    match std::env::args().nth(1).as_deref() {
        Some("--version") => println!("vijigit {}", env!("CARGO_PKG_VERSION")),
        // Packaged-build check without a window: storage, Git, and the update key.
        Some("--smoke-test") => std::process::exit(vijigit_lib::smoke_test()),
        _ => vijigit_lib::run(),
    }
}
