//! Linux: the binary plus `install.sh`, which asks "only me" (`~/.local`) or "all
//! users" (`/usr/local` through sudo/pkexec). Ships as a tarball, plus a
//! self-extracting `.run` when `makeself` is installed, and a `.deb` for Debian and
//! Ubuntu when the Debian packaging tools are (`sudo apt install dpkg-dev`).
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
    if util::has_tool("dpkg-deb", "--version") && util::has_tool("dpkg-shlibdeps", "--help") {
        outs.push(deb(meta, arch, &exe)?);
    } else {
        eprintln!("note: install dpkg-dev to also produce a .deb package");
    }
    Ok(outs)
}

/// A Debian package that installs for all users under `/usr`. Its updates come through the
/// package manager, so its `install-source` marker tells the built-in updater to only announce them.
fn deb(meta: &Meta, arch: &str, exe: &std::path::Path) -> Result<PathBuf> {
    let deb_arch = if arch == "arm64" { "arm64" } else { "amd64" };
    // Debian sorts `~` before anything, so 0.3.0~rc.1 comes before 0.3.0.
    let version = meta.version.replacen('-', "~", 1);
    let work = util::work_dir("deb")?;
    let package = work.join(&meta.binary);
    let lib = package.join("usr/lib").join(&meta.bundle_id);
    util::copy(exe, &lib.join(&meta.binary))?;
    util::copy(&meta.license, &lib.join("LICENSE"))?;
    for notice in &meta.notices {
        util::copy(notice, &lib.join(notice.file_name().unwrap()))?;
    }
    util::write(&lib.join("install-source"), "deb\n")?;
    let bin = package.join("usr/bin");
    std::fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        format!("../lib/{}/{}", meta.bundle_id, meta.binary),
        bin.join(&meta.binary),
    )
    .map_err(|e| e.to_string())?;
    util::copy(
        &meta.icon_png,
        &package.join(format!("usr/share/icons/hicolor/256x256/apps/{}.png", meta.bundle_id)),
    )?;
    util::write(
        &package.join(format!("usr/share/applications/{}.desktop", meta.bundle_id)),
        &format!(
            "[Desktop Entry]\nType=Application\nName={}\nComment={}\nExec={} %f\nIcon={}\nStartupWMClass={}\nTerminal=false\nCategories=Development;RevisionControl;\n",
            meta.product_name, meta.description, meta.binary, meta.bundle_id, meta.bundle_id
        ),
    )?;
    util::copy(
        &meta.license,
        &package.join(format!("usr/share/doc/{}/copyright", meta.binary)),
    )?;
    // dpkg-shlibdeps reads a source control file next to the package tree.
    util::write(
        &work.join("debian/control"),
        &format!(
            "Source: {0}\nMaintainer: {1}\n\nPackage: {0}\nArchitecture: any\nDescription: {2}\n",
            meta.binary, meta.publisher, meta.description
        ),
    )?;
    let output = Command::new("dpkg-shlibdeps")
        .arg("-O")
        .arg(format!("-e{}/usr/lib/{}/{}", meta.binary, meta.bundle_id, meta.binary))
        .current_dir(&work)
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        crate::bail!("dpkg-shlibdeps failed: {}", String::from_utf8_lossy(&output.stderr));
    }
    let shlibs = String::from_utf8_lossy(&output.stdout);
    let depends = shlibs
        .lines()
        .find_map(|line| line.strip_prefix("shlibs:Depends="))
        .ok_or("dpkg-shlibdeps listed no dependencies")?;
    let size: u64 = walk_size(&package);
    util::write(
        &package.join("DEBIAN/control"),
        &format!(
            "Package: {}\nVersion: {version}\nArchitecture: {deb_arch}\nMaintainer: {}\nInstalled-Size: {}\nSection: vcs\nPriority: optional\nHomepage: https://github.com/stelios-vitzi/gitcrow\nDepends: {depends}, git, curl, libgl1, libxkbcommon0, libwayland-client0, libx11-6, libxcursor1, libxi6, libxrandr2\nDescription: {}\n Native desktop Git client with history, staging, rebase and recovery.\n",
            meta.binary,
            meta.publisher,
            size.div_ceil(1024),
            meta.description
        ),
    )?;
    #[cfg(unix)]
    {
        util::make_executable(&lib.join(&meta.binary))?;
        std::fs::remove_dir_all(work.join("debian")).map_err(|e| e.to_string())?;
    }
    let file = util::dist_dir().join(format!("{}.deb", meta.asset(&format!("linux-{arch}"))));
    run(Command::new("dpkg-deb")
        .args(["--root-owner-group", "-Zxz", "--build"])
        .arg(&package)
        .arg(&file))?;
    Ok(file)
}

fn walk_size(dir: &std::path::Path) -> u64 {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| match entry.metadata() {
            Ok(meta) if meta.is_dir() => walk_size(&entry.path()),
            Ok(meta) => meta.len(),
            Err(_) => 0,
        })
        .sum()
}
