//! Dialogs for repository setup, sync, and recovering Git operations.
use super::{
    App, Intent, Tab, Theme, Then, backend, diff,
    icons::Icon,
    overlays::{Overlay, buttons, dialog, hero, label},
    power, theme,
    widgets::{self, Button},
};
use crate::model::*;
use eframe::egui::{self, ComboBox, RichText, ScrollArea, Ui};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use uuid::Uuid;

pub enum Load {
    Conflict(String),
    Discard(String, DiscardTarget, Option<String>),
    /// The stash list and save form; non-empty paths preselect only those files.
    Stashes(Vec<String>),
    /// One stash's files, with the diff of the first file.
    Stash(RecoveryEntry),
    /// The diff of one file in an open stash view (`true` for an untracked file).
    StashFile(Box<StashView>, String, bool),
    Reflog,
    Undo,
    Power(Box<power::Load>),
    Tools(Box<super::tools::Load>),
}

/// A switch, checkout or pull that can stash local changes around itself.
#[derive(Clone)]
pub enum AutostashTarget {
    Switch(String),
    Track(String, String),
    Checkout(String),
    Pull(String),
}

pub struct StashForm {
    message: String,
    untracked: bool,
    mode: StashMode,
    /// Selected paths when stashing only some files; `None` stashes everything.
    paths: Option<std::collections::BTreeSet<String>>,
    /// Restore the staged/unstaged split when applying.
    index: bool,
}

pub struct StashView {
    entry: RecoveryEntry,
    details: StashDetails,
    file: Option<(String, bool)>,
    doc: Option<Box<diff::Doc>>,
    index: bool,
}

/// A merge waiting for confirmation. It names the branches as they were when the dialog
/// opened, so it cannot end up merging into a branch checked out in the meantime.
pub struct MergeForm {
    target: String,
    name: String,
    branch: String,
    head: String,
    autostash: bool,
}

pub enum Workflow {
    Loading(Uuid, Arc<AtomicBool>),
    ConfirmMerge(MergeForm),
    /// Target branch, and whether to stash local changes during the operation.
    Integrate(String, bool),
    Conflict(Box<ConflictForm>),
    ConfirmStep(Integration, IntegrationStep),
    ConfirmDiscard(String, String, DiscardTarget, String),
    Stashes(Vec<RecoveryEntry>, StashForm),
    Stash(Box<StashView>),
    StashBranch(RecoveryEntry, String),
    Autostash(AutostashTarget),
    Flow(Box<super::flow::Dialog>),
    DropStash(RecoveryEntry),
    Reflog(Vec<RecoveryEntry>),
    Undo(Option<Box<UndoPreview>>),
    Remotes(String, String, bool),
    RemoveRemote(String),
    Push(PushForm),
    ConfirmPush(PushForm, String),
    CreateTag {
        commit: String,
        name: String,
        message: String,
        annotated: bool,
    },
    DeleteTag(GitRef),
    PushTag(GitRef, String),
    Power(Box<power::Dialog>),
    Tools(Box<super::tools::Dialog>),
}

impl Load {
    pub fn run(self, ws: &crate::workspace::Workspace, repo: String, cancel: &Arc<AtomicBool>) -> Result<Workflow> {
        Ok(match self {
            Self::Conflict(path) => {
                let conflict = backend::call(
                    ws,
                    Request::Conflict {
                        repo,
                        path: path.clone(),
                    },
                    cancel,
                )?;
                Workflow::Conflict(Box::new(ConflictForm::new(path, conflict)))
            }
            Self::Discard(path, target, diff_fingerprint) => {
                let fingerprint = backend::call(
                    ws,
                    Request::PreviewDiscard {
                        repo: repo.clone(),
                        path: path.clone(),
                        target,
                        diff_fingerprint,
                    },
                    cancel,
                )?;
                Workflow::ConfirmDiscard(repo, path, target, fingerprint)
            }
            Self::Stashes(paths) => Workflow::Stashes(
                backend::call(ws, Request::Stashes { repo }, cancel)?,
                StashForm {
                    message: String::new(),
                    untracked: true,
                    mode: StashMode::All,
                    paths: (!paths.is_empty()).then(|| paths.into_iter().collect()),
                    index: true,
                },
            ),
            Self::Stash(entry) => {
                let details: StashDetails = backend::call(
                    ws,
                    Request::StashDetails {
                        repo: repo.clone(),
                        oid: entry.oid.clone(),
                    },
                    cancel,
                )?;
                let first = details
                    .changes
                    .first()
                    .map(|c| (c.path.clone(), false))
                    .or_else(|| details.untracked.first().map(|c| (c.path.clone(), true)));
                let view = Box::new(StashView {
                    entry,
                    details,
                    file: None,
                    doc: None,
                    index: true,
                });
                match first {
                    Some((path, untracked)) => Self::StashFile(view, path, untracked).run(ws, repo, cancel)?,
                    None => Workflow::Stash(view),
                }
            }
            Self::StashFile(mut view, path, untracked) => {
                let patch: Diff = backend::call(
                    ws,
                    Request::StashDiff {
                        repo,
                        oid: view.entry.oid.clone(),
                        path: path.clone(),
                        untracked,
                        options: diff_options(ws),
                    },
                    cancel,
                )?;
                view.doc = Some(Box::new(diff::Doc::from_diff(&path, patch)));
                view.file = Some((path, untracked));
                Workflow::Stash(view)
            }
            Self::Reflog => Workflow::Reflog(backend::call(ws, Request::Reflog { repo }, cancel)?),
            Self::Undo => Workflow::Undo(backend::call(ws, Request::UndoPreview { repo }, cancel)?),
            Self::Power(load) => Workflow::Power(Box::new(load.run(ws, repo, cancel)?)),
            Self::Tools(load) => load.run(ws, repo, cancel)?,
        })
    }
}

#[derive(Clone)]
pub struct PushForm {
    source: String,
    remote: String,
    destination: String,
    track: bool,
    rewrite: bool,
    tags: bool,
}

#[derive(Clone)]
pub struct ConflictForm {
    path: String,
    conflict: Conflict,
    side: usize,
    pub error: Option<String>,
}

impl ConflictForm {
    pub fn new(path: String, conflict: Conflict) -> Self {
        Self {
            path,
            conflict,
            side: 1,
            error: None,
        }
    }
}

/// The saved diff options, read when a dialog loads its diff.
pub(super) fn diff_options(ws: &crate::workspace::Workspace) -> DiffOptions {
    ws.store.lock().unwrap().preferences().diff
}

impl Workflow {
    pub fn integration() -> Self {
        Self::Integrate(String::new(), false)
    }

    /// Ask before merging `from` into the current branch.
    pub fn merge(tab: &Tab, from: &GitRef, autostash: bool) -> Self {
        Self::ConfirmMerge(MergeForm {
            target: from.full_name.clone(),
            name: from.name.clone(),
            branch: tab.status.branch.clone(),
            head: tab.status.head.clone(),
            autostash,
        })
    }

