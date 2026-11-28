//! `dist/SHA256SUMS` over every release asset, signed with minisign when a key is
//! configured. The built-in updater refuses to install anything whose checksum is
//! not in a `SHA256SUMS` signed by the key compiled into the app.
//!
//! Signing: set `MINISIGN_SECRET_KEY_FILE` to a key made with
//! `minisign -G -W -p vijigit.pub -s vijigit.key` (`-W`: no password prompt), and
//! build the app with `VIJIGIT_UPDATE_PUBLIC_KEY` set to the base64 line of the
//! matching `vijigit.pub`.
use crate::{Result, bail, util};
use sha2::{Digest, Sha256};
use std::process::Command;

pub fn write() -> Result<()> {
    let dist = util::dist_dir();
    let mut names = std::fs::read_dir(&dist)
        .map_err(|e| format!("reading {}: {e}", dist.display()))?
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| !name.starts_with("SHA256SUMS"))
        .collect::<Vec<_>>();
    if names.is_empty() {
        bail!("dist/ is empty; build the installers and packages first");
    }
    names.sort();
    let mut sums = String::new();
    for name in &names {
        let bytes = std::fs::read(dist.join(name)).map_err(|e| e.to_string())?;
        let hash = Sha256::digest(&bytes);
        let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
        sums.push_str(&format!("{hex}  {name}\n"));
    }
    let file = dist.join("SHA256SUMS");
    util::write(&file, &sums)?;
    println!("wrote {} ({} assets)", file.display(), names.len());
    match std::env::var_os("MINISIGN_SECRET_KEY_FILE") {
        Some(key) => {
            let version = std::env::var("RELEASE_VERSION").unwrap_or_default();
            util::run(
                Command::new("minisign")
                    .arg("-S")
                    .arg("-s")
                    .arg(key)
                    .arg("-m")
                    .arg(&file)
                    .arg("-t")
                    .arg(format!("VijiGit {version} release checksums").trim()),
            )?;
            println!("signed {}.minisig", file.display());
        }
        None => eprintln!("note: MINISIGN_SECRET_KEY_FILE is not set; SHA256SUMS is unsigned"),
    }
    Ok(())
}
