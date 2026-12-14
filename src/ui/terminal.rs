//! Embedded terminal: portable-pty (ConPTY / Unix PTY) feeds a vt100 screen model that
//! is painted directly. Output is parsed on the reader thread, then acknowledged to the
//! PTY's 256 KiB flow-control budget, so a flood of output cannot grow memory unbounded.
use super::theme::{self, Theme};
use crate::{model::*, terminal::Terminal, workspace::Workspace};
use eframe::egui::{self, Color32, Event, EventFilter, Id, Key, Rect, Sense, Ui, pos2, text::LayoutJob, vec2};
use std::{
    io::Write,
    sync::{Arc, Mutex, OnceLock},
};

const SCROLLBACK: usize = 5000;

pub struct TermView {
    terminal: Arc<Mutex<Terminal>>,
    parser: Arc<Mutex<vt100::Parser>>,
    workspace: Arc<Workspace>,
    repo: String,
    size: (u16, u16),
    scroll: usize,
}

impl TermView {
    pub fn start(workspace: Arc<Workspace>, repo: &str, ctx: egui::Context) -> Result<Self> {
        let session = workspace.session(repo)?;
        {
            let info = session.info.lock().unwrap();
            if !info.trusted || info.bare {
                return Err(AppError::new(
                    "trust",
                    "Trust a working repository before opening a terminal.",
                ));
            }
        }
        let shell = workspace.store.lock().unwrap().preferences().shell;
        let parser = Arc::new(Mutex::new(vt100::Parser::new(24, 100, SCROLLBACK)));
        let slot: Arc<OnceLock<Arc<Mutex<Terminal>>>> = Arc::new(OnceLock::new());
        let (sink, handle) = (parser.clone(), slot.clone());
        let terminal = crate::terminal::start(
            &session.path,
            &shell,
            Arc::new(move |bytes: Vec<u8>| {
                let reply = {
                    let mut parser = sink.lock().unwrap();
                    parser.process(&bytes);
                    terminal_reply(&bytes, parser.screen())
                };
                if let Some(terminal) = handle.get() {
                    let mut terminal = terminal.lock().unwrap();
                    if let Some(reply) = reply {
                        let _ = terminal.writer.write_all(&reply);
                        let _ = terminal.writer.flush();
                    }
                    terminal.ack(bytes.len());
                }
                ctx.request_repaint();
            }),
        )?;
        let _ = slot.set(terminal.clone());
        Ok(Self {
            terminal,
            parser,
            workspace,
            repo: repo.to_owned(),
            size: (24, 100),
            scroll: 0,
        })
    }