    pub fn remotes() -> Self {
        Self::Remotes(String::new(), String::new(), true)
    }

    pub fn create_tag(commit: String) -> Self {
        Self::CreateTag {
            commit,
            name: String::new(),
            message: String::new(),
            annotated: false,
        }
    }

    pub fn push(tab: &Tab, remote: String) -> Self {
        let source = tab
            .refs
            .iter()
            .find(|r| r.current)
            .map(|r| r.full_name.trim_start_matches("refs/heads/"))
            .unwrap_or_default();
        let destination = tab
            .refs
            .iter()
            .find(|r| r.current && r.upstream_remote == remote)
            .and_then(|r| r.upstream_ref.strip_prefix("refs/heads/"))
            .unwrap_or(source);
        Self::Push(PushForm {
            source: source.into(),
            remote,
            destination: destination.into(),
            track: tab.status.upstream.is_none(),
            rewrite: false,
            tags: false,
        })
    }
}

pub(super) enum Action {
    Navigate(Workflow),
    Intent(Intent),
    Mutate(&'static str, Request, Then),
    /// Run the switch or pull, stashing local changes around it when `true`.
    Autostash(AutostashTarget, bool),
    Close,
}

pub fn show(app: &mut App, ctx: &egui::Context, t: &Theme, mut workflow: Workflow) {
    let Some(tab) = app.tab() else { return };
    let busy = app.busy.is_some();
    let (title, width) = match &workflow {
        Workflow::Loading(..) => ("Loading repository data", 400.0),
        Workflow::Integrate(..) => ("Integrate branches", 520.0),
        Workflow::ConfirmMerge(_) => ("Merge branch", 460.0),
        Workflow::Conflict(_) => ("Resolve file conflict", 980.0),
        Workflow::ConfirmStep(_, IntegrationStep::Skip) => ("Skip commit", 440.0),
        Workflow::ConfirmStep(_, _) => ("Abort operation", 440.0),
        Workflow::ConfirmDiscard(..) => ("Discard changes", 460.0),
        Workflow::Stashes(..) => ("Stashes", 640.0),
        Workflow::Stash(_) => ("Stash contents", 1040.0),
        Workflow::StashBranch(..) => ("Create branch from stash", 460.0),
        Workflow::Autostash(_) => ("Local changes", 480.0),
        Workflow::Flow(form) => form.size(),
        Workflow::DropStash(_) => ("Drop stash", 440.0),
        Workflow::Reflog(_) => ("Recovery history", 660.0),
        Workflow::Undo(None) => ("Nothing to undo", 440.0),
        Workflow::Undo(Some(preview)) => (undo_title(&preview.entry.action), 460.0),
        Workflow::Remotes(..) => ("Manage remotes", 460.0),
        Workflow::RemoveRemote(_) => ("Remove remote", 440.0),
        Workflow::Push(_) => ("Push branch", 460.0),
        Workflow::ConfirmPush(..) => ("Replace remote branch history", 520.0),
        Workflow::CreateTag { .. } => ("Create tag", 460.0),
        Workflow::DeleteTag(_) => ("Delete local tag", 440.0),
        Workflow::PushTag(..) => ("Push tag", 440.0),
        Workflow::Power(form) => form.size(),
        Workflow::Tools(form) => form.size(),
    };
    let mut action = None;
    // The push form draws its own header.
    let heading = if matches!(workflow, Workflow::Push(_)) {
        ""
    } else {
        title
    };
    let closed = dialog(ctx, t, title, heading, width, |ui| {
        let repo = tab.info.id.clone();
        ui.add_enabled_ui(!busy, |ui| {
            action = match &mut workflow {
                Workflow::Loading(..) => {
                    ui.spinner();
                    Button::new("Cancel").show(ui, t).clicked().then_some(Action::Close)
                }
                Workflow::Integrate(target, autostash) => integration(ui, t, tab, target, autostash),
                Workflow::ConfirmMerge(form) => confirm_merge(ui, t, tab, form),
                Workflow::Power(form) => form.show(ui, t, tab, &app.prefs),
                Workflow::Flow(form) => form.show(ui, t, tab),
                Workflow::Tools(form) => form.show(ui, t, tab),
                Workflow::Stash(view) => stash_view(ui, t, tab, view, &app.prefs),
                Workflow::StashBranch(entry, name) => {
                    ui.label(format!(
                        "Create a branch at the commit “{}” was saved on, apply it there, and drop it.",
                        entry.subject
                    ));
                    label(ui, t, "Branch name");
                    super::widgets::input(ui, t, "stash-branch", name, "");
                    if tab.has_tracked_changes() {
                        ui.label("Commit or stash local changes first.");
                    }
                    let enabled = tab.can_write() && !name.trim().is_empty() && !tab.has_tracked_changes();
                    match buttons(ui, t, "Cancel", "Create branch", enabled, false) {
                        Some(true) => Some(Action::Mutate(
                            "Create branch from stash",
                            Request::StashBranch {
                                repo,
                                selector: entry.selector.clone(),
                                oid: entry.oid.clone(),
                                branch: name.trim().into(),
                            },
                            Then::Integration,
                        )),
                        Some(false) => Some(Action::Close),
                        None => None,
                    }
                }
                Workflow::Autostash(target) => autostash(ui, t, tab, target),
                Workflow::Conflict(form) => conflict(ui, t, tab, form),
                Workflow::ConfirmStep(kind, step) => {
                    let skipping = *step == IntegrationStep::Skip;
                    let text = if skipping {
                        "Skip the current commit and discard its in-progress conflict resolution?"
                    } else if tab.status.split.is_some() {
                        "Abort the rebase? The branch returns to its original commits, and the parts committed so far and any uncommitted changes are discarded."
                    } else {
                        "Abort the operation and discard its in-progress conflict resolutions?"
                    };
                    ui.label(text);
                    confirm(
                        ui,
                        t,
                        if skipping { "Skip commit" } else { "Abort operation" },
                        "Change operation",
                        Request::IntegrationStep {
                            repo,
                            kind: *kind,
                            step: *step,
                        },
                        Then::Integration,
                    )
                }
                Workflow::ConfirmDiscard(preview_repo, path, target, fingerprint) => {
                    let (title, message) = match *target {
                        DiscardTarget::File => (
                            "Discard file",
                            "Discard all unstaged changes to this file? Staged changes are preserved.".into(),
                        ),
                        DiscardTarget::Hunk { index, .. } => (
                            "Discard hunk",
                            format!(
                                "Discard unstaged hunk {}? Other hunks and staged changes are preserved.",
                                index + 1
                            ),
                        ),
                        DiscardTarget::Untracked => (
                            "Remove untracked file",
                            "Permanently remove this untracked file?".into(),
                        ),
                    };
                    ui.label(message);
                    ui.label(RichText::new(path.as_str()).strong());
                    confirm(
                        ui,
                        t,
                        title,
                        title,
                        Request::Discard {
                            repo: preview_repo.clone(),
                            path: path.clone(),
                            target: *target,
                            fingerprint: fingerprint.clone(),
                        },
                        Then::Refresh,
                    )
                }
                Workflow::Stashes(entries, form) => stashes(ui, t, tab, entries, form),
                Workflow::DropStash(entry) => {
                    ui.label(format!("Remove the stash “{}”?", entry.subject));
                    confirm(
                        ui,
                        t,
                        "Drop stash",
                        "Drop stash",
                        stash_request(repo, entry, StashAction::Drop, true),
                        Then::Stashes,
                    )
                }
                Workflow::Reflog(entries) => reflog(ui, t, tab, entries),
                Workflow::Undo(preview) => undo(ui, t, tab, preview.as_deref()),
                Workflow::Remotes(name, url, adding) => remotes(ui, t, tab, name, url, adding),
                Workflow::RemoveRemote(name) => {
                    ui.label(format!("Remove {name} and its local remote-tracking refs?"));
                    confirm(
                        ui,
                        t,
                        "Remove remote",
                        "Remove remote",
                        Request::ConfigureRemote {
                            repo,
                            name: name.clone(),
                            change: RemoteChange::Remove,
                        },
                        Then::Refresh,
                    )
                }
                Workflow::Push(form) => push(ui, t, tab, form),
                Workflow::CreateTag {
                    commit,
                    name,
                    message,
                    annotated,
                } => {
                    ui.label(RichText::new(format!("Commit  {}", &commit[..commit.len().min(12)])).monospace());
                    label(ui, t, "Tag name");
                    super::widgets::input(ui, t, "tag-name", name, "");
                    super::widgets::check(ui, t, annotated, "Annotated tag");
                    if *annotated {
                        label(ui, t, "Tag message");
                        super::widgets::text_box(ui, t, "tag-message", message, "", 3, super::theme::sans(11.5));
                    }
                    let enabled =
                        tab.can_write() && !name.trim().is_empty() && (!*annotated || !message.trim().is_empty());
                    tag_buttons(ui, t, tab, "Create tag", name.trim(), enabled, false, || {
                        TagAction::Create {
                            commit: commit.clone(),
                            message: annotated.then(|| message.trim().into()),
                        }
                    })
                }
                Workflow::DeleteTag(tag) => {
                    let name = tag_name(tag);
                    ui.label(format!("Delete the local tag “{name}”?"));
                    tag_buttons(ui, t, tab, "Delete local tag", name, tab.can_write(), true, || {
                        TagAction::Delete {
                            expected_oid: tag.oid.clone(),
                        }
                    })
                }
                Workflow::PushTag(tag, remote) => {
                    let name = tag_name(tag);
                    ui.label(format!("Tag  {name}"));
                    label(ui, t, "Remote");
                    ComboBox::from_id_salt("tag-remote")
                        .selected_text(if remote.is_empty() {
                            "Select remote"
                        } else {
                            remote.as_str()
                        })
                        .show_ui(ui, |ui| {
                            for name in &tab.remotes {
                                ui.selectable_value(remote, name.clone(), name);
                            }
                        });
                    let enabled = tab.can_write() && tab.remotes.contains(remote);
                    tag_buttons(ui, t, tab, "Push tag", name, enabled, false, || TagAction::Push {
                        expected_oid: tag.oid.clone(),
                        remote: remote.clone(),
                    })
                }
                Workflow::ConfirmPush(form, oid) => {
                    ui.label(format!(
                        "Replace the history of {}/{} with local branch {}?",
                        form.remote,
                        form.destination.trim(),
                        form.source
                    ));
                    ui.label(RichText::new(format!("Expected remote tip  {oid}")).monospace());
                    ui.label("Git will reject this push if the remote tip has changed.");
                    match buttons(ui, t, "Back", "Replace with lease", tab.can_write(), true) {
                        Some(true) => Some(Action::Mutate(
                            "Push with lease",
                            push_request(repo, form, Some(oid.clone())),
                            Then::Refresh,
                        )),
                        Some(false) => Some(Action::Navigate(Workflow::Push(form.clone()))),
                        None => None,
                    }
                }
            };
        });
    });
    if (closed || matches!(action, Some(Action::Close)))
        && let Workflow::Loading(_, cancel) = &workflow
    {
        cancel.store(true, Ordering::Relaxed);
    }
    match action {
        Some(Action::Navigate(next)) => app.overlay = Overlay::Workflow(next),
        Some(Action::Intent(intent)) => app.apply(ctx, intent),
        Some(Action::Mutate(label, request, then)) => {
            let toast = match &request {
                Request::Reset { oid, .. } => Some(format!("Reset to {}", &oid[..7.min(oid.len())])),
                Request::Undo { .. } => Some("Undone".into()),
                _ => None,
            };
            app.mutate(label, request, toast, then)
        }
        Some(Action::Autostash(target, stash)) => app.run_autostash_target(target, stash),
        Some(Action::Close) => {}
        None if closed => {}
        None => app.overlay = Overlay::Workflow(workflow),
    }
}

fn tag_name(tag: &GitRef) -> &str {
    tag.full_name.strip_prefix("refs/tags/").unwrap_or(&tag.name)
}

#[allow(clippy::too_many_arguments)]
fn tag_buttons(
    ui: &mut Ui,
    t: &Theme,
    tab: &Tab,
    title: &'static str,
    name: &str,
    enabled: bool,
    danger: bool,
    action: impl FnOnce() -> TagAction,
) -> Option<Action> {
    match buttons(ui, t, "Cancel", title, enabled, danger) {
        Some(true) => Some(Action::Mutate(
            title,
            Request::Tag {
                repo: tab.info.id.clone(),
                name: name.into(),
                action: action(),
            },
            Then::Refresh,
        )),
        Some(false) => Some(Action::Close),
        None => None,
    }
}

fn flow_paused(ui: &mut Ui, t: &Theme, tab: &Tab, progress: &FlowProgress) -> Option<Action> {
    label(ui, t, "Git Flow");
    if progress.steps.is_empty() {
        ui.label("The saved Git Flow finish could not be read.");
    } else {
        ui.label(format!(
            "Finishing {} paused at step {} of {}: {}.",
            progress.branch,
            progress.next + 1,
            progress.steps.len(),
            progress.steps[progress.next.min(progress.steps.len() - 1)].describe()
        ));
    }
    let blocked = tab.status.operation.is_some() || tab.status.files.iter().any(|f| f.conflict);
    if blocked {
        ui.label(RichText::new("Finish the merge above, then continue the Git Flow finish.").color(t.text2));
    }
    ui.horizontal_wrapped(|ui| {
        if Button::new("Continue finish")
            .primary(true)
            .enabled(tab.can_write() && !blocked && !progress.steps.is_empty())
            .show(ui, t)
            .clicked()
        {
            Some(Action::Mutate(
                "Continue Git Flow finish",
                Request::FlowResume {
                    repo: tab.info.id.clone(),
                    abandon: false,
                },
                Then::Integration,
            ))
        } else if Button::new("Abandon…").enabled(tab.can_write()).show(ui, t).clicked() {
            Some(Action::Navigate(Workflow::Flow(Box::new(super::flow::Dialog::Abandon))))
        } else {
            None
        }
    })
    .inner
}

fn integration(ui: &mut Ui, t: &Theme, tab: &Tab, target: &mut String, autostash: &mut bool) -> Option<Action> {
    let status = &tab.status;
    let repo = &tab.info.id;
    let kind = Integration::in_progress(status.operation.as_deref());
    let conflicts = status.files.iter().filter(|f| f.conflict).collect::<Vec<_>>();
    let flow_action = tab
        .flow
        .pending
        .as_ref()
        .and_then(|progress| flow_paused(ui, t, tab, progress));
    if flow_action.is_some() {
        return flow_action;
    }
    if tab.flow.pending.is_some() && status.operation.is_none() && conflicts.is_empty() {
        return None;
    }
    if status.operation.is_some() || !conflicts.is_empty() {
        ui.label(status.operation.as_deref().unwrap_or("Unresolved conflicts"));
        if let Some((current, total)) = status.operation_progress {
            ui.label(format!("Step {current} of {total}"));
        }
        if let Some(oid) = &status.split {
            ui.label(format!("Splitting commit {}", &oid[..8.min(oid.len())]));
            let left = status.files.len();
            ui.label(if left == 0 {
                "Continue to replay the remaining commits.".to_owned()
            } else {
                format!(
                    "Stage and commit the changes in parts. {left} {} left to commit.",
                    if left == 1 { "file" } else { "files" }
                )
            });
        }
        if !conflicts.is_empty() {
            label(ui, t, "Files to resolve");
            let mut action = None;
            ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                for file in &conflicts {
                    ui.horizontal(|ui| {
                        if ui.add_enabled(tab.can_write(), egui::Button::new(&file.path)).clicked() {
                            action = Some(Action::Intent(Intent::ResolveConflict(file.path.clone())));
                        }
                        if ui
                            .add_enabled(tab.can_write() && !file.submodule, egui::Button::new("Merge tool"))
                            .on_hover_text("Open in the merge tool configured in Git settings")
                            .clicked()
                        {
                            action = Some(Action::Mutate(
                                "Open merge tool",
                                Request::ExternalTool {
                                    repo: repo.clone(),
                                    merge: true,
                                    path: file.path.clone(),
                                    staged: false,
                                    oid: None,
                                },
                                Then::Integration,
                            ));
                        }
                    });
                }
            });
            if action.is_some() {
                return action;
            }
        }
        if let Some(kind) = kind {
            return ui
                .horizontal_wrapped(|ui| {
                    if Button::new("Continue")
                        .primary(true)
                        .enabled(
                            tab.can_write()
                                && conflicts.is_empty()
                                && (status.split.is_none() || status.files.is_empty()),
                        )
                        .show(ui, t)
                        .clicked()
                    {
                        Some(Action::Mutate(
                            "Continue operation",
                            Request::IntegrationStep {
                                repo: repo.clone(),
                                kind,
                                step: IntegrationStep::Continue,
                            },
                            Then::Integration,
                        ))
                    } else if Button::new("Skip commit")
                        .enabled(tab.can_write() && kind.can_skip() && status.split.is_none())
                        .show(ui, t)
                        .clicked()
                    {
                        Some(Action::Navigate(Workflow::ConfirmStep(kind, IntegrationStep::Skip)))
                    } else if Button::new("Abort").enabled(tab.can_write()).show(ui, t).clicked() {
                        Some(Action::Navigate(Workflow::ConfirmStep(kind, IntegrationStep::Abort)))
                    } else {
                        None
                    }
                })
                .inner;
        }
        if status.operation.is_some() {
            ui.label("Use the terminal to continue this operation after resolving files.");
        } else {
            ui.label("Resolve each file to finish.");
        }
        return None;
    }

    ui.label(format!("Current branch  {}", status.branch));
    if !status.files.is_empty() {
        super::widgets::check(ui, t, autostash, "Stash local changes during the operation")
            .on_hover_text("Git stashes tracked changes first and restores them when the merge or rebase ends.");
        if !*autostash {
            ui.horizontal_wrapped(|ui| {
                ui.label("Commit or stash local changes first, or stash them automatically.");
            });
            if Button::new("Open stashes")
                .enabled(tab.can_write())
                .show(ui, t)
                .clicked()
            {
                return Some(Action::Intent(Intent::Stashes));
            }
        }
    }
    let branches = tab
        .refs
        .iter()
        .filter(|r| matches!(r.kind.as_str(), "local" | "remote") && !r.current)
        .collect::<Vec<_>>();
    if target.is_empty()
        && let Some(upstream) = &status.upstream
        && let Some(branch) = branches.iter().find(|r| &r.name == upstream)
    {
        target.clone_from(&branch.full_name);
    }
    label(ui, t, "Branch to integrate");
    let current = branches.iter().find(|r| r.full_name == *target);
    ComboBox::from_id_salt("integrate-target")
        .selected_text(current.map_or("Select branch", |r| &r.name))
        .show_ui(ui, |ui| {
            for branch in &branches {
                ui.selectable_value(target, branch.full_name.clone(), &branch.name);
            }
        });
    ui.label(
        RichText::new(
            "Rebase rewrites local commits and flattens local merges. A recovery ref keeps the previous tip.",
        )
        .color(t.text2),
    );
    let enabled = tab.can_write()
        && current.is_some()
        && (status.files.is_empty() || *autostash)
        && !status.head.is_empty()
        && status.head != "(initial)"
        && status.branch != "(detached)";
    ui.horizontal(|ui| {
        if Button::new("Merge…").enabled(enabled).show(ui, t).clicked() {
            return current.map(|from| Action::Navigate(Workflow::merge(tab, from, *autostash)));
        }
        Button::new("Rebase").enabled(enabled).show(ui, t).clicked().then(|| {
            Action::Mutate(
                "Rebase",
                Request::Integrate {
                    repo: repo.clone(),
                    kind: Integration::Rebase,
                    target: target.clone(),
                    head: status.head.clone(),
                    autostash: *autostash && !status.files.is_empty(),
                },
                Then::Integration,
            )
        })
    })
    .inner
}

