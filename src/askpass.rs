//! Ephemeral authenticated loopback bridge. Credentials are never persisted or logged.
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::{
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

pub type Prompt = Arc<dyn Fn(String, Arc<AtomicBool>) -> Result<String> + Send + Sync>;

pub fn host_key_prompt(text: &str) -> bool {
    text.starts_with("The authenticity of host ") && text.contains("Are you sure you want to continue connecting")
}
#[derive(Serialize, Deserialize)]
struct Message {
    token: String,
    prompt: String,
}
pub struct Bridge {
    pub endpoint: String,
    pub token: String,
    stopped: Arc<AtomicBool>,
}
impl Bridge {
    pub fn configure(&self, command: &mut std::process::Command) -> Result<()> {
        let exe = std::env::current_exe()?;
        command
            .env("GIT_ASKPASS", exe.to_string_lossy().replace('\\', "/"))
            .env("SSH_ASKPASS", &exe)
            .env("SSH_ASKPASS_REQUIRE", "prefer")
            .env("DISPLAY", "gitcrow:0")
            .env("GITCROW_ASKPASS_ENDPOINT", &self.endpoint)
            .env("GITCROW_ASKPASS_TOKEN", &self.token);
        Ok(())
    }
    pub fn start(prompt: Prompt, cancelled: Arc<AtomicBool>) -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        let endpoint = listener.local_addr()?.to_string();
        let token = uuid::Uuid::new_v4().to_string();
        let secret = token.clone();
        let stopped = Arc::new(AtomicBool::new(false));
        let done = stopped.clone();
        std::thread::spawn(move || {
            while !done.load(Ordering::Relaxed) && !cancelled.load(Ordering::Relaxed) {
                if let Ok((mut stream, _)) = listener.accept() {
                    // Windows and macOS sockets inherit non-blocking mode from the listener.
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let mut line = String::new();
                    let read = BufReader::new(&stream).take_line(&mut line);
                    if read.is_ok()
                        && let Ok(message) = serde_json::from_str::<Message>(&line)
                        && message.token == secret
                    {
                        let result = prompt(message.prompt, cancelled.clone());
                        let response = serde_json::to_string(&result.ok()).unwrap_or_else(|_| "null".into());
                        let _ = writeln!(stream, "{response}");
                    }
                } else {
                    std::thread::sleep(Duration::from_millis(40));
                }
            }
        });
        Ok(Self {
            endpoint,
            token,
            stopped,
        })
    }
}
impl Drop for Bridge {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
    }
}
trait BoundedLine {
    fn take_line(&mut self, result: &mut String) -> std::io::Result<usize>;
}
impl<R: BufRead> BoundedLine for R {
    fn take_line(&mut self, result: &mut String) -> std::io::Result<usize> {
        let mut bytes = Vec::new();
        loop {
            let available = self.fill_buf()?;
            if available.is_empty() {
                break;
            }
            let count = available
                .iter()
                .position(|b| *b == b'\n')
                .map_or(available.len(), |i| i + 1);
            bytes.extend_from_slice(&available[..count]);
            self.consume(count);
            if bytes.len() > 8192 {
                return Err(std::io::Error::other("Prompt too long"));
            }
            if bytes.last() == Some(&b'\n') {
                break;
            }
        }
        *result = String::from_utf8(bytes).map_err(std::io::Error::other)?;
        Ok(result.len())
    }
}
pub fn handle_helper() -> bool {
    let Ok(token) = std::env::var("GITCROW_ASKPASS_TOKEN") else {
        return false;
    };
    let result = (|| -> Result<()> {
        let endpoint =
            std::env::var("GITCROW_ASKPASS_ENDPOINT").map_err(|_| AppError::new("askpass", "No prompt endpoint"))?;
        let address: std::net::SocketAddr = endpoint
            .parse()
            .map_err(|_| AppError::new("askpass", "Invalid endpoint"))?;
        if !address.ip().is_loopback() {
            return Err(AppError::new("askpass", "Non-local endpoint rejected"));
        }
        let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(5))?;
        stream.set_read_timeout(Some(Duration::from_secs(300)))?;
        let mut prompt = std::env::args().nth(1).unwrap_or_default();
        if host_key_prompt(&prompt) {
            prompt.insert_str(0, "SSH host key: ");
        } else if std::env::var("SSH_ASKPASS_PROMPT").as_deref() == Ok("confirm") {
            prompt.insert_str(0, "SSH confirm: ");
        }
        let message = Message { token, prompt };
        writeln!(stream, "{}", serde_json::to_string(&message).unwrap())?;
        let mut line = String::new();
        BufReader::new(&stream).take_line(&mut line)?;
        let response: Option<String> =
            serde_json::from_str(&line).map_err(|_| AppError::new("askpass", "Prompt was cancelled"))?;
        if let Some(response) = response {
            println!("{response}");
            Ok(())
        } else {
            Err(AppError::new("askpass", "Prompt was cancelled"))
        }
    })();
    std::process::exit(if result.is_ok() { 0 } else { 1 });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bridge_authenticates_and_returns_only_ephemeral_response() {
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = calls.clone();
        let bridge = Bridge::start(
            Arc::new(move |prompt, _| {
                assert_eq!(prompt, "Password for fixture");
                count.fetch_add(1, Ordering::Relaxed);
                Ok("fixture-response".into())
            }),
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap();
        let mut stream = TcpStream::connect(&bridge.endpoint).unwrap();
        writeln!(
            stream,
            "{}",
            serde_json::to_string(&Message {
                token: "wrong-token".into(),
                prompt: "unauthorized".into()
            })
            .unwrap()
        )
        .unwrap();
        let mut response = String::new();
        BufReader::new(stream).read_line(&mut response).unwrap();
        assert!(response.is_empty());
        let mut stream = TcpStream::connect(&bridge.endpoint).unwrap();
        writeln!(
            stream,
            "{}",
            serde_json::to_string(&Message {
                token: bridge.token.clone(),
                prompt: "Password for fixture".into()
            })
            .unwrap()
        )
        .unwrap();
        response.clear();
        BufReader::new(stream).read_line(&mut response).unwrap();
        assert_eq!(serde_json::from_str::<String>(&response).unwrap(), "fixture-response");
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }
    #[test]
    fn bridge_waits_for_a_prompt_that_arrives_after_the_connection() {
        let bridge = Bridge::start(
            Arc::new(|_, _| Ok("fixture-response".into())),
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap();
        let mut stream = TcpStream::connect(&bridge.endpoint).unwrap();
        // Long enough for the bridge to accept and start reading first.
        std::thread::sleep(Duration::from_millis(300));
        let message = Message {
            token: bridge.token.clone(),
            prompt: "Password for fixture".into(),
        };
        writeln!(stream, "{}", serde_json::to_string(&message).unwrap()).unwrap();
        let mut response = String::new();
        BufReader::new(stream).read_line(&mut response).unwrap();
        assert_eq!(serde_json::from_str::<String>(&response).unwrap(), "fixture-response");
    }
}
