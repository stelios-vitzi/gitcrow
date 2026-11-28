//! Dialogs for submodules, Git LFS, bisect, and patches. The Git work happens in
//! the backend's `tools` module; each dialog reloads itself after an action so it
//! always shows what Git reports, together with Git's own message.
use super::{
    Intent, Tab, Theme, Then, backend,
    overlays::{buttons, label},
    power, theme,
    widgets::{self, Button},
    workflows::{Action, Workflow},
};
use crate::{model::*, workspace::Workspace};
use eframe::egui::{RichText, ScrollArea, Ui};
use std::sync::{Arc, atomic::AtomicBool};

/// Data to fetch before a dialog opens. `Option<String>` is the message from the
/// action that just ran, shown at the top of the reopened dialog.
#[derive(Clone)]
pub enum Load {
    Submodules(Option<String>),
    Lfs(Option<String>),
    Bisect(Option<String>),
    /// Preview a patch file before applying it.
    Patch(String),
}

impl Load {
    pub fn intent(self) -> Intent {
        Intent::LoadWorkflow(Box::new(super::workflows::Load::Tools(Box::new(self))))
    }

    /// The same dialog, reopened with the message the last action printed.
    pub fn noted(self, text: Option<String>) -> Self {
        let text = text.filter(|t| !t.trim().is_empty());
        match self {
            Self::Submodules(_) => Self::Submodules(text),
            Self::Lfs(_) => Self::Lfs(text),
            Self::Bisect(_) => Self::Bisect(text),
            other => other,
        }
    }

    pub fn run(self, ws: &Workspace, repo: String, cancel: &Arc<AtomicBool>) -> Result<Workflow> {
        let dialog = match self {
            Self::Submodules(note) => Dialog::Submodules {
                list: backend::call(ws, Request::Submodules { repo }, cancel)?,
                note,
                add: None,
                recursive: true,
            },
            Self::Lfs(note) => Dialog::Lfs {
                status: backend::call(ws, Request::Lfs { repo }, cancel)?,
                pattern: String::new(),
                note,
            },
            Self::Bisect(note) => Dialog::Bisect {
                state: backend::call(ws, Request::Bisect { repo }, cancel)?,
                bad: String::new(),
                good: String::new(),
                note,
            },
            Self::Patch(file) => {
                let preview = backend::call(
                    ws,
                    Request::PreviewPatch {
                        repo,
                        file: file.clone(),
                    },
                    cancel,
                )?;
                Dialog::apply_with(file, preview)
            }
        };
        Ok(Workflow::Tools(Box::new(dialog)))
    }
}

pub enum Dialog {
    Submodules {
        list: Vec<Submodule>,
        note: Option<String>,
        /// The add form: URL and path.
        add: Option<(String, String)>,
        recursive: bool,
    },
    Deinit(Submodule, bool),
    Lfs {
        status: LfsStatus,
        pattern: String,
        note: Option<String>,
    },
    Bisect {
        state: BisectState,
        bad: String,
        good: String,
        note: Option<String>,
    },
    Export {
        oid: String,
        subject: String,
        count: u32,
        directory: String,
    },
    SaveDiff {
        staged: bool,
        file: String,
    },
    Apply {
        file: String,
        preview: Option<PatchPreview>,
        mode: PatchMode,
    },
}

impl Dialog {
    pub fn intent(self) -> Intent {
        Intent::Workflow(Box::new(Workflow::Tools(Box::new(self))))
    }

    pub fn export(commit: &Commit) -> Self {
        Self::Export {
            oid: commit.oid.clone(),
            subject: commit.subject.clone(),
            count: 1,
            directory: String::new(),
        }
    }

    pub fn save_diff(staged: bool) -> Self {
        Self::SaveDiff {
            staged,
            file: String::new(),
        }
    }

    pub fn apply() -> Self {
        Self::Apply {
            file: String::new(),
            preview: None,
            mode: PatchMode::WorkingTree,
        }
    }

    fn apply_with(file: String, preview: PatchPreview) -> Self {
        let mode = if preview.mailbox {
            PatchMode::Mailbox
        } else if preview.applies {
            PatchMode::WorkingTree
        } else {
            PatchMode::ThreeWay
        };
        Self::Apply {
            file,
            preview: Some(preview),
            mode,
        }
    }

