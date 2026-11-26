pub mod askpass;
pub mod git;
pub mod model;
mod operations;
pub mod store;
pub mod terminal;
#[cfg(feature = "desktop")]
pub mod ui;
pub mod workspace;
#[cfg(feature = "desktop")]
pub use ui::run;

/// Per-user application data directory. Matches the path the Tauri build used,
/// so existing preferences, trust decisions and drafts carry over.
pub fn data_dir() -> std::path::PathBuf {
    dirs::data_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("dev.vijigit.desktop")
}
