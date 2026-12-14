//! The built-in updater.
//!
//! 1. **Check.** List GitHub releases (the release workflow publishes unsigned builds
//!    as pre-releases with `--latest=false`, so `/releases/latest` would miss them) and
//!    pick the newest version above this one on the chosen channel.
//! 2. **Download.** Fetch `SHA256SUMS` and its minisign signature, verify the signature
//!    with the public key compiled into this binary, then download the asset for this
//!    OS, architecture and install type and check it against the signed sum. A
//!    compromised release cannot ship a matching checksum without the signing key.
//! 3. **Install.** How depends on how GitCrow was installed (the `install-source`
//!    marker written by `cargo xtask installer`):
//!    - zip / tarball (no marker): replace the executable, or the whole `.app` bundle on
//!      macOS, then offer a restart;
//!    - Windows setup: run the new setup for the same users and exit; it reopens GitCrow;
//!    - macOS `.pkg`: open the new package in Installer and exit;
//!    - Linux `install.sh --user`: replace the binary in `~/.local/lib`;
//!    - Linux `install.sh --system`: notify only; updating needs the installer again.
//!
//! Builds without a compiled-in key (local and unsigned CI builds) only notify.
use crate::{
    http,
    model::{AppError, Result},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    cmp::Ordering,
    path::{Path, PathBuf},
    process::Command,
};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// `owner/name` of the GitHub repository that publishes releases.
pub const REPOSITORY: &str = match option_env!("GITCROW_UPDATE_REPOSITORY") {
    Some(repository) => repository,
    None => "stelios-vitzi/gitcrow",
};

/// The minisign public key (base64 line from `minisign.pub`) that signs `SHA256SUMS`.
/// Set at build time by the release workflow.
pub const PUBLIC_KEY: Option<&str> = option_env!("GITCROW_UPDATE_PUBLIC_KEY");

const SUMS: &str = "SHA256SUMS";
const MAX_ASSET: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Channel {
    #[default]
    Stable,
    Prerelease,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// Tell the user; download only when asked.
    #[default]
    Notify,
    /// Download in the background and offer a restart.
    Download,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub channel: Channel,
    pub mode: Mode,
    /// Hours between automatic checks; 0 checks only when asked.
    pub interval_hours: u32,
    /// A version the user chose to skip.
    pub skipped: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            channel: Channel::Stable,
            mode: Mode::Notify,
            interval_hours: 24,
            skipped: String::new(),
        }
    }
}

// ── Versions ─────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    core: [u64; 3],
    pre: Vec<String>,
}

impl Version {
    /// `1.2.3`, `v1.2.3-beta.2`, `1.2.3+build` (build metadata is ignored).
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim().trim_start_matches('v');
        let text = text.split('+').next()?;
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) => (core, pre.split('.').map(str::to_owned).collect()),
            None => (text, Vec::new()),
        };
        let mut numbers = core.split('.').map(|n| n.parse::<u64>().ok());
        let version = Self {
            core: [numbers.next()??, numbers.next()??, numbers.next()??],
            pre,
        };
        numbers.next().is_none().then_some(version)
    }

    pub fn is_prerelease(&self) -> bool {
        !self.pre.is_empty()
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.core
            .cmp(&other.core)
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => {
                    for (a, b) in self.pre.iter().zip(&other.pre) {
                        let order = match (a.parse::<u64>(), b.parse::<u64>()) {
                            (Ok(a), Ok(b)) => a.cmp(&b),
                            (Ok(_), Err(_)) => Ordering::Less,
                            (Err(_), Ok(_)) => Ordering::Greater,
                            (Err(_), Err(_)) => a.cmp(b),
                        };
                        if order != Ordering::Equal {
                            return order;
                        }
                    }
                    self.pre.len().cmp(&other.pre.len())
                }
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

// ── Releases ─────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Asset {
    pub name: String,
    #[serde(rename = "browser_download_url")]
    pub url: String,
    pub size: u64,
}

#[derive(Debug, Clone, Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    draft: bool,
    prerelease: bool,
    html_url: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    pub version: String,
    pub prerelease: bool,
    pub notes: String,
    pub page: String,
    pub assets: Vec<Asset>,
}