    pub fn size(&self) -> (&'static str, f32) {
        match self {
            Self::Submodules { .. } => ("Submodules", 680.0),
            Self::Deinit(..) => ("Deinitialize submodule", 480.0),
            Self::Lfs { .. } => ("Git LFS", 640.0),
            Self::Bisect { .. } => ("Bisect", 600.0),
            Self::Export { .. } => ("Save commits as patches", 500.0),
            Self::SaveDiff { .. } => ("Save changes as a patch", 500.0),
            Self::Apply { .. } => ("Apply patch", 600.0),
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, t: &Theme, tab: &Tab) -> Option<Action> {
        match self {
            Self::Submodules {
                list,
                note,
                add,
                recursive,
            } => submodules(ui, t, tab, list, note.as_deref(), add, recursive),
            Self::Deinit(module, force) => {
                ui.label(format!(
                    "Deinitialize {}? Its working tree is removed and it stays registered in .gitmodules, \
                     so Update can bring it back.",
                    module.path
                ));
                widgets::check(ui, t, force, "Remove it even if it has local changes");
                let repo = tab.info.id.clone();
                match buttons(ui, t, "Back", "Deinitialize", tab.can_write(), true)? {
                    true => Some(tool_mutation(
                        "Deinitialize submodule",
                        Request::Submodule {
                            repo,
                            action: SubmoduleAction::Deinit { force: *force },
                            paths: vec![module.path.clone()],
                        },
                        Load::Submodules(None),
                    )),
                    false => Some(Action::Intent(Load::Submodules(None).intent())),
                }
            }
            Self::Lfs { status, pattern, note } => lfs(ui, t, tab, status, pattern, note.as_deref()),
            Self::Bisect { state, bad, good, note } => bisect(ui, t, tab, state, bad, good, note.as_deref()),
            Self::Export {
                oid,
                subject,
                count,
                directory,
            } => export(ui, t, tab, oid, subject, count, directory),
            Self::SaveDiff { staged, file } => save_diff(ui, t, tab, *staged, file),
            Self::Apply { file, preview, mode } => apply(ui, t, tab, file, preview.as_ref(), mode),
        }
    }
}

/// A mutation that reopens `load` afterwards with Git's output as its message.
fn tool_mutation(label: &'static str, request: Request, load: Load) -> Action {
    Action::Mutate(label, request, Then::Tool(Box::new(load)))
}

fn note_box(ui: &mut Ui, t: &Theme, note: Option<&str>) {
    if let Some(note) = note {
        let mut text = note;
        ScrollArea::vertical()
            .id_salt("tool-note")
            .max_height(110.0)
            .show(ui, |ui| {
                widgets::text_box(ui, t, "tool-note-text", &mut text, "", 2, theme::mono(10.5));
            });
        ui.add_space(6.0);
    }
}

fn short(oid: &str) -> &str {
    oid.get(..8).unwrap_or(oid)
}

fn list_height(ui: &Ui) -> f32 {
    (ui.ctx().content_rect().height() - 320.0).clamp(90.0, 360.0)
}

// ── Submodules ───────────────────────────────────────────────────────

fn submodules(
    ui: &mut Ui,
    t: &Theme,
    tab: &Tab,
    list: &[Submodule],
    note: Option<&str>,
    add: &mut Option<(String, String)>,
    recursive: &mut bool,
) -> Option<Action> {
    let repo = tab.info.id.clone();
    let can = tab.can_write();
    note_box(ui, t, note);
    if let Some((url, path)) = add {
        label(ui, t, "Repository URL");
        widgets::input(ui, t, "submodule-url", url, "https://github.com/owner/library.git");
        label(ui, t, "Path inside this repository");
        widgets::input(ui, t, "submodule-path", path, "libs/library");
        let ready = can && !url.trim().is_empty() && !path.trim().is_empty();
        return match buttons(ui, t, "Back", "Add submodule", ready, false)? {
            true => Some(tool_mutation(
                "Add submodule",
                Request::AddSubmodule {
                    repo,
                    url: url.trim().into(),
                    path: path.trim().trim_matches('/').into(),
                },
                Load::Submodules(None),
            )),
            false => {
                *add = None;
                None
            }
        };
    }
    let mut action = None;
    if list.is_empty() {
        ui.label(RichText::new("This repository has no submodules.").color(t.text2));
    }
    ScrollArea::vertical()
        .id_salt("submodule-list")
        .max_height(list_height(ui))
        .show(ui, |ui| {
            for module in list {
                ui.push_id(&module.path, |ui| {
                    let (state, color) = match module.state {
                        SubmoduleState::Current => ("Up to date", t.text2),
                        SubmoduleState::Uninitialized => ("Not initialized", t.text3),
                        SubmoduleState::Modified => ("Different commit checked out", t.accent_text),
                        SubmoduleState::Conflict => ("Conflict", t.del),
                    };
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&module.path).font(theme::medium(11.5)).color(t.text1));
                        ui.label(RichText::new(short(&module.oid)).monospace().color(t.hash));
                        if !module.describe.is_empty() {
                            ui.label(RichText::new(&module.describe).color(t.text3));
                        }
                        ui.label(RichText::new(state).color(color));
                    });
                    if !module.url.is_empty() {
                        let branch = if module.branch.is_empty() {
                            String::new()
                        } else {
                            format!("  ·  tracks {}", module.branch)
                        };
                        ui.label(RichText::new(format!("{}{branch}", module.url)).color(t.text2));
                    }
                    ui.horizontal(|ui| {
                        let initialized = module.state != SubmoduleState::Uninitialized;
                        if Button::new("Open as tab")
                            .small()
                            .enabled(initialized)
                            .show(ui, t)
                            .clicked()
                        {
                            let path = std::path::Path::new(&tab.info.path).join(&module.path);
                            action = Some(Action::Intent(Intent::OpenPath(path.to_string_lossy().into_owned())));
                        }
                        let update = if initialized { "Update" } else { "Initialize" };
                        if Button::new(update).small().enabled(can).show(ui, t).clicked() {
                            action = Some(tool_mutation(
                                "Update submodule",
                                Request::Submodule {
                                    repo: repo.clone(),
                                    action: SubmoduleAction::Update { recursive: *recursive },
                                    paths: vec![module.path.clone()],
                                },
                                Load::Submodules(None),
                            ));
                        }
                        if Button::new("Deinitialize…")
                            .small()
                            .enabled(can && initialized)
                            .show(ui, t)
                            .clicked()
                        {
                            action = Some(Action::Navigate(Workflow::Tools(Box::new(Dialog::Deinit(
                                module.clone(),
                                false,
                            )))));
                        }
                    });
                    ui.separator();
                });
            }
        });
    widgets::check(ui, t, recursive, "Include nested submodules");
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        if Button::new("Update all")
            .primary(true)
            .enabled(can && !list.is_empty())
            .show(ui, t)
            .clicked()
        {
            action = Some(tool_mutation(
                "Update submodules",
                Request::Submodule {
                    repo: repo.clone(),
                    action: SubmoduleAction::Update { recursive: *recursive },
                    paths: Vec::new(),
                },
                Load::Submodules(None),
            ));
        }
        if Button::new("Sync URLs")
            .enabled(can && !list.is_empty())
            .show(ui, t)
            .on_hover_text("Copy URLs from .gitmodules into the local configuration")
            .clicked()
        {
            action = Some(tool_mutation(
                "Sync submodule URLs",
                Request::Submodule {
                    repo: repo.clone(),
                    action: SubmoduleAction::Sync { recursive: *recursive },
                    paths: Vec::new(),
                },
                Load::Submodules(None),
            ));
        }
        if Button::new("Add submodule…").enabled(can).show(ui, t).clicked() {
            *add = Some((String::new(), String::new()));
        }
        if Button::new("Refresh").show(ui, t).clicked() {
            action = Some(Action::Intent(Load::Submodules(None).intent()));
        }
    });
    action
}

