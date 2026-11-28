//! Linux: the binary plus `install.sh`, which asks "only me" (`~/.local`) or "all
//! users" (`/usr/local` through sudo/pkexec). Ships as a tarball, plus a
//! self-extracting `.run` when `makeself` is installed.
use crate::{
    Result,
    meta::{Meta, Scope},
    util::{self, run},
};
use std::{path::PathBuf, process::Command};

pub fn triple(arch: &str) -> &'static str {
    if arch == "arm64" {
        "aarch64-unknown-linux-gnu"
    } else {
        "x86_64-unknown-linux-gnu"
    }
}

pub fn build(meta: &Meta, arch: &str, skip_build: bool) -> Result<Vec<PathBuf>> {
    let exe = util::binary(meta, triple(arch), skip_build)?;
    // `-installer` keeps this tarball apart from the portable one the updater downloads.
    let name = format!("{}-installer", meta.asset(&format!("linux-{arch}")));
    let work = util::work_dir("linux")?;
    let stage = work.join(&name);
    let payload = stage.join("payload");
    util::copy(&exe, &payload.join(&meta.binary))?;
    util::copy(&meta.icon_png, &payload.join("icon.png"))?;
    util::copy(&meta.license, &stage.join("LICENSE"))?;
    for notice in &meta.notices {
        util::copy(notice, &payload.join(notice.file_name().unwrap()))?;
    }
    let script = stage.join("install.sh");
    util::render(
        &util::root().join("installer/linux/install.sh"),
        &script,
        &[
            ("APP_ID", &meta.bundle_id),
            ("BINARY", &meta.binary),
            ("PRODUCT_NAME", &meta.product_name),
            ("VERSION", &meta.version),
            ("DESCRIPTION", &meta.description),
            (
                "DEFAULT_SCOPE",
                if meta.default_scope == Scope::Machine {
                    "system"
                } else {
                    "user"
                },
            ),
        ],
    )?;
    #[cfg(unix)]
    {
        util::make_executable(&script)?;
        util::make_executable(&payload.join(&meta.binary))?;
    }
    let mut outs = Vec::new();
    let tarball = util::dist_dir().join(format!("{name}.tar.gz"));
    run(util::tar().arg("-czf").arg(&tarball).arg("-C").arg(&work).arg(&name))?;
    outs.push(tarball);
    if util::has_tool("makeself", "--version") {
        let file = util::dist_dir().join(format!("{name}.run"));
        run(Command::new("makeself")
            .args(["--quiet", "--nox11"])
            .arg(&stage)
            .arg(&file)
            .arg(format!("{} {} installer", meta.product_name, meta.version))
            .arg("./install.sh"))?;
        outs.push(file);
    } else {
        eprintln!("note: install `makeself` to also produce a self-extracting .run installer");
    }
    Ok(outs)
}