/// The newest release above `current` that the channel allows, from a GitHub
/// `/releases` listing.
pub fn newest(listing: &[u8], channel: Channel, current: &str) -> Result<Option<Update>> {
    let releases: Vec<Release> = serde_json::from_slice(listing)
        .map_err(|e| AppError::new("update", format!("Unexpected release listing: {e}")))?;
    let current = Version::parse(current).ok_or_else(|| AppError::new("update", "Invalid running version."))?;
    let best = releases
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|r| Some((Version::parse(&r.tag_name)?, r)))
        .filter(|(v, r)| channel == Channel::Prerelease || (!r.prerelease && !v.is_prerelease()))
        .filter(|(v, _)| *v > current)
        .max_by(|(a, _), (b, _)| a.cmp(b));
    Ok(best.map(|(version, release)| Update {
        version: release.tag_name.trim_start_matches('v').to_owned(),
        prerelease: release.prerelease || version.is_prerelease(),
        notes: release.body.unwrap_or_default(),
        page: release.html_url,
        assets: release.assets,
    }))
}

pub fn check(channel: Channel) -> Result<Option<Update>> {
    let url = format!("https://api.github.com/repos/{REPOSITORY}/releases?per_page=30");
    let listing = http::get(&url, 8 * 1024 * 1024, "application/vnd.github+json")?;
    newest(&listing, channel, CURRENT)
}

// ── Install type ─────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Install {
    /// Unpacked from a zip or tarball.
    Portable,
    /// Windows setup; `per_user` when installed "just for me".
    Setup { per_user: bool },
    /// macOS Installer package.
    Pkg,
    /// Linux `install.sh --user`.
    LinuxUser,
    /// Linux `install.sh --system`: updating needs administrator rights.
    LinuxSystem,
    /// Debian package: updates come through the package manager.
    Deb,
}

impl Install {
    pub fn can_install(self) -> bool {
        !matches!(self, Self::LinuxSystem | Self::Deb)
    }

    pub fn describe(self) -> &'static str {
        match self {
            Self::Portable => "portable copy",
            Self::Setup { per_user: true } => "Windows installer, just for you",
            Self::Setup { per_user: false } => "Windows installer, all users",
            Self::Pkg => "macOS installer package",
            Self::LinuxUser => "installed for you",
            Self::LinuxSystem => "installed for all users",
            Self::Deb => "Debian package",
        }
    }
}

fn executable() -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    Ok(exe.canonicalize().unwrap_or(exe))
}

/// The `.app` bundle the executable runs from, on macOS.
fn bundle(exe: &Path) -> Option<PathBuf> {
    let bundle = exe.parent()?.parent()?.parent()?;
    (bundle.extension().is_some_and(|e| e == "app") && exe.parent()?.ends_with("Contents/MacOS"))
        .then(|| bundle.to_owned())
}

/// Where the installer leaves its `install-source` marker for this executable.
fn marker(exe: &Path) -> PathBuf {
    match bundle(exe) {
        Some(app) => app.join("Contents/Resources/install-source"),
        None => exe.with_file_name("install-source"),
    }
}

pub fn install_kind() -> Install {
    let Ok(exe) = executable() else {
        return Install::Portable;
    };
    let source = std::fs::read_to_string(marker(&exe)).unwrap_or_default();
    match source.trim() {
        "setup-user" => Install::Setup { per_user: true },
        "setup-system" => Install::Setup { per_user: false },
        "pkg" => Install::Pkg,
        "linux-user" => Install::LinuxUser,
        "linux-system" => Install::LinuxSystem,
        "deb" => Install::Deb,
        _ => Install::Portable,
    }
}

/// The release asset suffix for this platform and install type.
pub fn asset_suffix(install: Install) -> Option<&'static str> {
    let arch = std::env::consts::ARCH;
    Some(match (std::env::consts::OS, arch, install) {
        ("windows", "x86_64", Install::Setup { .. }) => "-windows-x64-setup.exe",
        ("windows", "aarch64", Install::Setup { .. }) => "-windows-arm64-setup.exe",
        ("windows", "x86_64", _) => "-windows-x64.zip",
        ("windows", "aarch64", _) => "-windows-arm64.zip",
        ("macos", _, Install::Pkg) => "-macos-universal.pkg",
        ("macos", _, _) => "-macos-universal.tar.gz",
        ("linux", "x86_64", Install::Deb) => "-linux-x64.deb",
        ("linux", "aarch64", Install::Deb) => "-linux-arm64.deb",
        ("linux", "x86_64", _) => "-linux-x64.tar.gz",
        ("linux", "aarch64", _) => "-linux-arm64.tar.gz",
        _ => return None,
    })
}

pub fn asset(update: &Update, install: Install) -> Option<&Asset> {
    let suffix = asset_suffix(install)?;
    update.assets.iter().find(|a| a.name.ends_with(suffix))
}

