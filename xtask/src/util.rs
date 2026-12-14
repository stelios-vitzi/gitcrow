use crate::{Result, bail};
use std::{
    path::{Path, PathBuf},
    process::Command,
};

/// Workspace root (xtask lives at `<root>/xtask`).
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives one level below the workspace root")
        .to_path_buf()
}

pub fn dist_dir() -> PathBuf {
    root().join("dist")
}

pub fn work_dir(name: &str) -> Result<PathBuf> {
    let dir = root().join("target").join("installer").join(name);
    fresh_dir(&dir)?;
    Ok(dir)
}

pub fn host_arch() -> String {
    match std::env::consts::ARCH {
        "aarch64" => "arm64".into(),
        _ => "x64".into(),
    }
}

/// Run a command from the workspace root, echoing it and failing on a non-zero exit.
pub fn run(cmd: &mut Command) -> Result<()> {
    cmd.current_dir(root());
    eprintln!("$ {cmd:?}");
    let status = cmd.status().map_err(|e| {
        format!(
            "failed to start {:?} ({e}); is it installed and on PATH?",
            cmd.get_program()
        )
    })?;
    if !status.success() {
        bail!("{:?} exited with {status}", cmd.get_program());
    }
    Ok(())
}

pub fn has_tool(name: &str, version_arg: &str) -> bool {
    Command::new(name)
        .arg(version_arg)
        .output()
        .is_ok_and(|o| o.status.success())
}

pub fn cargo_build(package: &str, target: &str) -> Result<()> {
    run(
        Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into())).args([
            "build",
            "--release",
            "--locked",
            "-p",
            package,
            "--target",
            target,
        ]),
    )
}

pub fn release_bin(target: &str, binary: &str) -> PathBuf {
    let exe = if target.contains("windows") {
        format!("{binary}.exe")
    } else {
        binary.to_owned()
    };
    root().join("target").join(target).join("release").join(exe)
}

/// Build (unless skipped) and return the release binary for `target`.
pub fn binary(meta: &crate::meta::Meta, target: &str, skip_build: bool) -> Result<PathBuf> {
    if !skip_build {
        cargo_build(&meta.package, target)?;
    }
    let exe = release_bin(target, &meta.binary);
    if !exe.exists() {
        bail!("{} not found; build it or drop --skip-build", exe.display());
    }
    Ok(exe)
}

/// Replace `__KEY__` placeholders in a template file and write it out.
pub fn render(template: &Path, out: &Path, vars: &[(&str, &str)]) -> Result<()> {
    let mut text =
        std::fs::read_to_string(template).map_err(|e| format!("reading template {}: {e}", template.display()))?;
    for (key, value) in vars {
        text = text.replace(&format!("__{key}__"), value);
    }
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(out, text).map_err(|e| e.to_string())
}

pub fn fresh_dir(dir: &Path) -> Result<()> {
    if dir.exists() {
        std::fs::remove_dir_all(dir).map_err(|e| format!("removing {}: {e}", dir.display()))?;
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("creating {}: {e}", dir.display()))
}

pub fn copy(from: &Path, to: &Path) -> Result<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::copy(from, to)
        .map(|_| ())
        .map_err(|e| format!("copying {} to {}: {e}", from.display(), to.display()))
}

pub fn write(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("creating {}: {e}", parent.display()))?;
    }
    std::fs::write(path, text).map_err(|e| format!("writing {}: {e}", path.display()))
}

#[cfg(unix)]
pub fn make_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())
}

/// The archiver: bsdtar on Windows (it writes zip files too), tar elsewhere.
pub fn tar() -> Command {
    if cfg!(windows)
        && let Some(root) = std::env::var_os("SystemRoot")
    {
        let system = Path::new(&root).join("System32").join("tar.exe");
        if system.is_file() {
            return Command::new(system);
        }
    }
    Command::new("tar")
}

/// The macOS `.app` bundle with a universal binary: shared by the portable archive
/// and the installer package. `source` is written to `Resources/install-source` when set.
#[cfg(target_os = "macos")]
pub fn mac_app(meta: &crate::meta::Meta, stage: &Path, skip_build: bool, source: Option<&str>) -> Result<PathBuf> {
    let targets = ["aarch64-apple-darwin", "x86_64-apple-darwin"];
    for target in targets {
        binary(meta, target, skip_build)?;
    }
    let app = stage.join(format!("{}.app", meta.product_name));
    let macos = app.join("Contents/MacOS");
    let resources = app.join("Contents/Resources");
    fresh_dir(&app)?;
    std::fs::create_dir_all(&macos).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&resources).map_err(|e| e.to_string())?;
    let mut lipo = Command::new("lipo");
    lipo.arg("-create").arg("-output").arg(macos.join(&meta.binary));
    for target in targets {
        lipo.arg(release_bin(target, &meta.binary));
    }
    run(&mut lipo)?;
    copy(&meta.icon_icns, &resources.join("icon.icns"))?;
    copy(&meta.license, &resources.join("LICENSE.txt"))?;
    for notice in &meta.notices {
        copy(notice, &resources.join(notice.file_name().unwrap()))?;
    }
    if let Some(source) = source {
        write(&resources.join("install-source"), source)?;
    }
    render(
        &root().join("installer/macos/Info.plist"),
        &app.join("Contents/Info.plist"),
        &[
            ("PRODUCT_NAME", &meta.product_name),
            ("BUNDLE_ID", &meta.bundle_id),
            ("BINARY", &meta.binary),
            ("VERSION", &meta.numeric_version()),
        ],
    )?;
    run(Command::new("plutil").arg("-lint").arg(app.join("Contents/Info.plist")))?;
    if let Ok(identity) = std::env::var("MACOS_SIGN_IDENTITY") {
        run(Command::new("codesign")
            .args(["--force", "--options", "runtime", "--timestamp", "--sign", &identity])
            .arg(&app))?;
    }
    Ok(app)
}
