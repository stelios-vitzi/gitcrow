use crate::model::*;
use portable_pty::{CommandBuilder, MasterPty, PtySize};
use std::{
    io::{Read, Write},
    path::Path,
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

pub struct Terminal {
    pub master: Box<dyn MasterPty + Send>,
    pub writer: Box<dyn Write + Send>,
    pub child: Box<dyn portable_pty::Child + Send + Sync>,
    pub alive: Arc<AtomicBool>,
    pub flow: Arc<(Mutex<usize>, std::sync::Condvar)>,
}
impl Terminal {
    /// Release `bytes` of the outstanding-output budget once the UI has parsed them.
    pub fn ack(&self, bytes: usize) {
        let mut pending = self.flow.0.lock().unwrap();
        *pending = pending.saturating_sub(bytes);
        self.flow.1.notify_one();
    }
    pub fn resize(&self, rows: u16, cols: u16) -> Result<()> {
        self.master
            .resize(PtySize {
                rows: rows.clamp(1, 500),
                cols: cols.clamp(1, 1000),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| AppError::new("terminal", e.to_string()))
    }
}
impl Drop for Terminal {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Relaxed);
        self.flow.1.notify_all();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
pub fn default_shell() -> String {
    #[cfg(windows)]
    {
        for root in [
            std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".into()),
            std::env::var("LOCALAPPDATA").unwrap_or_default(),
        ] {
            for suffix in ["Git/bin/bash.exe", "Programs/Git/bin/bash.exe"] {
                let candidate = Path::new(&root).join(suffix);
                if candidate.exists() {
                    return candidate.to_string_lossy().into_owned();
                }
            }
        }
        "powershell.exe".into()
    }
    #[cfg(not(windows))]
    {
        std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".into())
    }
}
pub fn start(path: &Path, shell: &str, output: Arc<dyn Fn(Vec<u8>) + Send + Sync>) -> Result<Arc<Mutex<Terminal>>> {
    let pair = portable_pty::native_pty_system()
        .openpty(PtySize {
            rows: 24,
            cols: 100,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| AppError::new("terminal", e.to_string()))?;
    let shell = if shell.is_empty() {
        default_shell()
    } else {
        shell.into()
    };
    let mut command = CommandBuilder::new(&shell);
    if shell.contains("bash") || shell.contains("zsh") {
        command.arg("-l");
    }
    command.cwd(path);
    command.env("TERM", "xterm-256color");
    let child = pair
        .slave
        .spawn_command(command)
        .map_err(|e| AppError::new("terminal", e.to_string()))?;
    drop(pair.slave);
    let mut reader = pair
        .master
        .try_clone_reader()
        .map_err(|e| AppError::new("terminal", e.to_string()))?;
    let writer = pair
        .master
        .take_writer()
        .map_err(|e| AppError::new("terminal", e.to_string()))?;
    let alive = Arc::new(AtomicBool::new(true));
    let running = alive.clone();
    let flow = Arc::new((Mutex::new(0usize), std::sync::Condvar::new()));
    let reader_flow = flow.clone();
    std::thread::spawn(move || {
        let mut buffer = [0; 8192];
        while running.load(Ordering::Relaxed) {
            match reader.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let (lock, wake) = &*reader_flow;
                    let mut pending = lock.lock().unwrap();
                    while *pending >= 256 * 1024 && running.load(Ordering::Relaxed) {
                        pending = wake
                            .wait_timeout(pending, std::time::Duration::from_millis(100))
                            .unwrap()
                            .0;
                    }
                    if !running.load(Ordering::Relaxed) {
                        break;
                    }
                    *pending += n;
                    drop(pending);
                    output(buffer[..n].to_vec());
                }
            }
        }
        running.store(false, Ordering::Relaxed);
    });
    Ok(Arc::new(Mutex::new(Terminal {
        master: pair.master,
        writer,
        child,
        alive,
        flow,
    })))
}
pub fn external(path: &Path, shell: &str) -> Result<()> {
    #[cfg(any(windows, target_os = "linux"))]
    let shell = if shell.is_empty() {
        default_shell()
    } else {
        shell.into()
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut command = Command::new(&shell);
        command.current_dir(path).creation_flags(0x00000010);
        if shell.contains("bash") {
            command.arg("--login").arg("-i");
        }
        command.spawn()?;
    }
    #[cfg(target_os = "macos")]
    {
        // Terminal.app chooses the shell from its default profile.
        let _ = shell;
        Command::new("open").arg("-a").arg("Terminal").arg(path).spawn()?;
    }
    #[cfg(target_os = "linux")]
    {
        let mut command = Command::new("x-terminal-emulator");
        crate::git::hidden(&mut command);
        command.current_dir(path).arg("-e").arg(shell).spawn()?;
    }
    Ok(())
}