fn confirm_merge(ui: &mut Ui, t: &Theme, tab: &Tab, form: &mut MergeForm) -> Option<Action> {
    let status = &tab.status;
    ui.label(RichText::new(format!("Merge {} into {}?", form.name, form.branch)).strong());
    ui.label(
        RichText::new(format!(
            "This adds the commits of {} to {}. {} itself does not change.",
            form.name, form.branch, form.name
        ))
        .color(t.text2),
    );
    let moved = status.head != form.head || status.branch != form.branch;
    let tracked = tab.has_tracked_changes();
    if moved {
        ui.label(RichText::new("The current branch changed. Close this dialog and try again.").color(t.danger));
    } else if tracked {
        widgets::check(ui, t, &mut form.autostash, "Stash local changes during the merge")
            .on_hover_text("Git stashes tracked changes first and restores them when the merge ends.");
        if !form.autostash {
            ui.label(RichText::new("Commit or stash local changes first, or stash them automatically.").color(t.text2));
        }
    }
    let enabled = tab.can_write() && !moved && status.operation.is_none() && (!tracked || form.autostash);
    match buttons(ui, t, "Cancel", "Merge", enabled, false) {
        Some(true) => Some(Action::Mutate(
            "Merge",
            Request::Integrate {
                repo: tab.info.id.clone(),
                kind: Integration::Merge,
                target: form.target.clone(),
                head: form.head.clone(),
                // Untracked files stay in place, but a merge without autostash requires
                // a clean tree. Git itself refuses to overwrite them.
                autostash: !status.files.is_empty(),
            },
            Then::Integration,
        )),
        Some(false) => Some(Action::Close),
        None => None,
    }
}

