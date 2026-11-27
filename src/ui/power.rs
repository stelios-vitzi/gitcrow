use super::{
    Intent, PAGE, Tab, Theme, Then, backend, diff,
    overlays::{buttons, label},
    theme,
    widgets::Button,
    workflows::{Action, Workflow},
};
use crate::{model::*, workspace::Workspace};
use eframe::egui::{self, ComboBox, RichText, ScrollArea, TextEdit, Ui};
use std::{
    path::Path,
    sync::{Arc, atomic::AtomicBool},
};

pub enum Load {
    Rebase { head: String, start: String },
    Amend { head: String, branch: String },
    Compare(String, String),
    CompareDiff(CompareForm, String),
    FileHistory(String, String, u32),
    Blame(String, String),
    Worktrees,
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
    FileHistory {
        oid: String,
        path: String,
        skip: u32,
        commits: Vec<Commit>,
    },
    Blame(String, Vec<BlameLine>),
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

#[derive(Default, PartialEq)]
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
                    },
                    cancel,
                )?;
                let doc = diff::Doc::from_diff(&path, patch);
                Dialog::CompareDiff(form, path, Box::new(doc))
            }
            Self::FileHistory(oid, path, skip) => {
                let commits = backend::call(
                    ws,
                    Request::FileHistory {
                        repo,
                        oid: oid.clone(),
                        path: path.clone(),
                        skip,
                    },
                    cancel,
                )?;
                Dialog::FileHistory {
                    oid,
                    path,
                    skip,
                    commits,
                }
            }
            Self::Blame(oid, path) => {
                let lines = backend::call(
                    ws,
                    Request::Blame {
                        repo,
                        oid,
                        path: path.clone(),
                    },
                    cancel,
                )?;
                Dialog::Blame(path, lines)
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
            Self::FileHistory { .. } => ("File history", 670.0),
            Self::Blame(..) => ("File blame", 880.0),
            Self::Worktrees(_) => ("Worktrees", 700.0),
            Self::Remove(_) => ("Remove worktree", 500.0),
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, t: &Theme, tab: &Tab, layout: &str) -> Option<Action> {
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
                ui.label("A recovery ref keeps the current commit.");
                let previous = *mode;
                ui.horizontal(|ui| {
                    ui.selectable_value(mode, ResetMode::Soft, "Soft");
                    ui.selectable_value(mode, ResetMode::Mixed, "Mixed");
                    ui.selectable_value(mode, ResetMode::Hard, "Hard");
                });
                if previous != *mode {
                    *confirmed = false;
                }
                match mode {
                    ResetMode::Soft => ui.label("Move HEAD and preserve the index and working files."),
                    ResetMode::Mixed => ui.label("Move HEAD, reset the index, and preserve working files."),
                    ResetMode::Hard => {
                        ui.label("Reset the index and working files. Untracked paths in the way may be removed.");
                        ui.checkbox(confirmed, "Discard staged and unstaged changes")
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
                ui.allocate_ui(egui::vec2(ui.available_width(), panel_height(ui)), |ui| {
                    let layout = if layout == "split" {
                        diff::Layout::Split
                    } else {
                        diff::Layout::Unified
                    };
                    doc.show(ui, t, egui::Id::unique("comparison-diff"), layout, None);
                });
                Button::new("Back to comparison")
                    .show(ui, t)
                    .clicked()
                    .then(|| Dialog::Compare(form.clone()).navigate())
            }
            Self::FileHistory {
                oid,
                path,
                skip,
                commits,
            } => {
                ui.label(RichText::new(path.as_str()).color(t.text2));
                if let Some(oid) = commit_list(ui, t, commits) {
                    return Some(Action::Intent(Intent::JumpToCommit(oid)));
                }
                ui.horizontal(|ui| {
                    if Button::new("Previous page").enabled(*skip > 0).show(ui, t).clicked() {
                        return Some(Action::Intent(
                            Load::FileHistory(oid.clone(), path.clone(), skip.saturating_sub(PAGE as u32)).intent(),
                        ));
                    }
                    if Button::new("Next page")
                        .enabled(commits.len() == PAGE)
                        .show(ui, t)
                        .clicked()
                    {
                        return Some(Action::Intent(
                            Load::FileHistory(oid.clone(), path.clone(), skip.saturating_add(PAGE as u32)).intent(),
                        ));
                    }
                    None
                })
                .inner
            }
            Self::Blame(path, lines) => blame(ui, t, path, lines),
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
    ui.add(
        TextEdit::multiline(message)
            .desired_width(ui.available_width())
            .desired_rows(3),
    );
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
            "A recovery ref keeps the original tip. Squash combines messages. Fixup keeps the previous message.",
        )
        .color(t.text2),
    );
    let len = edits.len();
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
                                ] {
                                    ui.add_enabled_ui(
                                        index > 0 || matches!(action, RebaseAction::Pick | RebaseAction::Reword),
                                        |ui| {
                                            ui.selectable_value(&mut edit.action, action, action_label(action));
                                        },
                                    );
                                }
                            });
                        ui.label(RichText::new(short(&commit.oid)).monospace().color(t.text2));
                        ui.add(egui::Label::new(&commit.subject).truncate())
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
    let valid_first = matches!(
        edits.first().map(|e| e.action),
        Some(RebaseAction::Pick | RebaseAction::Reword)
    );
    if !valid_first {
        ui.label(RichText::new("The first commit must use Pick or Reword.").color(t.danger));
    }
    if !tab.status.files.is_empty() {
        ui.label("Commit or stash local changes before running this plan.");
    }
    let changed = edits
        .iter()
        .zip(&plan.commits)
        .any(|(edit, commit)| edit.oid != commit.oid || edit.action != RebaseAction::Pick);
    let valid = valid_first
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
    }
}

