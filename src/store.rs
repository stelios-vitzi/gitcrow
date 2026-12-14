use crate::model::*;
use rusqlite::{Connection, ErrorCode, OptionalExtension, TransactionBehavior, ffi, params};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs::{self, OpenOptions},
    io,
    path::{Path, PathBuf},
};

const MIGRATIONS: &[&str] = &[
    "CREATE TABLE IF NOT EXISTS preferences (id INTEGER PRIMARY KEY CHECK(id=1), value TEXT NOT NULL);
     CREATE TABLE IF NOT EXISTS repositories (path TEXT PRIMARY KEY, trusted INTEGER NOT NULL DEFAULT 0, last_opened INTEGER NOT NULL);
     CREATE TABLE IF NOT EXISTS drafts (path TEXT PRIMARY KEY, value TEXT NOT NULL);",
    "CREATE TABLE ui_state (
         scope TEXT NOT NULL,
         key TEXT NOT NULL,
         value TEXT NOT NULL,
         PRIMARY KEY(scope, key)
     );
     INSERT INTO ui_state
     SELECT '', 'window', json_patch('{}', json_object(
         'windowWidth', json_extract(value, '$.windowWidth'),
         'windowHeight', json_extract(value, '$.windowHeight'),
         'windowMaximized', value -> '$.windowMaximized'
     )) FROM preferences WHERE json_valid(value);
     INSERT INTO ui_state
     SELECT '', 'panes', json_object(
         'sidebarWidth', json_extract(value, '$.sidebarWidth'),
         'detailHeight', NULLIF(json_extract(value, '$.detailHeight'), 0)
     ) FROM preferences WHERE json_valid(value);
     UPDATE preferences SET value = json_remove(value,
         '$.windowWidth', '$.windowHeight', '$.windowMaximized',
         '$.sidebarWidth', '$.detailHeight') WHERE json_valid(value);",
];

