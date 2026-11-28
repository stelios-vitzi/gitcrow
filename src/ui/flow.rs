//! Git Flow dialogs: initialise the branch model, start a branch, finish one, and
//! abandon a paused finish. The work itself happens in the backend's `flow` module.
use super::{
    Tab, Theme, Then,
    overlays::{buttons, label},
    power,
    workflows::Action,
};
use crate::model::*;
use eframe::egui::{ComboBox, RichText, TextEdit, Ui};

pub enum Dialog {
    Init(FlowConfig),
    Start {
        kind: FlowKind,
        name: String,
        /// Only support branches need an explicit start point.
        base: String,
    },
    Finish {
        kind: FlowKind,
        name: String,
        options: FlowFinishOptions,
        push: bool,
        remote: String,
    },
    Abandon,
}

impl Dialog {
    /// Initialise with the repository's current settings, or sensible defaults that
    /// match whichever of `main` / `master` exists.
    pub fn init(tab: &Tab) -> Self {
        let config = tab.flow.config.clone().unwrap_or_else(|| {
            let mut config = FlowConfig::default();
            let has = |name: &str| tab.refs.iter().any(|r| r.full_name == format!("refs/heads/{name}"));
            if !has("main") && has("master") {
                config.main = "master".into();
            }
            config
        });
        Self::Init(config)
    }

    pub fn start(kind: FlowKind) -> Self {
        Self::Start {
            kind,
            name: String::new(),
            base: String::new(),
        }
    }

    pub fn finish(tab: &Tab, kind: FlowKind, name: &str) -> Self {
        let remote = tab
            .remotes
            .iter()
            .find(|r| *r == "origin")
            .or(tab.remotes.first())
            .cloned()
            .unwrap_or_default();
        Self::Finish {
            kind,
            name: name.into(),
            options: FlowFinishOptions {
                tag_message: if kind.tags() {
                    format!("{} {name}", kind.title())
                } else {
                    String::new()
                },
                ..Default::default()
            },
            push: false,
            remote,
        }
    }

    pub fn intent(self) -> super::Intent {
        super::Intent::Workflow(Box::new(super::workflows::Workflow::Flow(Box::new(self))))
    }

