//! HTTPS downloads through the system `curl`, as Git itself is the system `git`:
//! no TLS stack is compiled in, and the OS certificate store and proxy settings apply.
//! curl ships with Windows 10 1803+, macOS and mainstream Linux distributions.
//!
//! Only `https://` URLs are fetched, redirects may not leave HTTPS, and every
//! request is bounded in size and time.
use crate::{
    git::hidden,
    model::{AppError, Result},
};
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

fn curl() -> PathBuf {
    // Prefer the copy that ships with Windows over whatever is first on PATH.
    #[cfg(windows)]
    if let Some(root) = std::env::var_os("SystemRoot") {
        let system = Path::new(&root).join("System32").join("curl.exe");
        if system.is_file() {
            return system;
        }
    }
    PathBuf::from("curl")
}

fn command(url: &str, max_bytes: u64, timeout_secs: u32, accept: &str) -> Result<Command> {
    if !url.starts_with("https://") || url.contains(['\0', '\r', '\n', ' ']) {
        return Err(AppError::new("http", "Only HTTPS URLs can be downloaded."));
    }
    let mut c = Command::new(curl());
    hidden(&mut c);
    c.args([
        "--silent",
        "--show-error",
        "--fail",
        "--location",
        "--max-redirs",
        "5",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--connect-timeout",
        "15",
    ])
    .arg("--max-time")
    .arg(timeout_secs.to_string())
    .arg("--max-filesize")
    .arg(max_bytes.to_string())
    .arg("--user-agent")
    .arg(concat!("GitCrow/", env!("CARGO_PKG_VERSION")))
    .arg("--header")
    .arg(format!("Accept: {accept}"))
    .stdin(Stdio::null())
    .stderr(Stdio::piped());
    Ok(c)
}

fn failure(stderr: &[u8], status: std::process::ExitStatus) -> AppError {
    let message = String::from_utf8_lossy(stderr).trim().to_owned();
    // curl exit 22: HTTP status >= 400 with --fail.
    let code = if status.code() == Some(22) && message.contains("404") {
        "notFound"
    } else {
        "http"
    };
    AppError::new(
        code,
        if message.is_empty() {
            format!("The download failed ({status}).")
        } else {
            format!("The download failed: {message}")
        },
    )
}

fn spawn_error(e: std::io::Error) -> AppError {
    AppError::new(
        "http",
        format!("Could not run curl ({e}). Install curl to download updates and avatars."),
    )
}

/// Fetch `url` into memory, refusing bodies larger than `max_bytes`.
pub fn get(url: &str, max_bytes: u64, accept: &str) -> Result<Vec<u8>> {
    let mut c = command(url, max_bytes, 60, accept)?;
    c.arg("--").arg(url).stdout(Stdio::piped());
    let mut child = c.spawn().map_err(spawn_error)?;
    let mut stdout = child.stdout.take().expect("piped stdout");
    let mut stderr = child.stderr.take().expect("piped stderr");
    let errors = std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = (&mut stderr).take(64 * 1024).read_to_end(&mut text);
        text
    });
    let mut body = Vec::new();
    (&mut stdout).take(max_bytes + 1).read_to_end(&mut body)?;
    if body.len() as u64 > max_bytes {
        let _ = child.kill();
        let _ = child.wait();
        return Err(AppError::new("http", "The response was larger than expected."));
    }
    let status = child.wait()?;
    let errors = errors.join().unwrap_or_default();
    if !status.success() {
        return Err(failure(&errors, status));
    }
    Ok(body)
}

/// Download `url` to `file`, refusing more than `max_bytes`.
pub fn download(url: &str, file: &Path, max_bytes: u64) -> Result<()> {
    let mut c = command(url, max_bytes, 900, "application/octet-stream")?;
    c.arg("--output").arg(file).arg("--").arg(url).stdout(Stdio::null());
    let output = c.spawn().map_err(spawn_error)?.wait_with_output()?;
    if !output.status.success() {
        let _ = std::fs::remove_file(file);
        return Err(failure(&output.stderr, output.status));
    }
    if std::fs::metadata(file)?.len() > max_bytes {
        let _ = std::fs::remove_file(file);
        return Err(AppError::new("http", "The download was larger than expected."));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn refuses_anything_but_https() {
        for url in ["http://example.com/", "file:///etc/passwd", "https://a b/", "-o/tmp/x"] {
            assert!(super::get(url, 10, "*/*").is_err(), "{url}");
        }
    }
}