pub struct Store {
    conn: Connection,
    recovery_backup: Option<PathBuf>,
}
impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        prepare_database_file(path)?;
        match Self::connect(path) {
            Ok(conn) => Ok(Self {
                conn,
                recovery_backup: None,
            }),
            Err(error) if error.code == "databaseCorrupt" && path != Path::new(":memory:") => {
                let backup = backup_database(path)?;
                let conn = prepare_database_file(path)
                    .and_then(|()| Self::connect(path))
                    .map_err(|error| {
                        AppError::new(
                            &error.code,
                            format!(
                                "{} The previous database is backed up at {}.",
                                error.message,
                                backup.display()
                            ),
                        )
                    })?;
                Ok(Self {
                    conn,
                    recovery_backup: Some(backup),
                })
            }
            Err(error) => Err(error),
        }
    }

    pub fn recovery_backup(&self) -> Option<&Path> {
        self.recovery_backup.as_deref()
    }

    fn connect(path: &Path) -> Result<Connection> {
        let conn = Self::connect_sqlite(path).map_err(|error| {
            let code = match error.sqlite_error_code() {
                Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) => "databaseCorrupt",
                _ => "database",
            };
            AppError::new(code, error.to_string())
        })?;
        conn.ok_or_else(|| {
            AppError::new(
                "databaseVersion",
                "This preferences database belongs to a newer GitCrow version.",
            )
        })
    }

    fn connect_sqlite(path: &Path) -> rusqlite::Result<Option<Connection>> {
        let mut conn = Connection::open(path)?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version: u32 = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version as usize > MIGRATIONS.len() {
            return Ok(None);
        }
        let check: String = tx.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
        if check != "ok" {
            return Err(rusqlite::Error::SqliteFailure(
                ffi::Error::new(ffi::SQLITE_CORRUPT),
                Some(check),
            ));
        }
        for (index, migration) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            tx.execute_batch(migration)?;
            tx.pragma_update(None, "user_version", (index + 1) as u32)?;
        }
        tx.commit()?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
        Ok(Some(conn))
    }
    pub fn ui_state<T: DeserializeOwned>(&self, repository: Option<&str>, key: &str) -> Result<Option<T>> {
        let value: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM ui_state WHERE scope=?1 AND key=?2",
                params![repository.unwrap_or_default(), key],
                |row| row.get(0),
            )
            .optional()?;
        value
            .map(|value| serde_json::from_str(&value).map_err(|error| AppError::new("uiState", error.to_string())))
            .transpose()
    }
    pub fn save_ui_state<T: Serialize>(&self, repository: Option<&str>, key: &str, value: &T) -> Result<()> {
        let value = serde_json::to_string(value).map_err(|error| AppError::new("uiState", error.to_string()))?;
        self.conn.execute(
            "INSERT INTO ui_state VALUES(?1,?2,?3) ON CONFLICT(scope,key) DO UPDATE SET value=excluded.value",
            params![repository.unwrap_or_default(), key, value],
        )?;
        Ok(())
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
            || p.auto_fetch_minutes > 1440
            || !(1..=DiffOptions::WHOLE_FILE).contains(&p.diff.context)
        {
            return Err(AppError::new(
                "preferences",
                "Check font size (10–20), density, theme, diff layout and context, Git executable, and auto-fetch interval (0–1440 minutes).",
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

const DATABASE_SIDECARS: &[&str] = &["-wal", "-shm", "-journal"];

fn sidecar(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

fn prepare_database_file(path: &Path) -> Result<()> {
    if path == Path::new(":memory:") || path.as_os_str().is_empty() {
        return Ok(());
    }
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)?;
    restrict_access(path, false)?;
    for suffix in DATABASE_SIDECARS {
        if let Err(error) = restrict_access(&sidecar(path, suffix), false)
            && error.kind() != io::ErrorKind::NotFound
        {
            return Err(error.into());
        }
    }
    Ok(())
}

fn backup_database(path: &Path) -> Result<PathBuf> {
    let backup = path.with_file_name(format!("gitcrow-recovery-{}", uuid::Uuid::new_v4()));
    private_data_dir(&backup)?;
    let mut moved = Vec::new();
    for suffix in DATABASE_SIDECARS.iter().copied().chain([""]) {
        let source = sidecar(path, suffix);
        let destination = backup.join(source.file_name().unwrap());
        match fs::rename(&source, &destination) {
            Ok(()) => moved.push((source, destination)),
            Err(error) if !suffix.is_empty() && error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                for (source, destination) in moved.into_iter().rev() {
                    if let Err(restore_error) = fs::rename(destination, source) {
                        return Err(AppError::new(
                            "databaseRecovery",
                            format!(
                                "{error}. Could not restore all database files: {restore_error}. Recovered files are at {}.",
                                backup.display(),
                            ),
                        ));
                    }
                }
                let _ = fs::remove_dir(&backup);
                return Err(error.into());
            }
        }
    }
    Ok(backup)
}

/// Take over the data directory from when the app was called VijiGit, so preferences,
/// trust decisions and drafts carry over. Each step can be repeated after an interruption.
/// Fails on Windows while the old app is open.
#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
pub(crate) fn adopt_old_data(dir: &Path) -> io::Result<()> {
    let old = dir.with_file_name("dev.vijigit.desktop");
    if !dir.exists() && old.is_dir() {
        fs::rename(&old, dir)?;
    }
    // The database goes last: SQLite must find its write-ahead log beside it.
    for suffix in ["-shm", "-wal", ""] {
        let from = dir.join(format!("vijigit.sqlite{suffix}"));
        let to = dir.join(format!("gitcrow.sqlite{suffix}"));
        if from.exists() && !to.exists() {
            fs::rename(from, to)?;
        }
    }
    Ok(())
}

pub(crate) fn private_data_dir(path: &Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)?;
    restrict_access(path, true)?;
    Ok(())
}

#[cfg(unix)]
pub(crate) fn restrict_access(path: &Path, directory: bool) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(if directory { 0o700 } else { 0o600 }))
}

