pub mod git_cmds;

use crate::db;
use crate::user_identity;
use crate::AppState;
use serde::{Deserialize, Serialize};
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
}

#[tauri::command]
pub fn get_user_profile(state: State<AppState>) -> Result<UserProfile, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let name = db::get_meta(&conn, user_identity::META_USER_NAME)
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    let email = db::get_meta(&conn, user_identity::META_USER_EMAIL)
        .map_err(|e| e.to_string())?
        .unwrap_or_default();
    Ok(UserProfile { name, email })
}

#[tauri::command]
pub fn set_user_profile(state: State<AppState>, profile: UserProfile) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::set_meta(&conn, user_identity::META_USER_NAME, &profile.name).map_err(|e| e.to_string())?;
    db::set_meta(&conn, user_identity::META_USER_EMAIL, &profile.email).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn get_git_accounts(state: State<AppState>) -> Result<Vec<GitHostAccount>, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let raw = db::get_meta(&conn, user_identity::META_GIT_ACCOUNTS).map_err(|e| e.to_string())?;
    match raw {
        None => Ok(Vec::new()),
        Some(s) if s.trim().is_empty() => Ok(Vec::new()),
        Some(s) => serde_json::from_str(&s).map_err(|e| e.to_string()),
    }
}

#[tauri::command]
pub fn set_git_accounts(state: State<AppState>, accounts: Vec<GitHostAccount>) -> Result<(), String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let json = serde_json::to_string(&accounts).map_err(|e| e.to_string())?;
    db::set_meta(&conn, user_identity::META_GIT_ACCOUNTS, &json).map_err(|e| e.to_string())?;
    Ok(())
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