    pub fn alive(&self) -> bool {
        self.terminal
            .lock()
            .unwrap()
            .alive
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    fn write(&self, bytes: &[u8]) -> Result<()> {
        // Trust is rechecked on every write: revoking it stops input immediately.
        if !self.workspace.session(&self.repo)?.info.lock().unwrap().trusted {
            return Err(AppError::new("trust", "Repository trust was revoked."));
        }
        let mut terminal = self.terminal.lock().unwrap();
        terminal.writer.write_all(bytes)?;
        terminal.writer.flush()?;
        Ok(())
    }

    pub fn show(&mut self, ui: &mut Ui, t: &Theme, id: Id) -> Option<AppError> {
        let rect = ui.available_rect_before_wrap();
        let response = ui.interact(rect, id, Sense::click());
        if response.clicked() {
            response.request_focus();
        }
        let focused = response.has_focus();
        ui.data_mut(|d| d.insert_temp(focus_key(), id));
        if focused {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    id,
                    EventFilter {
                        tab: true,
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        escape: true,
                    },
                )
            });
        }
        let font = theme::mono(11.0);
        let (cw, lh) = {
            let g = ui.painter().layout_no_wrap("M".into(), font.clone(), Color32::WHITE);
            (g.size().x, g.size().y.max(13.0))
        };
        let pad = 8.0;
        let cols = (((rect.width() - pad * 2.0) / cw).floor() as u16).max(10);
        let rows = (((rect.height() - pad * 2.0) / lh).floor() as u16).max(3);
        if (rows, cols) != self.size {
            self.size = (rows, cols);
            self.parser.lock().unwrap().screen_mut().set_size(rows, cols);
            let _ = self.terminal.lock().unwrap().resize(rows, cols);
        }
        let mut error = None;
        if focused {
            let events = ui.input(|i| i.events.clone());
            let (app_cursor, paste_mode) = {
                let p = self.parser.lock().unwrap();
                (p.screen().application_cursor(), p.screen().bracketed_paste())
            };
            for event in events {
                let bytes: Option<Vec<u8>> = match event {
                    Event::Text(text) => Some(text.into_bytes()),
                    Event::Paste(text) => Some(if paste_mode {
                        format!("\x1b[200~{text}\x1b[201~").into_bytes()
                    } else {
                        text.replace("\r\n", "\r").replace('\n', "\r").into_bytes()
                    }),
                    // egui turns Ctrl+C / Ctrl+X into clipboard events (no key event follows).
                    // Off macOS those chords belong to the shell: interrupt / ^X.
                    Event::Copy if !cfg!(target_os = "macos") => Some(vec![0x03]),
                    Event::Cut if !cfg!(target_os = "macos") => Some(vec![0x18]),
                    Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => key_bytes(key, modifiers, app_cursor),
                    _ => None,
                };
                if let Some(bytes) = bytes {
                    self.scroll = 0;
                    if let Err(e) = self.write(&bytes) {
                        error = Some(e);
                    }
                }
            }
        }
        if response.hovered() {
            let delta = ui.input(|i| i.smooth_scroll_delta.y);
            if delta != 0.0 {
                let lines = (delta / lh).round() as i64;
                self.scroll = (self.scroll as i64 + lines).clamp(0, SCROLLBACK as i64) as usize;
            }
        }
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 6, t.sunken);
        let mut parser = self.parser.lock().unwrap();
        parser.screen_mut().set_scrollback(self.scroll);
        self.scroll = parser.screen().scrollback();
        let screen = parser.screen();
        let origin = rect.min + vec2(pad, pad);
        for row in 0..rows {
            let mut job = LayoutJob::default();
            let mut col = 0;
            while col < cols {
                let Some(cell) = screen.cell(row, col) else {
                    break;
                };
                let (mut fg, mut bg) = (color(t, cell.fgcolor(), true), color(t, cell.bgcolor(), false));
                if cell.inverse() {
                    std::mem::swap(&mut fg, &mut bg);
                    if fg == Color32::TRANSPARENT {
                        fg = t.sunken;
                    }
                    if bg == Color32::TRANSPARENT {
                        bg = t.text1;
                    }
                }
                if cell.dim() {
                    fg = theme::with_alpha(fg, 0.6);
                }
                let mut format =
                    egui::TextFormat::simple(if cell.bold() { theme::medium(11.0) } else { font.clone() }, fg);
                format.background = bg;
                format.italics = cell.italic();
                if cell.underline() {
                    format.underline = egui::Stroke::new(1.0_f32, fg);
                }
                let contents = cell.contents();
                let text = if contents.is_empty() { " " } else { contents };
                job.append(text, 0.0, format);
                col += if cell.is_wide() { 2 } else { 1 };
            }
            let galley = painter.layout_job(job);
            painter.galley(pos2(origin.x, origin.y + row as f32 * lh), galley, t.text1);
        }
        if self.scroll == 0 && !screen.hide_cursor() {
            let (crow, ccol) = screen.cursor_position();
            let r = Rect::from_min_size(
                pos2(origin.x + ccol as f32 * cw, origin.y + crow as f32 * lh),
                vec2(cw, lh),
            );
            if focused {
                painter.rect_filled(r, 1, theme::with_alpha(t.accent, 0.75));
            } else {
                painter.rect_stroke(r, 1, egui::Stroke::new(1.0_f32, t.accent), egui::StrokeKind::Inside);
            }
        }
        ui.allocate_rect(rect, Sense::hover());
        error
    }
}

