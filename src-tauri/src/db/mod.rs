use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;

const MIGRATION_SQL: &str = include_str!("../../migrations/001_init.sql");

/// Opens a SQLite database file, creates parent directories, and applies migrations.
pub fn open_and_migrate(db_path: &Path) -> Result<Connection, String> {
    if db_path.to_string_lossy() != ":memory:" {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
    conn.execute_batch(MIGRATION_SQL).map_err(|e| e.to_string())?;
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
}