// ── Download and verify ──────────────────────────────────────────────

/// Check the minisign signature of `sums` and return the SHA-256 it lists for `name`.
pub fn signed_sum(public_key: &str, sums: &[u8], signature: &str, name: &str) -> Result<String> {
    let key = minisign_verify::PublicKey::from_base64(public_key.trim())
        .or_else(|_| minisign_verify::PublicKey::decode(public_key))
        .map_err(|e| AppError::new("update", format!("The update key in this build is invalid: {e}")))?;
    let signature = minisign_verify::Signature::decode(signature)
        .map_err(|e| AppError::new("update", format!("The release signature is malformed: {e}")))?;
    key.verify(sums, &signature, false).map_err(|_| {
        AppError::new(
            "updateSignature",
            "The release checksums are not signed with the GitCrow release key. The update was not installed.",
        )
    })?;
    let text = std::str::from_utf8(sums).map_err(|_| AppError::new("update", "SHA256SUMS is not text."))?;
    text.lines()
        .filter_map(|line| {
            let (hash, file) = line.split_once(char::is_whitespace)?;
            Some((hash, file.trim_start().trim_start_matches('*')))
        })
        .find(|(_, file)| *file == name)
        .map(|(hash, _)| hash.to_ascii_lowercase())
        .filter(|hash| hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| AppError::new("update", format!("SHA256SUMS does not list {name}.")))
}

fn sha256_file(path: &Path) -> Result<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 16];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

pub fn download_dir() -> PathBuf {
    crate::data_dir().join("updates")
}

/// Download and verify the asset for this installation. Returns the verified file.
pub fn download(update: &Update, install: Install) -> Result<PathBuf> {
    let key = PUBLIC_KEY.ok_or_else(|| {
        AppError::new(
            "updateUnsigned",
            "This build cannot verify update signatures. Download the new version from the release page.",
        )
    })?;
    if !install.can_install() {
        return Err(AppError::new(
            "update",
            "GitCrow is installed for all users. Run the new installer with administrator rights to update.",
        ));
    }
    let asset = asset(update, install)
        .ok_or_else(|| AppError::new("update", "This release has no download for this platform."))?;
    let find = |name: &str| {
        update
            .assets
            .iter()
            .find(|a| a.name == name)
            .ok_or_else(|| AppError::new("update", format!("The release has no {name}; it cannot be verified.")))
    };
    let sums = http::get(&find(SUMS)?.url, 256 * 1024, "application/octet-stream")?;
    let signature = http::get(
        &find(&format!("{SUMS}.minisig"))?.url,
        16 * 1024,
        "application/octet-stream",
    )?;
    let signature = String::from_utf8_lossy(&signature);
    let expected = signed_sum(key, &sums, &signature, &asset.name)?;
    if asset.name.contains(['/', '\\']) || asset.name.starts_with('.') {
        return Err(AppError::new("update", "Unexpected asset name."));
    }
    let dir = download_dir().join(&update.version);
    std::fs::create_dir_all(&dir)?;
    let file = dir.join(&asset.name);
    if !file.is_file() || sha256_file(&file)? != expected {
        http::download(&asset.url, &file, asset.size.clamp(1, MAX_ASSET) + 1024)?;
    }
    let actual = sha256_file(&file)?;
    if actual != expected {
        let _ = std::fs::remove_file(&file);
        return Err(AppError::new(
            "updateSignature",
            "The download does not match its signed checksum. The update was not installed.",
        ));
    }
    Ok(file)
}

// ── Install ──────────────────────────────────────────────────────────

/// What the app should do after [`install`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum After {
    /// Files were replaced; start this program and exit.
    Restart(PathBuf),
    /// An installer is running; exit so it can replace the files.
    Exit,
}

fn tar() -> PathBuf {
    // Windows 10+ ships bsdtar, which also unpacks zip archives.
    #[cfg(windows)]
    if let Some(root) = std::env::var_os("SystemRoot") {
        let system = Path::new(&root).join("System32").join("tar.exe");
        if system.is_file() {
            return system;
        }
    }
    PathBuf::from("tar")
}

fn extract(archive: &Path, into: &Path) -> Result<()> {
    if into.exists() {
        std::fs::remove_dir_all(into)?;
    }
    std::fs::create_dir_all(into)?;
    let mut command = Command::new(tar());
    crate::git::hidden(&mut command);
    let status = command.arg("-xf").arg(archive).arg("-C").arg(into).status()?;
    if !status.success() {
        return Err(AppError::new(
            "update",
            format!("Could not unpack {}.", archive.display()),
        ));
    }
    Ok(())
}

