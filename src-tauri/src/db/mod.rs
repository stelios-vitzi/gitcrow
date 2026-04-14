use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;

const MIGRATIONS: &[&str] = &[
    include_str!("../../migrations/001_init.sql"),
    include_str!("../../migrations/002_recent_repos.sql"),
    include_str!("../../migrations/003_git_command_log.sql"),
];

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