fn revision_picker(ui: &mut Ui, t: &Theme, tab: &Tab, name: &str, oid: &mut String) {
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
        ui.add(
            TextEdit::singleline(oid)
                .hint_text("Full commit hash")
                .desired_width(132.0)
                .id_salt((name, "oid")),
        );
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
    ui.horizontal_wrapped(|ui| {
        for (section, text) in [
            (CompareSection::Files, format!("Changed files ({})", result.files.len())),
            (CompareSection::Base, format!("Base only ({})", result.base_count)),
            (CompareSection::Target, format!("Target only ({})", result.target_count)),
        ] {
            ui.selectable_value(&mut form.section, section, text);
        }
    });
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

fn commit_list(ui: &mut Ui, t: &Theme, commits: &[Commit]) -> Option<String> {
    commit_list_with_height(ui, t, commits, panel_height(ui))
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
                    ui.label(RichText::new(short(&commit.oid)).monospace().color(t.text2));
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

fn blame(ui: &mut Ui, t: &Theme, path: &str, lines: &[BlameLine]) -> Option<Action> {
    ui.label(RichText::new(path).color(t.text2));
    if lines.is_empty() {
        ui.label("This file is empty.");
    }
    let mut selected = None;
    ScrollArea::both()
        .id_salt("blame-lines")
        .max_height(panel_height(ui))
        .show_rows(ui, 22.0, lines.len(), |ui, range| {
            for index in range {
                let line = &lines[index];
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [48.0, 20.0],
                        egui::Label::new(
                            RichText::new((index + 1).to_string())
                                .font(theme::mono(10.5))
                                .color(t.text3),
                        ),
                    );
                    if ui
                        .button(
                            RichText::new(short(&line.oid))
                                .font(theme::mono(10.5))
                                .color(t.accent_text),
                        )
                        .on_hover_text(format!("Open commit by {}", line.author))
                        .clicked()
                    {
                        selected = Some(line.oid.clone());
                    }
                    ui.add_sized(
                        [106.0, 20.0],
                        egui::Label::new(RichText::new(&line.author).color(t.text2)).truncate(),
                    )
                    .on_hover_text(&line.author);
                    ui.add(egui::Label::new(RichText::new(&line.text).font(theme::mono(10.5))).extend());
                });
            }
        });
    selected.map(|oid| Action::Intent(Intent::JumpToCommit(oid)))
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
                        ui.label(RichText::new(short(&worktree.oid)).monospace().color(t.text3));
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
        ui.add(
            TextEdit::singleline(&mut form.path)
                .hint_text("Absolute path")
                .desired_width((ui.available_width() - 95.0).max(70.0)),
        );
        if Button::new("Browse…").show(ui, t).clicked()
            && let Some(folder) = rfd::FileDialog::new()
                .set_title("Select an empty worktree directory")
                .pick_folder()
        {
            form.path = folder.to_string_lossy().into_owned();
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut form.mode, WorktreeMode::New, "New branch");
        ui.selectable_value(&mut form.mode, WorktreeMode::Existing, "Existing branch");
        ui.selectable_value(&mut form.mode, WorktreeMode::Detached, "Detached HEAD");
    });
    let start = match form.mode {
        WorktreeMode::New => {
            label(ui, t, "New branch name");
            ui.add(TextEdit::singleline(&mut form.branch).desired_width(ui.available_width()));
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