/// Find `name` (a file or `.app` directory) at the top of `dir` or one level down.
fn find_in(dir: &Path, name: &str) -> Option<PathBuf> {
    let direct = dir.join(name);
    if direct.exists() {
        return Some(direct);
    }
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path().join(name))
        .find(|p| p.exists())
}

/// Swap `new` into `target`'s place. A running Windows executable cannot be
/// overwritten but can be renamed, so the old file moves aside first and is
/// deleted on the next start ([`clean_up`]).
fn replace_file(target: &Path, new: &Path) -> Result<()> {
    let staged = target.with_extension("new");
    std::fs::copy(new, &staged)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))?;
    }
    if cfg!(windows) {
        let old = target.with_extension("old");
        let _ = std::fs::remove_file(&old);
        std::fs::rename(target, &old)?;
        if let Err(e) = std::fs::rename(&staged, target) {
            let _ = std::fs::rename(&old, target);
            return Err(e.into());
        }
    } else {
        std::fs::rename(&staged, target)?;
    }
    Ok(())
}

fn replace_bundle(target: &Path, new: &Path) -> Result<()> {
    let old = target.with_extension("app.old");
    if old.exists() {
        std::fs::remove_dir_all(&old)?;
    }
    std::fs::rename(target, &old)?;
    if let Err(e) = std::fs::rename(new, target) {
        let _ = std::fs::rename(&old, target);
        return Err(e.into());
    }
    let _ = std::fs::remove_dir_all(&old);
    Ok(())
}

pub fn install(file: &Path, install: Install) -> Result<After> {
    let exe = executable()?;
    match install {
        Install::Setup { per_user } => {
            Command::new(file)
                .args(["/SILENT", "/SP-", "/NORESTART", "/RELAUNCH=1"])
                .arg(if per_user { "/CURRENTUSER" } else { "/ALLUSERS" })
                .spawn()?;
            Ok(After::Exit)
        }
        Install::Pkg => {
            Command::new("open").arg(file).spawn()?;
            Ok(After::Exit)
        }
        Install::Deb => Err(AppError::new(
            "update",
            "GitCrow was installed from a Debian package. Install the new .deb from the release page.",
        )),
        Install::LinuxSystem => Err(AppError::new(
            "update",
            "GitCrow is installed for all users. Run the new installer with administrator rights to update.",
        )),
        Install::Portable | Install::LinuxUser => {
            let unpacked = file.with_extension("unpacked");
            extract(file, &unpacked)?;
            if let Some(app) = bundle(&exe) {
                let new = find_in(&unpacked, "GitCrow.app")
                    .ok_or_else(|| AppError::new("update", "The update has no GitCrow.app."))?;
                replace_bundle(&app, &new)?;
                let _ = std::fs::remove_dir_all(&unpacked);
                return Ok(After::Restart(app));
            }
            let name = if cfg!(windows) { "gitcrow.exe" } else { "gitcrow" };
            let new = find_in(&unpacked, name)
                .ok_or_else(|| AppError::new("update", format!("The update has no {name}.")))?;
            replace_file(&exe, &new)?;
            let _ = std::fs::remove_dir_all(&unpacked);
            Ok(After::Restart(exe))
        }
    }
}

/// Start the updated program (an executable, or an `.app` bundle on macOS).
pub fn relaunch(program: &Path) -> Result<()> {
    if program.extension().is_some_and(|e| e == "app") {
        Command::new("open").arg("-n").arg(program).spawn()?;
    } else {
        Command::new(program).spawn()?;
    }
    Ok(())
}