// ── Git LFS ──────────────────────────────────────────────────────────

fn lfs(
    ui: &mut Ui,
    t: &Theme,
    tab: &Tab,
    status: &LfsStatus,
    pattern: &mut String,
    note: Option<&str>,
) -> Option<Action> {
    let repo = tab.info.id.clone();
    let can = tab.can_write();
    if !status.available {
        ui.label("Git LFS is not installed. Install it from git-lfs.com, then reopen this dialog.");
        return Button::new("Close").show(ui, t).clicked().then_some(Action::Close);
    }
    ui.label(RichText::new(&status.version).color(t.text3));
    note_box(ui, t, note);
    let run = |label: &'static str, action: LfsAction| {
        tool_mutation(
            label,
            Request::LfsAction {
                repo: repo.clone(),
                action,
            },
            Load::Lfs(None),
        )
    };
    let mut action = None;
    if !status.installed {
        ui.label("The LFS filters are not set up, so large files stay as pointer files.");
        if Button::new("Set up Git LFS for this repository")
            .primary(true)
            .enabled(can)
            .show(ui, t)
            .clicked()
        {
            action = Some(run("Set up Git LFS", LfsAction::Install));
        }
        ui.add_space(8.0);
    }
    label(ui, t, "Tracked patterns");
    if status.patterns.is_empty() {
        ui.label(RichText::new("No patterns are tracked yet.").color(t.text3));
    }
    for entry in &status.patterns {
        ui.horizontal(|ui| {
            ui.label(RichText::new(&entry.pattern).monospace().color(t.text1));
            ui.label(RichText::new(&entry.source).color(t.text3));
            if entry.lockable {
                ui.label(RichText::new("lockable").color(t.text2));
            }
            if Button::new("Untrack").small().enabled(can).show(ui, t).clicked() {
                action = Some(run("Untrack LFS pattern", LfsAction::Untrack(entry.pattern.clone())));
            }
        });
    }
    ui.horizontal(|ui| {
        widgets::input_sized(ui, t, "lfs-pattern", pattern, "*.psd", 200.0);
        if Button::new("Track")
            .enabled(can && !pattern.trim().is_empty())
            .show(ui, t)
            .clicked()
        {
            action = Some(run("Track LFS pattern", LfsAction::Track(pattern.trim().into())));
        }
    });
    ui.label(RichText::new("Tracking edits .gitattributes; commit it to share the pattern.").color(t.text3));
    label(ui, t, &format!("LFS files at HEAD ({})", status.files.len()));
    ScrollArea::vertical()
        .id_salt("lfs-files")
        .max_height(list_height(ui).min(200.0))
        .show(ui, |ui| {
            for file in status.files.iter().take(1000) {
                ui.horizontal(|ui| {
                    let (mark, color) = if file.downloaded {
                        ("Downloaded", t.add)
                    } else {
                        ("Pointer only", t.text3)
                    };
                    ui.label(RichText::new(mark).color(color));
                    ui.label(RichText::new(&file.path).color(t.text1));
                });
            }
        });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        for (name, log, lfs_action, tip) in [
            (
                "Pull",
                "LFS pull",
                LfsAction::Pull,
                "Download and check out the LFS files for HEAD",
            ),
            (
                "Fetch",
                "LFS fetch",
                LfsAction::Fetch,
                "Download LFS objects without checking them out",
            ),
            (
                "Prune",
                "LFS prune",
                LfsAction::Prune,
                "Delete old local LFS objects that are already pushed",
            ),
        ] {
            if Button::new(name).enabled(can).show(ui, t).on_hover_text(tip).clicked() {
                action = Some(run(log, lfs_action));
            }
        }
        if Button::new("Refresh").show(ui, t).clicked() {
            action = Some(Action::Intent(Load::Lfs(None).intent()));
        }
    });
    action
}