fn conflict(ui: &mut Ui, t: &Theme, tab: &Tab, form: &mut ConflictForm) -> Option<Action> {
    ui.label(RichText::new(&form.path).monospace());
    if Integration::in_progress(tab.status.operation.as_deref()) == Some(Integration::Rebase) {
        ui.label("During rebase, Ours is the new base and Theirs is the commit being replayed.");
    }
    if let Some(side) = super::widgets::segmented(
        ui,
        t,
        ui.make_persistent_id("conflict-side-pick"),
        &["Base", "Ours", "Theirs"],
        form.side,
    ) {
        form.side = side;
    }
    let version = [&form.conflict.base, &form.conflict.ours, &form.conflict.theirs][form.side];
    let version = version.as_ref().map_or("File absent on this side", |v| {
        v.text.as_deref().unwrap_or("Text preview unavailable")
    });
    let code_height = (ui.ctx().content_rect().height() * 0.22).clamp(85.0, 210.0);
    let preview = |ui: &mut Ui| {
        label(ui, t, "Selected version");
        let mut text = version;
        let rows = (code_height / 15.0) as usize;
        super::widgets::text_box(ui, t, "conflict-side", &mut text, "", rows, super::theme::mono(11.0));
    };
    let mut edit = |ui: &mut Ui| {
        label(ui, t, "Result");
        if let Some(text) = &mut form.conflict.result {
            let rows = (code_height / 15.0) as usize;
            super::widgets::text_box(ui, t, "conflict-result", text, "", rows, super::theme::mono(11.0));
        } else {
            ui.label("Choose a side or mark the current file resolved after editing externally.");
        }
    };
    if ui.available_width() > 660.0 {
        ui.columns(2, |cols| {
            preview(&mut cols[0]);
            edit(&mut cols[1]);
        });
    } else {
        preview(ui);
        edit(ui);
    }
    if let Some(error) = &form.error {
        ui.label(error);
    }
    if form.conflict.result.as_ref().is_some_and(|text| {
        text.lines().any(|line| line.starts_with("<<<<<<< ")) && text.lines().any(|line| line.starts_with(">>>>>>> "))
    }) {
        ui.label("The result still contains Git conflict markers.");
    }
    let ours = if form.conflict.ours.is_some() {
        "Use ours"
    } else {
        "Remove (ours)"
    };
    let theirs = if form.conflict.theirs.is_some() {
        "Use theirs"
    } else {
        "Remove (theirs)"
    };
    ui.horizontal_wrapped(|ui| {
        let resolution = if let Some(result) = &form.conflict.result {
            Button::new("Save and mark resolved")
                .primary(true)
                .enabled(tab.can_write())
                .show(ui, t)
                .clicked()
                .then(|| Resolution::Edit(result.clone()))
        } else {
            Button::new("Mark current file resolved")
                .primary(true)
                .enabled(tab.can_write())
                .show(ui, t)
                .clicked()
                .then_some(Resolution::MarkResolved)
        };
        let resolution = if Button::new(ours).enabled(tab.can_write()).show(ui, t).clicked() {
            Some(Resolution::Ours)
        } else if Button::new(theirs).enabled(tab.can_write()).show(ui, t).clicked() {
            Some(Resolution::Theirs)
        } else {
            resolution
        };
        if let Some(resolution) = resolution {
            Some(Action::Mutate(
                "Resolve file",
                Request::Resolve {
                    repo: tab.info.id.clone(),
                    path: form.path.clone(),
                    fingerprint: form.conflict.fingerprint.clone(),
                    resolution,
                },
                Then::Resolve(Box::new(form.clone())),
            ))
        } else if Button::new("Back").show(ui, t).clicked() {
            Some(Action::Navigate(Workflow::integration()))
        } else {
            None
        }
    })
    .inner
}

