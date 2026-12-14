//! A small rotating log file in the data directory (`logs/gitcrow.log`), for
//! "Copy diagnostics" and bug reports. It records operations, failures and panics,
//! never credentials: URLs are redacted the same way Git output is.
use std::{
    fs::{self, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

/// The log rotates once it passes this size; two older files are kept.
const LIMIT: u64 = 1024 * 1024;
const KEEP: usize = 2;

static FILE: OnceLock<Mutex<PathBuf>> = OnceLock::new();

pub fn dir() -> PathBuf {
    crate::data_dir().join("logs")
}

/// Start logging into `dir` and record panics there too. Safe to call once per process.
pub fn init(dir: &Path) {
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    if FILE.set(Mutex::new(dir.join("gitcrow.log"))).is_err() {
        return;
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        write("panic", &info.to_string());
        previous(info);
    }));
    info(&format!(
        "GitCrow {} started on {} {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
}

pub fn info(message: &str) {
    write("info", message);
}

pub fn warn(message: &str) {
    write("warn", message);
}

pub fn error(message: &str) {
    write("error", message);
}

fn write(level: &str, message: &str) {
    let Some(file) = FILE.get() else { return };
    let path = file.lock().unwrap_or_else(|e| e.into_inner());
    if fs::metadata(&*path).is_ok_and(|m| m.len() > LIMIT) {
        rotate(&path);
    }
    let message = crate::git::redact(message).replace(['\r', '\n'], " ");
    let line = format!("{} {level:<5} {message}\n", timestamp(SystemTime::now()));
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    if let Ok(mut out) = options.open(&*path) {
        let _ = out.write_all(line.as_bytes());
    }
}

fn rotate(path: &Path) {
    let numbered = |n: usize| path.with_extension(format!("{n}.log"));
    let _ = fs::remove_file(numbered(KEEP));
    for n in (1..KEEP).rev() {
        let _ = fs::rename(numbered(n), numbered(n + 1));
    }
    let _ = fs::rename(path, numbered(1));
}

/// The last `bytes` of the current log, starting at a line boundary.
pub fn tail(bytes: u64) -> String {
    let Some(file) = FILE.get() else {
        return String::new();
    };
    let path = file.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let Ok(mut f) = fs::File::open(path) else {
        return String::new();
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let start = len.saturating_sub(bytes);
    if f.seek(SeekFrom::Start(start)).is_err() {
        return String::new();
    }
    let mut data = Vec::new();
    let _ = f.take(bytes).read_to_end(&mut data);
    let text = String::from_utf8_lossy(&data).into_owned();
    match (start > 0, text.find('\n')) {
        (true, Some(at)) => text[at + 1..].to_owned(),
        _ => text,
    }
}

/// `YYYY-MM-DD HH:MM:SSZ` in UTC, without a date library.
pub fn timestamp(time: SystemTime) -> String {
    let secs = time.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // Howard Hinnant's civil-from-days.
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn formats_utc_timestamps() {
        assert_eq!(timestamp(UNIX_EPOCH), "1970-01-01 00:00:00Z");
        let leap = UNIX_EPOCH + Duration::from_secs(951_782_400 + 3_723);
        assert_eq!(timestamp(leap), "2000-02-29 01:02:03Z");
    }

    #[test]
    fn rotation_keeps_two_older_files() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("gitcrow.log");
        for round in 0..4 {
            fs::write(&path, format!("round {round}")).unwrap();
            rotate(&path);
        }
        assert!(!path.exists());
        assert_eq!(fs::read_to_string(dir.path().join("gitcrow.1.log")).unwrap(), "round 3");
        assert_eq!(fs::read_to_string(dir.path().join("gitcrow.2.log")).unwrap(), "round 2");
        assert!(!dir.path().join("gitcrow.3.log").exists());
    }
}