// ── Bisect ───────────────────────────────────────────────────────────

fn bisect(
    ui: &mut Ui,
    t: &Theme,
    tab: &Tab,
    state: &BisectState,
    bad: &mut String,
    good: &mut String,
    note: Option<&str>,
) -> Option<Action> {
    let repo = tab.info.id.clone();
    let can = tab.can_write();
    let subject = |oid: &str| {
        tab.commits
            .iter()
            .find(|c| c.oid == oid)
            .map(|c| c.subject.clone())
            .unwrap_or_default()
    };
    note_box(ui, t, note);
    if !state.active {
        ui.label(
            "Bisect checks out commits between a bad and a good one so you can test each; \
             Git halves the range every time until it finds the commit that introduced the problem.",
        );
        if bad.is_empty() {
            *bad = tab.status.head.clone();
        }
        if good.is_empty()
            && let Some(selected) = tab.selected_commit().filter(|c| c.oid != *bad)
        {
            *good = selected.oid.clone();
        }
        power::revision_picker(ui, t, tab, "Bad commit (has the problem)", bad);
        power::revision_picker(ui, t, tab, "Good commit (before the problem)", good);
        let clean = tab.status.files.iter().all(|f| f.index == "?");
        if !clean {
            ui.label(
                RichText::new("Commit or stash local changes first: bisect checks out other commits.").color(t.del),
            );
        }
        let ready = can
            && clean
            && crate::git::validate_oid(bad).is_ok()
            && crate::git::validate_oid(good).is_ok()
            && bad != good;
        return match buttons(ui, t, "Cancel", "Start bisect", ready, false)? {
            true => Some(tool_mutation(
                "Start bisect",
                Request::BisectAction {
                    repo,
                    action: BisectAction::Start {
                        bad: bad.clone(),
                        good: vec![good.clone()],
                    },
                },
                Load::Bisect(None),
            )),
            false => Some(Action::Close),
        };
    }
    let mut action = None;
    if let Some(culprit) = &state.first_bad {
        ui.label(
            RichText::new("Found the first bad commit")
                .font(theme::semibold(12.5))
                .color(t.text1),
        );
        ui.horizontal(|ui| {
            ui.label(RichText::new(short(culprit)).monospace().color(t.hash));
            ui.label(subject(culprit));
        });
        if Button::new("Show in history").show(ui, t).clicked() {
            action = Some(Action::Intent(Intent::JumpToCommit(culprit.clone())));
        }
    } else {
        let head = &tab.status.head;
        ui.label(RichText::new("Test the checked-out commit, then mark it").color(t.text1));
        ui.horizontal(|ui| {
            ui.label(RichText::new(short(head)).monospace().color(t.hash));
            ui.label(subject(head));
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            for (name, verdict) in [
                ("Good", BisectVerdict::Good),
                ("Bad", BisectVerdict::Bad),
                ("Skip", BisectVerdict::Skip),
            ] {
                if Button::new(name)
                    .primary(verdict != BisectVerdict::Skip)
                    .enabled(can)
                    .show(ui, t)
                    .clicked()
                {
                    action = Some(tool_mutation(
                        "Mark bisect commit",
                        Request::BisectAction {
                            repo: repo.clone(),
                            action: BisectAction::Mark { verdict, oid: None },
                        },
                        Load::Bisect(None),
                    ));
                }
            }
        });
    }
    ui.add_space(6.0);
    ui.label(
        RichText::new(format!(
            "{} good · {} bad · {} skipped",
            state.good.len(),
            usize::from(state.bad.is_some()),
            state.skipped.len()
        ))
        .color(t.text2),
    );
    ui.collapsing("Bisect log", |ui| {
        let mut log = state.log.as_str();
        ScrollArea::vertical()
            .id_salt("bisect-log")
            .max_height(180.0)
            .show(ui, |ui| {
                widgets::text_box(ui, t, "bisect-log-text", &mut log, "", 4, theme::mono(10.5));
            });
    });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if Button::new("End bisect")
            .enabled(can)
            .show(ui, t)
            .on_hover_text("Return to the branch you started from")
            .clicked()
        {
            action = Some(Action::Mutate(
                "End bisect",
                Request::BisectAction {
                    repo: repo.clone(),
                    action: BisectAction::Reset,
                },
                Then::Refresh,
            ));
        }
        if Button::new("Close").show(ui, t).clicked() {
            action = Some(Action::Close);
        }
    });
    action
}

