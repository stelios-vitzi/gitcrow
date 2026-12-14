//! Reads `[package.metadata.installer]` from the app crate: the single source of
//! truth for every platform's installer.
use crate::{Result, bail, util};
use serde_json::Value;
use std::{path::PathBuf, process::Command};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    User,
    Machine,
}

pub struct Meta {
    pub package: String,
    pub binary: String,
    pub version: String,
    pub description: String,
    pub product_name: String,
    pub bundle_id: String,
    pub publisher: String,
    pub windows_app_id: String,
    pub default_scope: Scope,
    pub license: PathBuf,
    pub icon_ico: PathBuf,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub icon_icns: PathBuf,
    pub icon_png: PathBuf,
    /// Extra license files shipped next to the binary (bundled fonts).
    pub notices: Vec<PathBuf>,
}

impl Meta {
    /// Windows file versions must be numeric: `major.minor.patch`.
    pub fn numeric_version(&self) -> String {
        self.version
            .split(['-', '+'])
            .next()
            .unwrap_or(&self.version)
            .to_owned()
    }

    /// `gitcrow-<version>-<platform>`: the stem of every release asset.
    pub fn asset(&self, platform: &str) -> String {
        format!("{}-{}-{platform}", self.binary, self.version)
    }
}

pub fn load() -> Result<Meta> {
    let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(util::root())
        .output()
        .map_err(|e| format!("running cargo metadata: {e}"))?;
    if !out.status.success() {
        bail!("cargo metadata failed: {}", String::from_utf8_lossy(&out.stderr));
    }
    let v: Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let packages = v["packages"].as_array().ok_or("no packages")?;
    let pkg = packages
        .iter()
        .find(|p| !p["metadata"]["installer"].is_null())
        .ok_or("no crate has [package.metadata.installer]")?;
    let m = &pkg["metadata"]["installer"];
    let dir = PathBuf::from(pkg["manifest_path"].as_str().unwrap_or_default())
        .parent()
        .map(PathBuf::from)
        .unwrap_or_default();
    let text = |key: &str| -> Result<String> {
        m[key]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| format!("[package.metadata.installer] is missing `{key}`"))
    };
    let path = |key: &str| -> Result<PathBuf> {
        let file = dir.join(text(key)?);
        if !file.exists() {
            bail!("{} (from `{key}`) does not exist", file.display());
        }
        Ok(file)
    };
    let windows_app_id = text("windows-app-id")?;
    if windows_app_id.len() != 36 {
        bail!("windows-app-id must be a GUID; generate it once and never change it");
    }
    Ok(Meta {
        package: pkg["name"].as_str().unwrap_or_default().to_owned(),
        binary: text("binary").unwrap_or_else(|_| pkg["name"].as_str().unwrap_or_default().to_owned()),
        version: pkg["version"].as_str().unwrap_or_default().to_owned(),
        description: pkg["description"].as_str().unwrap_or_default().to_owned(),
        product_name: text("product-name")?,
        bundle_id: text("bundle-id")?,
        publisher: text("publisher")?,
        windows_app_id,
        default_scope: match text("default-scope").as_deref() {
            Ok("machine") => Scope::Machine,
            _ => Scope::User,
        },
        license: path("license")?,
        icon_ico: path("icon-ico")?,
        icon_icns: path("icon-icns")?,
        icon_png: path("icon-png")?,
        notices: m["notices"]
            .as_array()
            .map(|list| list.iter().filter_map(Value::as_str).map(|p| dir.join(p)).collect())
            .unwrap_or_default(),
    })
}
