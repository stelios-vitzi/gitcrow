use crate::model::*;
use rusqlite::{Connection, params};
use std::path::Path;

pub struct Store {
    conn: Connection,
}
impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        let version: u32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > 1 {
            return Err(AppError::new(
                "databaseVersion",
                "This preferences database belongs to a newer VijiGit version.",
            ));
        }
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
        if version == 0 {
            conn.execute_batch("BEGIN IMMEDIATE;
            CREATE TABLE IF NOT EXISTS preferences (id INTEGER PRIMARY KEY CHECK(id=1), value TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS repositories (path TEXT PRIMARY KEY, trusted INTEGER NOT NULL DEFAULT 0, last_opened INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS drafts (path TEXT PRIMARY KEY, value TEXT NOT NULL);
            PRAGMA user_version=1; COMMIT;")?;
        }
        Ok(Self { conn })
    }
    pub fn preferences(&self) -> Preferences {
        self.conn
            .query_row("SELECT value FROM preferences WHERE id=1", [], |r| {
                r.get::<_, String>(0)
            })
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }
    pub fn save_preferences(&self, p: &Preferences) -> Result<()> {
        if !(10..=20).contains(&p.font_size)
            || !["compact", "comfortable"].contains(&p.density.as_str())
            || !["unified", "split"].contains(&p.diff_layout.as_str())
            || !["system", "light", "dark"].contains(&p.theme.as_str())
            || p.git_path.trim().is_empty()
        {
            return Err(AppError::new(
                "preferences",
                "Check font size (10–20), density, theme, diff layout and Git executable.",
            ));
        }
        self.conn.execute(
            "INSERT OR REPLACE INTO preferences VALUES(1,?1)",
            [serde_json::to_string(p).unwrap()],
        )?;
        Ok(())
    }
    pub fn recent(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT path FROM repositories ORDER BY last_opened DESC LIMIT 15")?;
        Ok(stmt
            .query_map([], |r| r.get(0))?
            .collect::<std::result::Result<_, _>>()?)
    }
    pub fn trusted(&self, path: &str) -> bool {
        self.conn
            .query_row("SELECT trusted FROM repositories WHERE path=?1", [path], |r| r.get(0))
            .unwrap_or(false)
    }
    pub fn touch(&self, path: &str, trusted: bool) -> Result<()> {
        self.conn.execute("INSERT INTO repositories VALUES(?1,?2,unixepoch()) ON CONFLICT(path) DO UPDATE SET trusted=?2,last_opened=unixepoch()", params![path, trusted])?;
        Ok(())
    }
    pub fn draft(&self, path: &str, value: Option<Draft>) -> Result<Draft> {
        if let Some(value) = value {
            self.conn.execute(
                "INSERT OR REPLACE INTO drafts VALUES(?1,?2)",
                params![path, serde_json::to_string(&value).unwrap()],
            )?;
            return Ok(value);
        }
        Ok(self
            .conn
            .query_row("SELECT value FROM drafts WHERE path=?1", [path], |r| {
                r.get::<_, String>(0)
            })
            .ok()
            .and_then(|v| serde_json::from_str(&v).ok())
            .unwrap_or(Draft {
                subject: String::new(),
                body: String::new(),
            }))
    }
}
