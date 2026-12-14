use super::{
    Intent, PAGE, Tab, Theme, Then, backend, diff,
    overlays::{buttons, label},
    theme,
    widgets::Button,
    workflows::{self, Action, Workflow, diff_options},
};
use crate::{model::*, workspace::Workspace};
use eframe::egui::{self, ComboBox, RichText, ScrollArea, Ui};
use std::{
    path::Path,
    sync::{Arc, atomic::AtomicBool},
};

pub enum Load {
    Rebase {
        head: String,
        start: String,
    },
    Amend {
        head: String,
        branch: String,
    },
    Compare(String, String),
    CompareDiff(CompareForm, String),
    FileHistory(String, String, u32),
    /// Show one revision of an open file history as a diff (`false`) or its source (`true`).
    FileRevision(Box<FileHistoryView>, usize, bool),
    LineHistory {
        oid: String,
        path: String,
        start: u32,
        end: u32,
    },
    Blame(Box<BlameTarget>),
    Worktrees,
}

/// What to blame. `oid` empty blames the working copy. `back` holds earlier
/// (commit, path) pairs when blaming a line's previous revision.
#[derive(Clone)]
pub struct BlameTarget {
    pub oid: String,
    pub path: String,
    pub options: BlameOptions,
    pub back: Vec<(String, String)>,
}

pub struct BlameView {
    target: BlameTarget,
    lines: Vec<BlameLine>,
    /// Selected line range as (anchor, cursor), zero-based.
    selection: Option<(usize, usize)>,
}

pub struct FileHistoryView {
    oid: String,
    path: String,
    skip: u32,
    revisions: Vec<FileRevision>,
    selected: Option<usize>,
    source: bool,
    doc: Option<Box<diff::Doc>>,
    /// Text of the selected revision when it is shown as source, for "Save a copy".
    text: Option<String>,
}

pub struct LineView {
    oid: String,
    path: String,
    start: u32,
    end: u32,
    revisions: Vec<LineRevision>,
    selected: usize,
    doc: Option<(usize, Box<diff::Doc>)>,
}

pub enum Dialog {
    Rebase(RebasePlan, Vec<RebaseEdit>),
    Amend {
        head: String,
        branch: String,
        message: String,
    },
    Apply {
        commit: Commit,
        kind: Integration,
        head: String,
        branch: String,
        mainline: Option<u32>,
    },
    Reset {
        commit: Commit,
        head: String,
        branch: String,
        mode: ResetMode,
        confirmed: bool,
    },
    Compare(CompareForm),
    CompareDiff(CompareForm, String, Box<diff::Doc>),
    FileHistory(Box<FileHistoryView>),
    LineHistory(Box<LineView>),
    Blame(Box<BlameView>),
    Restore {
        oid: String,
        path: String,
        subject: String,
        dirty: bool,
        confirmed: bool,
    },
    Filter(backend::HistoryQuery),
    Worktrees(WorktreeForm),
    Remove(Worktree),
}

#[derive(Clone)]
pub struct CompareForm {
    base: String,
    target: String,
    result: Option<Arc<Comparison>>,
    section: CompareSection,
}

#[derive(Clone, Copy, PartialEq)]
enum CompareSection {
    Files,
    Base,
    Target,
}

pub struct WorktreeForm {
    entries: Vec<Worktree>,
    create: Option<WorktreeFormStart>,
}

#[derive(Default)]
struct WorktreeFormStart {
    path: String,
    mode: WorktreeMode,
    branch: String,
    existing: String,
    oid: String,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum WorktreeMode {
    Existing,
    #[default]
    New,
    Detached,
}

impl Load {
    pub fn intent(self) -> Intent {
        Intent::PowerLoad(Box::new(self))
    }

    /// Reload a diff shown in a dialog with other options.
    fn with_options(self, options: DiffOptions) -> Action {
        let load = workflows::Load::Power(Box::new(self));
        Action::Intent(Intent::SetDiffOptions(options, Some(Box::new(load))))
    }

    /// Blame `path` at `oid` (the working copy when empty) with default options.
    pub fn blame(oid: String, path: String) -> Self {
        Self::Blame(Box::new(BlameTarget {
            oid,
            path,
            options: BlameOptions::default(),
            back: Vec::new(),
        }))
    }

    pub fn run(self, ws: &Workspace, repo: String, cancel: &Arc<AtomicBool>) -> Result<Dialog> {
        Ok(match self {
            Self::Rebase { head, start } => {
                let plan: RebasePlan = backend::call(ws, Request::RebasePlan { repo, head, start }, cancel)?;
                let edits = plan
                    .commits
                    .iter()
                    .zip(&plan.messages)
                    .map(|(commit, message)| RebaseEdit {
                        oid: commit.oid.clone(),
                        action: RebaseAction::Pick,
                        message: message.clone(),
                    })
                    .collect();
                Dialog::Rebase(plan, edits)
            }
            Self::Amend { head, branch } => {
                let message: String = backend::call(
                    ws,
                    Request::CommitMessage {
                        repo,
                        oid: head.clone(),
                    },
                    cancel,
                )?;
                let message = message.trim_end_matches('\n').into();
                Dialog::Amend { head, branch, message }
            }
            Self::Compare(base, target) => {
                let data = backend::call(
                    ws,
                    Request::Compare {
                        repo,
                        base: base.clone(),
                        target: target.clone(),
                    },
                    cancel,
                )?;
                Dialog::Compare(CompareForm {
                    base,
                    target,
                    result: Some(Arc::new(data)),
                    section: CompareSection::Files,
                })
            }
            Self::CompareDiff(form, path) => {
                let patch = backend::call(
                    ws,
                    Request::CompareDiff {
                        repo,
                        base: form.base.clone(),
                        target: form.target.clone(),
                        path: path.clone(),
                        options: diff_options(ws),
                    },
                    cancel,
                )?;
                let doc = diff::Doc::from_diff(&path, patch);
                Dialog::CompareDiff(form, path, Box::new(doc))
            }
            Self::FileHistory(oid, path, skip) => {
                let revisions: Vec<FileRevision> = backend::call(
                    ws,
                    Request::FileHistory {
                        repo: repo.clone(),
                        oid: oid.clone(),
                        path: path.clone(),
                        skip,
                    },
                    cancel,
                )?;
                let view = Box::new(FileHistoryView {
                    oid,
                    path,
                    skip,
                    revisions,
                    selected: None,
                    source: false,
                    doc: None,
                    text: None,
                });
                if view.revisions.is_empty() {
                    Dialog::FileHistory(view)
                } else {
                    Load::FileRevision(view, 0, false).run(ws, repo, cancel)?
                }
            }
            Self::FileRevision(mut view, index, source) => {
                let revision = view
                    .revisions
                    .get(index)
                    .ok_or_else(|| AppError::new("history", "Select a revision."))?;
                let (oid, path) = (revision.commit.oid.clone(), revision.path.clone());
                view.selected = Some(index);
                view.source = source;
                view.text = None;
                if source {
                    let file: backend::Source = backend::call(
                        ws,
                        Request::Source {
                            repo,
                            oid,
                            path: path.clone(),
                        },
                        cancel,
                    )?;
                    view.text = (!file.binary).then(|| file.text.clone());
                    let mut doc = diff::Doc::from_source(&path, file.text, file.binary);
                    doc.line_history = true;
                    view.doc = Some(Box::new(doc));
                } else {
                    let patch: Diff = backend::call(
                        ws,
                        Request::Diff {
                            repo,
                            path: path.clone(),
                            staged: false,
                            oid: Some(oid),
                            options: diff_options(ws),
                        },
                        cancel,
                    )?;
                    view.doc = Some(Box::new(diff::Doc::from_diff(&path, patch)));
                }
                Dialog::FileHistory(view)
            }
            Self::LineHistory { oid, path, start, end } => {
                let revisions = backend::call(
                    ws,
                    Request::LineHistory {
                        repo,
                        oid: oid.clone(),
                        path: path.clone(),
                        start,
                        end,
                    },
                    cancel,
                )?;
                Dialog::LineHistory(Box::new(LineView {
                    oid,
                    path,
                    start,
                    end,
                    revisions,
                    selected: 0,
                    doc: None,
                }))
            }
            Self::Blame(target) => {
                let lines = backend::call(
                    ws,
                    Request::Blame {
                        repo,
                        oid: target.oid.clone(),
                        path: target.path.clone(),
                        options: target.options,
                    },
                    cancel,
                )?;
                Dialog::Blame(Box::new(BlameView {
                    target: *target,
                    lines,
                    selection: None,
                }))
            }
            Self::Worktrees => {
                let entries = backend::call(ws, Request::Worktrees { repo }, cancel)?;
                Dialog::Worktrees(WorktreeForm { entries, create: None })
            }
        })
    }
}

impl Dialog {
    pub fn intent(self) -> Intent {
        Intent::Power(Box::new(self))
    }

