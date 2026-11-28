//! Release automation for VijiGit. Run with `cargo xtask <command>`.
//!
//! ```text
//! cargo xtask installer [--arch x64|arm64] [--skip-build]   installer wizard for this OS
//! cargo xtask package   [--arch x64|arm64] [--skip-build]   portable zip / tarball
//! cargo xtask checksums                                     dist/SHA256SUMS (+ minisign signature)
//! cargo xtask clean                                         remove dist/
//! ```
//!
//! Every installer offers an install-scope choice: "only for me" (no elevation) or
//! "all users" (elevated). Asset names match what the built-in updater looks for
//! (`src/updater.rs`, `asset_suffix`), so change both together.

mod checksums;
mod linux;
mod macos;
mod meta;
mod portable;
mod util;
mod windows;

pub type Result<T> = std::result::Result<T, String>;

macro_rules! bail {
    ($($arg:tt)*) => { return Err(format!($($arg)*)) };
}
pub(crate) use bail;

const USAGE: &str = "usage: cargo xtask <installer|package|checksums|clean> [--arch x64|arm64] [--skip-build]";

fn main() {
    if let Err(error) = run() {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let command = args.next().ok_or(USAGE)?;
    let mut arch = None;
    let mut skip_build = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--arch" => arch = Some(args.next().ok_or("--arch needs x64 or arm64")?),
            "--skip-build" => skip_build = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            other => bail!("unknown option {other}\n{USAGE}"),
        }
    }
    let arch = arch.unwrap_or_else(util::host_arch);
    if !matches!(arch.as_str(), "x64" | "arm64") {
        bail!("unsupported arch {arch} (use x64 or arm64)");
    }
    match command.as_str() {
        "installer" | "package" => {
            let meta = meta::load()?;
            std::fs::create_dir_all(util::dist_dir()).map_err(|e| e.to_string())?;
            let installer = command == "installer";
            let out = if cfg!(target_os = "windows") {
                if installer {
                    windows::build(&meta, &arch, skip_build)?
                } else {
                    portable::windows(&meta, &arch, skip_build)?
                }
            } else if cfg!(target_os = "macos") {
                if installer {
                    macos::build(&meta, skip_build)?
                } else {
                    portable::macos(&meta, skip_build)?
                }
            } else if cfg!(target_os = "linux") {
                if installer {
                    linux::build(&meta, &arch, skip_build)?
                } else {
                    portable::linux(&meta, &arch, skip_build)?
                }
            } else {
                bail!("unsupported host OS");
            };
            for path in out {
                println!("built {}", path.display());
            }
        }
        "checksums" => checksums::write()?,
        "clean" => {
            let dist = util::dist_dir();
            if dist.exists() {
                std::fs::remove_dir_all(&dist).map_err(|e| e.to_string())?;
            }
        }
        other => bail!("unknown command {other}\n{USAGE}"),
    }
    Ok(())
}