/// Remove what a previous update left behind: the renamed old executable and
/// downloads of versions that are now installed.
pub fn clean_up() {
    if let Ok(exe) = executable() {
        let _ = std::fs::remove_file(exe.with_extension("old"));
    }
    let Ok(entries) = std::fs::read_dir(download_dir()) else {
        return;
    };
    let current = Version::parse(CURRENT);
    for entry in entries.flatten() {
        let installed = Version::parse(&entry.file_name().to_string_lossy())
            .zip(current.clone())
            .is_none_or(|(v, c)| v <= c);
        if installed {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_versions_like_semver() {
        let v = |s| Version::parse(s).unwrap();
        assert!(v("1.0.0") > v("1.0.0-rc.1"));
        assert!(v("1.0.0-rc.2") > v("1.0.0-rc.1"));
        assert!(v("1.0.0-rc.10") > v("1.0.0-rc.2"));
        assert!(v("1.0.0-beta") > v("1.0.0-alpha.9"));
        assert!(v("1.0.0-alpha.1") > v("1.0.0-alpha"));
        assert!(v("v0.10.0") > v("0.9.9"));
        assert_eq!(v("1.2.3+build"), v("1.2.3"));
        assert!(Version::parse("1.2").is_none());
        assert!(Version::parse("1.2.3.4").is_none());
    }

    fn listing() -> Vec<u8> {
        serde_json::json!([
            {"tag_name": "0.4.0-beta.1", "draft": false, "prerelease": true, "html_url": "p4b", "assets": []},
            {"tag_name": "0.3.1", "draft": false, "prerelease": false, "html_url": "p31", "body": "Fixes",
             "assets": [{"name": "gitcrow-0.3.1-windows-x64-setup.exe", "browser_download_url": "https://x/a.exe", "size": 9}]},
            {"tag_name": "0.5.0", "draft": true, "prerelease": false, "html_url": "draft", "assets": []},
            {"tag_name": "not-a-version", "draft": false, "prerelease": false, "html_url": "x", "assets": []}
        ])
        .to_string()
        .into_bytes()
    }

    #[test]
    fn picks_the_newest_release_on_the_channel() {
        let stable = newest(&listing(), Channel::Stable, "0.2.0").unwrap().unwrap();
        assert_eq!(stable.version, "0.3.1");
        assert_eq!(stable.notes, "Fixes");
        let pre = newest(&listing(), Channel::Prerelease, "0.2.0").unwrap().unwrap();
        assert_eq!(pre.version, "0.4.0-beta.1");
        assert!(pre.prerelease);
        assert!(newest(&listing(), Channel::Prerelease, "0.4.0").unwrap().is_none());
    }

    #[test]
    fn verifies_signed_checksums() {
        // Signed before the app was renamed, so the signed text keeps the old file name.
        // A real minisign key and prehashed signature (Ed25519 over BLAKE2b-512).
        let public = "RWTG44xqhb4zkC+03l2AEhBVvsq5iLqizt0QKlu8Q4ok83fCRf7I2hnx";
        let sums = b"3d8f2c1e0d86c3e7f5f6b6a8c8b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b9  vijigit-0.3.1-windows-x64.msi
";
        let signature = "untrusted comment: signature from minisign secret key
RUTG44xqhb4zkO2F1EKrYR3QYbN+tTyLC+8Ef5ZJtTvMfGlUCCxGsBy9vJQycvH5gkBQemf2Hvttt2UN6QYXCaFP8QUkQ5iZ1Ac=
trusted comment: timestamp:1764288000	file:SHA256SUMS	hashed
g+XVp67FzS8xT4hj1SrPp+7S7HDP5IW1+kDAp3JmIHN/4smY6UMuQgcr8fQAIeQ1AY6C0U/jzh0f5m2/SdBqCQ==
";
        let name = "vijigit-0.3.1-windows-x64.msi";
        assert_eq!(
            signed_sum(public, sums, signature, name).unwrap(),
            "3d8f2c1e0d86c3e7f5f6b6a8c8b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b9"
        );
        assert!(signed_sum(public, sums, signature, "other.zip").is_err());
        // One changed byte in the checksums breaks the signature.
        let mut tampered = sums.to_vec();
        tampered[0] = b'4';
        assert_eq!(
            signed_sum(public, &tampered, signature, name).unwrap_err().code,
            "updateSignature"
        );
        assert!(signed_sum("not a key", sums, signature, name).is_err());
    }

    #[test]
    fn asset_matches_install_type() {
        let update = Update {
            version: "0.3.1".into(),
            prerelease: false,
            notes: String::new(),
            page: String::new(),
            assets: [
                "-windows-x64-setup.exe",
                "-windows-x64.zip",
                "-macos-universal.pkg",
                "-macos-universal.tar.gz",
                "-linux-x64.tar.gz",
            ]
            .iter()
            .map(|s| Asset {
                name: format!("gitcrow-0.3.1{s}"),
                url: String::new(),
                size: 1,
            })
            .collect(),
        };
        if let Some(suffix) = asset_suffix(Install::Portable) {
            assert!(asset(&update, Install::Portable).unwrap().name.ends_with(suffix));
        }
        if cfg!(all(windows, target_arch = "x86_64")) {
            let setup = asset(&update, Install::Setup { per_user: true }).unwrap();
            assert_eq!(setup.name, "gitcrow-0.3.1-windows-x64-setup.exe");
        }
    }
}
