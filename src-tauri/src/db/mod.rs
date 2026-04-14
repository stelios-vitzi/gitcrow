use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;

const MIGRATIONS: &[&str] = &[
    include_str!("../../migrations/001_init.sql"),
    include_str!("../../migrations/002_recent_repos.sql"),
    include_str!("../../migrations/003_git_command_log.sql"),
    include_str!("../../migrations/004_git_action_history.sql"),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitActionRow {
    pub id: i64,
    pub repo_path: String,
    pub action_type: String,
    pub payload_json: String,
    pub created_at_ms: i64,
    pub undone: bool,
}

/// Opens a SQLite database file, creates parent directories, and applies migrations.
pub fn open_and_migrate(db_path: &Path) -> Result<Connection, String> {
    if db_path.to_string_lossy() != ":memory:" {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
    for sql in MIGRATIONS {
        conn.execute_batch(sql).map_err(|e| e.to_string())?;
    }
    Ok(conn)
}

pub fn get_meta(conn: &Connection, key: &str) -> Result<Option<String>, rusqlite::Error> {
    let mut stmt = conn.prepare("SELECT value FROM app_meta WHERE key = ?1")?;
    stmt.query_row(params![key], |row| row.get(0)).optional()
}

pub fn set_meta(conn: &Connection, key: &str, value: &str) -> Result<(), rusqlite::Error> {
    conn.execute(
        "INSERT INTO app_meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

pub fn touch_recent_repo(conn: &Connection, path: &str) -> Result<(), rusqlite::Error> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    conn.execute(
        "INSERT INTO recent_repos (path, last_opened_ms) VALUES (?1, ?2)
         ON CONFLICT(path) DO UPDATE SET last_opened_ms = excluded.last_opened_ms",
        params![path, now],
    )?;
    Ok(())
}

pub fn list_recent_repos(conn: &Connection, limit: usize) -> Result<Vec<String>, rusqlite::Error> {
    let mut stmt = conn.prepare(
        "SELECT path FROM recent_repos ORDER BY last_opened_ms DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map(params![limit as i64], |row| row.get(0))?;
    rows.collect()
}

pub fn insert_git_command_log(conn: &Connection, command: &str, user_name: &str) -> Result<(), rusqlite::Error> {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let keep_after_ms = now_ms - (3_i64 * 24 * 60 * 60 * 1000);
    conn.execute(
        "INSERT INTO git_command_log (command, user_name, run_at_ms) VALUES (?1, ?2, ?3)",
        params![command, user_name, now_ms],
    )?;
    conn.execute(
        "DELETE FROM git_command_log WHERE run_at_ms < ?1",
        params![keep_after_ms],
    )?;
    Ok(())
}

pub fn list_git_command_log_recent(conn: &Connection, limit: usize) -> Result<Vec<(String, String, i64)>, rusqlite::Error> {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let keep_after_ms = now_ms - (3_i64 * 24 * 60 * 60 * 1000);
    let mut stmt = conn.prepare(
        "SELECT command, user_name, run_at_ms
         FROM git_command_log
         WHERE run_at_ms >= ?1
         ORDER BY run_at_ms DESC
         LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![keep_after_ms, limit as i64], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, i64>(2)?,
        ))
    })?;
    rows.collect()
}

pub fn insert_git_action(
    conn: &Connection,
    repo_path: &str,
    action_type: &str,
    payload_json: &str,
) -> Result<i64, rusqlite::Error> {
    // Once a new action is recorded, redo chain is invalid.
    conn.execute(
        "DELETE FROM git_action_history WHERE repo_path = ?1 AND undone = 1",
        params![repo_path],
    )?;
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    conn.execute(
        "INSERT INTO git_action_history (repo_path, action_type, payload_json, created_at_ms, undone)
         VALUES (?1, ?2, ?3, ?4, 0)",
        params![repo_path, action_type, payload_json, now_ms],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn latest_undo_action(conn: &Connection, repo_path: &str) -> Result<Option<GitActionRow>, rusqlite::Error> {
    let mut stmt = conn.prepare(
        "SELECT id, repo_path, action_type, payload_json, created_at_ms, undone
         FROM git_action_history
         WHERE repo_path = ?1 AND undone = 0
         ORDER BY id DESC
         LIMIT 1",
    )?;
    stmt.query_row(params![repo_path], |r| {
        Ok(GitActionRow {
            id: r.get(0)?,
            repo_path: r.get(1)?,
            action_type: r.get(2)?,
            payload_json: r.get(3)?,
            created_at_ms: r.get(4)?,
            undone: r.get::<_, i64>(5)? != 0,
        })
    })
    .optional()
}

pub fn latest_redo_action(conn: &Connection, repo_path: &str) -> Result<Option<GitActionRow>, rusqlite::Error> {
    let mut stmt = conn.prepare(
        "SELECT id, repo_path, action_type, payload_json, created_at_ms, undone
         FROM git_action_history
         WHERE repo_path = ?1 AND undone = 1
         ORDER BY id ASC
         LIMIT 1",
    )?;
    stmt.query_row(params![repo_path], |r| {
        Ok(GitActionRow {
            id: r.get(0)?,
            repo_path: r.get(1)?,
            action_type: r.get(2)?,
            payload_json: r.get(3)?,
            created_at_ms: r.get(4)?,
            undone: r.get::<_, i64>(5)? != 0,
        })
    })
    .optional()
}

pub fn mark_git_action_undone(conn: &Connection, id: i64, undone: bool) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE git_action_history SET undone = ?2 WHERE id = ?1",
        params![id, if undone { 1_i64 } else { 0_i64 }],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn migration_creates_app_meta() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("test.db");
        let conn = open_and_migrate(&path).expect("open");
        set_meta(&conn, "k", "v").expect("set");
        assert_eq!(get_meta(&conn, "k").expect("get"), Some("v".into()));
    }

    #[test]
    fn memory_db_roundtrip() {
        let conn = open_and_migrate(Path::new(":memory:")).expect("open");
        set_meta(&conn, "theme", "dark").expect("set");
        assert_eq!(
            get_meta(&conn, "theme").expect("get"),
            Some("dark".into())
        );
    }

    #[test]
    fn recent_repos_order() {
        let conn = open_and_migrate(Path::new(":memory:")).expect("open");
        touch_recent_repo(&conn, "a").expect("a");
        touch_recent_repo(&conn, "b").expect("b");
        touch_recent_repo(&conn, "a").expect("a again");
        let list = list_recent_repos(&conn, 10).expect("list");
        assert_eq!(list, vec!["a", "b"]);
    }
}
