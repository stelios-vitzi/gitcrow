//! Single instance. The first VijiGit listens on an ephemeral loopback port and
//! records the port and a random token in `instance.json` inside the owner-only data
//! directory. A later launch (`vijigit <path>`, or "Open in VijiGit" from the file
//! manager) hands its path to that window and exits; with no path it just brings the
//! window forward. A stale file from a crashed instance simply fails to connect.
use serde::{Deserialize, Serialize};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    time::Duration,
};

const FILE: &str = "instance.json";
/// Requests are one short JSON line; anything longer is refused.
const MAX_REQUEST: u64 = 16 * 1024;

#[derive(Serialize, Deserialize)]
struct Endpoint {
    port: u16,
    token: String,
}

#[derive(Serialize, Deserialize)]
struct Handoff {
    token: String,
    /// Absolute path to open, already resolved against the sender's working directory.
    path: Option<String>,
}

/// What the running window is asked to do.
pub enum Request {
    Focus,
    Open(String),
}

/// Hand `path` to a running instance. Returns `true` when one accepted it, in which
/// case this process should exit.
pub fn forward(dir: &Path, path: Option<&Path>) -> bool {
    // Let the running window take the foreground when it is asked to.
    #[cfg(windows)]
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(
            windows_sys::Win32::UI::WindowsAndMessaging::ASFW_ANY,
        );
    }
    let Ok(text) = std::fs::read_to_string(dir.join(FILE)) else {
        return false;
    };
    let Ok(endpoint) = serde_json::from_str::<Endpoint>(&text) else {
        return false;
    };
    let path = path
        .and_then(|p| p.canonicalize().ok())
        .map(|p| p.to_string_lossy().into_owned());
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, endpoint.port));
    let Ok(mut stream) = TcpStream::connect_timeout(&address, Duration::from_millis(400)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let Ok(mut line) = serde_json::to_string(&Handoff {
        token: endpoint.token,
        path,
    }) else {
        return false;
    };
    line.push('\n');
    if stream.write_all(line.as_bytes()).is_err() {
        return false;
    }
    let mut reply = String::new();
    let _ = BufReader::new(stream).take(16).read_line(&mut reply);
    reply.trim() == "ok"
}

/// Keeps the endpoint file while the app runs and removes it on exit, unless a
/// newer instance has replaced it.
pub struct Guard {
    file: PathBuf,
    token: String,
}

impl Drop for Guard {
    fn drop(&mut self) {
        let ours = std::fs::read_to_string(&self.file)
            .ok()
            .and_then(|text| serde_json::from_str::<Endpoint>(&text).ok())
            .is_some_and(|e| e.token == self.token);
        if ours {
            let _ = std::fs::remove_file(&self.file);
        }
    }
}

/// Become the primary instance. `handle` runs on the listener thread for each request.
pub fn listen(dir: &Path, handle: impl Fn(Request) + Send + 'static) -> Option<Guard> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
    let port = listener.local_addr().ok()?.port();
    let token = uuid::Uuid::new_v4().simple().to_string() + &uuid::Uuid::new_v4().simple().to_string();
    let file = dir.join(FILE);
    let text = serde_json::to_string(&Endpoint {
        port,
        token: token.clone(),
    })
    .ok()?;
    // Write beside the target and rename, so a reader never sees half a file.
    let partial = dir.join(format!("{FILE}.{}", std::process::id()));
    std::fs::write(&partial, text).ok()?;
    let _ = crate::store::restrict_access(&partial, false);
    if std::fs::rename(&partial, &file).is_err() {
        let _ = std::fs::remove_file(&partial);
        return None;
    }
    let expected = token.clone();
    std::thread::Builder::new()
        .name("vijigit-instance".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                if let Some(request) = read_request(&stream, &expected) {
                    let mut stream = &stream;
                    let _ = stream.write_all(b"ok\n");
                    handle(request);
                }
            }
        })
        .ok()?;
    Some(Guard { file, token })
}

fn read_request(stream: &TcpStream, token: &str) -> Option<Request> {
    let peer = stream.peer_addr().ok()?;
    if !peer.ip().is_loopback() {
        return None;
    }
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut line = String::new();
    BufReader::new(stream).take(MAX_REQUEST).read_line(&mut line).ok()?;
    let handoff: Handoff = serde_json::from_str(line.trim()).ok()?;
    if !constant_time_eq(handoff.token.as_bytes(), token.as_bytes()) {
        return None;
    }
    Some(match handoff.path {
        Some(path) if Path::new(&path).is_absolute() && !path.contains('\0') => Request::Open(path),
        _ => Request::Focus,
    })
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn forwards_paths_to_the_running_instance_only_with_its_token() {
        let dir = tempfile::TempDir::new().unwrap();
        let (tx, rx) = mpsc::channel();
        let guard = listen(dir.path(), move |request| {
            let _ = tx.send(match request {
                Request::Focus => None,
                Request::Open(path) => Some(path),
            });
        })
        .unwrap();
        assert!(forward(dir.path(), Some(dir.path())));
        let opened = rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
        assert_eq!(PathBuf::from(opened), dir.path().canonicalize().unwrap());
        assert!(forward(dir.path(), None));
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), None);

        // A wrong token is ignored.
        let text = std::fs::read_to_string(dir.path().join(FILE)).unwrap();
        let mut endpoint: Endpoint = serde_json::from_str(&text).unwrap();
        endpoint.token = "wrong".into();
        let other = tempfile::TempDir::new().unwrap();
        std::fs::write(other.path().join(FILE), serde_json::to_string(&endpoint).unwrap()).unwrap();
        assert!(!forward(other.path(), None));

        drop(guard);
        assert!(!dir.path().join(FILE).exists());
        assert!(!forward(dir.path(), None));
    }
}