    fn navigate(self) -> Action {
        Action::Navigate(Workflow::Power(Box::new(self)))
    }

    pub fn compare(tab: &Tab, selected: Option<&str>) -> Self {
        let base = tab.compare_base.clone().unwrap_or_else(|| tab.status.head.clone());
        let selected = selected.unwrap_or_default();
        let target = if selected == base {
            String::new()
        } else {
            selected.into()
        };
        Self::Compare(CompareForm {
            base,
            target,
            result: None,
            section: CompareSection::Files,
        })
    }

    pub fn apply(tab: &Tab, commit: &Commit, kind: Integration) -> Self {
        Self::Apply {
            commit: commit.clone(),
            kind,
            head: tab.status.head.clone(),
            branch: tab.status.branch.clone(),
            mainline: None,
        }
    }

    pub fn reset(tab: &Tab, commit: &Commit) -> Self {
        Self::Reset {
            commit: commit.clone(),
            head: tab.status.head.clone(),
            branch: tab.status.branch.clone(),
            mode: ResetMode::Soft,
            confirmed: false,
        }
    }

    pub fn size(&self) -> (&'static str, f32) {
        match self {
            Self::Rebase(..) => ("Interactive rebase", 720.0),
            Self::Amend { .. } => ("Amend latest commit", 560.0),
            Self::Apply {
                kind: Integration::CherryPick,
                ..
            } => ("Cherry-pick commit", 520.0),
            Self::Apply { .. } => ("Revert commit", 520.0),
            Self::Reset { .. } => ("Reset to commit", 520.0),
            Self::Compare(_) => ("Compare branches or commits", 740.0),
            Self::CompareDiff(..) => ("Comparison diff", 880.0),
            Self::FileHistory(..) => ("File history", 1040.0),
            Self::LineHistory(..) => ("Line history", 1040.0),
            Self::Blame(..) => ("File blame", 940.0),
            Self::Restore { .. } => ("Restore file", 500.0),
            Self::Filter(_) => ("Filter history", 520.0),
            Self::Worktrees(_) => ("Worktrees", 700.0),
            Self::Remove(_) => ("Remove worktree", 500.0),
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, t: &Theme, tab: &Tab, prefs: &Preferences) -> Option<Action> {
        let layout = prefs.diff_layout.as_str();
        let repo = tab.info.id.clone();
        match self {
            Self::Rebase(plan, edits) => rebase(ui, t, tab, plan, edits),
            Self::Amend { head, branch, message } => {
                let staged = tab.staged_files().count();
                ui.label(format!(
                    "Amend {} on {branch}, including {staged} staged {}",
                    short(head),
                    if staged == 1 { "file" } else { "files" }
                ));
                ui.label("A recovery ref keeps the original commit.");
                message_field(ui, t, message);
                let enabled = tab.can_write()
                    && tab.status.head == *head
                    && tab.status.branch == *branch
                    && tab.status.operation.is_none()
                    && !message.trim().is_empty();
                confirm(
                    ui,
                    t,
                    "Amend commit",
                    enabled,
                    || Request::Amend {
                        repo,
                        head: head.clone(),
                        branch: branch.clone(),
                        message: message.clone(),
                    },
                    Then::Refresh,
                )
            }
            Self::Apply {
                commit,
                kind,
                head,
                branch,
                mainline,
            } => {
                ui.label(format!("{}  {}", short(&commit.oid), commit.subject));
                ui.label(format!("Current checkout  {branch}"));
                if commit.parents.len() > 1 {
                    label(ui, t, "Mainline parent");
                    ComboBox::from_id_salt("commit-mainline")
                        .selected_text(mainline.map_or_else(
                            || "Select parent".into(),
                            |n| parent_label(n, &commit.parents[n as usize - 1]),
                        ))
                        .show_ui(ui, |ui| {
                            for (index, oid) in commit.parents.iter().enumerate() {
                                let n = index as u32 + 1;
                                ui.selectable_value(mainline, Some(n), parent_label(n, oid));
                            }
                        });
                }
                let enabled = ready(tab, head, branch) && (commit.parents.len() < 2 || mainline.is_some());
                if !tab.status.files.is_empty() {
                    ui.label("Commit or stash local changes before applying this commit.");
                }
                confirm(
                    ui,
                    t,
                    if *kind == Integration::CherryPick {
                        "Cherry-pick"
                    } else {
                        "Revert"
                    },
                    enabled,
                    || Request::ApplyCommit {
                        repo,
                        kind: *kind,
                        oid: commit.oid.clone(),
                        head: head.clone(),
                        branch: branch.clone(),
                        mainline: *mainline,
                    },
                    Then::Integration,
                )
            }
            Self::Reset {
                commit,
                head,
                branch,
                mode,
                confirmed,
            } => {
                ui.label(format!("{}  {}", short(&commit.oid), commit.subject));
                ui.label(format!("Current checkout  {branch}"));
                ui.label("A recovery ref keeps the current commit, and Undo can return to it.");
                let previous = *mode;
                super::widgets::choice(
                    ui,
                    t,
                    ui.make_persistent_id("reset-mode"),
                    mode,
                    &[
                        (ResetMode::Soft, "Soft"),
                        (ResetMode::Mixed, "Mixed"),
                        (ResetMode::Hard, "Hard"),
                    ],
                );
                if previous != *mode {
                    *confirmed = false;
                }
                match mode {
                    ResetMode::Soft => ui.label("Move HEAD and preserve the index and working files."),
                    ResetMode::Mixed => ui.label("Move HEAD, reset the index, and preserve working files."),
                    ResetMode::Hard => {
                        ui.label("Reset the index and working files. Undo can restore changes to tracked files. Untracked paths in the way may be removed for good.");
                        super::widgets::check(ui, t, confirmed, "Discard staged and unstaged changes")
                    }
                };
                let enabled = tab.can_write()
                    && tab.status.head == *head
                    && tab.status.branch == *branch
                    && tab.status.operation.is_none()
                    && !tab.status.files.iter().any(|file| file.conflict)
                    && (*mode != ResetMode::Hard || *confirmed);
                confirm(
                    ui,
                    t,
                    "Reset to commit",
                    enabled,
                    || Request::Reset {
                        repo,
                        oid: commit.oid.clone(),
                        head: head.clone(),
                        branch: branch.clone(),
                        mode: *mode,
                    },
                    Then::Refresh,
                )
            }
            Self::Compare(form) => compare(ui, t, tab, form),
            Self::CompareDiff(form, path, doc) => {
                ui.label(RichText::new(path.as_str()).color(t.text2));
                let options = diff::tools_row(ui, t, doc, Some(prefs.diff));
                ui.allocate_ui(egui::vec2(ui.available_width(), panel_height(ui)), |ui| {
                    let id = egui::Id::unique("comparison-diff");
                    doc.show(ui, t, id, diff_layout(layout), None);
                });
                if let Some(options) = options {
                    return Some(Load::CompareDiff(form.clone(), path.clone()).with_options(options));
                }
                Button::new("Back to comparison")
                    .show(ui, t)
                    .clicked()
                    .then(|| Dialog::Compare(form.clone()).navigate())
            }
            Self::FileHistory(view) => file_history(ui, t, tab, view, prefs),
            Self::LineHistory(view) => line_history(ui, t, view, layout),
            Self::Blame(view) => blame(ui, t, tab, view),
            Self::Restore {
                oid,
                path,
                subject,
                dirty,
                confirmed,
            } => {
                ui.label(format!("Restore {path} to its version in {}  {subject}?", short(oid)));
                ui.label("The file is replaced in the index and the working copy, ready to commit.");
                if *dirty {
                    super::widgets::check(ui, t, confirmed, "Replace my uncommitted changes to this file");
                }
                confirm(
                    ui,
                    t,
                    "Restore file",
                    tab.can_write() && (!*dirty || *confirmed),
                    || Request::RestoreFile {
                        repo,
                        oid: oid.clone(),
                        path: path.clone(),
                        discard_changes: *confirmed,
                    },
                    Then::Refresh,
                )
            }
            Self::Filter(query) => filter(ui, t, query),
            Self::Worktrees(form) => worktrees(ui, t, tab, form),
            Self::Remove(worktree) => {
                ui.label("Remove this linked worktree directory? Its branch and commits will be kept.");
                ui.label(RichText::new(&worktree.path).color(t.text2));
                match buttons(ui, t, "Back", "Remove worktree", tab.can_write(), true) {
                    Some(true) => Some(Action::Mutate(
                        "Remove worktree",
                        Request::RemoveWorktree {
                            repo,
                            worktree: worktree.clone(),
                        },
                        Then::Worktrees,
                    )),
                    Some(false) => Some(Action::Intent(Load::Worktrees.intent())),
                    None => None,
                }
            }
        }
    }
}

fn short(oid: &str) -> &str {
    oid.get(..8).unwrap_or(oid)
}

fn parent_label(number: u32, oid: &str) -> String {
    format!("Parent {number}  {}", short(oid))
}

fn panel_height(ui: &Ui) -> f32 {
    (ui.ctx().content_rect().height() - 240.0).clamp(100.0, 410.0)
}

fn ready(tab: &Tab, head: &str, branch: &str) -> bool {
    tab.can_write()
        && tab.status.head == head
        && tab.status.branch == branch
        && tab.status.operation.is_none()
        && tab.status.files.is_empty()
}

fn message_field(ui: &mut Ui, t: &Theme, message: &mut String) {
    label(ui, t, "Commit message");
    super::widgets::text_box(ui, t, "commit-message", message, "", 3, super::theme::sans(11.5));
}

fn confirm(
    ui: &mut Ui,
    t: &Theme,
    name: &'static str,
    enabled: bool,
    request: impl FnOnce() -> Request,
    then: Then,
) -> Option<Action> {
    match buttons(ui, t, "Cancel", name, enabled, true) {
        Some(true) => Some(Action::Mutate(name, request(), then)),
        Some(false) => Some(Action::Close),
        None => None,
    }
}

fn rebase(ui: &mut Ui, t: &Theme, tab: &Tab, plan: &RebasePlan, edits: &mut [RebaseEdit]) -> Option<Action> {
    ui.label(format!("{} commits on {} · oldest first", edits.len(), plan.branch));
    ui.label(
        RichText::new(
            "A recovery ref keeps the original tip. Squash combines messages. Fixup keeps the previous message. Split pauses so you can commit the changes in parts. Drop removes the commit.",
        )
        .color(t.text2),
    );
    let len = edits.len();
    let first_kept = edits.iter().position(|edit| edit.action != RebaseAction::Drop);
    let mut swap = None;
    ScrollArea::vertical()
        .id_salt("rebase-plan")
        .max_height(panel_height(ui))
        .show(ui, |ui| {
            for (index, edit) in edits.iter_mut().enumerate() {
                let Some(commit) = plan.commits.iter().find(|commit| commit.oid == edit.oid) else {
                    continue;
                };
                ui.push_id(&edit.oid, |ui| {
                    ui.horizontal(|ui| {
                        for (name, other) in [
                            ("Up", index.checked_sub(1)),
                            ("Down", (index + 1 < len).then_some(index + 1)),
                        ] {
                            if Button::new(name).enabled(other.is_some()).show(ui, t).clicked() {
                                swap = other.map(|other| (index, other));
                            }
                        }
                        ComboBox::from_id_salt("rebase-action")
                            .width(89.0)
                            .selected_text(action_label(edit.action))
                            .show_ui(ui, |ui| {
                                for action in [
                                    RebaseAction::Pick,
                                    RebaseAction::Reword,
                                    RebaseAction::Squash,
                                    RebaseAction::Fixup,
                                    RebaseAction::Split,
                                    RebaseAction::Drop,
                                ] {
                                    ui.add_enabled_ui(
                                        !action.melds() || first_kept.is_some_and(|first| first < index),
                                        |ui| {
                                            ui.selectable_value(&mut edit.action, action, action_label(action));
                                        },
                                    );
                                }
                            });
                        ui.label(RichText::new(short(&commit.oid)).monospace().color(t.hash));
                        let subject = if edit.action == RebaseAction::Drop {
                            RichText::new(&commit.subject).strikethrough().color(t.text3)
                        } else {
                            RichText::new(&commit.subject)
                        };
                        ui.add(egui::Label::new(subject).truncate())
                            .on_hover_text(&commit.subject);
                    });
                    if edit.action == RebaseAction::Reword {
                        message_field(ui, t, &mut edit.message);
                    }
                });
            }
        });
    if let Some((index, other)) = swap {
        edits.swap(index, other);
    }
    let root = plan.commits.first().is_some_and(|commit| commit.parents.is_empty());
    let problem = match edits.iter().find(|edit| edit.action != RebaseAction::Drop) {
        None => Some("Keep at least one commit. To remove them all, reset the branch to an earlier commit."),
        Some(first) if first.action.melds() => Some("The first kept commit must use Pick, Reword or Split."),
        Some(first) if root && first.action == RebaseAction::Split => {
            Some("The first commit of the repository cannot be split.")
        }
        Some(_) => None,
    };
    if let Some(problem) = problem {
        ui.label(RichText::new(problem).color(t.danger));
    }
    if !tab.status.files.is_empty() {
        ui.label("Commit or stash local changes before running this plan.");
    }
    let changed = edits
        .iter()
        .zip(&plan.commits)
        .any(|(edit, commit)| edit.oid != commit.oid || edit.action != RebaseAction::Pick);
    let valid = problem.is_none()
        && changed
        && edits
            .iter()
            .all(|edit| edit.action != RebaseAction::Reword || !edit.message.trim().is_empty());
    confirm(
        ui,
        t,
        "Rewrite commits",
        valid && ready(tab, &plan.head, &plan.branch),
        || Request::InteractiveRebase {
            repo: tab.info.id.clone(),
            head: plan.head.clone(),
            branch: plan.branch.clone(),
            start: plan.start.clone(),
            edits: edits.to_vec(),
        },
        Then::Integration,
    )
}

fn action_label(action: RebaseAction) -> &'static str {
    match action {
        RebaseAction::Pick => "Pick",
        RebaseAction::Reword => "Reword",
        RebaseAction::Squash => "Squash",
        RebaseAction::Fixup => "Fixup",
        RebaseAction::Split => "Split",
        RebaseAction::Drop => "Drop",
    }
}

pub(super) fn revision_picker(ui: &mut Ui, t: &Theme, tab: &Tab, name: &str, oid: &mut String) {
    label(ui, t, name);
    let ref_oid = |r: &GitRef| {
        if r.peeled_oid.is_empty() {
            r.oid.clone()
        } else {
            r.peeled_oid.clone()
        }
    };
    let selected = tab
        .refs
        .iter()
        .find(|r| ref_oid(r) == *oid)
        .map(|r| format!("{}  {}", r.name, short(oid)))
        .unwrap_or_else(|| {
            if oid.len() < 40 {
                "Select a branch or commit".into()
            } else {
                short(oid).into()
            }
        });
    ui.horizontal(|ui| {
        ComboBox::from_id_salt(name)
            .selected_text(selected)
            .height(260.0)
            .width(ui.available_width().min(230.0))
            .show_ui(ui, |ui| {
                for r in &tab.refs {
                    ui.selectable_value(oid, ref_oid(r), &r.name);
                }
                if !tab.commits.is_empty() {
                    ui.separator();
                    for commit in tab.commits.iter().take(PAGE) {
                        ui.selectable_value(
                            oid,
                            commit.oid.clone(),
                            format!("{}  {}", short(&commit.oid), commit.subject),
                        );
                    }
                }
            });
        super::widgets::input_sized(ui, t, (name, "oid"), oid, "Full commit hash", 132.0);
    });
}

fn valid_oid(oid: &str) -> bool {
    crate::git::validate_oid(oid).is_ok()
}

fn compare(ui: &mut Ui, t: &Theme, tab: &Tab, form: &mut CompareForm) -> Option<Action> {
    let old = (form.base.clone(), form.target.clone());
    revision_picker(ui, t, tab, "Base", &mut form.base);
    revision_picker(ui, t, tab, "Target", &mut form.target);
    let action = ui
        .horizontal_wrapped(|ui| {
            if Button::new("Swap").show(ui, t).clicked() {
                std::mem::swap(&mut form.base, &mut form.target);
            }
            if Button::new("Compare")
                .primary(true)
                .enabled(valid_oid(form.base.trim()) && valid_oid(form.target.trim()))
                .show(ui, t)
                .clicked()
            {
                return Some(Action::Intent(
                    Load::Compare(form.base.trim().into(), form.target.trim().into()).intent(),
                ));
            }
            None
        })
        .inner;
    if old != (form.base.clone(), form.target.clone()) {
        form.result = None;
    }
    if action.is_some() {
        return action;
    }
    let result = form.result.as_ref()?;
    ui.separator();
    let labels = [
        format!("Changed files ({})", result.files.len()),
        format!("Base only ({})", result.base_count),
        format!("Target only ({})", result.target_count),
    ];
    super::widgets::choice(
        ui,
        t,
        ui.make_persistent_id("compare-section"),
        &mut form.section,
        &[
            (CompareSection::Files, labels[0].as_str()),
            (CompareSection::Base, labels[1].as_str()),
            (CompareSection::Target, labels[2].as_str()),
        ],
    );
    match form.section {
        CompareSection::Files => {
            if result.files.is_empty() {
                ui.label("The two trees have identical contents.");
            }
            let mut path = None;
            ScrollArea::vertical()
                .max_height((panel_height(ui) - 85.0).max(85.0))
                .show_rows(ui, 26.0, result.files.len(), |ui, range| {
                    for file in &result.files[range] {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&file.status).monospace().color(t.text2));
                            if let (Some(add), Some(del)) = (file.additions, file.deletions) {
                                ui.label(RichText::new(format!("+{add}")).color(t.add));
                                ui.label(RichText::new(format!("−{del}")).color(t.del));
                            }
                            if ui
                                .add(egui::Button::new(&file.path).truncate())
                                .on_hover_text(&file.path)
                                .clicked()
                            {
                                path = Some(file.path.clone());
                            }
                        });
                    }
                });
            path.map(|path| Action::Intent(Load::CompareDiff(form.clone(), path).intent()))
        }
        section => {
            let (commits, count) = if section == CompareSection::Base {
                (&result.base_only, result.base_count)
            } else {
                (&result.target_only, result.target_count)
            };
            if commits.len() < count {
                ui.label(format!("Showing the first {} commits of {count}.", commits.len()));
            }
            commit_list_with_height(ui, t, commits, (panel_height(ui) - 110.0).max(85.0))
                .map(|oid| Action::Intent(Intent::JumpToCommit(oid)))
        }
    }
}

