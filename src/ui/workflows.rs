//! Dialogs for repository setup, sync, and recovering Git operations.
use super::{
    App, Intent, Tab, Theme, Then, backend,
    overlays::{Overlay, buttons, dialog, label},
    power,
    widgets::Button,
};
use crate::model::*;
use eframe::egui::{self, ComboBox, RichText, ScrollArea, TextEdit, Ui};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use uuid::Uuid;

pub enum Load {
    Conflict(String),
    Discard(String, DiscardTarget, Option<String>),
    Stashes,
    Reflog,
    Power(Box<power::Load>),
}

pub enum Workflow {
    Loading(Uuid, Arc<AtomicBool>),
    Integrate(String),
    Conflict(Box<ConflictForm>),
    ConfirmStep(Integration, IntegrationStep),
    ConfirmDiscard(String, String, DiscardTarget, String),
    Stashes(Vec<RecoveryEntry>, String, bool),
    DropStash(RecoveryEntry),
    Reflog(Vec<RecoveryEntry>),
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
            Self::Stashes => Workflow::Stashes(
                backend::call(ws, Request::Stashes { repo }, cancel)?,
                String::new(),
                true,
            ),
            Self::Reflog => Workflow::Reflog(backend::call(ws, Request::Reflog { repo }, cancel)?),
            Self::Power(load) => Workflow::Power(Box::new(load.run(ws, repo, cancel)?)),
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

impl Workflow {
    pub fn integration() -> Self {
        Self::Integrate(String::new())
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
        })
    }
}

