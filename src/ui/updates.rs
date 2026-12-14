//! The updater's UI: scheduled and manual checks, the title-bar "Update" button,
//! the update dialog, and restarting into the new version. The work itself is in
//! `crate::updater`; settings live in Preferences and the last check time in the
//! `ui_state` table.
use super::{
    App,
    backend::{Payload, Tag},
    overlays::{Overlay, buttons, dialog},
    theme::{self, Theme},
    widgets::{self, Button},
};
use crate::{
    model::{AppError, Result},
    updater::{self, After, Install, Mode, Update},
};
use eframe::egui::{self, RichText, ScrollArea};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Saved {
    /// Unix seconds of the last completed check.
    last_check: i64,
}

#[derive(Default)]
pub enum Phase {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(Box<Update>),
    Downloading(Box<Update>),
    Ready(Box<Update>, PathBuf),
    Installing,
    Failed(Option<Box<Update>>, String),
}

#[derive(Default)]
pub struct Updates {
    pub phase: Phase,
    next_check: Option<Instant>,
}

impl Updates {
    /// Show the title-bar button: there is something for the user to act on.
    pub fn attention(&self) -> Option<&'static str> {
        match self.phase {
            Phase::Available(_) => Some("Update available"),
            Phase::Downloading(_) => Some("Downloading update…"),
            Phase::Ready(..) => Some("Restart to update"),
            _ => None,
        }
    }
}