    pub fn size(&self) -> (&'static str, f32) {
        match self {
            Self::Init(_) => ("Initialize Git Flow", 520.0),
            Self::Start { .. } => ("Start Git Flow branch", 480.0),
            Self::Finish { .. } => ("Finish Git Flow branch", 520.0),
            Self::Abandon => ("Abandon Git Flow finish", 460.0),
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, t: &Theme, tab: &Tab) -> Option<Action> {
        let repo = tab.info.id.clone();
        match self {
            Self::Init(config) => init(ui, t, tab, config),
            Self::Start { kind, name, base } => start(ui, t, tab, kind, name, base),
            Self::Finish {
                kind,
                name,
                options,
                push,
                remote,
            } => finish(ui, t, tab, *kind, name, options, push, remote),
            Self::Abandon => {
                ui.label(
                    "VijiGit will forget the paused Git Flow finish. Steps that already ran (merges, the tag, \
                     a deleted branch) stay as they are; nothing is undone.",
                );
                match buttons(ui, t, "Cancel", "Abandon finish", tab.can_write(), true)? {
                    true => Some(Action::Mutate(
                        "Abandon Git Flow finish",
                        Request::FlowResume { repo, abandon: true },
                        Then::Refresh,
                    )),
                    false => Some(Action::Close),
                }
            }
        }
    }
}

fn field(ui: &mut Ui, t: &Theme, title: &str, value: &mut String, hint: &str) {
    label(ui, t, title);
    ui.add(
        TextEdit::singleline(value)
            .hint_text(hint)
            .desired_width(ui.available_width()),
    );
}

fn init(ui: &mut Ui, t: &Theme, tab: &Tab, config: &mut FlowConfig) -> Option<Action> {
    ui.label(
        "Git Flow keeps finished work on a production branch and integrates it on a development branch. \
         The settings are stored in this repository's gitflow.* config keys, so the git-flow CLI reads them too.",
    );
    let branches = tab
        .refs
        .iter()
        .filter_map(|r| r.full_name.strip_prefix("refs/heads/"))
        .map(str::to_owned)
        .collect::<Vec<_>>();
    label(ui, t, "Production branch");
    ComboBox::from_id_salt("flow-main")
        .selected_text(&config.main)
        .width(ui.available_width().min(260.0))
        .show_ui(ui, |ui| {
            for branch in &branches {
                ui.selectable_value(&mut config.main, branch.clone(), branch);
            }
        });
    field(ui, t, "Development branch", &mut config.develop, "develop");
    let creates = !branches.contains(&config.develop);
    if creates && !config.develop.trim().is_empty() {
        ui.label(RichText::new(format!("{} will be created from {}.", config.develop, config.main)).color(t.text3));
    }
    ui.columns(2, |cols| {
        field(&mut cols[0], t, "Feature prefix", &mut config.feature, "feature/");
        field(&mut cols[1], t, "Bugfix prefix", &mut config.bugfix, "bugfix/");
        field(&mut cols[0], t, "Release prefix", &mut config.release, "release/");
        field(&mut cols[1], t, "Hotfix prefix", &mut config.hotfix, "hotfix/");
        field(&mut cols[0], t, "Support prefix", &mut config.support, "support/");
        field(&mut cols[1], t, "Version tag prefix", &mut config.version_tag, "e.g. v");
    });
    let prefixes = [
        &config.feature,
        &config.bugfix,
        &config.release,
        &config.hotfix,
        &config.support,
    ];
    let valid = !config.develop.trim().is_empty()
        && config.develop != config.main
        && branches.contains(&config.main)
        && prefixes.iter().all(|p| !p.trim().is_empty());
    let primary = if tab.flow.config.is_some() {
        "Save settings"
    } else {
        "Initialize"
    };
    match buttons(ui, t, "Cancel", primary, valid && tab.can_write(), false)? {
        true => Some(Action::Mutate(
            "Initialize Git Flow",
            Request::FlowInit {
                repo: tab.info.id.clone(),
                config: config.clone(),
            },
            Then::Refresh,
        )),
        false => Some(Action::Close),
    }
}

fn start(
    ui: &mut Ui,
    t: &Theme,
    tab: &Tab,
    kind: &mut FlowKind,
    name: &mut String,
    base: &mut String,
) -> Option<Action> {
    let Some(config) = &tab.flow.config else {
        ui.label("Initialize Git Flow for this repository first.");
        return buttons(ui, t, "Cancel", "Initialize…", tab.can_write(), false).map(|init| match init {
            true => Action::Navigate(super::workflows::Workflow::Flow(Box::new(Dialog::init(tab)))),
            false => Action::Close,
        });
    };
    ui.horizontal_wrapped(|ui| {
        for k in FlowKind::ALL {
            ui.selectable_value(kind, k, k.title());
        }
    });
    let from = match kind {
        FlowKind::Hotfix => Some(config.main.as_str()),
        FlowKind::Support => None,
        _ => Some(config.develop.as_str()),
    };
    let hint = match kind {
        FlowKind::Release | FlowKind::Hotfix | FlowKind::Support => "1.2.0",
        _ => "short-description",
    };
    field(ui, t, "Name", name, hint);
    let prefix = config.prefix(*kind);
    let branch = format!("{prefix}{}", name.trim());
    let exists = tab.refs.iter().any(|r| r.full_name == format!("refs/heads/{branch}"));
    let open = (kind.tags())
        .then(|| {
            tab.refs.iter().find_map(|r| {
                let short = r.full_name.strip_prefix("refs/heads/")?;
                short.strip_prefix(prefix).map(|_| short.to_owned())
            })
        })
        .flatten();
    match from {
        Some(from) => {
            ui.label(RichText::new(format!("Creates {branch} from {from} and switches to it.")).color(t.text3));
        }
        None => {
            power::revision_picker(ui, t, tab, "Start from", base);
            ui.label(RichText::new(format!("Creates {branch} and switches to it.")).color(t.text3));
        }
    }
    if exists {
        ui.label(RichText::new(format!("{branch} already exists.")).color(t.danger));
    } else if let Some(open) = &open {
        ui.label(
            RichText::new(format!("Finish {open} first: only one {} runs at a time.", kind.name())).color(t.danger),
        );
    }
    let dirty = tab.has_tracked_changes();
    if dirty {
        ui.label(RichText::new("Your uncommitted changes come along to the new branch.").color(t.text3));
    }
    let valid = !name.trim().is_empty()
        && !exists
        && open.is_none()
        && (from.is_some() || !base.is_empty())
        && tab.status.operation.is_none();
    match buttons(ui, t, "Cancel", "Start", valid && tab.can_write(), false)? {
        true => Some(Action::Mutate(
            "Start Git Flow branch",
            Request::FlowStart {
                repo: tab.info.id.clone(),
                kind: *kind,
                name: name.trim().into(),
                base: if from.is_some() { String::new() } else { base.clone() },
            },
            Then::Refresh,
        )),
        false => Some(Action::Close),
    }
}

#[allow(clippy::too_many_arguments)]
fn finish(
    ui: &mut Ui,
    t: &Theme,
    tab: &Tab,
    kind: FlowKind,
    name: &str,
    options: &mut FlowFinishOptions,
    push: &mut bool,
    remote: &mut String,
) -> Option<Action> {
    let Some(config) = &tab.flow.config else {
        ui.label("Git Flow is not initialized for this repository.");
        return super::widgets::Button::new("Close")
            .show(ui, t)
            .clicked()
            .then_some(Action::Close);
    };
    let branch = format!("{}{name}", config.prefix(kind));
    ui.label(RichText::new(&branch).strong());
    let tag = format!("{}{name}", config.version_tag);
    let mut steps = Vec::new();
    if kind.tags() {
        steps.push(format!("Merge {branch} into {}", config.main));
        steps.push(format!("Tag {tag}"));
        steps.push(format!("Merge {tag} back into {}", config.develop));
    } else {
        steps.push(format!("Merge {branch} into {}", config.develop));
    }
    if !options.keep_branch {
        steps.push(format!("Delete {branch}"));
    }
    if *push && !remote.is_empty() {
        steps.push(format!("Push to {remote}"));
    }
    for (i, step) in steps.iter().enumerate() {
        ui.label(RichText::new(format!("{}. {step}", i + 1)).color(t.text2));
    }
    if kind.tags() {
        field(
            ui,
            t,
            "Tag message",
            &mut options.tag_message,
            "Release notes or version",
        );
    }
    ui.add_space(4.0);
    super::widgets::check(ui, t, &mut options.keep_branch, "Keep the branch after finishing");
    if !tab.remotes.is_empty() {
        ui.horizontal(|ui| {
            super::widgets::check(ui, t, push, "Push to");
            ui.add_enabled_ui(*push, |ui| {
                ComboBox::from_id_salt("flow-remote")
                    .selected_text(remote.as_str())
                    .show_ui(ui, |ui| {
                        for r in &tab.remotes {
                            ui.selectable_value(remote, r.clone(), r);
                        }
                    });
            });
        });
    }
    ui.label(
        RichText::new("If a merge conflicts, resolve it in Review and continue; the finish picks up where it stopped.")
            .color(t.text3),
    );
    let dirty = tab.has_tracked_changes();
    if dirty {
        ui.label(RichText::new("Commit or stash your changes first.").color(t.danger));
    }
    let pending = tab.flow.pending.is_some();
    if pending {
        ui.label(RichText::new("Another Git Flow finish is paused. Continue or abandon it first.").color(t.danger));
    }
    let valid = !dirty
        && !pending
        && tab.status.operation.is_none()
        && (!kind.tags() || !options.tag_message.trim().is_empty());
    match buttons(ui, t, "Cancel", "Finish", valid && tab.can_write(), false)? {
        true => {
            let mut options = options.clone();
            options.push_remote = (*push && !remote.is_empty()).then(|| remote.clone());
            Some(Action::Mutate(
                "Finish Git Flow branch",
                Request::FlowFinish {
                    repo: tab.info.id.clone(),
                    kind,
                    name: name.into(),
                    options,
                },
                Then::Integration,
            ))
        }
        false => Some(Action::Close),
    }
}