pub(super) enum Action {
    Navigate(Workflow),
    Intent(Intent),
    Mutate(&'static str, Request, Then),
    Close,
}

pub fn show(app: &mut App, ctx: &egui::Context, t: &Theme, mut workflow: Workflow) {
    let Some(tab) = app.tab() else { return };
    let busy = app.busy.is_some();
    let (title, width) = match &workflow {
        Workflow::Loading(..) => ("Loading repository data", 400.0),
        Workflow::Integrate(_) => ("Integrate branches", 520.0),
        Workflow::Conflict(_) => ("Resolve file conflict", 980.0),
        Workflow::ConfirmStep(_, IntegrationStep::Skip) => ("Skip commit", 440.0),
        Workflow::ConfirmStep(_, _) => ("Abort operation", 440.0),
        Workflow::ConfirmDiscard(..) => ("Discard changes", 460.0),
        Workflow::Stashes(..) => ("Stashes", 640.0),
        Workflow::DropStash(_) => ("Drop stash", 440.0),
        Workflow::Reflog(_) => ("Recovery history", 660.0),
        Workflow::Remotes(..) => ("Manage remotes", 460.0),
        Workflow::RemoveRemote(_) => ("Remove remote", 440.0),
        Workflow::Push(_) => ("Push branch", 500.0),
        Workflow::ConfirmPush(..) => ("Replace remote branch history", 520.0),
        Workflow::CreateTag { .. } => ("Create tag", 460.0),
        Workflow::DeleteTag(_) => ("Delete local tag", 440.0),
        Workflow::PushTag(..) => ("Push tag", 440.0),
        Workflow::Power(form) => form.size(),
    };
    let mut action = None;
    let closed = dialog(ctx, t, title, title, width, |ui| {
        let repo = tab.info.id.clone();
        ui.add_enabled_ui(!busy, |ui| {
            action = match &mut workflow {
                Workflow::Loading(..) => {
                    ui.spinner();
                    Button::new("Cancel").show(ui, t).clicked().then_some(Action::Close)
                }
                Workflow::Integrate(target) => integration(ui, t, tab, target),
                Workflow::Power(form) => form.show(ui, t, tab, &app.prefs.diff_layout),
                Workflow::Conflict(form) => conflict(ui, t, tab, form),
                Workflow::ConfirmStep(kind, step) => {
                    let skipping = *step == IntegrationStep::Skip;
                    let text = if skipping {
                        "Skip the current commit and discard its in-progress conflict resolution?"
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
                        DiscardTarget::Hunk(index) => (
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
                Workflow::Stashes(entries, message, untracked) => stashes(ui, t, tab, entries, message, untracked),
                Workflow::DropStash(entry) => {
                    ui.label(format!("Remove the stash “{}”?", entry.subject));
                    confirm(
                        ui,
                        t,
                        "Drop stash",
                        "Drop stash",
                        stash_request(repo, entry, StashAction::Drop),
                        Then::Stashes,
                    )
                }
                Workflow::Reflog(entries) => reflog(ui, t, tab, entries),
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
                    ui.add(TextEdit::singleline(name).desired_width(ui.available_width()));
                    ui.checkbox(annotated, "Annotated tag");
                    if *annotated {
                        label(ui, t, "Tag message");
                        ui.add(
                            TextEdit::multiline(message)
                                .desired_width(ui.available_width())
                                .desired_rows(3),
                        );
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
        Some(Action::Mutate(label, request, then)) => app.mutate(label, request, None, then),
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

fn integration(ui: &mut Ui, t: &Theme, tab: &Tab, target: &mut String) -> Option<Action> {
    let status = &tab.status;
    let repo = &tab.info.id;
    let kind = Integration::in_progress(status.operation.as_deref());
    let conflicts = status.files.iter().filter(|f| f.conflict).collect::<Vec<_>>();
    if status.operation.is_some() || !conflicts.is_empty() {
        ui.label(status.operation.as_deref().unwrap_or("Unresolved conflicts"));
        if let Some((current, total)) = status.operation_progress {
            ui.label(format!("Commit {current} of {total}"));
        }
        if !conflicts.is_empty() {
            label(ui, t, "Files to resolve");
            let mut action = None;
            ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                for file in &conflicts {
                    if ui.add_enabled(tab.can_write(), egui::Button::new(&file.path)).clicked() {
                        action = Some(Action::Intent(Intent::ResolveConflict(file.path.clone())));
                    }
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
                        .enabled(tab.can_write() && conflicts.is_empty())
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
                        .enabled(tab.can_write() && kind.can_skip())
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
        ui.label("Commit or stash local changes first.");
        if Button::new("Open stashes")
            .enabled(tab.can_write())
            .show(ui, t)
            .clicked()
        {
            return Some(Action::Intent(Intent::Stashes));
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
        && status.files.is_empty()
        && !status.head.is_empty()
        && status.head != "(initial)"
        && status.branch != "(detached)";
    ui.horizontal(|ui| {
        for (name, kind) in [("Merge", Integration::Merge), ("Rebase", Integration::Rebase)] {
            if Button::new(name).enabled(enabled).show(ui, t).clicked() {
                return Some(Action::Mutate(
                    name,
                    Request::Integrate {
                        repo: repo.clone(),
                        kind,
                        target: target.clone(),
                        head: status.head.clone(),
                    },
                    Then::Integration,
                ));
            }
        }
        None
    })
    .inner
}

fn conflict(ui: &mut Ui, t: &Theme, tab: &Tab, form: &mut ConflictForm) -> Option<Action> {
    ui.label(RichText::new(&form.path).monospace());
    if Integration::in_progress(tab.status.operation.as_deref()) == Some(Integration::Rebase) {
        ui.label("During rebase, Ours is the new base and Theirs is the commit being replayed.");
    }
    ui.horizontal(|ui| {
        for (i, title) in ["Base", "Ours", "Theirs"].into_iter().enumerate() {
            ui.selectable_value(&mut form.side, i, title);
        }
    });
    let version = [&form.conflict.base, &form.conflict.ours, &form.conflict.theirs][form.side];
    let version = version.as_ref().map_or("File absent on this side", |v| {
        v.text.as_deref().unwrap_or("Text preview unavailable")
    });
    let code_height = (ui.ctx().content_rect().height() * 0.22).clamp(85.0, 210.0);
    let preview = |ui: &mut Ui| {
        label(ui, t, "Selected version");
        let mut text = version;
        ScrollArea::both()
            .id_salt("conflict-side")
            .max_height(code_height)
            .show(ui, |ui| {
                ui.add(
                    TextEdit::multiline(&mut text)
                        .code_editor()
                        .desired_rows(6)
                        .desired_width(ui.available_width()),
                );
            });
    };
    let mut edit = |ui: &mut Ui| {
        label(ui, t, "Result");
        if let Some(text) = &mut form.conflict.result {
            ScrollArea::both()
                .id_salt("conflict-result")
                .max_height(code_height)
                .show(ui, |ui| {
                    ui.add(
                        TextEdit::multiline(text)
                            .code_editor()
                            .desired_rows(6)
                            .desired_width(ui.available_width()),
                    );
                });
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

fn stash_request(repo: String, entry: &RecoveryEntry, action: StashAction) -> Request {
    Request::UseStash {
        repo,
        action,
        selector: entry.selector.clone(),
        oid: entry.oid.clone(),
    }
}

fn stashes(
    ui: &mut Ui,
    t: &Theme,
    tab: &Tab,
    entries: &[RecoveryEntry],
    message: &mut String,
    untracked: &mut bool,
) -> Option<Action> {
    label(ui, t, "Stash local changes");
    ui.add(
        TextEdit::singleline(message)
            .hint_text("Message (optional)")
            .desired_width(ui.available_width()),
    );
    ui.checkbox(untracked, "Include untracked files");
    let repo = &tab.info.id;
    let status = &tab.status;
    let can_save = tab.can_write()
        && !status.head.is_empty()
        && status.head != "(initial)"
        && status.operation.is_none()
        && !status.files.iter().any(|f| f.conflict)
        && status.files.iter().any(|f| *untracked || f.index != "?");
    if Button::new("Save stash")
        .primary(true)
        .enabled(can_save)
        .show(ui, t)
        .clicked()
    {
        return Some(Action::Mutate(
            "Save stash",
            Request::SaveStash {
                repo: repo.clone(),
                message: message.clone(),
                include_untracked: *untracked,
            },
            Then::Stashes,
        ));
    }
    ui.separator();
    if entries.is_empty() {
        ui.label("No saved stashes");
    }
    let can_apply = tab.can_write() && status.operation.is_none() && !status.files.iter().any(|f| f.conflict);
    ScrollArea::vertical()
        .max_height(240.0)
        .show(ui, |ui| {
            for entry in entries {
                ui.label(RichText::new(format!("{}  {}", entry.selector, entry.subject)).strong());
                let action = ui
                    .horizontal(|ui| {
                        if Button::new("Apply").enabled(can_apply).show(ui, t).clicked() {
                            Some(Action::Mutate(
                                "Apply stash",
                                stash_request(repo.clone(), entry, StashAction::Apply),
                                Then::Stashes,
                            ))
                        } else if Button::new("Pop").enabled(can_apply).show(ui, t).clicked() {
                            Some(Action::Mutate(
                                "Pop stash",
                                stash_request(repo.clone(), entry, StashAction::Pop),
                                Then::Stashes,
                            ))
                        } else if Button::new("Drop").enabled(tab.can_write()).show(ui, t).clicked() {
                            Some(Action::Navigate(Workflow::DropStash(entry.clone())))
                        } else {
                            None
                        }
                    })
                    .inner;
                if action.is_some() {
                    return action;
                }
            }
            None
        })
        .inner
}

fn reflog(ui: &mut Ui, t: &Theme, tab: &Tab, entries: &[RecoveryEntry]) -> Option<Action> {
    if entries.is_empty() {
        ui.label("No recovery entries");
    }
    ScrollArea::vertical()
        .max_height(360.0)
        .show(ui, |ui| {
            for entry in entries {
                let selector = if entry.selector.starts_with("refs/vijigit/recovery/push/") {
                    "Before push"
                } else if entry.selector.starts_with("refs/vijigit/recovery/") {
                    "Before rebase"
                } else {
                    &entry.selector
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
        ui.add(TextEdit::singleline(&mut *name).desired_width(ui.available_width()));
    }
    label(ui, t, if *adding { "Repository URL" } else { "New fetch URL" });
    ui.add(TextEdit::singleline(&mut *url).desired_width(ui.available_width()));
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
    label(ui, t, "Local branch");
    ComboBox::from_id_salt("push-source")
        .selected_text(if form.source.is_empty() {
            "Select branch"
        } else {
            &form.source
        })
        .show_ui(ui, |ui| {
            for branch in tab.refs.iter().filter_map(|r| r.full_name.strip_prefix("refs/heads/")) {
                if ui.selectable_value(&mut form.source, branch.into(), branch).changed() {
                    form.destination = branch.into();
                    form.track = false;
                }
            }
        });
    label(ui, t, "Remote");
    ComboBox::from_id_salt("push-remote")
        .selected_text(&form.remote)
        .show_ui(ui, |ui| {
            for remote in &tab.remotes {
                ui.selectable_value(&mut form.remote, remote.clone(), remote);
            }
        });
    label(ui, t, "Destination branch");
    ui.add(TextEdit::singleline(&mut form.destination).desired_width(ui.available_width()));
    ui.checkbox(&mut form.track, "Set as upstream");
    ui.checkbox(&mut form.rewrite, "Replace remote history with lease");
    let tracking_ref = format!("refs/remotes/{}/{}", form.remote, form.destination.trim());
    let remote_tip = tab.refs.iter().find(|r| r.full_name == tracking_ref).map(|r| &r.oid);
    if form.rewrite && remote_tip.is_none() {
        ui.label("Fetch the destination branch to enable replacement.");
    }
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
        if form.rewrite { "Review replacement" } else { "Push" },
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
    }
}

fn confirm(ui: &mut Ui, t: &Theme, title: &str, log: &'static str, request: Request, then: Then) -> Option<Action> {
    match buttons(ui, t, "Cancel", title, true, true) {
        Some(true) => Some(Action::Mutate(log, request, then)),
        Some(false) => Some(Action::Close),
        None => None,
    }
}
