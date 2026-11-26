#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
fn main() {
    // The same executable doubles as Git's askpass helper; that path exits early.
    if !vijigit_lib::askpass::handle_helper() {
        vijigit_lib::run();
    }
}