#[cfg(windows)]
pub(crate) fn restrict_access(path: &Path, directory: bool) -> io::Result<()> {
    use std::{
        os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
        ptr,
    };
    use windows_sys::Win32::{
        Foundation::{ERROR_SUCCESS, LocalFree},
        Security::{
            Authorization::{
                EXPLICIT_ACCESS_W, GetSecurityInfo, SE_FILE_OBJECT, SET_ACCESS, SetEntriesInAclW, SetSecurityInfo,
                TRUSTEE_IS_SID, TRUSTEE_W,
            },
            DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION,
            SUB_CONTAINERS_AND_OBJECTS_INHERIT,
        },
        Storage::FileSystem::{FILE_ALL_ACCESS, FILE_FLAG_BACKUP_SEMANTICS, READ_CONTROL, WRITE_DAC},
    };
    let file = OpenOptions::new()
        .access_mode(READ_CONTROL | WRITE_DAC)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)?;
    let handle = file.as_raw_handle();
    let mut owner = ptr::null_mut();
    let mut descriptor = ptr::null_mut();
    let mut acl = ptr::null_mut();
    // The descriptor owns the SID. Keep it alive until the new ACL has been built.
    let status = unsafe {
        let mut status = GetSecurityInfo(
            handle,
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &mut owner,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            &mut descriptor,
        );
        if status == ERROR_SUCCESS {
            let entry = EXPLICIT_ACCESS_W {
                grfAccessPermissions: FILE_ALL_ACCESS,
                grfAccessMode: SET_ACCESS,
                grfInheritance: if directory {
                    SUB_CONTAINERS_AND_OBJECTS_INHERIT
                } else {
                    0
                },
                Trustee: TRUSTEE_W {
                    TrusteeForm: TRUSTEE_IS_SID,
                    ptstrName: owner.cast(),
                    ..Default::default()
                },
            };
            status = SetEntriesInAclW(1, &entry, ptr::null(), &mut acl);
            if status == ERROR_SUCCESS {
                status = SetSecurityInfo(
                    handle,
                    SE_FILE_OBJECT,
                    DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    acl,
                    ptr::null(),
                );
            }
        }
        LocalFree(acl.cast());
        LocalFree(descriptor);
        status
    };
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status as i32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn upgrades_v1_and_keeps_ui_state_independent_of_preferences() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.sqlite");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(MIGRATIONS[0]).unwrap();
            conn.pragma_update(None, "user_version", 1).unwrap();
            let old = json!({
                "theme": "dark", "sidebarWidth": 270, "detailHeight": 0,
                "windowWidth": 1200, "windowHeight": 680, "windowMaximized": true
            });
            conn.execute("INSERT INTO preferences VALUES(1, ?1)", [old.to_string()])
                .unwrap();
        }
        {
            let store = Store::open(&path).unwrap();
            assert_eq!(store.preferences().theme, "dark");
            assert_eq!(
                store
                    .conn
                    .pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))
                    .unwrap(),
                2
            );
            assert_eq!(
                store.ui_state::<Value>(None, "panes").unwrap().unwrap(),
                json!({
                    "sidebarWidth": 270, "detailHeight": null
                })
            );
            assert_eq!(
                store.ui_state::<Value>(None, "window").unwrap().unwrap(),
                json!({
                    "windowWidth": 1200, "windowHeight": 680, "windowMaximized": true
                })
            );
            let stored: String = store
                .conn
                .query_row("SELECT value FROM preferences", [], |row| row.get(0))
                .unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(&stored).unwrap(),
                json!({"theme": "dark"})
            );

            store
                .save_ui_state(None, "window", &json!({"windowWidth": 1300}))
                .unwrap();
            store
                .save_ui_state(Some("/repo"), "window", &json!({"windowWidth": 800}))
                .unwrap();
            store
                .save_preferences(&Preferences {
                    theme: "light".into(),
                    ..store.preferences()
                })
                .unwrap();
        }
        let store = Store::open(&path).unwrap();
        assert_eq!(store.preferences().theme, "light");
        assert_eq!(
            store.ui_state::<Value>(None, "window").unwrap().unwrap(),
            json!({"windowWidth": 1300})
        );
        assert_eq!(
            store.ui_state::<Value>(Some("/repo"), "window").unwrap().unwrap(),
            json!({"windowWidth": 800})
        );
    }

    #[test]
    fn backs_up_a_corrupt_database_and_reopens_the_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.sqlite");
        let corrupt = b"these are the original bytes, not a SQLite database";
        fs::write(&path, corrupt).unwrap();
        {
            let store = Store::open(&path).unwrap();
            let backup = store.recovery_backup().unwrap().join(path.file_name().unwrap());
            assert_eq!(fs::read(backup).unwrap(), corrupt);
            store.save_ui_state(None, "panes", &42).unwrap();
        }
        let store = Store::open(&path).unwrap();
        assert!(store.recovery_backup().is_none());
        assert_eq!(store.ui_state::<u32>(None, "panes").unwrap(), Some(42));
    }

    #[test]
    fn adopts_the_data_directory_of_the_old_name_once() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join("dev.vijigit.desktop");
        let new = root.path().join("dev.gitcrow.desktop");
        adopt_old_data(&new).unwrap();
        assert!(!new.exists());

        fs::create_dir(&old).unwrap();
        Store::open(&old.join("vijigit.sqlite"))
            .unwrap()
            .save_ui_state(None, "panes", &42)
            .unwrap();
        adopt_old_data(&new).unwrap();
        assert!(!old.exists());
        let store = Store::open(&new.join("gitcrow.sqlite")).unwrap();
        assert_eq!(store.ui_state::<u32>(None, "panes").unwrap(), Some(42));

        // Data already under the new name is never replaced.
        fs::create_dir(&old).unwrap();
        adopt_old_data(&new).unwrap();
        assert!(old.exists());
        assert_eq!(store.ui_state::<u32>(None, "panes").unwrap(), Some(42));
    }

    #[test]
    fn leaves_a_newer_schema_intact() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.sqlite");
        {
            let conn = Connection::open(&path).unwrap();
            conn.pragma_update(None, "user_version", 99).unwrap();
        }
        assert!(matches!(Store::open(&path), Err(error) if error.code == "databaseVersion"));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        let conn = Connection::open(&path).unwrap();
        assert_eq!(
            conn.pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))
                .unwrap(),
            99
        );
    }
}