fn stash_request(repo: String, entry: &RecoveryEntry, action: StashAction, index: bool) -> Request {
    Request::UseStash {
        repo,
        action,
        selector: entry.selector.clone(),
        oid: entry.oid.clone(),
        index,
    }
}

/// Apply / Pop / Create branch / Drop for one stash entry.
fn stash_actions(ui: &mut Ui, t: &Theme, tab: &Tab, entry: &RecoveryEntry, index: bool) -> Option<Action> {
    let status = &tab.status;
    let can_apply = tab.can_write() && status.operation.is_none() && !status.files.iter().any(|f| f.conflict);
    let repo = tab.info.id.clone();
    if Button::new("Apply").enabled(can_apply).show(ui, t).clicked() {
        Some(Action::Mutate(
            "Apply stash",
            stash_request(repo, entry, StashAction::Apply, index),
            Then::Stashes,
        ))
    } else if Button::new("Pop").enabled(can_apply).show(ui, t).clicked() {
        Some(Action::Mutate(
            "Pop stash",
            stash_request(repo, entry, StashAction::Pop, index),
            Then::Stashes,
        ))
    } else if Button::new("Branch…")
        .enabled(can_apply)
        .show(ui, t)
        .on_hover_text("Create a branch at the commit this stash was saved on and apply it there")
        .clicked()
    {
        Some(Action::Navigate(Workflow::StashBranch(entry.clone(), String::new())))
    } else if Button::new("Drop…").enabled(tab.can_write()).show(ui, t).clicked() {
        Some(Action::Navigate(Workflow::DropStash(entry.clone())))
    } else {
        None
    }
}