// ── Patches ──────────────────────────────────────────────────────────

fn browse_row(ui: &mut Ui, t: &Theme, id: &str, value: &mut String, hint: &str, pick: impl FnOnce() -> Option<String>) {
    ui.horizontal(|ui| {
        let w = (ui.available_width() - 95.0).max(70.0);
        widgets::input_sized(ui, t, id, value, hint, w);
        if Button::new("Browse…").show(ui, t).clicked()
            && let Some(path) = pick()
        {
            *value = path;
        }
    });
}

fn export(
    ui: &mut Ui,
    t: &Theme,
    tab: &Tab,
    oid: &str,
    subject: &str,
    count: &mut u32,
    directory: &mut String,
) -> Option<Action> {
    ui.label(format!(
        "Write {}  {subject} as a mailbox patch that git am can apply.",
        short(oid)
    ));
    ui.horizontal(|ui| {
        ui.label("Commits ending here");
        ui.add(eframe::egui::DragValue::new(count).range(1..=1000));
    });
    label(ui, t, "Folder");
    browse_row(ui, t, "patch-folder", directory, "Absolute folder path", || {
        rfd::FileDialog::new()
            .set_title("Choose a folder for the patch files")
            .pick_folder()
            .map(|p| p.to_string_lossy().into_owned())
    });
    let ready = !directory.trim().is_empty() && std::path::Path::new(directory.trim()).is_dir();
    match buttons(ui, t, "Cancel", "Save patches", ready, false)? {
        true => Some(Action::Mutate(
            "Save patches",
            Request::FormatPatch {
                repo: tab.info.id.clone(),
                oid: oid.into(),
                count: *count,
                directory: directory.trim().into(),
            },
            Then::Refresh,
        )),
        false => Some(Action::Close),
    }
}