fn commit_list_with_height(ui: &mut Ui, t: &Theme, commits: &[Commit], height: f32) -> Option<String> {
    if commits.is_empty() {
        ui.label("No commits on this page.");
    }
    let mut open = None;
    ScrollArea::vertical()
        .id_salt("investigation-commits")
        .max_height(height)
        .show_rows(ui, 24.0, commits.len(), |ui, range| {
            for commit in &commits[range] {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(short(&commit.oid)).monospace().color(t.hash));
                    if ui
                        .add(egui::Button::new(&commit.subject).truncate())
                        .on_hover_text(format!("{}\n{}", commit.subject, commit.author))
                        .clicked()
                    {
                        open = Some(commit.oid.clone());
                    }
                });
            }
        });
    open
}

fn uncommitted(oid: &str) -> bool {
    oid.bytes().all(|b| b == b'0')
}

fn diff_layout(layout: &str) -> diff::Layout {
    if layout == "split" {
        diff::Layout::Split
    } else {
        diff::Layout::Unified
    }
}

/// A list column and a detail column side by side, or stacked when narrow.
fn two_panes<R>(
    ui: &mut Ui,
    list_width: f32,
    height: f32,
    list: impl FnOnce(&mut Ui) -> R,
    detail: impl FnOnce(&mut Ui),
) -> R {
    let wide = ui.available_width() > list_width + 320.0;
    if wide {
        // The columns would otherwise inherit the row's horizontal layout.
        let column = egui::Layout::top_down(egui::Align::Min);
        ui.horizontal_top(|ui| {
            let result = ui
                .allocate_ui_with_layout(egui::vec2(list_width, height), column, |ui| {
                    ui.set_min_size(egui::vec2(list_width, height));
                    list(ui)
                })
                .inner;
            ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), height), column, |ui| {
                ui.set_min_size(egui::vec2(ui.available_width(), height));
                detail(ui)
            });
            result
        })
        .inner
    } else {
        let result = ui
            .allocate_ui(egui::vec2(ui.available_width(), height * 0.4), |ui| list(ui))
            .inner;
        ui.allocate_ui(egui::vec2(ui.available_width(), height * 0.6), |ui| {
            ui.set_min_height(height * 0.6);
            detail(ui)
        });
        result
    }
}

