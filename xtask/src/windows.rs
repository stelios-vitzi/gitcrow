//! Windows: an Inno Setup wizard (`installer/windows/setup.iss`) that installs just for
//! you or for all users. Requires Inno Setup 6; set `ISCC` to its `ISCC.exe` when it is
//! not in a default location.
use crate::{
    Result, bail,
    meta::{Meta, Scope},
    util::{self, run},
};
use std::{path::PathBuf, process::Command};

pub fn triple(arch: &str) -> &'static str {
    if arch == "arm64" {
        "aarch64-pc-windows-msvc"
    } else {
        "x86_64-pc-windows-msvc"
    }
}

fn compiler() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("ISCC") {
        return Ok(path.into());
    }
    [
        ("ProgramFiles(x86)", "Inno Setup 6/ISCC.exe"),
        ("ProgramFiles", "Inno Setup 6/ISCC.exe"),
        ("LOCALAPPDATA", "Programs/Inno Setup 6/ISCC.exe"),
    ]
    .iter()
    .filter_map(|(dir, file)| Some(PathBuf::from(std::env::var_os(dir)?).join(file)))
    .find(|path| path.is_file())
    .ok_or_else(|| "Inno Setup 6 not found. Install it from https://jrsoftware.org/isdl.php or set ISCC".into())
}

pub fn build(meta: &Meta, arch: &str, skip_build: bool) -> Result<Vec<PathBuf>> {
    let exe = util::binary(meta, triple(arch), skip_build)?;
    sign(&exe)?;
    let compiler = compiler()?;
    let work = util::work_dir("windows")?;
    // One of these becomes `install-source`, which tells the built-in updater how to update.
    for marker in ["setup-user", "setup-system"] {
        util::write(&work.join(marker), marker)?;
    }
    let Some(fonts) = meta.notices.first() else {
        bail!("add the font license to `notices` in [package.metadata.installer]");
    };
    let name = format!("{}-setup", meta.asset(&format!("windows-{arch}")));
    let defines = [
        ("AppGuid", meta.windows_app_id.clone()),
        ("ProductName", meta.product_name.clone()),
        ("Publisher", meta.publisher.clone()),
        ("AppVersion", meta.version.clone()),
        ("NumericVersion", meta.numeric_version()),
        ("BinaryName", format!("{}.exe", meta.binary)),
        ("BinaryPath", exe.display().to_string()),
        ("IconPath", meta.icon_ico.display().to_string()),
        ("LicensePath", meta.license.display().to_string()),
        ("FontLicensePath", fonts.display().to_string()),
        ("MarkerDir", work.display().to_string()),
        ("OutputDir", util::dist_dir().display().to_string()),
        ("OutputName", name.clone()),
        (
            "Architecture",
            if arch == "arm64" { "arm64" } else { "x64compatible" }.into(),
        ),
        (
            "Privileges",
            match meta.default_scope {
                Scope::User => "lowest".into(),
                Scope::Machine => "admin".into(),
            },
        ),
    ];
    let mut cmd = Command::new(compiler);
    cmd.arg("/Qp");
    for (key, value) in defines {
        cmd.arg(format!("/D{key}={value}"));
    }
    run(cmd.arg(util::root().join("installer/windows/setup.iss")))?;
    let out = util::dist_dir().join(format!("{name}.exe"));
    sign(&out)?;
    Ok(vec![out])
}

/// Optional Authenticode signing with a certificate in the store, selected by
/// thumbprint in `WINDOWS_SIGN_CERT_SHA1`.
pub fn sign(file: &std::path::Path) -> Result<()> {
    let Ok(thumbprint) = std::env::var("WINDOWS_SIGN_CERT_SHA1") else {
        return Ok(());
    };
    run(Command::new("signtool")
        .args([
            "sign",
            "/sha1",
            &thumbprint,
            "/fd",
            "SHA256",
            "/tr",
            "http://timestamp.digicert.com",
            "/td",
            "SHA256",
        ])
        .arg(file))?;
    run(Command::new("signtool").args(["verify", "/pa"]).arg(file))
}
