//! macOS: a universal `VijiGit.app` in a product `.pkg` whose distribution enables both
//! the current-user-home and local-system domains, so Installer asks "Install for me
//! only" or "Install for all users of this computer". Requires Xcode command line tools.
#[cfg(target_os = "macos")]
use crate::util::{self, run};
use crate::{Result, meta::Meta};
use std::path::PathBuf;
#[cfg(target_os = "macos")]
use std::process::Command;

#[cfg(not(target_os = "macos"))]
pub fn build(_: &Meta, _: bool) -> Result<Vec<PathBuf>> {
    Err("macOS installers are built on macOS".into())
}

#[cfg(target_os = "macos")]
pub fn build(meta: &Meta, skip_build: bool) -> Result<Vec<PathBuf>> {
    let work = util::work_dir("macos")?;
    let stage = work.join("root");
    util::mac_app(meta, &stage, skip_build, Some("pkg"))?;

    // Non-relocatable, so it always lands in /Applications or ~/Applications.
    let plist = work.join("component.plist");
    run(Command::new("pkgbuild")
        .arg("--analyze")
        .arg("--root")
        .arg(&stage)
        .arg(&plist))?;
    run(Command::new("plutil")
        .args(["-replace", "0.BundleIsRelocatable", "-bool", "NO"])
        .arg(&plist))?;
    let pkgs = work.join("pkgs");
    std::fs::create_dir_all(&pkgs).map_err(|e| e.to_string())?;
    run(Command::new("pkgbuild")
        .arg("--root")
        .arg(&stage)
        .arg("--component-plist")
        .arg(&plist)
        .args(["--identifier", &meta.bundle_id, "--version", &meta.version])
        .args(["--install-location", "/Applications"])
        .arg(pkgs.join("app.pkg")))?;

    let resources = work.join("resources");
    util::copy(&meta.license, &resources.join("LICENSE.txt"))?;
    let distribution = work.join("distribution.xml");
    util::render(
        &util::root().join("installer/macos/distribution.xml"),
        &distribution,
        &[
            ("PRODUCT_NAME", &meta.product_name),
            ("BUNDLE_ID", &meta.bundle_id),
            ("VERSION", &meta.version),
        ],
    )?;
    let out = util::dist_dir().join(format!("{}.pkg", meta.asset("macos-universal")));
    let mut product = Command::new("productbuild");
    product
        .arg("--distribution")
        .arg(&distribution)
        .arg("--package-path")
        .arg(&pkgs)
        .arg("--resources")
        .arg(&resources);
    if let Ok(identity) = std::env::var("MACOS_INSTALLER_IDENTITY") {
        product.args(["--sign", &identity]);
    }
    product.arg(&out);
    run(&mut product)?;
    notarize(&out)?;
    Ok(vec![out])
}

/// Notarize and staple when a `notarytool` keychain profile is configured.
#[cfg(target_os = "macos")]
pub fn notarize(file: &std::path::Path) -> Result<()> {
    let Ok(profile) = std::env::var("MACOS_NOTARY_PROFILE") else {
        return Ok(());
    };
    let submit = if file.extension().is_some_and(|e| e == "app") {
        let zip = file.with_extension("zip");
        run(Command::new("ditto")
            .args(["-c", "-k", "--keepParent"])
            .arg(file)
            .arg(&zip))?;
        zip
    } else {
        file.to_owned()
    };
    run(Command::new("xcrun").args(["notarytool", "submit"]).arg(&submit).args([
        "--keychain-profile",
        &profile,
        "--wait",
    ]))?;
    run(Command::new("xcrun").args(["stapler", "staple"]).arg(file))
}