fn revision_row(ui: &mut Ui, t: &Theme, commit: &Commit, note: Option<&str>, selected: bool) -> egui::Response {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        short(&commit.oid),
        0.0,
        egui::TextFormat::simple(theme::mono(10.5), t.hash),
    );
    if let Some(note) = note {
        job.append(note, 8.0, egui::TextFormat::simple(theme::mono(10.5), t.text3));
    }
    job.append(
        &commit.subject,
        8.0,
        egui::TextFormat::simple(theme::sans(11.0), t.text1),
    );
    job.wrap = egui::text::TextWrapping {
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
        ..Default::default()
    };
    ui.add_sized(
        [ui.available_width(), 22.0],
        egui::Button::selectable(selected, job).truncate(),
    )
    .on_hover_text(format!(
        "{}\n{} · {}",
        commit.subject,
        commit.author,
        commit.date.get(..10).unwrap_or(&commit.date)
    ))
}

fn file_history(ui: &mut Ui, t: &Theme, tab: &Tab, view: &mut FileHistoryView, prefs: &Preferences) -> Option<Action> {
    ui.label(RichText::new(view.path.as_str()).color(t.text2));
    if view.revisions.is_empty() {
        ui.label("No commits on this page.");
    }
    let height = panel_height(ui) + 40.0;
    let mut switch = None;
    let mut options = None;
    let mut lines = None;
    let picked = two_panes(
        ui,
        330.0,
        height,
        |ui| {
            let mut picked = None;
            ScrollArea::vertical()
                .id_salt("file-revisions")
                .max_height(height)
                .auto_shrink([false, false])
                .show_rows(ui, 24.0, view.revisions.len(), |ui, range| {
                    for index in range {
                        let revision = &view.revisions[index];
                        let renamed = (revision.path != view.path).then_some(revision.path.as_str());
                        let note = revision.status.as_str();
                        let response = revision_row(
                            ui,
                            t,
                            &revision.commit,
                            Some(note).filter(|n| !n.is_empty()),
                            view.selected == Some(index),
                        );
                        let response = match renamed {
                            Some(path) => response.on_hover_text(format!("Then named {path}")),
                            None => response,
                        };
                        if response.clicked() && view.selected != Some(index) {
                            picked = Some(index);
                        }
                    }
                });
            picked
        },
        |ui| {
            let Some(index) = view.selected else {
                ui.label("Select a revision to see its changes.");
                return;
            };
            let revision = &view.revisions[index];
            ui.horizontal(|ui| {
                if let Some(choice) = super::widgets::segmented(
                    ui,
                    t,
                    egui::Id::unique("file-revision-mode"),
                    &["Changes", "File"],
                    usize::from(view.source),
                ) && (choice == 1) != view.source
                {
                    switch = Some((index, choice == 1));
                }
                if revision.path != view.path {
                    ui.label(RichText::new(format!("as {}", revision.path)).color(t.text3));
                }
                if let Some(doc) = &view.doc {
                    options = diff::tools_row(ui, t, doc, (!view.source).then_some(prefs.diff));
                }
            });
            if let Some(doc) = &view.doc {
                ui.allocate_ui(egui::vec2(ui.available_width(), height - 34.0), |ui| {
                    let id = egui::Id::unique(("file-revision", index, view.source));
                    if let Some(diff::Action::LineHistory(start, end)) =
                        doc.show(ui, t, id, diff_layout(&prefs.diff_layout), None)
                    {
                        lines = Some((revision.commit.oid.clone(), revision.path.clone(), start, end));
                    }
                });
            }
        },
    );
    if let Some(index) = picked {
        return Some(Action::Intent(
            Load::FileRevision(placeholder(view), index, view.source).intent(),
        ));
    }
    if let (Some(options), Some(index)) = (options, view.selected) {
        return Some(Load::FileRevision(placeholder(view), index, false).with_options(options));
    }
    if let Some((oid, path, start, end)) = lines {
        return Some(Action::Intent(Load::LineHistory { oid, path, start, end }.intent()));
    }
    if let Some((index, source)) = switch {
        return Some(Action::Intent(
            Load::FileRevision(placeholder(view), index, source).intent(),
        ));
    }
    let selected = view.selected.and_then(|i| view.revisions.get(i));
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        if Button::new("Previous page")
            .enabled(view.skip > 0)
            .show(ui, t)
            .clicked()
        {
            return Some(Action::Intent(
                Load::FileHistory(
                    view.oid.clone(),
                    view.path.clone(),
                    view.skip.saturating_sub(PAGE as u32),
                )
                .intent(),
            ));
        }
        if Button::new("Next page")
            .enabled(view.revisions.len() == PAGE)
            .show(ui, t)
            .clicked()
        {
            return Some(Action::Intent(
                Load::FileHistory(
                    view.oid.clone(),
                    view.path.clone(),
                    view.skip.saturating_add(PAGE as u32),
                )
                .intent(),
            ));
        }
        let revision = selected?;
        if Button::new("Open commit").show(ui, t).clicked() {
            return Some(Action::Intent(Intent::JumpToCommit(revision.commit.oid.clone())));
        }
        if Button::new("Blame this version")
            .enabled(revision.status != "D")
            .show(ui, t)
            .clicked()
        {
            return Some(Action::Intent(
                Load::blame(revision.commit.oid.clone(), revision.path.clone()).intent(),
            ));
        }
        if Button::new("Restore this version…")
            .enabled(tab.can_write() && revision.status != "D")
            .show(ui, t)
            .clicked()
        {
            let dirty =
                tab.status.files.iter().any(|f| {
                    f.index != "?" && (f.path == revision.path || f.old_path.as_ref() == Some(&revision.path))
                });
            return Some(
                Dialog::Restore {
                    oid: revision.commit.oid.clone(),
                    path: revision.path.clone(),
                    subject: revision.commit.subject.clone(),
                    dirty,
                    confirmed: false,
                }
                .navigate(),
            );
        }
        if let Some(text) = &view.text
            && Button::new("Save a copy…").show(ui, t).clicked()
        {
            let name = Path::new(&revision.path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if let Some(target) = rfd::FileDialog::new()
                .set_title("Save this version of the file")
                .set_file_name(format!("{}-{name}", short(&revision.commit.oid)))
                .save_file()
            {
                return Some(match std::fs::write(&target, text) {
                    Ok(()) => Action::Intent(Intent::Copy(
                        target.to_string_lossy().into_owned(),
                        "Saved a copy; its path is on the clipboard".into(),
                    )),
                    Err(error) => Action::Intent(Intent::Fail(AppError::from(error))),
                });
            }
        }
        None
    })
    .inner
}