/// Answer device status / attribute queries the shell sends (ConPTY asks for the
/// cursor position at startup and waits for the reply).
fn terminal_reply(bytes: &[u8], screen: &vt100::Screen) -> Option<Vec<u8>> {
    let has = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    let mut reply = Vec::new();
    if has(b"\x1b[6n") {
        let (row, col) = screen.cursor_position();
        reply.extend(format!("\x1b[{};{}R", row + 1, col + 1).into_bytes());
    }
    if has(b"\x1b[c") || has(b"\x1b[0c") {
        reply.extend(b"\x1b[?1;2c");
    }
    (!reply.is_empty()).then_some(reply)
}

fn focus_key() -> Id {
    Id::unique("terminal-focus")
}

/// Whether the embedded terminal has the keyboard.
pub fn focused(ctx: &egui::Context) -> bool {
    let terminal: Option<Id> = ctx.data(|d| d.get_temp(focus_key()));
    terminal.is_some() && ctx.memory(|m| m.focused()) == terminal
}

fn key_bytes(key: Key, m: egui::Modifiers, app_cursor: bool) -> Option<Vec<u8>> {
    let csi = |s: &str| Some(format!("\x1b[{s}").into_bytes());
    let cursor = |c: char| {
        Some(if app_cursor {
            format!("\x1bO{c}").into_bytes()
        } else {
            format!("\x1b[{c}").into_bytes()
        })
    };
    if m.ctrl && !m.alt {
        // Ctrl+letter → C0 control code (text events are not sent for these).
        let name = key.name();
        if name.len() == 1 {
            let c = name.as_bytes()[0].to_ascii_lowercase();
            if c.is_ascii_lowercase() {
                return Some(vec![c & 0x1f]);
            }
        }
    }
    match key {
        Key::Enter => Some(b"\r".to_vec()),
        Key::Backspace => Some(vec![0x7f]),
        Key::Tab if m.shift => csi("Z"),
        Key::Tab => Some(b"\t".to_vec()),
        Key::Escape => Some(b"\x1b".to_vec()),
        Key::ArrowUp => cursor('A'),
        Key::ArrowDown => cursor('B'),
        Key::ArrowRight => cursor('C'),
        Key::ArrowLeft => cursor('D'),
        Key::Home => cursor('H'),
        Key::End => cursor('F'),
        Key::Delete => csi("3~"),
        Key::Insert => csi("2~"),
        Key::PageUp => csi("5~"),
        Key::PageDown => csi("6~"),
        _ => None,
    }
}

fn color(t: &Theme, c: vt100::Color, fg: bool) -> Color32 {
    let ansi = |i: u8| -> Color32 {
        // Greys carry the theme's indigo tint; bright black stays readable, since programs
        // use it for secondary text.
        let grey = |dark: f32, light: f32| theme::oklch(if t.dark { dark } else { light }, 0.03, 280.0, 1.0);
        let table: [Color32; 16] = [
            grey(0.45, 0.30),
            t.del,
            t.add,
            t.ansi_yellow,
            t.accent_text,
            t.renamed,
            t.syn_str,
            grey(0.86, 0.48),
            t.text3,
            t.del,
            t.add,
            t.ansi_yellow,
            t.accent_text,
            t.renamed,
            t.syn_str,
            t.text1,
        ];
        table[i as usize]
    };
    match c {
        vt100::Color::Default => {
            if fg {
                t.text1
            } else {
                Color32::TRANSPARENT
            }
        }
        vt100::Color::Idx(i) if i < 16 => ansi(i),
        vt100::Color::Idx(i) if i < 232 => {
            let i = i - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            Color32::from_rgb(level(i / 36), level((i / 6) % 6), level(i % 6))
        }
        vt100::Color::Idx(i) => Color32::from_gray(8 + (i - 232) * 10),
        vt100::Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
    }
}
