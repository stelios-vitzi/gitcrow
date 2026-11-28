//! Portable archives: unpack and run, no installer. These are also what the built-in
//! updater downloads for portable copies, so each holds the binary (or `.app`) at
//! its top level and no `install-source` marker.
use crate::{Result, meta::Meta, util};
use std::path::PathBuf;

pub fn windows(meta: &Meta, arch: &str, skip_build: bool) -> Result<Vec<PathBuf>> {
    let exe = util::binary(meta, crate::windows::triple(arch), skip_build)?;
    crate::windows::sign(&exe)?;
    let stage = stage(meta, &exe)?;
    let out = util::dist_dir().join(format!("{}.zip", meta.asset(&format!("windows-{arch}"))));
    let _ = std::fs::remove_file(&out);
    // bsdtar picks the zip format from the extension with -a.
    util::run(
        util::tar()
            .arg("-a")
            .arg("-cf")
            .arg(&out)
            .arg("-C")
            .arg(&stage)
            .arg("."),
    )?;
    Ok(vec![out])
}

pub fn linux(meta: &Meta, arch: &str, skip_build: bool) -> Result<Vec<PathBuf>> {
    let exe = util::binary(meta, crate::linux::triple(arch), skip_build)?;
    let stage = stage(meta, &exe)?;
    #[cfg(unix)]
    util::make_executable(&stage.join(&meta.binary))?;
    let out = util::dist_dir().join(format!("{}.tar.gz", meta.asset(&format!("linux-{arch}"))));
    util::run(util::tar().arg("-czf").arg(&out).arg("-C").arg(&stage).arg("."))?;
    Ok(vec![out])
}

#[cfg(not(target_os = "macos"))]
pub fn macos(_: &Meta, _: bool) -> Result<Vec<PathBuf>> {
    Err("macOS archives are built on macOS".into())
}

#[cfg(target_os = "macos")]
pub fn macos(meta: &Meta, skip_build: bool) -> Result<Vec<PathBuf>> {
    let stage = util::work_dir("portable")?;
    let app = util::mac_app(meta, &stage, skip_build, None)?;
    crate::macos::notarize(&app)?;
    let _ = std::fs::remove_file(app.with_extension("zip"));
    let out = util::dist_dir().join(format!("{}.tar.gz", meta.asset("macos-universal")));
    util::run(
        util::tar()
            .arg("-czf")
            .arg(&out)
            .arg("-C")
            .arg(&stage)
            .arg(app.file_name().unwrap()),
    )?;
    Ok(vec![out])
}

fn stage(meta: &Meta, exe: &std::path::Path) -> Result<PathBuf> {
    let stage = util::work_dir("portable")?;
    util::copy(exe, &stage.join(exe.file_name().unwrap()))?;
    util::copy(&meta.license, &stage.join("LICENSE.txt"))?;
    for notice in &meta.notices {
        util::copy(notice, &stage.join(notice.file_name().unwrap()))?;
    }
    Ok(stage)
}