/// The view moves into the loader; the dialog keeps showing until the new one arrives.
fn placeholder(view: &mut FileHistoryView) -> Box<FileHistoryView> {
    Box::new(FileHistoryView {
        oid: view.oid.clone(),
        path: view.path.clone(),
        skip: view.skip,
        revisions: std::mem::take(&mut view.revisions),
        selected: view.selected,
        source: view.source,
        doc: None,
        text: None,
    })
}

fn line_history(ui: &mut Ui, t: &Theme, view: &mut LineView, layout: &str) -> Option<Action> {
    let range = if view.start == view.end {
        format!("Line {}", view.start)
    } else {
        format!("Lines {}–{}", view.start, view.end)
    };
    ui.label(RichText::new(format!("{range} of {} at {}", view.path, short(&view.oid))).color(t.text2));
    if view.revisions.is_empty() {
        ui.label("No commits changed these lines.");
        return None;
    }
    if view.revisions.len() == 100 {
        ui.label(RichText::new("Showing the 100 most recent changes.").color(t.text3));
    }
    if view.doc.as_ref().is_none_or(|(i, _)| *i != view.selected) {
        let diff = crate::git::parse_diff(view.revisions[view.selected].diff.clone());
        view.doc = Some((view.selected, Box::new(diff::Doc::from_diff(&view.path, diff))));
    }
    let height = panel_height(ui) + 40.0;
    two_panes(
        ui,
        330.0,
        height,
        |ui| {
            ScrollArea::vertical()
                .id_salt("line-revisions")
                .max_height(height)
                .auto_shrink([false, false])
                .show_rows(ui, 24.0, view.revisions.len(), |ui, range| {
                    for index in range {
                        if revision_row(ui, t, &view.revisions[index].commit, None, view.selected == index).clicked() {
                            view.selected = index;
                        }
                    }
                });
        },
        |ui| {
            if let Some((index, doc)) = &view.doc {
                // `git log -L` has no whitespace or context options.
                diff::tools_row(ui, t, doc, None);
                doc.show(
                    ui,
                    t,
                    egui::Id::unique(("line-revision", *index)),
                    diff_layout(layout),
                    None,
                );
            }
        },
    );
    ui.add_space(6.0);
    Button::new("Open commit")
        .show(ui, t)
        .clicked()
        .then(|| Action::Intent(Intent::JumpToCommit(view.revisions[view.selected].commit.oid.clone())))
}