fn stashes(ui: &mut Ui, t: &Theme, tab: &Tab, entries: &[RecoveryEntry], form: &mut StashForm) -> Option<Action> {
    label(ui, t, "Stash local changes");
    super::widgets::input(ui, t, "stash-message", &mut form.message, "Message (optional)");
    super::widgets::choice_tips(
        ui,
        t,
        ui.make_persistent_id("stash-mode"),
        &mut form.mode,
        &[
            (StashMode::All, "All changes"),
            (StashMode::Staged, "Staged only"),
            (StashMode::KeepIndex, "Keep staged"),
        ],
        &[
            "Stash staged and unstaged changes",
            "Stash only staged changes; unstaged changes stay (--staged)",
            "Stash everything, but leave staged changes in place too (--keep-index)",
        ],
    );
    if form.mode == StashMode::Staged {
        form.untracked = false;
    }
    ui.add_enabled_ui(form.mode != StashMode::Staged, |ui| {
        super::widgets::check(ui, t, &mut form.untracked, "Include untracked files");
    });
    let status = &tab.status;
    let eligible = |f: &&FileChange| {
        !f.conflict
            && match form.mode {
                StashMode::Staged => f.index != "." && f.index != "?",
                _ => form.untracked || f.index != "?",
            }
    };
    let files = status.files.iter().filter(eligible).collect::<Vec<_>>();
    let mut only = form.paths.is_some();
    if super::widgets::check(ui, t, &mut only, "Only selected files").changed() {
        form.paths = only.then(|| files.iter().map(|f| f.path.clone()).collect());
    }
    if let Some(paths) = &mut form.paths {
        ScrollArea::vertical()
            .id_salt("stash-paths")
            .max_height(150.0)
            .show(ui, |ui| {
                if files.is_empty() {
                    ui.label(RichText::new("No changes match this mode.").color(t.text3));
                }
                for file in &files {
                    let mut on = paths.contains(&file.path);
                    if super::widgets::check(ui, t, &mut on, &file.path).changed() {
                        if on {
                            paths.insert(file.path.clone());
                        } else {
                            paths.remove(&file.path);
                        }
                    }
                }
            });
    }
    let selected = files
        .iter()
        .filter(|f| form.paths.as_ref().is_none_or(|p| p.contains(&f.path)))
        .flat_map(|f| [Some(f.path.clone()), f.old_path.clone()])
        .flatten()
        .collect::<Vec<_>>();
    let can_save = tab.can_write()
        && !status.head.is_empty()
        && status.head != "(initial)"
        && status.operation.is_none()
        && !status.files.iter().any(|f| f.conflict)
        && !selected.is_empty();
    if Button::new("Save stash")
        .primary(true)
        .enabled(can_save)
        .show(ui, t)
        .clicked()
    {
        return Some(Action::Mutate(
            "Save stash",
            Request::SaveStash {
                repo: tab.info.id.clone(),
                message: form.message.clone(),
                include_untracked: form.untracked,
                mode: form.mode,
                paths: if form.paths.is_some() { selected } else { Vec::new() },
            },
            Then::Stashes,
        ));
    }
    ui.separator();
    if entries.is_empty() {
        ui.label("No saved stashes");
        return None;
    }
    super::widgets::check(ui, t, &mut form.index, "Restore staged changes when applying")
        .on_hover_text("git stash apply --index: files staged when the stash was saved are staged again");
    let index = form.index;
    ScrollArea::vertical()
        .id_salt("stash-entries")
        .max_height(260.0)
        .show(ui, |ui| {
            let mut picked = None;
            for entry in entries {
                let action = ui
                    .push_id(&entry.oid, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&entry.selector).monospace().color(t.text3));
                            ui.add(egui::Label::new(RichText::new(&entry.subject).strong()).truncate());
                        });
                        ui.horizontal(|ui| {
                            if Button::new("View").show(ui, t).clicked() {
                                return Some(Action::Intent(Intent::LoadWorkflow(Box::new(Load::Stash(
                                    entry.clone(),
                                )))));
                            }
                            stash_actions(ui, t, tab, entry, index)
                        })
                        .inner
                    })
                    .inner;
                picked = picked.or(action);
            }
            picked
        })
        .inner
}

fn stash_view(ui: &mut Ui, t: &Theme, tab: &Tab, view: &mut StashView, prefs: &Preferences) -> Option<Action> {
    ui.horizontal(|ui| {
        ui.label(RichText::new(&view.entry.selector).monospace().color(t.text3));
        ui.add(egui::Label::new(RichText::new(&view.entry.subject).strong()).truncate());
    });
    ui.label(
        RichText::new(format!(
            "Saved on {}",
            &view.details.base[..view.details.base.len().min(8)]
        ))
        .color(t.text2),
    );
    let height = (ui.ctx().content_rect().height() - 300.0).clamp(140.0, 460.0);
    let mut picked = None;
    let mut options = None;
    // The columns would otherwise inherit the row's horizontal layout.
    let column = egui::Layout::top_down(egui::Align::Min);
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(300.0, height), column, |ui| {
            ui.set_min_size(egui::vec2(300.0, height));
            ScrollArea::vertical()
                .id_salt("stash-files")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let groups = [
                        ("Changes", &view.details.changes, false),
                        ("Untracked files", &view.details.untracked, true),
                    ];
                    for (title, files, untracked) in groups {
                        if files.is_empty() {
                            continue;
                        }
                        label(ui, t, title);
                        for file in files {
                            let selected = view.file.as_ref() == Some(&(file.path.clone(), untracked));
                            let staged = view.details.staged.contains(&file.path);
                            let text = format!(
                                "{}  {}{}",
                                file.status,
                                file.path,
                                if staged { "  · staged" } else { "" }
                            );
                            if ui
                                .add(egui::Button::selectable(selected, text).truncate())
                                .on_hover_text(&file.path)
                                .clicked()
                                && !selected
                            {
                                picked = Some((file.path.clone(), untracked));
                            }
                        }
                    }
                    if view.details.changes.is_empty() && view.details.untracked.is_empty() {
                        ui.label("This stash has no file changes.");
                    }
                });
        });
        ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), height), column, |ui| {
            ui.set_min_size(egui::vec2(ui.available_width(), height));
            match &view.doc {
                Some(doc) => {
                    options = diff::tools_row(ui, t, doc, Some(prefs.diff));
                    doc.show(
                        ui,
                        t,
                        egui::Id::unique(("stash-diff", &view.entry.oid, &view.file)),
                        if prefs.diff_layout == "split" {
                            diff::Layout::Split
                        } else {
                            diff::Layout::Unified
                        },
                        None,
                    );
                }
                None => diff::centered_note(ui, t, "Select a file"),
            }
        });
    });
    if let Some((path, untracked)) = picked.or_else(|| options.and(view.file.clone())) {
        let placeholder = Box::new(StashView {
            entry: view.entry.clone(),
            details: view.details.clone(),
            file: None,
            doc: None,
            index: view.index,
        });
        let load = Box::new(Load::StashFile(placeholder, path, untracked));
        return Some(Action::Intent(match options {
            Some(options) => Intent::SetDiffOptions(options, Some(load)),
            None => Intent::LoadWorkflow(load),
        }));
    }
    ui.add_space(6.0);
    super::widgets::check(ui, t, &mut view.index, "Restore staged changes when applying");
    ui.horizontal_wrapped(|ui| {
        if Button::new("Back to stashes").show(ui, t).clicked() {
            return Some(Action::Intent(Intent::Stashes));
        }
        stash_actions(ui, t, tab, &view.entry, view.index)
    })
    .inner
}

