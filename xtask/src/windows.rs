//! Windows: a WiX v5 dual-purpose MSI (`Scope="perUserOrMachine"`) with the
//! WixUI_Advanced "Install just for you / for all users" dialog.
//! Requires `dotnet tool install --global wix --version 5.0.2`.
use crate::{
    Result, bail,
    meta::{Meta, Scope},
    util::{self, run},
};
use std::{path::PathBuf, process::Command};

/// Keep the UI extension version equal to the wix CLI version.
const WIX_VERSION: &str = "5.0.2";

pub fn triple(arch: &str) -> &'static str {
    if arch == "arm64" {
        "aarch64-pc-windows-msvc"
    } else {
        "x86_64-pc-windows-msvc"
    }
}

pub fn build(meta: &Meta, arch: &str, skip_build: bool) -> Result<Vec<PathBuf>> {
    let exe = util::binary(meta, triple(arch), skip_build)?;
    sign(&exe)?;
    if !util::has_tool("wix", "--version") {
        bail!("WiX not found. Install it with: dotnet tool install --global wix --version {WIX_VERSION}");
    }
    run(Command::new("wix").args(["extension", "add", "-g", &format!("WixToolset.UI.wixext/{WIX_VERSION}")]))?;
    let work = util::work_dir("windows")?;
    let license = work.join("license.rtf");
    let text = std::fs::read_to_string(&meta.license).map_err(|e| e.to_string())?;
    util::write(&license, &rtf(&text))?;
    // Tells the built-in updater to update through the MSI rather than replacing files.
    let marker = work.join("install-source");
    util::write(&marker, "msi")?;
    let fonts = meta
        .notices
        .first()
        .ok_or("add the font license to `notices` in [package.metadata.installer]")?;
    let out = util::dist_dir().join(format!("{}.msi", meta.asset(&format!("windows-{arch}"))));
    let defines = [
        ("ProductName", meta.product_name.clone()),
        ("Manufacturer", meta.publisher.clone()),
        ("Version", meta.numeric_version()),
        ("UpgradeCode", meta.upgrade_code.clone()),
        ("BinaryName", format!("{}.exe", meta.binary)),
        ("BinaryPath", exe.display().to_string()),
        ("IconPath", meta.icon_ico.display().to_string()),
        ("LicenseRtf", license.display().to_string()),
        ("LicenseTxt", meta.license.display().to_string()),
        ("FontLicense", fonts.display().to_string()),
        ("MarkerPath", marker.display().to_string()),
        (
            "DefaultAppFolder",
            match meta.default_scope {
                Scope::User => "WixPerUserFolder".into(),
                Scope::Machine => "WixPerMachineFolder".into(),
            },
        ),
    ];
    let mut cmd = Command::new("wix");
    cmd.arg("build")
        .arg(util::root().join("installer/windows/main.wxs"))
        .args(["-arch", arch, "-ext", "WixToolset.UI.wixext"])
        .arg("-intermediatefolder")
        .arg(&work)
        .arg("-o")
        .arg(&out);
    for (key, value) in defines {
        cmd.arg("-d").arg(format!("{key}={value}"));
    }
    run(&mut cmd)?;
    // The debug database is not a release asset; keep dist/ to what gets published.
    let _ = std::fs::remove_file(out.with_extension("wixpdb"));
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

fn rtf(text: &str) -> String {
    let mut out = String::from("{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 Segoe UI;}}\\fs18 ");
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '\n' => out.push_str("\\par\n"),
            '\r' => {}
            c if (c as u32) > 127 => out.push_str(&format!("\\u{}?", c as u32 as i16)),
            c => out.push(c),
        }
    }
    out.push('}');
    out
}
