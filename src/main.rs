#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
fn main() {
    if !vijigit_lib::credentials::handle_helper() && !vijigit_lib::askpass::handle_helper() {
        vijigit_lib::run();
    }
}