fn autostash(ui: &mut Ui, t: &Theme, tab: &Tab, target: &AutostashTarget) -> Option<Action> {
    let (what, verb) = match target {
        AutostashTarget::Switch(name) => (format!("Switch to {name}"), "switch"),
        AutostashTarget::Track(reference, _) => (
            format!("Check out {}", reference.trim_start_matches("refs/remotes/")),
            "check out",
        ),
        AutostashTarget::Checkout(oid) => (format!("Check out {}", &oid[..oid.len().min(8)]), "check out"),
        AutostashTarget::Pull(remote) => (format!("Pull from {remote}"), "pull"),
    };
    let count = tab.status.files.iter().filter(|f| f.index != "?").count();
    ui.label(RichText::new(what).strong());
    ui.label(format!(
        "You have uncommitted changes in {count} file{}. GitCrow can stash them, {verb}, and restore them afterwards. If they conflict, the stash is kept so nothing is lost.",
        if count == 1 { "" } else { "s" }
    ));
    let pull = matches!(target, AutostashTarget::Pull(_));
    if pull {
        ui.label(RichText::new("A pull needs a clean working tree, so this uses git pull --autostash.").color(t.text3));
    } else {
        ui.label(
            RichText::new("Or keep them in place: Git carries changes along unless they would be overwritten.")
                .color(t.text3),
        );
    }
    ui.add_space(14.0);
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), 30.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let primary = if pull { "Stash and pull" } else { "Stash and restore" };
            if Button::new(primary)
                .primary(true)
                .enabled(tab.can_write())
                .show(ui, t)
                .clicked()
            {
                return Some(Action::Autostash(target.clone(), true));
            }
            if !pull
                && Button::new("Keep changes in place")
                    .enabled(tab.can_write())
                    .show(ui, t)
                    .clicked()
            {
                return Some(Action::Autostash(target.clone(), false));
            }
            Button::new("Cancel").show(ui, t).clicked().then_some(Action::Close)
        },
    )
    .inner
}

fn undo_title(action: &UndoAction) -> &'static str {
    match action {
        UndoAction::Head { change, .. } => match change {
            HeadChange::Commit => "Undo commit",
            HeadChange::Amend => "Undo amend",
            HeadChange::Reset { .. } => "Undo reset",
        },
        UndoAction::DeleteBranch { .. } => "Restore branch",
    }
}

fn undo(ui: &mut Ui, t: &Theme, tab: &Tab, preview: Option<&UndoPreview>) -> Option<Action> {
    let Some(preview) = preview else {
        ui.label(
            "GitCrow can undo its own commits, amends, resets and branch deletions while the branch is still where they left it. Recovery history lists earlier commits.",
        );
        return match buttons(ui, t, "Close", "Recovery history", true, false) {
            Some(true) => Some(Action::Intent(Intent::Reflog)),
            Some(false) => Some(Action::Close),
            None => None,
        };
    };
    let short = |oid: &str| oid.get(..7).unwrap_or(oid).to_owned();
    let (commit, effect) = match &preview.entry.action {
        UndoAction::Head {
            change,
            branch,
            before,
            after,
        } => match change {
            HeadChange::Commit => (
                after,
                format!(
                    "Removes this commit from {branch}. Its changes stay staged, and its message returns to the composer if that is empty."
                ),
            ),
            HeadChange::Amend => (
                after,
                format!(
                    "Returns {branch} to the commit as it was before the amend. Changes the amend added stay staged."
                ),
            ),
            HeadChange::Reset { changes, .. } => (
                before.as_ref().unwrap_or(after),
                if changes.is_some() {
                    format!("Returns {branch} to this commit and restores the uncommitted changes the reset dropped.")
                } else {
                    format!("Returns {branch} to this commit.")
                },
            ),
        },
        UndoAction::DeleteBranch { name, oid, .. } => (
            oid,
            format!("Creates {name} again at this commit, with its upstream settings."),
        ),
    };
    ui.label(RichText::new(format!("{}  {}", short(commit), preview.subject)).strong());
    ui.label(effect);
    if preview.published {
        ui.label(
            RichText::new("This commit is already on a remote. Undoing it here does not change the remote, and the branches will differ.")
                .color(t.text2),
        );
    }
    if let Some(reason) = &preview.blocked {
        ui.label(RichText::new(reason).color(t.del));
    }
    let title = undo_title(&preview.entry.action);
    match buttons(
        ui,
        t,
        "Cancel",
        title,
        tab.can_write() && preview.blocked.is_none(),
        false,
    ) {
        Some(true) => Some(Action::Mutate(
            title,
            Request::Undo {
                repo: tab.info.id.clone(),
                id: preview.entry.id.clone(),
            },
            Then::Undone {
                repo: tab.info.id.clone(),
            },
        )),
        Some(false) => Some(Action::Close),
        None => None,
    }
}

fn reflog(ui: &mut Ui, t: &Theme, tab: &Tab, entries: &[RecoveryEntry]) -> Option<Action> {
    if entries.is_empty() {
        ui.label("No recovery entries");
    }
    ScrollArea::vertical()
        .max_height(360.0)
        .show(ui, |ui| {
            for entry in entries {
                let kind = entry
                    .selector
                    .strip_prefix("refs/gitcrow/recovery/")
                    .and_then(|rest| rest.split('/').next());
                let selector = match kind {
                    Some("push") => "Before push",
                    Some("reset") => "Before reset",
                    Some("reset-changes") => "Uncommitted changes before reset",
                    Some("amend") => "Before amend",
                    Some("undo") => "Before undo",
                    Some("branch-delete") => "Deleted branch",
                    Some(_) => "Before rebase",
                    None => &entry.selector,
                };
                let oid = entry.oid.get(..12).unwrap_or(&entry.oid);
                ui.label(RichText::new(format!("{selector}  {oid}")).monospace());
                ui.label(&entry.subject);
                if Button::new("Create branch here")
                    .enabled(tab.can_write() && tab.status.operation.is_none())
                    .show(ui, t)
                    .clicked()
                {
                    return Some(Action::Intent(Intent::BranchDialog(
                        "recover",
                        String::new(),
                        entry.oid.clone(),
                    )));
                }
            }
            None
        })
        .inner
}