/// How soon to check again after a failed check, such as one made while offline.
const RETRY: Duration = Duration::from_secs(3600);

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl App {
    /// After startup: tidy up the last update, then schedule the next check.
    pub(super) fn start_updates(&mut self) {
        std::thread::spawn(updater::clean_up);
        let hours = self.prefs.updates.interval_hours;
        if hours == 0 {
            return;
        }
        let saved: Saved = self
            .runner
            .workspace
            .store
            .lock()
            .unwrap()
            .ui_state(None, "updater")
            .ok()
            .flatten()
            .unwrap_or_default();
        let interval = i64::from(hours) * 3600;
        let wait = (saved.last_check + interval - now()).clamp(0, interval);
        // Give startup a few seconds before the first network request.
        self.updates.next_check = Some(Instant::now() + Duration::from_secs(wait.max(5) as u64));
    }

    pub(super) fn tick_updates(&mut self, ctx: &egui::Context) {
        let Some(at) = self.updates.next_check else { return };
        let now = Instant::now();
        if now >= at {
            self.updates.next_check = None;
            if matches!(self.updates.phase, Phase::Idle | Phase::UpToDate | Phase::Failed(..)) {
                self.check_updates(false);
            }
        } else {
            ctx.request_repaint_after(at - now);
        }
    }

    pub(super) fn check_updates(&mut self, manual: bool) {
        self.start_update_check(manual, manual);
    }

    /// `open` shows the update dialog; `manual` reports the outcome even when there is
    /// nothing new or the check fails.
    pub(super) fn start_update_check(&mut self, manual: bool, open: bool) {
        if matches!(
            self.updates.phase,
            Phase::Checking | Phase::Downloading(_) | Phase::Installing
        ) {
            if open {
                self.overlay = Overlay::Update;
            }
            return;
        }
        self.updates.phase = Phase::Checking;
        if open {
            self.overlay = Overlay::Update;
        }
        let channel = self.prefs.updates.channel;
        self.runner.spawn(
            Tag::UpdateCheck { manual },
            Arc::new(AtomicBool::new(false)),
            false,
            Box::new(move |_, _, _| Ok(Payload::UpdateFound(updater::check(channel)?.map(Box::new)))),
        );
    }

    fn download_update(&mut self, update: Box<Update>) {
        let install = updater::install_kind();
        self.updates.phase = Phase::Downloading(update.clone());
        crate::log::info(&format!("Downloading GitCrow {}", update.version));
        self.runner.spawn(
            Tag::UpdateDownload,
            Arc::new(AtomicBool::new(false)),
            false,
            Box::new(move |_, _, _| Ok(Payload::UpdateFile(updater::download(&update, install)?))),
        );
    }

    pub(super) fn update_done(&mut self, tag: Tag, result: Result<Payload>) {
        match (tag, result) {
            (Tag::UpdateCheck { manual }, Ok(Payload::UpdateFound(found))) => {
                let _ = self.runner.workspace.store.lock().unwrap().save_ui_state(
                    None,
                    "updater",
                    &Saved { last_check: now() },
                );
                let hours = self.prefs.updates.interval_hours;
                if hours > 0 {
                    self.updates.next_check = Some(Instant::now() + Duration::from_secs(u64::from(hours) * 3600));
                }
                match found {
                    None => self.updates.phase = Phase::UpToDate,
                    Some(update) if !manual && update.version == self.prefs.updates.skipped => {
                        self.updates.phase = Phase::Idle;
                    }
                    Some(update) => {
                        crate::log::info(&format!("GitCrow {} is available", update.version));
                        let automatic = !manual
                            && self.prefs.updates.mode == Mode::Download
                            && updater::PUBLIC_KEY.is_some()
                            && updater::install_kind().can_install()
                            && updater::asset(&update, updater::install_kind()).is_some();
                        if automatic {
                            self.download_update(update);
                        } else {
                            self.updates.phase = Phase::Available(update);
                        }
                    }
                }
            }
            (Tag::UpdateDownload, Ok(Payload::UpdateFile(file))) => {
                if let Phase::Downloading(update) = std::mem::take(&mut self.updates.phase) {
                    crate::log::info(&format!("Verified the GitCrow {} download", update.version));
                    self.updates.phase = Phase::Ready(update, file);
                }
            }
            (Tag::UpdateInstall, Ok(Payload::UpdateAfter(after))) => {
                self.exit_for_update(after);
            }
            (tag, Err(error)) => {
                crate::log::warn(&format!("Update failed: [{}] {}", error.code, error.message));
                let update = match std::mem::take(&mut self.updates.phase) {
                    Phase::Available(u) | Phase::Downloading(u) | Phase::Ready(u, _) => Some(u),
                    _ => None,
                };
                // A failed background check stays quiet; anything the user started reports.
                let quiet = matches!(tag, Tag::UpdateCheck { manual: false });
                if matches!(tag, Tag::UpdateCheck { .. }) && self.prefs.updates.interval_hours > 0 {
                    self.updates.next_check = Some(Instant::now() + RETRY);
                }
                self.updates.phase = if quiet {
                    Phase::Idle
                } else {
                    Phase::Failed(update, error.message)
                };
            }
            _ => {}
        }
    }

    fn install_update(&mut self, file: PathBuf) {
        self.updates.phase = Phase::Installing;
        let install = updater::install_kind();
        self.runner.spawn(
            Tag::UpdateInstall,
            Arc::new(AtomicBool::new(false)),
            false,
            Box::new(move |_, _, _| Ok(Payload::UpdateAfter(updater::install(&file, install)?))),
        );
    }

    fn exit_for_update(&mut self, after: After) {
        self.save_panes();
        // Stop being the running instance first, so the new process does not hand
        // itself back to this one.
        self._instance = None;
        if let After::Restart(program) = &after
            && let Err(error) = updater::relaunch(program)
        {
            self.fail(error);
            self.updates.phase = Phase::Idle;
            return;
        }
        crate::log::info("Closing to finish the update");
        self.runner.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

/// Open an `https://` page in the default browser.
pub fn open_url(url: &str) -> Result<()> {
    if !url.starts_with("https://") || url.contains(['"', '\0', '\n', ' ']) {
        return Err(AppError::new("url", "Only https links can be opened."));
    }
    let mut command = if cfg!(windows) {
        let mut c = std::process::Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", url]);
        c
    } else if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("open");
        c.arg(url);
        c
    } else {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(url);
        c
    };
    crate::git::hidden(&mut command);
    command.spawn()?;
    Ok(())
}

fn release_page(update: Option<&Update>) -> String {
    update.map_or_else(
        || format!("https://github.com/{}/releases", updater::REPOSITORY),
        |u| u.page.clone(),
    )
}

enum Choice {
    Download,
    Install(PathBuf),
    Page(String),
    Skip(String),
    Check,
    Close,
}

/// One line in Preferences on the state of updates. Returns true when the user asks
/// to see the update.
pub fn status(app: &App, ui: &mut egui::Ui, t: &Theme) -> bool {
    let (text, color, action) = match &app.updates.phase {
        Phase::Idle => ("Not checked since GitCrow started.".to_owned(), t.text2, None),
        Phase::Checking => ("Checking for updates…".to_owned(), t.text2, None),
        Phase::UpToDate => ("GitCrow is up to date.".to_owned(), t.text2, None),
        Phase::Available(update) => (
            format!("GitCrow {} is available.", update.version),
            t.accent_text,
            Some("View update"),
        ),
        Phase::Downloading(update) => (format!("Downloading GitCrow {}…", update.version), t.text2, None),
        Phase::Ready(update, _) => (
            format!("GitCrow {} is ready to install.", update.version),
            t.accent_text,
            Some("Restart to update…"),
        ),
        Phase::Installing => ("Installing the update…".to_owned(), t.text2, None),
        Phase::Failed(_, error) => (format!("The last check failed: {error}"), t.del, Some("Details")),
    };
    let mut open = false;
    ui.horizontal_wrapped(|ui| {
        if matches!(
            app.updates.phase,
            Phase::Checking | Phase::Downloading(_) | Phase::Installing
        ) {
            ui.spinner();
        }
        ui.label(RichText::new(text).color(color));
        if let Some(label) = action {
            open = widgets::Button::new(label).small().show(ui, t).clicked();
        }
    });
    open
}

pub fn show(app: &mut App, ctx: &egui::Context, t: &Theme) {
    let install = updater::install_kind();
    let mut choice = None;
    let closed = dialog(ctx, t, "update", "Software update", 520.0, |ui| {
        ui.label(
            RichText::new(format!(
                "GitCrow {} · {} · {} channel",
                updater::CURRENT,
                install.describe(),
                match app.prefs.updates.channel {
                    updater::Channel::Stable => "stable",
                    updater::Channel::Prerelease => "pre-release",
                }
            ))
            .color(t.text2),
        );
        ui.add_space(8.0);
        let can_verify = updater::PUBLIC_KEY.is_some();
        let notes = |ui: &mut egui::Ui, update: &Update| {
            ui.label(
                RichText::new(format!(
                    "GitCrow {}{}",
                    update.version,
                    if update.prerelease { " (pre-release)" } else { "" }
                ))
                .font(theme::semibold(13.0))
                .color(t.text1),
            );
            if !update.notes.trim().is_empty() {
                let mut text = update.notes.as_str();
                ScrollArea::vertical()
                    .id_salt("update-notes")
                    .max_height(220.0)
                    .show(ui, |ui| {
                        widgets::text_box(ui, t, "update-notes-text", &mut text, "", 4, theme::sans(11.0));
                    });
            }
        };
        match &app.updates.phase {
            Phase::Idle => {
                ui.label("Check GitHub Releases for a newer version.");
                match buttons(ui, t, "Close", "Check for updates", true, false) {
                    Some(true) => choice = Some(Choice::Check),
                    Some(false) => choice = Some(Choice::Close),
                    None => {}
                }
            }
            Phase::Checking => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Checking for updates…");
                });
            }
            Phase::UpToDate => {
                ui.label("You have the latest version.");
                match buttons(ui, t, "Check again", "Close", true, false) {
                    Some(true) => choice = Some(Choice::Close),
                    Some(false) => choice = Some(Choice::Check),
                    None => {}
                }
            }
            Phase::Available(update) => {
                notes(ui, update);
                let asset = updater::asset(update, install);
                let reason = if !can_verify {
                    Some(
                        "This build has no update key, so it cannot verify downloads. Get the new version from the release page.",
                    )
                } else if install == Install::Deb {
                    Some("GitCrow was installed from a Debian package. Download the new .deb from the release page.")
                } else if !install.can_install() {
                    Some("GitCrow is installed for all users. Run the new installer with administrator rights.")
                } else if asset.is_none() {
                    Some("This release has no download for this platform.")
                } else {
                    None
                };
                if let Some(reason) = reason {
                    ui.label(RichText::new(reason).color(t.text2));
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if Button::new("Download and install")
                        .primary(true)
                        .enabled(reason.is_none())
                        .show(ui, t)
                        .clicked()
                    {
                        choice = Some(Choice::Download);
                    }
                    if Button::new("Release page").show(ui, t).clicked() {
                        choice = Some(Choice::Page(update.page.clone()));
                    }
                    if Button::new("Skip this version").show(ui, t).clicked() {
                        choice = Some(Choice::Skip(update.version.clone()));
                    }
                    if Button::new("Later").show(ui, t).clicked() {
                        choice = Some(Choice::Close);
                    }
                });
            }
            Phase::Downloading(update) => {
                notes(ui, update);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Downloading and verifying…");
                });
                if Button::new("Hide").show(ui, t).clicked() {
                    choice = Some(Choice::Close);
                }
            }
            Phase::Ready(update, file) => {
                notes(ui, update);
                ui.label(match install {
                    Install::Setup { .. } => "GitCrow closes while the installer runs, then opens again.",
                    Install::Pkg => "Installer opens and GitCrow closes. Follow the installer, then reopen GitCrow.",
                    _ => "The download is verified. GitCrow restarts into the new version.",
                });
                match buttons(ui, t, "Later", "Restart to update", app.busy.is_none(), false) {
                    Some(true) => choice = Some(Choice::Install(file.clone())),
                    Some(false) => choice = Some(Choice::Close),
                    None => {}
                }
            }
            Phase::Installing => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Installing…");
                });
            }
            Phase::Failed(update, error) => {
                ui.label(RichText::new(error).color(t.del));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if Button::new("Try again").primary(true).show(ui, t).clicked() {
                        choice = Some(match update {
                            Some(_) => Choice::Download,
                            None => Choice::Check,
                        });
                    }
                    if Button::new("Release page").show(ui, t).clicked() {
                        choice = Some(Choice::Page(release_page(update.as_deref())));
                    }
                    if Button::new("Close").show(ui, t).clicked() {
                        choice = Some(Choice::Close);
                    }
                });
            }
        }
    });
    match choice {
        Some(Choice::Check) => app.check_updates(true),
        Some(Choice::Download) => {
            let update = match std::mem::take(&mut app.updates.phase) {
                Phase::Available(u) | Phase::Failed(Some(u), _) => Some(u),
                other => {
                    app.updates.phase = other;
                    None
                }
            };
            if let Some(update) = update {
                app.download_update(update);
            }
            app.overlay = Overlay::Update;
        }
        Some(Choice::Install(file)) => {
            app.install_update(file);
            app.overlay = Overlay::Update;
        }
        Some(Choice::Page(url)) => {
            if let Err(e) = open_url(&url) {
                app.fail(e);
            }
            app.overlay = Overlay::Update;
        }
        Some(Choice::Skip(version)) => {
            let mut prefs = app.prefs.clone();
            prefs.updates.skipped = version;
            app.save_preferences(prefs);
            app.updates.phase = Phase::Idle;
        }
        Some(Choice::Close) => {
            if matches!(app.updates.phase, Phase::UpToDate | Phase::Failed(..)) {
                app.updates.phase = Phase::Idle;
            }
        }
        None if closed => {}
        None => app.overlay = Overlay::Update,
    }
}

/// The title-bar button shown while an update needs attention.
pub fn title_button(app: &App, ui: &mut egui::Ui, t: &Theme, rect: egui::Rect) -> bool {
    let Some(label) = app.updates.attention() else {
        return false;
    };
    Button::new(label)
        .small()
        .primary(true)
        .show_at(ui, t, rect, egui::Id::unique("title-update"))
        .on_hover_text("Software update")
        .clicked()
}
