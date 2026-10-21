use crate::{git::Progress, model::*, terminal::Terminal, workspace::Workspace};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::Write,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::{Emitter, Manager};
type Terminals = HashMap<String, (String, Arc<Mutex<Terminal>>)>;

struct Runtime {
    workspace: Arc<Workspace>,
    operations: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
    terminals: Mutex<Terminals>,
    prompts: Arc<Mutex<HashMap<String, std::sync::mpsc::Sender<Option<String>>>>>,
}
#[tauri::command]
fn answer_prompt(id: String, value: Option<String>, state: tauri::State<'_, Runtime>) {
    if let Some(sender) = state.prompts.lock().unwrap().remove(&id) {
        let _ = sender.send(value.filter(|v| !v.contains(['\r', '\n', '\0'])));
    }
}
#[tauri::command]
async fn rpc(
    request: Request,
    id: Option<String>,
    state: tauri::State<'_, Runtime>,
) -> Result<Value> {
    let workspace = state.workspace.clone();
    let id = id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let cancel = Arc::new(AtomicBool::new(false));
    let operations = state.operations.clone();
    operations
        .lock()
        .unwrap()
        .insert(id.clone(), cancel.clone());
    tauri::async_runtime::spawn_blocking(move || {
        let result = workspace.dispatch(request, cancel, Arc::new(|_| {}));
        operations.lock().unwrap().remove(&id);
        result
    })
    .await
    .map_err(|e| AppError::new("runtime", e.to_string()))?
}
#[tauri::command]
fn begin(
    request: Request,
    state: tauri::State<'_, Runtime>,
    app: tauri::AppHandle,
) -> Result<String> {
    let id = uuid::Uuid::new_v4().to_string();
    let cancel = Arc::new(AtomicBool::new(false));
    state
        .operations
        .lock()
        .unwrap()
        .insert(id.clone(), cancel.clone());
    let workspace = state.workspace.clone();
    let operations = state.operations.clone();
    let operation_id = id.clone();
    std::thread::spawn(move || {
        let p_app = app.clone();
        let p_id = operation_id.clone();
        let progress: Progress = Arc::new(move |text| {
            let _ = p_app.emit(
                "operation",
                json!({"id":p_id,"kind":"progress","text":text}),
            );
        });
        let result = workspace.dispatch(request, cancel, progress);
        operations.lock().unwrap().remove(&operation_id);
        let _ = app.emit("operation", json!({"id":operation_id,"kind":"complete","result":result.as_ref().ok(),"error":result.err()}));
    });
    Ok(id)
}
#[tauri::command]
fn cancel(id: String, state: tauri::State<'_, Runtime>) {
    if let Some(cancel) = state.operations.lock().unwrap().get(&id) {
        cancel.store(true, Ordering::Relaxed);
    }
}
#[tauri::command]
fn terminal_start(
    repo: String,
    output: tauri::ipc::Channel<Vec<u8>>,
    state: tauri::State<'_, Runtime>,
) -> Result<String> {
    let session = state.workspace.session(&repo)?;
    let info = session.info.lock().unwrap();
    if !info.trusted || info.bare {
        return Err(AppError::new(
            "trust",
            "Trust a working repository before opening a terminal.",
        ));
    }
    let shell = state.workspace.store.lock().unwrap().preferences().shell;
    let terminal = crate::terminal::start(
        &session.path,
        &shell,
        Arc::new(move |bytes| {
            let _ = output.send(bytes);
        }),
    )?;
    let id = uuid::Uuid::new_v4().to_string();
    state
        .terminals
        .lock()
        .unwrap()
        .insert(id.clone(), (repo, terminal));
    Ok(id)
}
#[tauri::command]
fn terminal_write(id: String, data: String, state: tauri::State<'_, Runtime>) -> Result<()> {
    let terminals = state.terminals.lock().unwrap();
    let (repo, terminal) = terminals
        .get(&id)
        .ok_or_else(|| AppError::new("terminal", "Terminal is closed."))?;
    if !state.workspace.session(repo)?.info.lock().unwrap().trusted {
        return Err(AppError::new("trust", "Repository trust was revoked."));
    }
    let mut terminal = terminal.lock().unwrap();
    terminal.writer.write_all(data.as_bytes())?;
    terminal.writer.flush()?;
    Ok(())
}
#[tauri::command]
fn terminal_ack(id: String, bytes: usize, state: tauri::State<'_, Runtime>) {
    if let Some((_, terminal)) = state.terminals.lock().unwrap().get(&id) {
        let flow = terminal.lock().unwrap().flow.clone();
        let mut pending = flow.0.lock().unwrap();
        *pending = pending.saturating_sub(bytes);
        flow.1.notify_one();
    }
}
#[tauri::command]
fn terminal_resize(
    id: String,
    rows: u16,
    cols: u16,
    state: tauri::State<'_, Runtime>,
) -> Result<()> {
    let terminals = state.terminals.lock().unwrap();
    if let Some((_, terminal)) = terminals.get(&id) {
        terminal
            .lock()
            .unwrap()
            .master
            .resize(portable_pty::PtySize {
                rows: rows.clamp(1, 500),
                cols: cols.clamp(1, 1000),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| AppError::new("terminal", e.to_string()))?;
    }
    Ok(())
}
#[tauri::command]
fn terminal_close(id: String, state: tauri::State<'_, Runtime>) {
    state.terminals.lock().unwrap().remove(&id);
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let workspace = Workspace::new(&dir.join("vijigit.sqlite"))
                .map_err(|e| std::io::Error::other(e.message))?;
            if let Some(window) = app.get_webview_window("main") {
                let prefs = workspace.store.lock().unwrap().preferences();
                let bounds = window
                    .current_monitor()?
                    .map(|m| m.size().to_logical::<f64>(m.scale_factor()));
                let width = (prefs.window_width.clamp(760, 3840) as f64)
                    .min(bounds.map_or(3840.0, |b| b.width));
                let height = (prefs.window_height.clamp(560, 2160) as f64)
                    .min(bounds.map_or(2160.0, |b| b.height));
                let _ = window.set_size(tauri::LogicalSize::new(width, height));
                if prefs.window_maximized {
                    let _ = window.maximize();
                }
            }
            let prompts = Arc::new(Mutex::new(HashMap::<
                String,
                std::sync::mpsc::Sender<Option<String>>,
            >::new()));
            let replies = prompts.clone();
            let handle = app.handle().clone();
            *workspace.prompt.lock().unwrap() = Some(Arc::new(move |text, cancelled| {
                let id = uuid::Uuid::new_v4().to_string();
                let (sender, receiver) = std::sync::mpsc::channel();
                replies.lock().unwrap().insert(id.clone(), sender);
                let _ = handle.emit(
                    "credential-prompt",
                    json!({"id":id,"text":crate::git::redact(&text)}),
                );
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(240);
                let result = loop {
                    if cancelled.load(Ordering::Relaxed) || std::time::Instant::now() > deadline {
                        break Err(AppError::new("cancelled", "Credential request cancelled."));
                    }
                    match receiver.recv_timeout(std::time::Duration::from_millis(100)) {
                        Ok(Some(value)) => break Ok(value),
                        Ok(None) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                            break Err(AppError::new("cancelled", "Credential request cancelled."));
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    }
                };
                replies.lock().unwrap().remove(&id);
                let _ = handle.emit("credential-dismiss", json!({"id":id}));
                result
            }));
            app.manage(Runtime {
                workspace: Arc::new(workspace),
                operations: Arc::new(Mutex::new(HashMap::new())),
                terminals: Mutex::new(HashMap::new()),
                prompts,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            rpc,
            begin,
            cancel,
            terminal_start,
            terminal_write,
            terminal_resize,
            terminal_close,
            terminal_ack,
            answer_prompt
        ])
        .on_window_event(|window, event| {
            if matches!(event, tauri::WindowEvent::CloseRequested { .. }) {
                let state = window.state::<Runtime>();
                let store = state.workspace.store.lock().unwrap();
                let mut prefs = store.preferences();
                prefs.window_maximized = window.is_maximized().unwrap_or(false);
                if !prefs.window_maximized
                    && !window.is_minimized().unwrap_or(false)
                    && let (Ok(size), Ok(scale)) = (window.inner_size(), window.scale_factor())
                {
                    let logical = size.to_logical::<u32>(scale);
                    prefs.window_width = logical.width;
                    prefs.window_height = logical.height;
                }
                let _ = store.save_preferences(&prefs);
            }
            if matches!(event, tauri::WindowEvent::Destroyed) {
                let state = window.state::<Runtime>();
                for cancel in state.operations.lock().unwrap().values() {
                    cancel.store(true, Ordering::Relaxed);
                }
                state.terminals.lock().unwrap().clear();
            }
        })
        .run(tauri::generate_context!())
        .expect("VijiGit desktop runtime failed");
}