fn save_diff(ui: &mut Ui, t: &Theme, tab: &Tab, staged: bool, file: &mut String) -> Option<Action> {
    ui.label(if staged {
        "Save the staged changes as a patch file."
    } else {
        "Save the unstaged changes to tracked files as a patch file. Untracked files are not included."
    });
    label(ui, t, "Patch file");
    browse_row(ui, t, "patch-file", file, "Absolute file path", || {
        rfd::FileDialog::new()
            .set_title("Save patch")
            .set_file_name(format!("{}.patch", tab.info.name))
            .add_filter("Patch", &["patch", "diff"])
            .save_file()
            .map(|p| p.to_string_lossy().into_owned())
    });
    let ready = std::path::Path::new(file.trim()).is_absolute();
    match buttons(ui, t, "Cancel", "Save patch", ready, false)? {
        true => Some(Action::Mutate(
            "Save patch",
            Request::DiffPatch {
                repo: tab.info.id.clone(),
                staged,
                file: file.trim().into(),
            },
            Then::Refresh,
        )),
        false => Some(Action::Close),
    }
}

fn apply(
    ui: &mut Ui,
    t: &Theme,
    tab: &Tab,
    file: &mut String,
    preview: Option<&PatchPreview>,
    mode: &mut PatchMode,
) -> Option<Action> {
    label(ui, t, "Patch file");
    let before = file.clone();
    browse_row(ui, t, "apply-file", file, "Absolute file path", || {
        rfd::FileDialog::new()
            .set_title("Choose a patch")
            .add_filter("Patches", &["patch", "diff", "mbox", "eml"])
            .add_filter("All files", &["*"])
            .pick_file()
            .map(|p| p.to_string_lossy().into_owned())
    });
    if *file != before && std::path::Path::new(file.trim()).is_file() {
        return Some(Action::Intent(Load::Patch(file.trim().into()).intent()));
    }
    let Some(preview) = preview else {
        if Button::new("Preview")
            .enabled(std::path::Path::new(file.trim()).is_file())
            .show(ui, t)
            .clicked()
        {
            return Some(Action::Intent(Load::Patch(file.trim().into()).intent()));
        }
        return buttons(ui, t, "Cancel", "Apply", false, false).map(|_| Action::Close);
    };
    let mut stat = preview.stat.as_str();
    ScrollArea::vertical()
        .id_salt("patch-stat")
        .max_height(180.0)
        .show(ui, |ui| {
            widgets::text_box(ui, t, "patch-stat-text", &mut stat, "", 3, theme::mono(10.5));
        });
    if let Some(error) = &preview.error {
        ui.label(RichText::new(format!("Does not apply cleanly: {error}")).color(t.del));
    }
    label(ui, t, "Apply as");
    let mut options = vec![
        (PatchMode::WorkingTree, "Working tree changes"),
        (PatchMode::Index, "Staged changes"),
        (PatchMode::ThreeWay, "Three-way merge (conflicts can be resolved)"),
    ];
    if preview.mailbox {
        options.insert(0, (PatchMode::Mailbox, "Commits (git am)"));
    }
    for (value, text) in options {
        ui.radio_value(mode, value, text);
    }
    let ready = tab.can_write() && tab.status.operation.is_none();
    match buttons(ui, t, "Cancel", "Apply patch", ready, false)? {
        true => Some(Action::Mutate(
            "Apply patch",
            Request::ApplyPatch {
                repo: tab.info.id.clone(),
                file: file.trim().into(),
                mode: *mode,
            },
            Then::Integration,
        )),
        false => Some(Action::Close),
    }
}
