pub mod askpass;
pub mod credentials;
mod flow;
pub mod git;
mod history_tools;
pub mod http;
mod ignore_templates;
pub mod instance;
pub mod log;
pub mod model;
mod operations;
mod rewrite;
pub mod settings;
pub mod shell;
pub mod ssh;
mod stash;
pub mod store;
pub mod terminal;
mod tools;
#[cfg(feature = "desktop")]
pub mod ui;
mod undo;
pub mod updater;
pub mod workspace;
mod worktrees;
#[cfg(feature = "desktop")]
pub use ui::run;

/// Per-user application data directory. Matches the path the Tauri build used,
/// so existing preferences, trust decisions and drafts carry over.
pub fn data_dir() -> std::path::PathBuf {
    dirs::data_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("dev.vijigit.desktop")
}

/// Exercise an installed build without opening a window: create a preferences
/// database in a scratch directory, run Git, and report whether update signatures
/// can be verified. Prints a report and returns the process exit code.
pub fn smoke_test() -> i32 {
    let report = || -> model::Result<String> {
        let dir = std::env::temp_dir().join(format!("vijigit-smoke-{}", std::process::id()));
        store::private_data_dir(&dir)?;
        let workspace = workspace::Workspace::new(&dir.join("vijigit.sqlite"))?;
        let value = workspace.dispatch(
            model::Request::Bootstrap,
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            std::sync::Arc::new(|_| {}),
        )?;
        drop(workspace);
        let _ = std::fs::remove_dir_all(&dir);
        let git = value["gitVersion"]
            .as_str()
            .map(str::trim)
            .ok_or_else(|| model::AppError::new("git", "Git was not found."))?
            .to_owned();
        Ok(format!(
            "vijigit {}\nos: {} {}\ngit: {git}\ninstall: {:?}\nupdate signatures: {}\n",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            updater::install_kind(),
            if updater::PUBLIC_KEY.is_some() {
                "verified"
            } else {
                "no key (notify only)"
            },
        ))
    };
    match report() {
        Ok(text) => {
            print!("{text}");
            0
        }
        Err(e) => {
            eprintln!("smoke test failed: [{}] {}", e.code, e.message);
            1
        }
    }
}