fn blame(ui: &mut Ui, t: &Theme, tab: &Tab, view: &mut BlameView) -> Option<Action> {
    let target = &view.target;
    let working = target.oid.is_empty();
    let mut action = None;
    ui.horizontal_wrapped(|ui| {
        if !target.back.is_empty() && Button::new("Back").show(ui, t).clicked() {
            let mut back = target.back.clone();
            let (oid, path) = back.pop().unwrap_or_default();
            action = Some(Action::Intent(
                Load::Blame(Box::new(BlameTarget {
                    oid,
                    path,
                    options: target.options,
                    back,
                }))
                .intent(),
            ));
        }
        let at = if working {
            "working copy".to_owned()
        } else {
            format!("at {}", short(&target.oid))
        };
        ui.label(RichText::new(format!("{}  ·  {at}", target.path)).color(t.text2));
    });
    let mut options = target.options;
    ui.horizontal_wrapped(|ui| {
        super::widgets::check(ui, t, &mut options.ignore_whitespace, "Ignore whitespace").on_hover_text("git blame -w");
        super::widgets::check(ui, t, &mut options.moves, "Detect moved lines")
            .on_hover_text("git blame -M: credit lines moved within the file to their origin");
        super::widgets::check(ui, t, &mut options.copies, "Detect copied lines")
            .on_hover_text("git blame -C: credit lines moved or copied from other files");
    });
    if options != target.options {
        return Some(Action::Intent(
            Load::Blame(Box::new(BlameTarget {
                options,
                ..target.clone()
            }))
            .intent(),
        ));
    }
    if action.is_some() {
        return action;
    }
    let lines = &view.lines;
    if lines.is_empty() {
        ui.label("This file is empty.");
    }
    let range = view.selection.map(|(a, b)| (a.min(b), a.max(b)));
    let shift = ui.input(|i| i.modifiers.shift);
    let mut pick = None;
    ScrollArea::both()
        .id_salt("blame-lines")
        .max_height(panel_height(ui))
        .show_rows(ui, 22.0, lines.len(), |ui, rows| {
            for index in rows {
                let line = &lines[index];
                let selected = range.is_some_and(|(a, b)| (a..=b).contains(&index));
                ui.horizontal(|ui| {
                    let number = ui
                        .add_sized(
                            [48.0, 20.0],
                            egui::Button::selectable(
                                selected,
                                RichText::new((index + 1).to_string())
                                    .font(theme::mono(10.5))
                                    .color(t.text3),
                            ),
                        )
                        .on_hover_text("Select a line; Shift-click to select a range");
                    if number.clicked() {
                        pick = Some(index);
                    }
                    if uncommitted(&line.oid) {
                        ui.add_sized(
                            [66.0, 20.0],
                            egui::Label::new(RichText::new("Uncommitted").font(theme::sans(10.0)).color(t.text3)),
                        );
                    } else if ui
                        .button(
                            RichText::new(short(&line.oid))
                                .font(theme::mono(10.5))
                                .color(t.accent_text),
                        )
                        .on_hover_text(format!("Open commit by {}", line.author))
                        .clicked()
                    {
                        action = Some(Action::Intent(Intent::JumpToCommit(line.oid.clone())));
                    }
                    ui.add_sized(
                        [106.0, 20.0],
                        egui::Label::new(RichText::new(&line.author).color(t.text2)).truncate(),
                    )
                    .on_hover_text(&line.author);
                    let text = ui.add(
                        egui::Label::new(RichText::new(&line.text).font(theme::mono(10.5)))
                            .extend()
                            .sense(egui::Sense::click()),
                    );
                    super::widgets::context_menu(&text, |ui| {
                        if ui
                            .add_enabled(!uncommitted(&line.oid), egui::Button::new("Open commit"))
                            .clicked()
                        {
                            action = Some(Action::Intent(Intent::JumpToCommit(line.oid.clone())));
                            ui.close();
                        }
                        if ui
                            .add_enabled(line.previous.is_some(), egui::Button::new("Blame previous revision"))
                            .on_disabled_hover_text("This line has no earlier version")
                            .clicked()
                            && let Some((oid, path)) = &line.previous
                        {
                            let mut back = view.target.back.clone();
                            back.push((view.target.oid.clone(), view.target.path.clone()));
                            action = Some(Action::Intent(
                                Load::Blame(Box::new(BlameTarget {
                                    oid: oid.clone(),
                                    path: path.clone(),
                                    options: view.target.options,
                                    back,
                                }))
                                .intent(),
                            ));
                            ui.close();
                        }
                        if ui
                            .add_enabled(!working, egui::Button::new("History of this line"))
                            .clicked()
                        {
                            action = Some(Action::Intent(
                                Load::LineHistory {
                                    oid: view.target.oid.clone(),
                                    path: view.target.path.clone(),
                                    start: index as u32 + 1,
                                    end: index as u32 + 1,
                                }
                                .intent(),
                            ));
                            ui.close();
                        }
                        if ui.button("Copy line").clicked() {
                            ui.ctx().copy_text(line.text.clone());
                            ui.close();
                        }
                    });
                });
            }
        });
    if let Some(index) = pick {
        view.selection = match view.selection {
            Some((anchor, _)) if shift => Some((anchor, index)),
            Some((anchor, cursor)) if anchor == index && cursor == index => None,
            _ => Some((index, index)),
        };
    }
    if action.is_some() {
        return action;
    }
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        let label = match range {
            Some((a, b)) if a != b => format!("History of lines {}–{}", a + 1, b + 1),
            Some((a, _)) => format!("History of line {}", a + 1),
            None => "History of selected lines".into(),
        };
        let history = Button::new(&label).enabled(range.is_some() && !working).show(ui, t);
        let history = if working {
            history.on_hover_text("Line history follows committed lines. Blame a commit to use it.")
        } else {
            history.on_hover_text("Select line numbers first; Shift-click selects a range.")
        };
        if history.clicked()
            && let Some((a, b)) = range
        {
            return Some(Action::Intent(
                Load::LineHistory {
                    oid: view.target.oid.clone(),
                    path: view.target.path.clone(),
                    start: a as u32 + 1,
                    end: b as u32 + 1,
                }
                .intent(),
            ));
        }
        if !working && tab.can_write() && Button::new("Blame working copy").show(ui, t).clicked() {
            return Some(Action::Intent(
                Load::Blame(Box::new(BlameTarget {
                    oid: String::new(),
                    path: view.target.path.clone(),
                    options: view.target.options,
                    back: Vec::new(),
                }))
                .intent(),
            ));
        }
        None
    })
    .inner
}