fn remotes(
    ui: &mut Ui,
    t: &Theme,
    tab: &Tab,
    name: &mut String,
    url: &mut String,
    adding: &mut bool,
) -> Option<Action> {
    label(ui, t, "Remote");
    let selected = if *adding {
        "New remote".to_owned()
    } else {
        name.to_string()
    };
    ComboBox::from_id_salt("manage-remote")
        .selected_text(selected)
        .show_ui(ui, |ui| {
            if ui.selectable_label(*adding, "New remote").clicked() {
                *adding = true;
                name.clear();
                url.clear();
            }
            for remote in &tab.remotes {
                if ui
                    .selectable_label(!*adding && name.as_str() == remote.as_str(), remote)
                    .clicked()
                {
                    *adding = false;
                    name.clone_from(remote);
                    url.clear();
                }
            }
        });
    if *adding {
        label(ui, t, "Name");
        super::widgets::input(ui, t, "remote-name", &mut *name, "");
    }
    label(ui, t, if *adding { "Repository URL" } else { "New fetch URL" });
    super::widgets::input(ui, t, "remote-url", &mut *url, "");
    ui.horizontal(|ui| {
        if Button::new(if *adding { "Add remote" } else { "Update URL" })
            .primary(true)
            .enabled(tab.can_write() && !name.trim().is_empty() && !url.trim().is_empty())
            .show(ui, t)
            .clicked()
        {
            let change = if *adding {
                RemoteChange::Add(url.trim().into())
            } else {
                RemoteChange::SetUrl(url.trim().into())
            };
            Some(Action::Mutate(
                "Save remote",
                Request::ConfigureRemote {
                    repo: tab.info.id.clone(),
                    name: name.trim().into(),
                    change,
                },
                Then::Refresh,
            ))
        } else if !*adding
            && Button::new("Remove remote")
                .enabled(tab.can_write())
                .show(ui, t)
                .clicked()
        {
            Some(Action::Navigate(Workflow::RemoveRemote(name.clone())))
        } else {
            None
        }
    })
    .inner
}

fn push(ui: &mut Ui, t: &Theme, tab: &Tab, form: &mut PushForm) -> Option<Action> {
    let destination = form.destination.trim();
    let tracking_ref = format!("refs/remotes/{}/{destination}", form.remote);
    let remote_tip = tab.refs.iter().find(|r| r.full_name == tracking_ref).map(|r| &r.oid);
    let source_ref = tab
        .refs
        .iter()
        .find(|r| r.full_name.strip_prefix("refs/heads/") == Some(form.source.as_str()));
    let target = format!("{}/{destination}", form.remote);
    let subtitle = match source_ref {
        _ if form.source.is_empty() || destination.is_empty() => "Choose a branch and where to push it".to_owned(),
        Some(r) if r.upstream_full == tracking_ref && r.ahead == 0 => format!("{target} is already up to date"),
        Some(r) if r.upstream_full == tracking_ref => format!(
            "{} commit{} to push to {target}",
            r.ahead,
            if r.ahead == 1 { "" } else { "s" }
        ),
        _ if remote_tip.is_none() => format!("Creates {target} on the remote"),
        _ => format!("Updates {target}"),
    };
    if hero(ui, t, Icon::Up, "Push", &subtitle) {
        return Some(Action::Close);
    }

    const LABEL_W: f32 = 48.0;
    const GAP: f32 = 10.0;
    let row_label = |ui: &mut Ui, text: &str| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(LABEL_W, 28.0), egui::Sense::hover());
        ui.painter().text(
            egui::pos2(r.right(), r.center().y),
            egui::Align2::RIGHT_CENTER,
            text,
            theme::sans(11.5),
            t.text2,
        );
    };
    let field_w = ui.available_width() - LABEL_W - GAP;
    ui.spacing_mut().item_spacing = egui::vec2(GAP, 8.0);
    ui.horizontal(|ui| {
        row_label(ui, "Branch");
        let current = if form.source.is_empty() {
            "Select branch".to_owned()
        } else {
            form.source.clone()
        };
        widgets::select(ui, t, Some(Icon::Branch), &current, field_w, |ui| {
            for branch in tab.refs.iter().filter_map(|r| r.full_name.strip_prefix("refs/heads/")) {
                if ui.selectable_value(&mut form.source, branch.into(), branch).changed() {
                    form.destination = branch.into();
                    form.track = false;
                }
            }
        });
    });
    ui.horizontal(|ui| {
        row_label(ui, "To");
        let remote_w = 124.0;
        let current = form.remote.clone();
        widgets::select(ui, t, Some(Icon::Cloud), &current, remote_w, |ui| {
            for remote in &tab.remotes {
                ui.selectable_value(&mut form.remote, remote.clone(), remote);
            }
        });
        widgets::field(
            ui,
            t,
            egui::Id::unique("push-destination"),
            &mut form.destination,
            "branch name",
            Some(Icon::Branch),
            field_w - remote_w - GAP,
            28.0,
            false,
        );
    });
    ui.horizontal(|ui| {
        ui.add_space(LABEL_W);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            widgets::check(ui, t, &mut form.track, "Set as upstream")
                .on_hover_text("Make the destination this branch's upstream for pull and push.");
            widgets::check(ui, t, &mut form.tags, "Push all tags")
                .on_hover_text("Also push local tags. Tags that already exist on the remote are left untouched.");
            widgets::check(ui, t, &mut form.rewrite, "Force push").on_hover_text(
                "Replace the remote branch history with a lease: Git rejects the push if the remote moved since your last fetch.",
            );
            if form.rewrite && remote_tip.is_none() {
                ui.label(
                    RichText::new("Fetch the destination branch first to force push.")
                        .font(theme::sans(10.5))
                        .color(t.danger),
                );
            }
        });
    });
    let enabled = tab.can_write()
        && tab.status.operation.is_none()
        && !form.source.is_empty()
        && tab.remotes.contains(&form.remote)
        && !form.destination.trim().is_empty()
        && (!form.rewrite || remote_tip.is_some());
    match buttons(
        ui,
        t,
        "Cancel",
        if form.rewrite { "Force push…" } else { "Push" },
        enabled,
        false,
    ) {
        Some(true) if form.rewrite => {
            remote_tip.map(|oid| Action::Navigate(Workflow::ConfirmPush(form.clone(), oid.clone())))
        }
        Some(true) => Some(Action::Mutate(
            "Push branch",
            push_request(tab.info.id.clone(), form, None),
            Then::Refresh,
        )),
        Some(false) => Some(Action::Close),
        None => None,
    }
}

fn push_request(repo: String, form: &PushForm, expected_remote_tip: Option<String>) -> Request {
    Request::PushBranch {
        repo,
        remote: form.remote.clone(),
        source: form.source.clone(),
        destination: form.destination.trim().into(),
        track: form.track,
        expected_remote_tip,
        tags: form.tags,
    }
}

fn confirm(ui: &mut Ui, t: &Theme, title: &str, log: &'static str, request: Request, then: Then) -> Option<Action> {
    match buttons(ui, t, "Cancel", title, true, true) {
        Some(true) => Some(Action::Mutate(log, request, then)),
        Some(false) => Some(Action::Close),
        None => None,
    }
}
