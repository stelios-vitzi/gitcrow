pub mod git_cmds;

use crate::db;
use crate::user_identity;
use crate::AppState;
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tauri::{AppHandle, State};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserProfile {
    pub name: String,
    pub email: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHostAccount {
    pub id: String,
    pub provider: String,
    pub host: String,
    pub username: String,
    pub email: Option<String>,
    #[serde(default)]
    pub auth_method: String,
    #[serde(default)]
    pub secret_stored: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalAccount {
    pub id: String,
    pub name: String,
    pub email: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalAccountsState {
    pub accounts: Vec<LocalAccount>,
    pub active_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshKeyInfo {
    pub name: String,
    pub public_key_path: String,
    pub algorithm: String,
    pub public_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledEditorInfo {
    pub id: String,
    pub label: String,
    pub launch_command: String,
}

fn log_cmd_error(scope: &str, err: &str) -> String {
    eprintln!("[rust:{scope}] {err}");
    err.to_string()
}

fn account_secret_service() -> &'static str {
    "vijigit.git.provider.auth"
}

fn account_secret_key(account_id: &str) -> String {
    format!("account:{account_id}")
}

fn user_home_dir() -> Result<PathBuf, String> {
    if let Ok(v) = env::var("HOME") {
        let t = v.trim();
        if !t.is_empty() {
            return Ok(PathBuf::from(t));
        }
    }
    if let Ok(v) = env::var("USERPROFILE") {
        let t = v.trim();
        if !t.is_empty() {
            return Ok(PathBuf::from(t));
        }
    }
    Err("Cannot resolve user home directory".to_string())
}

fn ssh_dir() -> Result<PathBuf, String> {
    Ok(user_home_dir()?.join(".ssh"))
}

fn read_ssh_public_keys(dir: &Path) -> Result<Vec<SshKeyInfo>, String> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    let entries = fs::read_dir(dir).map_err(|e| e.to_string())?;
    for e in entries {
        let entry = e.map_err(|e| e.to_string())?;
        let p = entry.path();
        if p.extension().and_then(|x| x.to_str()) != Some("pub") {
            continue;
        }
        let name = match p.file_name().and_then(|x| x.to_str()) {
            Some(v) => v.to_string(),
            None => continue,
        };
        let content = fs::read_to_string(&p).map_err(|e| e.to_string())?;
        let trimmed = content.trim().to_string();
        if trimmed.is_empty() {
            continue;
        }
        let algorithm = trimmed
            .split_whitespace()
            .next()
            .unwrap_or("unknown")
            .to_string();
        out.push(SshKeyInfo {
            name,
            public_key_path: p.to_string_lossy().to_string(),
            algorithm,
            public_key: trimmed,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

#[tauri::command]
pub fn get_user_profile(state: State<AppState>) -> Result<UserProfile, String> {
    let conn = state
        .db
        .lock()
        .map_err(|e| log_cmd_error("get_user_profile.lock", &e.to_string()))?;
    let name = db::get_meta(&conn, user_identity::META_USER_NAME)
        .map_err(|e| log_cmd_error("get_user_profile.name", &e.to_string()))?
        .unwrap_or_default();
    let email = db::get_meta(&conn, user_identity::META_USER_EMAIL)
        .map_err(|e| log_cmd_error("get_user_profile.email", &e.to_string()))?
        .unwrap_or_default();
    Ok(UserProfile { name, email })
}

#[tauri::command]
pub fn set_user_profile(state: State<AppState>, profile: UserProfile) -> Result<(), String> {
    let conn = state
        .db
        .lock()
        .map_err(|e| log_cmd_error("set_user_profile.lock", &e.to_string()))?;
    db::set_meta(&conn, user_identity::META_USER_NAME, &profile.name)
        .map_err(|e| log_cmd_error("set_user_profile.name", &e.to_string()))?;
    db::set_meta(&conn, user_identity::META_USER_EMAIL, &profile.email)
        .map_err(|e| log_cmd_error("set_user_profile.email", &e.to_string()))?;
    Ok(())
}

#[tauri::command]
pub fn get_git_accounts(state: State<AppState>) -> Result<Vec<GitHostAccount>, String> {
    let conn = state
        .db
        .lock()
        .map_err(|e| log_cmd_error("get_git_accounts.lock", &e.to_string()))?;
    let raw = db::get_meta(&conn, user_identity::META_GIT_ACCOUNTS)
        .map_err(|e| log_cmd_error("get_git_accounts.meta", &e.to_string()))?;
    match raw {
        None => Ok(Vec::new()),
        Some(s) if s.trim().is_empty() => Ok(Vec::new()),
        Some(s) => serde_json::from_str(&s)
            .map_err(|e| log_cmd_error("get_git_accounts.json", &e.to_string())),
    }
}

#[tauri::command]
pub fn set_git_accounts(state: State<AppState>, accounts: Vec<GitHostAccount>) -> Result<(), String> {
    let conn = state
        .db
        .lock()
        .map_err(|e| log_cmd_error("set_git_accounts.lock", &e.to_string()))?;
    let json = serde_json::to_string(&accounts)
        .map_err(|e| log_cmd_error("set_git_accounts.json", &e.to_string()))?;
    db::set_meta(&conn, user_identity::META_GIT_ACCOUNTS, &json)
        .map_err(|e| log_cmd_error("set_git_accounts.meta", &e.to_string()))?;
    Ok(())
}

#[tauri::command]
pub fn set_git_account_secret(account_id: String, secret: String) -> Result<(), String> {
    let id = account_id.trim();
    if id.is_empty() {
        return Err(log_cmd_error("set_git_account_secret.id", "Account id is empty"));
    }
    let s = secret.trim();
    if s.is_empty() {
        return Err(log_cmd_error("set_git_account_secret.secret", "Secret is empty"));
    }
    let entry = keyring::Entry::new(account_secret_service(), &account_secret_key(id))
        .map_err(|e| log_cmd_error("set_git_account_secret.entry", &e.to_string()))?;
    entry
        .set_password(s)
        .map_err(|e| log_cmd_error("set_git_account_secret.set", &e.to_string()))
}

#[tauri::command]
pub fn delete_git_account_secret(account_id: String) -> Result<(), String> {
    let id = account_id.trim();
    if id.is_empty() {
        return Err(log_cmd_error("delete_git_account_secret.id", "Account id is empty"));
    }
    let entry = keyring::Entry::new(account_secret_service(), &account_secret_key(id))
        .map_err(|e| log_cmd_error("delete_git_account_secret.entry", &e.to_string()))?;
    match entry.delete_credential() {
        Ok(_) => Ok(()),
        Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(log_cmd_error("delete_git_account_secret.delete", &e.to_string())),
    }
}

#[tauri::command]
pub fn get_ssh_keys() -> Result<Vec<SshKeyInfo>, String> {
    let dir = ssh_dir()?;
    read_ssh_public_keys(&dir)
}

#[tauri::command]
pub fn generate_ssh_key(
    key_name: String,
    comment: Option<String>,
    passphrase: Option<String>,
) -> Result<SshKeyInfo, String> {
    let name = key_name.trim();
    if name.is_empty() {
        return Err("Key name is empty".to_string());
    }
    let dir = ssh_dir()?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let private_path = dir.join(name);
    let public_path = dir.join(format!("{name}.pub"));
    if private_path.exists() || public_path.exists() {
        return Err(format!("SSH key already exists: {}", private_path.to_string_lossy()));
    }
    let c = comment.unwrap_or_default();
    let p = passphrase.unwrap_or_default();
    let output = Command::new("ssh-keygen")
        .arg("-t")
        .arg("ed25519")
        .arg("-C")
        .arg(c)
        .arg("-f")
        .arg(&private_path)
        .arg("-N")
        .arg(p)
        .output()
        .map_err(|e| format!("Failed to run ssh-keygen: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let msg = if !stderr.is_empty() { stderr } else { stdout };
        return Err(format!("ssh-keygen failed: {msg}"));
    }
    let keys = read_ssh_public_keys(&dir)?;
    keys.into_iter()
        .find(|k| k.name == format!("{name}.pub"))
        .ok_or_else(|| "Generated key but failed to read public key".to_string())
}

#[tauri::command]
pub fn get_local_accounts(state: State<AppState>) -> Result<LocalAccountsState, String> {
    let conn = state
        .db
        .lock()
        .map_err(|e| log_cmd_error("get_local_accounts.lock", &e.to_string()))?;
    let raw = db::get_meta(&conn, user_identity::META_LOCAL_ACCOUNTS)
        .map_err(|e| log_cmd_error("get_local_accounts.meta", &e.to_string()))?;
    let active = db::get_meta(&conn, user_identity::META_ACTIVE_LOCAL_ACCOUNT_ID)
        .map_err(|e| log_cmd_error("get_local_accounts.active_meta", &e.to_string()))?;
    let accounts = match raw {
        None => Vec::new(),
        Some(s) if s.trim().is_empty() => Vec::new(),
        Some(s) => serde_json::from_str(&s)
            .map_err(|e| log_cmd_error("get_local_accounts.json", &e.to_string()))?,
    };
    let active_id = active.and_then(|s| {
        let t = s.trim().to_string();
        if t.is_empty() { None } else { Some(t) }
    });
    Ok(LocalAccountsState { accounts, active_id })
}

#[tauri::command]
pub fn set_local_accounts(state: State<AppState>, data: LocalAccountsState) -> Result<(), String> {
    let conn = state
        .db
        .lock()
        .map_err(|e| log_cmd_error("set_local_accounts.lock", &e.to_string()))?;
    let json = serde_json::to_string(&data.accounts)
        .map_err(|e| log_cmd_error("set_local_accounts.json", &e.to_string()))?;
    db::set_meta(&conn, user_identity::META_LOCAL_ACCOUNTS, &json)
        .map_err(|e| log_cmd_error("set_local_accounts.meta", &e.to_string()))?;
    db::set_meta(
        &conn,
        user_identity::META_ACTIVE_LOCAL_ACCOUNT_ID,
        &data.active_id.unwrap_or_default(),
    )
    .map_err(|e| log_cmd_error("set_local_accounts.active_meta", &e.to_string()))?;
    Ok(())
}

#[tauri::command]
pub fn debug_log(scope: String, message: String, is_error: Option<bool>) {
    let tag = if scope.trim().is_empty() {
        "ui"
    } else {
        scope.trim()
    };
    if is_error.unwrap_or(false) {
        eprintln!("[ui:{tag}] {message}");
    } else {
        println!("[ui:{tag}] {message}");
    }
}

#[tauri::command]
pub fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[tauri::command]
pub fn health_check() -> serde_json::Value {
    serde_json::json!({
        "ok": true,
        "version": env!("CARGO_PKG_VERSION"),
    })
}

#[tauri::command]
pub fn get_app_meta(state: State<AppState>, key: String) -> Result<Option<String>, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::get_meta(&conn, &key).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_app_meta(state: State<AppState>, key: String, value: String) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::set_meta(&conn, &key, &value).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}

fn current_repo_path(state: &State<AppState>) -> Result<PathBuf, String> {
    let guard = state.current_repo.lock().map_err(|e| e.to_string())?;
    guard
        .clone()
        .ok_or_else(|| "No repository is currently open".to_string())
}

fn command_exists(cmd: &str) -> bool {
    #[cfg(target_os = "windows")]
    {
        Command::new("where")
            .arg(cmd)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "windows"))]
    {
        Command::new("which")
            .arg(cmd)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
}

fn candidate_editors() -> Vec<(&'static str, &'static str, &'static str)> {
    vec![
        ("cursor", "Cursor", "cursor"),
        ("vscode", "VS Code", "code"),
        ("vscode-insiders", "VS Code Insiders", "code-insiders"),
        ("windsurf", "Windsurf", "windsurf"),
        ("idea", "IntelliJ IDEA", "idea64"),
        ("webstorm", "WebStorm", "webstorm64"),
        ("pycharm", "PyCharm", "pycharm64"),
    ]
}

#[cfg(target_os = "windows")]
fn launch_git_bash_in(dir: &Path) -> Result<(), String> {
    let candidates = [
        PathBuf::from(r"C:\Program Files\Git\git-bash.exe"),
        PathBuf::from(r"C:\Program Files (x86)\Git\git-bash.exe"),
    ];
    let arg = format!("--cd={}", dir.display());
    for exe in candidates {
        if !exe.exists() {
            continue;
        }
        return Command::new(exe)
            .arg(&arg)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Could not open Git Bash: {e}"));
    }
    Command::new("git-bash.exe")
        .arg(&arg)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Git Bash not found. Install Git for Windows or add git-bash.exe to PATH. {e}"))
}

#[cfg(not(target_os = "windows"))]
fn launch_git_bash_in(_dir: &Path) -> Result<(), String> {
    Err("Git Bash launcher is currently supported on Windows only.".to_string())
}

#[tauri::command]
pub fn open_git_bash_current_repo(state: State<AppState>) -> Result<(), String> {
    let repo = current_repo_path(&state)?;
    launch_git_bash_in(&repo)
}

#[tauri::command]
pub fn open_in_file_manager(state: State<AppState>, path: String) -> Result<(), String> {
    let input = path.trim();
    if input.is_empty() {
        return Err("Path is empty".to_string());
    }
    let repo = current_repo_path(&state)?;
    let target = {
        let p = Path::new(input);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            repo.join(p)
        }
    };
    let target = std::fs::canonicalize(&target).unwrap_or(target);

    #[cfg(target_os = "windows")]
    {
        if target.is_dir() {
            Command::new("explorer")
                .arg(&target)
                .spawn()
                .map_err(|e| format!("Could not open Explorer: {e}"))?;
        } else {
            Command::new("explorer")
                .arg(format!("/select,{}", target.display()))
                .spawn()
                .map_err(|e| format!("Could not open Explorer: {e}"))?;
        }
        return Ok(());
    }

    #[cfg(target_os = "macos")]
    {
        if target.is_dir() {
            Command::new("open")
                .arg(&target)
                .spawn()
                .map_err(|e| format!("Could not open Finder: {e}"))?;
        } else {
            Command::new("open")
                .args(["-R", &target.to_string_lossy()])
                .spawn()
                .map_err(|e| format!("Could not open Finder: {e}"))?;
        }
        return Ok(());
    }

    #[cfg(target_os = "linux")]
    {
        let open_target = if target.is_dir() {
            target
        } else {
            target
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| target.clone())
        };
        Command::new("xdg-open")
            .arg(open_target)
            .spawn()
            .map_err(|e| format!("Could not open file manager: {e}"))?;
        return Ok(());
    }

    #[allow(unreachable_code)]
    Err("Unsupported OS".to_string())
}

#[tauri::command]
pub fn list_installed_editors() -> Vec<InstalledEditorInfo> {
    let mut out = Vec::new();
    for (id, label, cmd) in candidate_editors() {
        if command_exists(cmd) {
            out.push(InstalledEditorInfo {
                id: id.to_string(),
                label: label.to_string(),
                launch_command: cmd.to_string(),
            });
        }
    }
    out
}

#[tauri::command]
pub fn open_in_editor(state: State<AppState>, editor_id: String, path: String) -> Result<(), String> {
    let input = path.trim();
    if input.is_empty() {
        return Err("Path is empty".to_string());
    }
    let repo = current_repo_path(&state)?;
    let target = {
        let p = Path::new(input);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            repo.join(p)
        }
    };
    let target = std::fs::canonicalize(&target).unwrap_or(target);
    let id = editor_id.trim().to_lowercase();
    let cmd = candidate_editors()
        .into_iter()
        .find(|(eid, _, _)| *eid == id)
        .map(|(_, _, c)| c)
        .ok_or_else(|| format!("Unsupported editor id: {editor_id}"))?;
    Command::new(cmd)
        .arg(&target)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not open editor {cmd}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use rusqlite::Connection;
    use std::sync::Mutex;

    fn test_state() -> AppState {
        let conn = Connection::open_in_memory().expect("memory");
        for sql in [
            include_str!("../../migrations/001_init.sql"),
            include_str!("../../migrations/002_recent_repos.sql"),
        ] {
            conn.execute_batch(sql).expect("migrate");
        }
        AppState {
            db: Mutex::new(conn),
            current_repo: std::sync::Mutex::new(None),
        }
    }

    #[test]
    fn health_check_ok() {
        let v = health_check();
        assert_eq!(v["ok"], true);
    }

    #[test]
    fn meta_roundtrip_via_db() {
        let state = test_state();
        let conn = state.db.lock().expect("lock");
        db::set_meta(&conn, "theme", "light").expect("set");
        drop(conn);
        let conn = state.db.lock().expect("lock");
        assert_eq!(
            db::get_meta(&conn, "theme").expect("get"),
            Some("light".into())
        );
    }
}