fn filter(ui: &mut Ui, t: &Theme, query: &mut backend::HistoryQuery) -> Option<Action> {
    let field = |ui: &mut Ui, title: &str, value: &mut String, hint: &str| {
        label(ui, t, title);
        super::widgets::input(ui, t, ("history-filter", title), value, hint);
    };
    field(ui, "Message", &mut query.search, "Text in the commit message");
    field(ui, "Author", &mut query.filter.author, "Name or email");
    ui.columns(2, |cols| {
        field(
            &mut cols[0],
            "Since",
            &mut query.filter.since,
            "2026-01-31 or 2 weeks ago",
        );
        field(
            &mut cols[1],
            "Until",
            &mut query.filter.until,
            "2026-06-30 or yesterday",
        );
    });
    field(ui, "Path", &mut query.filter.path, "A file or folder, e.g. src/ui");
    field(
        ui,
        "Content",
        &mut query.filter.content,
        "Commits that add or remove this text",
    );
    super::widgets::check(
        ui,
        t,
        &mut query.filter.content_regex,
        "Match content as a regular expression in changed lines (-G)",
    );
    ui.label(RichText::new("Message and author ignore case. Every filled field must match.").color(t.text3));
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if Button::new("Clear filters").show(ui, t).clicked() {
            return Some(Action::Intent(Intent::SetHistoryQuery(Default::default())));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if Button::new("Apply").primary(true).show(ui, t).clicked() {
                let mut query = query.clone();
                query.filter.path = query.filter.path.trim().trim_matches('/').to_owned();
                return Some(Action::Intent(Intent::SetHistoryQuery(query)));
            }
            if Button::new("Cancel").show(ui, t).clicked() {
                return Some(Action::Close);
            }
            None
        })
        .inner
    })
    .inner
}

fn worktrees(ui: &mut Ui, t: &Theme, tab: &Tab, form: &mut WorktreeForm) -> Option<Action> {
    if let Some(start) = &mut form.create {
        return create_worktree(ui, t, tab, &form.entries, start).or_else(|| {
            if Button::new("Back to worktrees").show(ui, t).clicked() {
                form.create = None;
            }
            None
        });
    }
    let mut action = None;
    ScrollArea::vertical()
        .id_salt("worktree-list")
        .max_height(panel_height(ui))
        .show(ui, |ui| {
            for worktree in &form.entries {
                ui.push_id(&worktree.path, |ui| {
                    let current = same_path(&worktree.path, &tab.info.path);
                    let checkout = worktree.branch.as_deref().unwrap_or(if worktree.bare {
                        "Bare repository"
                    } else {
                        "Detached HEAD"
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(checkout).font(theme::medium(11.5)).color(t.text1));
                        ui.label(RichText::new(short(&worktree.oid)).monospace().color(t.hash));
                        for (flag, text) in [
                            (current, "Current"),
                            (worktree.main, "Main"),
                            (worktree.locked, "Locked"),
                            (worktree.prunable, "Unavailable"),
                        ] {
                            if flag {
                                ui.label(RichText::new(text).color(t.text2));
                            }
                        }
                    });
                    ui.label(RichText::new(&worktree.path).color(t.text2));
                    ui.horizontal(|ui| {
                        if Button::new("Open worktree")
                            .enabled(!current && !worktree.prunable)
                            .show(ui, t)
                            .clicked()
                        {
                            action = Some(Action::Intent(Intent::OpenPath(worktree.path.clone())));
                        }
                        if Button::new("Remove…")
                            .enabled(
                                tab.can_write() && !current && !worktree.main && !worktree.locked && !worktree.prunable,
                            )
                            .show(ui, t)
                            .clicked()
                        {
                            action = Some(Dialog::Remove(worktree.clone()).navigate());
                        }
                    });
                    ui.separator();
                });
            }
        });
    ui.horizontal(|ui| {
        if Button::new("Create worktree…")
            .primary(true)
            .enabled(tab.can_write())
            .show(ui, t)
            .clicked()
        {
            form.create = Some(WorktreeFormStart {
                oid: tab.status.head.clone(),
                ..Default::default()
            });
        }
        if Button::new("Refresh").show(ui, t).clicked() {
            action = Some(Action::Intent(Load::Worktrees.intent()));
        }
    });
    action
}

fn same_path(left: &str, right: &str) -> bool {
    // Git displays forward slashes. Workspace paths are canonicalized by the platform.
    #[cfg(windows)]
    {
        let right = right.trim_start_matches(r"\\?\").replace('\\', "/");
        left.eq_ignore_ascii_case(&right)
    }
    #[cfg(not(windows))]
    {
        left == right
    }
}

fn create_worktree(
    ui: &mut Ui,
    t: &Theme,
    tab: &Tab,
    entries: &[Worktree],
    form: &mut WorktreeFormStart,
) -> Option<Action> {
    label(ui, t, "Worktree directory");
    ui.horizontal(|ui| {
        let w = (ui.available_width() - 95.0).max(70.0);
        super::widgets::input_sized(ui, t, "worktree-path", &mut form.path, "Absolute path", w);
        if Button::new("Browse…").show(ui, t).clicked()
            && let Some(folder) = rfd::FileDialog::new()
                .set_title("Select an empty worktree directory")
                .pick_folder()
        {
            form.path = folder.to_string_lossy().into_owned();
        }
    });
    super::widgets::choice(
        ui,
        t,
        ui.make_persistent_id("worktree-mode"),
        &mut form.mode,
        &[
            (WorktreeMode::New, "New branch"),
            (WorktreeMode::Existing, "Existing branch"),
            (WorktreeMode::Detached, "Detached HEAD"),
        ],
    );
    let start = match form.mode {
        WorktreeMode::New => {
            label(ui, t, "New branch name");
            super::widgets::input(ui, t, "worktree-branch", &mut form.branch, "");
            revision_picker(ui, t, tab, "Start from", &mut form.oid);
            (!form.branch.trim().is_empty() && valid_oid(form.oid.trim())).then(|| WorktreeStart::New {
                branch: form.branch.trim().into(),
                oid: form.oid.trim().into(),
            })
        }
        WorktreeMode::Existing => {
            label(ui, t, "Branch");
            let branches = tab
                .refs
                .iter()
                .filter(|r| {
                    r.kind == "local"
                        && !entries
                            .iter()
                            .any(|w| w.branch.as_deref() == r.full_name.strip_prefix("refs/heads/"))
                })
                .collect::<Vec<_>>();
            ComboBox::from_id_salt("worktree-existing")
                .selected_text(if form.existing.is_empty() {
                    "Select an available branch"
                } else {
                    &form.existing
                })
                .show_ui(ui, |ui| {
                    for branch in &branches {
                        let name = branch.full_name.trim_start_matches("refs/heads/");
                        ui.selectable_value(&mut form.existing, name.into(), name);
                    }
                });
            if branches.is_empty() {
                ui.label("All local branches are checked out.");
            }
            branches
                .into_iter()
                .find(|r| r.full_name.strip_prefix("refs/heads/") == Some(form.existing.as_str()))
                .map(|r| WorktreeStart::Existing {
                    branch: form.existing.clone(),
                    oid: r.oid.clone(),
                })
        }
        WorktreeMode::Detached => {
            revision_picker(ui, t, tab, "Start from", &mut form.oid);
            valid_oid(form.oid.trim()).then(|| WorktreeStart::Detached {
                oid: form.oid.trim().into(),
            })
        }
    };
    if Button::new("Create worktree")
        .primary(true)
        .enabled(tab.can_write() && Path::new(form.path.trim()).is_absolute() && start.is_some())
        .show(ui, t)
        .clicked()
        && let Some(start) = start
    {
        return Some(Action::Mutate(
            "Create worktree",
            Request::AddWorktree {
                repo: tab.info.id.clone(),
                path: form.path.trim().into(),
                start,
            },
            Then::Worktrees,
        ));
    }
    None
}
