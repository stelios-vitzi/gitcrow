//! Command palette, dialogs, credential prompt and error sheet.
use super::{
    App, Intent, Scope, View,
    icons::{self, Icon},
    power,
    theme::{self, Theme},
    widgets::{self, Button},
};
use crate::model::{AppError, Preferences};
use eframe::egui::{self, Align, Align2, Color32, Id, Key, Modifiers, Rect, Sense, Ui, UiBuilder, Vec2, pos2, vec2};
use std::sync::mpsc::Sender;

pub enum Overlay {
    None,
    Palette(Palette),
    Clone(CloneForm),
    Settings(Box<Preferences>),
    GitSettings(Box<super::git_settings::Form>),
    Branch(BranchForm),
    Workflow(super::workflows::Workflow),
    Identity(IdentityForm),
    /// The tab bar's + button: open, clone or initialize a repository.
    AddRepository,
    Update,
    /// Pick built-in .gitignore templates to create or extend the root .gitignore.
    Gitignore(GitignoreForm),
}

pub struct Palette {
    scope: Scope,
    query: String,
    index: usize,
    focus: bool,
}
pub struct CloneForm {
    url: String,
    parent: String,
    name: String,
    name_edited: bool,
    focus: bool,
}
pub struct BranchForm {
    action: &'static str,
    name: String,
    target: String,
    confirmed: bool,
    focus: bool,
}
pub struct GitignoreForm {
    exists: bool,
    query: String,
    selected: Vec<&'static str>,
    focus: bool,
}
pub struct IdentityForm {
    name: String,
    email: String,
}

impl Overlay {
    pub fn palette(scope: Scope) -> Self {
        Self::Palette(Palette {
            scope,
            query: String::new(),
            index: 0,
            focus: true,
        })
    }
    pub fn clone_form() -> Self {
        Self::Clone(CloneForm {
            url: String::new(),
            parent: dirs::home_dir()
                .map(|h| h.to_string_lossy().into_owned())
                .unwrap_or_default(),
            name: String::new(),
            name_edited: false,
            focus: true,
        })
    }
    pub fn settings(prefs: Preferences) -> Self {
        Self::Settings(Box::new(prefs))
    }
    pub fn branch(action: &'static str, name: String, target: String) -> Self {
        Self::Branch(BranchForm {
            action,
            name,
            target,
            confirmed: false,
            focus: true,
        })
    }
    pub fn gitignore(exists: bool) -> Self {
        Self::Gitignore(GitignoreForm {
            exists,
            query: String::new(),
            selected: Vec::new(),
            focus: true,
        })
    }
    pub fn identity() -> Self {
        Self::Identity(IdentityForm {
            name: String::new(),
            email: String::new(),
        })
    }
}

pub struct PromptState {
    pub id: String,
    text: String,
    value: String,
    reply: Sender<Option<String>>,
    focus: bool,
}
impl PromptState {
    pub fn new(id: String, text: String, reply: Sender<Option<String>>) -> Self {
        Self {
            id,
            text,
            value: String::new(),
            reply,
            focus: true,
        }
    }
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let t = app.t.clone();
    if let Some(prompt) = &mut app.prompt {
        let mut answer = None;
        let secret = !prompt.text.to_ascii_lowercase().starts_with("username");
        let host_key = prompt.text.strip_prefix("SSH host key: ");
        let confirmation = host_key.or_else(|| prompt.text.strip_prefix("SSH confirm: "));
        let title = if host_key.is_some() {
            "Verify SSH host key"
        } else if confirmation.is_some() {
            "Confirm SSH request"
        } else {
            "Git needs your credentials"
        };
        let response = dialog(ctx, &t, "prompt", title, 420.0, |ui| {
            if let Some(text) = confirmation {
                ui.label(text);
                if host_key.is_some() {
                    ui.label("Check the fingerprint with the server administrator before trusting this host.");
                }
                let accept = if host_key.is_some() { "Trust host" } else { "Allow" };
                answer = buttons(ui, &t, "Decline", accept, true, false)
                    .map(|trust| Some(if trust { "yes".into() } else { "no".into() }));
                return;
            }
            ui.label(egui::RichText::new(prompt.text.trim()).color(t.text2));
            ui.add_space(10.0);
            let id = Id::unique("prompt-value");
            let r = widgets::field(
                ui,
                &t,
                id,
                &mut prompt.value,
                "",
                None,
                ui.available_width(),
                30.0,
                secret,
            );
            if std::mem::take(&mut prompt.focus) {
                r.request_focus();
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                answer = Some(Some(prompt.value.clone()));
            }
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("Sent once to Git. GitCrow never stores credentials.")
                    .font(theme::sans(10.5))
                    .color(t.text3),
            );
            match buttons(ui, &t, "Cancel", "Continue", !prompt.value.is_empty(), false) {
                Some(true) => answer = Some(Some(prompt.value.clone())),
                Some(false) => answer = Some(None),
                None => {}
            }
        });
        if response {
            answer = Some(None);
        }
        if let Some(answer) = answer {
            let _ = prompt.reply.send(answer);
            app.prompt = None;
        }
        return;
    }
    match std::mem::replace(&mut app.overlay, Overlay::None) {
        Overlay::None => {}
        Overlay::Palette(p) => palette(app, ctx, &t, p),
        Overlay::Clone(form) => clone_dialog(app, ctx, &t, form),
        Overlay::Settings(prefs) => settings_dialog(app, ctx, &t, prefs),
        Overlay::GitSettings(form) => super::git_settings::show(app, ctx, &t, form),
        Overlay::Branch(form) => branch_dialog(app, ctx, &t, form),
        Overlay::Workflow(workflow) => super::workflows::show(app, ctx, &t, workflow),
        Overlay::Identity(form) => identity_dialog(app, ctx, &t, form),
        Overlay::Update => super::updates::show(app, ctx, &t),
        Overlay::AddRepository => add_repository_dialog(app, ctx, &t),
        Overlay::Gitignore(form) => gitignore_dialog(app, ctx, &t, form),
    }
    if matches!(app.overlay, Overlay::None)
        && let Some(error) = app.error.clone()
    {
        error_dialog(app, ctx, &t, error);
    }
}

/// A centred sheet on a scrim. Returns true when dismissed (Esc / scrim click).
/// It never grows past the window: taller content scrolls inside it.
pub(super) fn dialog(
    ctx: &egui::Context,
    t: &Theme,
    id: &str,
    title: &str,
    width: f32,
    content: impl FnOnce(&mut Ui),
) -> bool {
    let frame = egui::Frame::NONE
        .fill(t.surface2)
        .corner_radius(16)
        .shadow(t.shadows(3)[1])
        .inner_margin(egui::Margin::same(20));
    let screen = ctx.content_rect();
    let width = width.min(screen.width() - 48.0);
    // The window less a margin around the sheet, its padding and the title.
    let title_height = if title.is_empty() { 0.0 } else { 30.0 };
    let max_height = (screen.height() - 48.0 - 40.0 - title_height).max(80.0);
    let response = egui::Modal::new(Id::unique(("dialog", id)))
        .backdrop_color(t.scrim)
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
            if !title.is_empty() {
                ui.label(egui::RichText::new(title).font(theme::semibold(14.0)).color(t.text1));
                ui.add_space(10.0);
            }
            egui::ScrollArea::vertical()
                .id_salt(("dialog-scroll", id))
                .max_height(max_height)
                .auto_shrink([false, true])
                .show(ui, content);
        });
    response.should_close()
}

/// A dialog header: an accent disc with `icon`, a title and subtitle, and a close
/// button at the top right. Returns true when the close button was clicked.
pub(super) fn hero(ui: &mut Ui, t: &Theme, icon: Icon, title: &str, subtitle: &str) -> bool {
    let mut close = false;
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    let painter = ui.painter();
    let disc = Rect::from_min_size(row.min, vec2(38.0, 38.0));
    painter.circle_filled(disc.center(), 19.0, t.accent_tint);
    icons::paint(
        painter,
        Rect::from_center_size(disc.center(), vec2(18.0, 18.0)),
        icon,
        t.accent_text,
    );
    let x = disc.right() + 12.0;
    painter.text(
        pos2(x, row.top() + 1.0),
        Align2::LEFT_TOP,
        title,
        theme::semibold(14.5),
        t.text1,
    );
    painter.text(
        pos2(x, row.top() + 21.0),
        Align2::LEFT_TOP,
        subtitle,
        theme::sans(11.0),
        t.text2,
    );
    let x_rect = Rect::from_min_size(pos2(row.right() - 22.0, row.top() - 4.0), vec2(22.0, 22.0));
    if Button::icon(Icon::X)
        .small()
        .show_at(ui, t, x_rect, Id::unique(("hero-close", title)))
        .on_hover_text("Close")
        .clicked()
    {
        close = true;
    }
    ui.add_space(12.0);
    close
}

pub(super) fn label(ui: &mut Ui, t: &Theme, text: &str) {
    ui.add_space(4.0);
    ui.label(egui::RichText::new(text).font(theme::medium(10.5)).color(t.text2));
}

/// Right-aligned Cancel / primary pair. Some(true) = primary, Some(false) = cancel.
pub(super) fn buttons(
    ui: &mut Ui,
    t: &Theme,
    cancel: &str,
    primary: &str,
    enabled: bool,
    danger: bool,
) -> Option<bool> {
    ui.add_space(14.0);
    let mut result = None;
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 30.0),
        egui::Layout::right_to_left(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let mut b = Button::new(primary).primary(true).enabled(enabled);
            if danger {
                b = Button::new(primary).primary(true).enabled(enabled);
            }
            if b.show(ui, t).clicked() {
                result = Some(true);
            }
            if Button::new(cancel).show(ui, t).clicked() {
                result = Some(false);
            }
        },
    );
    result
}

// ── Command palette ──────────────────────────────────────────────────

struct Item {
    group: &'static str,
    icon: Icon,
    label: String,
    hint: Option<(String, bool)>,
    intent: Intent,
}

fn items(app: &App, scope: Scope, query: &str) -> Vec<Item> {
    let q = query.trim().to_lowercase();
    let mut list = Vec::new();
    let mut push = |group, icon, label: String, hint: Option<(String, bool)>, intent| {
        list.push(Item {
            group,
            icon,
            label,
            hint,
            intent,
        })
    };
    let tab = app.tab();
    let can = tab.is_some_and(|t| t.can_write()) && app.busy.is_none();
    let cmd = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" };
    if scope == Scope::All && app.busy.is_none() {
        push(
            "Actions",
            Icon::Plus,
            "Initialize repository…".into(),
            None,
            Intent::Init,
        );
    }
    if scope == Scope::All
        && let Some(tab) = tab
    {
        if can && !tab.remotes.is_empty() {
            let push_label = match (tab.status.upstream.as_deref(), tab.status.ahead) {
                (None, _) => format!("Publish {}", tab.status.branch),
                (Some(up), 0) => format!("Push to {up}"),
                (Some(up), n) => format!("Push {n} commit{} to {up}", if n == 1 { "" } else { "s" }),
            };
            push("Actions", Icon::Up, push_label, None, Intent::Push);
            if tab.status.upstream.is_some() {
                push("Actions", Icon::Down, "Pull (fast-forward)".into(), None, Intent::Pull);
            }
            push("Actions", Icon::Fetch, "Fetch".into(), None, Intent::Fetch);
        }
        if can {
            for (name, icon, action) in [
                ("Merge, rebase, or resolve conflicts…", Icon::Branch, Intent::Integrate),
                ("Stashes…", Icon::Changes, Intent::Stashes),
                ("Manage remotes…", Icon::Fetch, Intent::Remotes),
            ] {
                push("Actions", icon, name.into(), None, action);
            }
            push(
                "Actions",
                Icon::Plus,
                "Create branch…".into(),
                None,
                Intent::BranchDialog("create", String::new(), String::new()),
            );
            if crate::git::validate_oid(&tab.status.head).is_ok() {
                push(
                    "Actions",
                    Icon::History,
                    "Amend latest commit…".into(),
                    None,
                    power::Load::Amend {
                        head: tab.status.head.clone(),
                        branch: tab.status.branch.clone(),
                    }
                    .intent(),
                );
                if tab.status.branch != "(detached)" {
                    let start = tab.selected_commit().map_or(&tab.status.head, |c| &c.oid);
                    push(
                        "Actions",
                        Icon::History,
                        "Interactive rebase from selected commit…".into(),
                        None,
                        power::Load::Rebase {
                            head: tab.status.head.clone(),
                            start: start.clone(),
                        }
                        .intent(),
                    );
                }
            }
        }
        push(
            "Actions",
            Icon::Branch,
            "Compare branches or commits…".into(),
            None,
            power::Dialog::compare(tab, tab.selected_commit().map(|c| c.oid.as_str())).intent(),
        );
        push(
            "Actions",
            Icon::Folder,
            "Manage worktrees…".into(),
            None,
            power::Load::Worktrees.intent(),
        );
        if !tab.info.bare {
            use super::tools;
            push(
                "Tools",
                Icon::Folder,
                "Submodules…".into(),
                None,
                tools::Load::Submodules(None).intent(),
            );
            push(
                "Tools",
                Icon::Folder,
                "Git LFS…".into(),
                None,
                tools::Load::Lfs(None).intent(),
            );
            if can {
                push(
                    "Tools",
                    Icon::History,
                    if tab.status.operation.as_deref() == Some("Bisect in progress") {
                        "Continue bisect…".into()
                    } else {
                        "Bisect to find a bad commit…".into()
                    },
                    None,
                    tools::Load::Bisect(None).intent(),
                );
                push(
                    "Tools",
                    Icon::Code,
                    "Apply patch…".into(),
                    None,
                    tools::Dialog::apply().intent(),
                );
            }
            if tab.staged_files().next().is_some() {
                push(
                    "Tools",
                    Icon::Code,
                    "Save staged changes as a patch…".into(),
                    None,
                    tools::Dialog::save_diff(true).intent(),
                );
            }
            if tab.unstaged_files().any(|f| f.index != "?") {
                push(
                    "Tools",
                    Icon::Code,
                    "Save unstaged changes as a patch…".into(),
                    None,
                    tools::Dialog::save_diff(false).intent(),
                );
            }
        }
        if let Some(commit) = tab.selected_commit() {
            push(
                "Tools",
                Icon::Code,
                "Save selected commit as a patch…".into(),
                None,
                super::tools::Dialog::export(commit).intent(),
            );
        }
        if tab.history_anchor.is_some() {
            push(
                "Actions",
                Icon::History,
                "Show all commits".into(),
                None,
                Intent::AllHistory,
            );
        }
        if tab.view == View::History
            && let Some(commit) = tab.selected_commit()
        {
            if can && crate::git::validate_oid(&tab.status.head).is_ok() {
                push(
                    "Actions",
                    Icon::History,
                    "Reset to selected commit…".into(),
                    None,
                    power::Dialog::reset(tab, commit).intent(),
                );
                for (name, kind) in [
                    ("Cherry-pick selected commit…", crate::model::Integration::CherryPick),
                    ("Revert selected commit…", crate::model::Integration::Revert),
                ] {
                    push(
                        "Actions",
                        Icon::History,
                        name.into(),
                        None,
                        power::Dialog::apply(tab, commit, kind).intent(),
                    );
                }
            }
            if let Some((path, _)) = &tab.file {
                push(
                    "Actions",
                    Icon::History,
                    "File history…".into(),
                    None,
                    power::Load::FileHistory(commit.oid.clone(), path.clone(), 0).intent(),
                );
                if !tab.details.as_ref().is_some_and(|details| {
                    details
                        .changes
                        .iter()
                        .any(|file| file.path == *path && file.status == "D")
                }) {
                    push(
                        "Actions",
                        Icon::Code,
                        "Blame file…".into(),
                        None,
                        power::Load::blame(commit.oid.clone(), path.clone()).intent(),
                    );
                }
            }
        }
        if tab.view == View::Changes
            && let Some((path, _)) = &tab.file
            && !tab.info.bare
            && tab.status.files.iter().any(|f| f.path == *path && f.worktree != "D")
        {
            push(
                "Actions",
                Icon::Code,
                "Blame working copy…".into(),
                None,
                power::Load::blame(String::new(), path.clone()).intent(),
            );
            if crate::git::validate_oid(&tab.status.head).is_ok() {
                push(
                    "Actions",
                    Icon::History,
                    "File history…".into(),
                    None,
                    power::Load::FileHistory(tab.status.head.clone(), path.clone(), 0).intent(),
                );
            }
        }
        push(
            "Actions",
            Icon::History,
            "Filter history…".into(),
            None,
            power::Dialog::Filter(tab.history_query.clone()).intent(),
        );
        if !tab.history_query.is_empty() {
            push(
                "Actions",
                Icon::History,
                "Clear history filters".into(),
                None,
                Intent::SetHistoryQuery(Default::default()),
            );
        }
        if can {
            push(
                "Actions",
                Icon::History,
                "Undo last commit, reset or branch deletion…".into(),
                Some((format!("{cmd} Z"), false)),
                Intent::Undo,
            );
        }
        if !tab.info.bare {
            push(
                "Actions",
                Icon::Branch,
                "Recovery history…".into(),
                None,
                Intent::Reflog,
            );
        }
        if can && !tab.info.bare {
            let flow = super::flow::Dialog::init;
            match &tab.flow.config {
                None => push(
                    "Git Flow",
                    Icon::Branch,
                    "Initialize Git Flow…".into(),
                    None,
                    flow(tab).intent(),
                ),
                Some(_) => {
                    for kind in crate::model::FlowKind::ALL {
                        push(
                            "Git Flow",
                            Icon::Plus,
                            format!("Start {}…", kind.name()),
                            None,
                            super::flow::Dialog::start(kind).intent(),
                        );
                    }
                    if let Some((kind, name)) = tab.current_flow_branch()
                        && kind.finishes()
                    {
                        push(
                            "Git Flow",
                            Icon::Branch,
                            format!("Finish {}", tab.status.branch),
                            None,
                            super::flow::Dialog::finish(tab, kind, name).intent(),
                        );
                    }
                    push(
                        "Git Flow",
                        Icon::Branch,
                        "Git Flow settings…".into(),
                        None,
                        flow(tab).intent(),
                    );
                }
            }
            if tab.flow.pending.is_some() {
                push(
                    "Git Flow",
                    Icon::Branch,
                    "Continue Git Flow finish…".into(),
                    None,
                    Intent::Integrate,
                );
            }
        }
        if !tab.info.bare {
            push(
                "Actions",
                Icon::Changes,
                "Go to local changes".into(),
                None,
                Intent::SetView(View::Changes),
            );
        }
        push(
            "Actions",
            Icon::History,
            "Go to history".into(),
            None,
            Intent::SetView(View::History),
        );
        if tab.file.is_some() {
            for (label, intent) in [
                ("Show unified diff", Intent::SetLayout(super::diff::Layout::Unified)),
                ("Show split diff", Intent::SetLayout(super::diff::Layout::Split)),
                (
                    if tab.source_mode {
                        "Show diff"
                    } else {
                        "View file source"
                    },
                    Intent::SetSource(!tab.source_mode),
                ),
            ] {
                push("Actions", Icon::Code, label.into(), None, intent);
            }
            if !tab.source_mode {
                let ignored = app.prefs.diff.ignore_whitespace;
                let options = crate::model::DiffOptions {
                    ignore_whitespace: !ignored,
                    ..app.prefs.diff
                };
                push(
                    "Actions",
                    Icon::Code,
                    if ignored {
                        "Show whitespace changes in diffs"
                    } else {
                        "Ignore whitespace in diffs"
                    }
                    .into(),
                    None,
                    Intent::SetDiffOptions(options, None),
                );
            }
            push(
                "Actions",
                Icon::Search,
                "Find in diff".into(),
                Some((format!("{cmd} F"), false)),
                Intent::FindInDiff,
            );
        }
        if tab.can_write() {
            push(
                "Actions",
                Icon::Terminal,
                "Toggle terminal".into(),
                Some((format!("{cmd} `"), false)),
                Intent::ToggleTerminal,
            );
            push(
                "Actions",
                Icon::External,
                "Open external terminal".into(),
                None,
                Intent::External(false, None),
            );
            push(
                "Actions",
                Icon::Code,
                "Open repository in editor".into(),
                None,
                Intent::External(true, None),
            );
        }
        push(
            "Actions",
            Icon::Shield,
            if tab.info.trusted {
                "Revoke trust (inspection mode)".into()
            } else {
                "Trust this repository".into()
            },
            None,
            Intent::Trust(!tab.info.trusted),
        );
        push(
            "Actions",
            Icon::Fetch,
            "Refresh".into(),
            Some(("F5".into(), false)),
            Intent::Refresh,
        );
    }
    if scope == Scope::All {
        push(
            "Actions",
            if app.t.dark { Icon::Sun } else { Icon::Moon },
            "Toggle theme".into(),
            None,
            Intent::ToggleTheme,
        );
        push(
            "Actions",
            Icon::Settings,
            "Preferences".into(),
            Some((format!("{cmd} ,"), false)),
            Intent::Settings,
        );
        push("Help", Icon::Down, "Check for updates…".into(), None, Intent::Updates);
        push(
            "Help",
            Icon::Code,
            "Copy diagnostics".into(),
            None,
            Intent::CopyDiagnostics,
        );
        push(
            "Help",
            Icon::Folder,
            "Open log folder".into(),
            None,
            Intent::OpenLogFolder,
        );
    }
    if let Some(tab) = tab {
        if scope == Scope::Branches && can {
            push(
                "Branches",
                Icon::Plus,
                "Create branch…".into(),
                None,
                Intent::BranchDialog("create", String::new(), String::new()),
            );
        }
        for r in tab.refs.iter().filter(|r| r.kind == "local") {
            push(
                "Branches",
                Icon::Branch,
                r.name.clone(),
                r.current.then(|| ("current".into(), false)),
                if r.current {
                    Intent::SetView(View::History)
                } else {
                    Intent::Switch(r.name.clone())
                },
            );
        }
        if (scope == Scope::Branches || !q.is_empty()) && can {
            for r in &tab.refs {
                if let Some((_, local)) = tab.remote_branch(r) {
                    push(
                        "Remote branches",
                        Icon::Clone,
                        format!("Check out {}", r.name),
                        None,
                        tab.tracking_checkout(r, local),
                    );
                }
            }
        }
    }
    if scope == Scope::All {
        let cmd_o = format!("{cmd} O");
        push(
            "Repositories",
            Icon::Folder,
            "Open repository…".into(),
            Some((cmd_o, false)),
            Intent::OpenDialog,
        );
        push(
            "Repositories",
            Icon::Clone,
            "Clone repository…".into(),
            None,
            Intent::CloneDialog,
        );
        for (i, t) in app.tabs.iter().enumerate() {
            if app.active != Some(i) {
                push(
                    "Repositories",
                    Icon::Folder,
                    format!("Switch to {}", t.info.name),
                    None,
                    Intent::Activate(i),
                );
            }
        }
        for path in &app.recent {
            if !app.tabs.iter().any(|t| &t.info.path == path) {
                let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
                push(
                    "Repositories",
                    Icon::Folder,
                    format!("Open {name}"),
                    Some((path.clone(), false)),
                    Intent::OpenPath(path.clone()),
                );
            }
        }
    }
    let mut list: Vec<Item> = list
        .into_iter()
        .filter(|i| q.is_empty() || i.label.to_lowercase().contains(&q))
        .collect();
    if scope == Scope::All
        && !q.is_empty()
        && let Some(tab) = tab
    {
        let hits = tab
            .commits
            .iter()
            .enumerate()
            .filter(|(_, c)| c.subject.to_lowercase().contains(&q) || c.oid.starts_with(&q))
            .take(6);
        for (i, c) in hits {
            list.push(Item {
                group: "Commits",
                icon: Icon::History,
                label: c.subject.clone(),
                hint: Some((c.oid[..7.min(c.oid.len())].to_owned(), true)),
                intent: Intent::Select(i),
            });
        }
    }
    list
}

fn palette(app: &mut App, ctx: &egui::Context, t: &Theme, mut p: Palette) {
    let list = items(app, p.scope, &p.query);
    let mut chosen: Option<usize> = None;
    let mut close = false;
    let mut moved = false;
    ctx.input_mut(|i| {
        if i.consume_key(Modifiers::NONE, Key::ArrowDown) && !list.is_empty() {
            p.index = (p.index + 1) % list.len();
            moved = true;
        }
        if i.consume_key(Modifiers::NONE, Key::ArrowUp) && !list.is_empty() {
            p.index = (p.index + list.len() - 1) % list.len();
            moved = true;
        }
        if i.consume_key(Modifiers::NONE, Key::Enter) && !list.is_empty() {
            chosen = Some(p.index.min(list.len() - 1));
        }
    });
    p.index = p.index.min(list.len().saturating_sub(1));
    let screen = ctx.content_rect();
    let compact = screen.width() <= super::views::COMPACT_BREAKPOINT;
    let width = if compact {
        screen.width()
    } else {
        560.0_f32.min(screen.width() - 32.0)
    };
    let row_h = if compact { 40.0 } else { 28.0 };
    let corners = if compact {
        egui::CornerRadius {
            nw: 16,
            ne: 16,
            sw: 0,
            se: 0,
        }
    } else {
        egui::CornerRadius::same(16)
    };
    let (anchor, offset) = if compact {
        (Align2::CENTER_BOTTOM, Vec2::ZERO)
    } else {
        (Align2::CENTER_TOP, vec2(0.0, screen.height() * 0.14))
    };
    let area = egui::Modal::default_area(Id::unique("palette"))
        .anchor(anchor, offset)
        .fade_in(false);
    let response = egui::Modal::new(Id::unique("palette"))
        .area(area)
        .backdrop_color(t.scrim)
        .frame(egui::Frame::NONE)
        .show(ctx, |ui| {
            let background = ui.painter().add(egui::Shape::Noop);
            let rect = ui
                .scope(|ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    // Query row
                    let (q, _) = ui.allocate_exact_size(vec2(width, 46.0), Sense::hover());
                    icons::paint(
                        ui.painter(),
                        Rect::from_min_size(pos2(q.left() + 16.0, q.center().y - 8.0), Vec2::splat(16.0)),
                        Icon::Search,
                        t.text3,
                    );
                    let kw = widgets::kbd_width(ui, "Esc");
                    widgets::paint_kbd(ui.painter(), t, pos2(q.right() - 16.0 - kw, q.center().y), "Esc", false);
                    let input =
                        Rect::from_min_max(pos2(q.left() + 42.0, q.top()), pos2(q.right() - 24.0 - kw, q.bottom()));
                    let mut c = ui.new_child(
                        UiBuilder::new()
                            .max_rect(input)
                            .layout(egui::Layout::left_to_right(Align::Center)),
                    );
                    let hint = if p.scope == Scope::Branches {
                        "Switch to a branch"
                    } else {
                        "Search commits, branches, actions"
                    };
                    let edit = c.add_sized(
                        input.size(),
                        egui::TextEdit::singleline(&mut p.query)
                            .id(Id::unique("palette-query"))
                            .frame(egui::Frame::NONE)
                            .font(theme::sans(12.5))
                            .text_color(t.text1)
                            .align(Align2::LEFT_CENTER)
                            .margin(egui::Margin::ZERO)
                            .hint_text(egui::RichText::new(hint).font(theme::sans(12.5)).color(t.text3))
                            .desired_width(input.width()),
                    );
                    if std::mem::take(&mut p.focus) {
                        edit.request_focus();
                    }
                    if edit.changed() {
                        p.index = 0;
                    }
                    // Results
                    if list.is_empty() {
                        let (r, _) = ui.allocate_exact_size(vec2(width, 72.0), Sense::hover());
                        let message = widgets::elided(
                            ui.painter(),
                            &format!("No matches for “{}”", p.query.trim()),
                            theme::sans(11.5),
                            t.text3,
                            width - 24.0,
                        );
                        ui.painter().galley(r.center() - message.size() / 2.0, message, t.text3);
                        return;
                    }
                    let rows: f32 = {
                        let mut h = 0.0;
                        let mut g = "";
                        for item in &list {
                            if item.group != g {
                                g = item.group;
                                h += 27.0;
                            }
                            h += row_h;
                        }
                        h
                    };
                    let max_h = 380.0_f32.min(screen.height() * 0.5) - 8.0;
                    egui::ScrollArea::vertical()
                        .max_height(max_h.min(rows))
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            let inner_w = width - 16.0;
                            let mut group = "";
                            for (k, item) in list.iter().enumerate() {
                                if item.group != group {
                                    group = item.group;
                                    let (r, _) = ui.allocate_exact_size(vec2(width, 27.0), Sense::hover());
                                    ui.painter().text(
                                        pos2(r.left() + 18.0, r.bottom() - 6.0),
                                        Align2::LEFT_BOTTOM,
                                        group,
                                        theme::medium(10.0),
                                        t.text3,
                                    );
                                }
                                let (row, _) = ui.allocate_exact_size(vec2(width, row_h), Sense::hover());
                                let r = Rect::from_min_size(pos2(row.left() + 8.0, row.top()), vec2(inner_w, row_h));
                                let response = ui.interact(r, Id::unique(("palette-item", k)), Sense::click());
                                if response.hovered() && ui.input(|i| i.pointer.delta() != Vec2::ZERO) {
                                    p.index = k;
                                }
                                let selected = k == p.index;
                                if selected {
                                    ui.painter().rect_filled(r, 8, t.accent_tint);
                                    if moved {
                                        ui.scroll_to_rect(r, None);
                                    }
                                }
                                icons::paint(
                                    ui.painter(),
                                    Rect::from_min_size(pos2(r.left() + 10.0, r.center().y - 7.0), Vec2::splat(14.0)),
                                    item.icon,
                                    if selected { t.accent_text } else { t.text2 },
                                );
                                let mut right = r.right() - 10.0;
                                if let Some((hint, mono)) = &item.hint {
                                    if *mono || hint.len() > 12 {
                                        let g = widgets::elided(
                                            ui.painter(),
                                            hint,
                                            if *mono { theme::mono(10.5) } else { theme::sans(10.5) },
                                            t.text3,
                                            220.0,
                                        );
                                        right -= g.size().x;
                                        ui.painter()
                                            .galley(pos2(right, r.center().y - g.size().y / 2.0), g, t.text3);
                                    } else {
                                        let w = widgets::kbd_width(ui, hint);
                                        right -= w;
                                        widgets::paint_kbd(ui.painter(), t, pos2(right, r.center().y), hint, false);
                                    }
                                    right -= 10.0;
                                }
                                let g = widgets::elided(
                                    ui.painter(),
                                    &item.label,
                                    theme::sans(11.5),
                                    t.text1,
                                    right - r.left() - 34.0,
                                );
                                ui.painter()
                                    .galley(pos2(r.left() + 34.0, r.center().y - g.size().y / 2.0), g, t.text1);
                                if response.clicked() {
                                    chosen = Some(k);
                                }
                            }
                        });
                    ui.add_space(8.0);
                })
                .response
                .rect;
            let [near, far] = t.shadows(3);
            ui.painter().set(
                background,
                egui::Shape::Vec(vec![
                    near.as_shape(rect, corners).into(),
                    far.as_shape(rect, corners).into(),
                    egui::Shape::rect_filled(rect, corners, t.surface2),
                ]),
            );
            t.surface_highlight(ui.painter(), rect, corners, 3);
        });
    if response.should_close() {
        close = true;
    }
    // Keep the selected row visible when moving with the keyboard.
    if let Some(k) = chosen {
        let intent = list.into_iter().nth(k).map(|i| i.intent);
        if let Some(intent) = intent {
            if let Intent::Select(_) = intent {
                app.intents.push(Intent::SetView(View::History));
            }
            app.intents.push(intent);
        }
        return;
    }
    if !close {
        app.overlay = Overlay::Palette(p);
    }
}

// ── Dialogs ──────────────────────────────────────────────────────────

/// Chooser behind the tab bar's + button: open a folder, clone a URL, initialize a new
/// repository, or reopen a recent one that isn't already in a tab.
fn add_repository_dialog(app: &mut App, ctx: &egui::Context, t: &Theme) {
    let mut chosen: Option<Intent> = None;
    let mut close = false;
    let recent: Vec<String> = app
        .recent
        .iter()
        .filter(|path| !app.tabs.iter().any(|tab| &tab.info.path == *path))
        .take(5)
        .cloned()
        .collect();
    let cmd_o = if cfg!(target_os = "macos") { "⌘ O" } else { "Ctrl O" };
    let can_init = app.busy.is_none();
    let dismissed = dialog(ctx, t, "add-repository", "", 440.0, |ui| {
        close = hero(
            ui,
            t,
            Icon::Plus,
            "Add a repository",
            "Open one from disk, clone it from a remote, or start a new one.",
        );
        let options = [
            (
                Icon::Folder,
                "Open repository…",
                "Choose a folder that contains a Git repository",
                Some(cmd_o),
                true,
                Intent::OpenDialog,
            ),
            (
                Icon::Clone,
                "Clone repository…",
                "Copy a remote repository to this computer",
                None,
                true,
                Intent::CloneDialog,
            ),
            (
                Icon::Plus,
                "Initialize repository…",
                "Turn a folder into a new, empty repository",
                None,
                can_init,
                Intent::Init,
            ),
        ];
        for (i, (icon, title, subtitle, hint, enabled, intent)) in options.into_iter().enumerate() {
            if option_row(ui, t, ("add-repo", i), icon, title, subtitle, hint, enabled) {
                chosen = Some(intent);
            }
        }
        if !recent.is_empty() {
            ui.add_space(8.0);
            label(ui, t, "Recent");
            for path in &recent {
                let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
                if option_row(ui, t, ("add-repo-recent", path), Icon::Folder, name, path, None, true) {
                    chosen = Some(Intent::OpenPath(path.clone()));
                }
            }
        }
    });
    match chosen {
        Some(intent) => app.intents.push(intent),
        None if close || dismissed => {}
        None => app.overlay = Overlay::AddRepository,
    }
}

/// One clickable choice: an icon, a title over a muted subtitle, and a key hint or a
/// chevron on the right. Returns true when clicked.
#[allow(clippy::too_many_arguments)]
fn option_row(
    ui: &mut Ui,
    t: &Theme,
    id: impl std::hash::Hash + std::fmt::Debug,
    icon: Icon,
    title: &str,
    subtitle: &str,
    hint: Option<&str>,
    enabled: bool,
) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::hover());
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let response = ui.interact(r, Id::unique(id), sense);
    if enabled {
        widgets::row_bg(ui, t, r, &response, false, Color32::TRANSPARENT);
    }
    let painter = ui.painter();
    let (fg, sub) = if enabled {
        (t.text1, t.text3)
    } else {
        (t.text3, t.text3)
    };
    icons::paint(
        painter,
        Rect::from_min_size(pos2(r.left() + 12.0, r.center().y - 8.0), Vec2::splat(16.0)),
        icon,
        if enabled { t.accent_text } else { t.text3 },
    );
    let right = match hint {
        Some(hint) => {
            let g = painter.layout_no_wrap(hint.to_owned(), theme::sans(10.5), t.text3);
            let w = g.size().x;
            painter.galley(pos2(r.right() - 12.0 - w, r.center().y - g.size().y / 2.0), g, t.text3);
            r.right() - 24.0 - w
        }
        None => {
            icons::paint(
                painter,
                Rect::from_min_size(pos2(r.right() - 26.0, r.center().y - 7.0), Vec2::splat(14.0)),
                Icon::ChevRight,
                t.text3,
            );
            r.right() - 34.0
        }
    };
    let text_w = (right - (r.left() + 40.0)).max(0.0);
    let g = widgets::elided(painter, title, theme::medium(11.5), fg, text_w);
    painter.galley(pos2(r.left() + 40.0, r.top() + 8.0), g, fg);
    let g = widgets::elided(painter, subtitle, theme::sans(10.5), sub, text_w);
    painter.galley(pos2(r.left() + 40.0, r.top() + 26.0), g, sub);
    response.clicked()
}

fn clone_dialog(app: &mut App, ctx: &egui::Context, t: &Theme, mut f: CloneForm) {
    let mut result = None;
    let mut browse = false;
    let closed = dialog(ctx, t, "clone", "Clone repository", 460.0, |ui| {
        let w = ui.available_width();
        label(ui, t, "Repository URL");
        let before = f.url.clone();
        let r = widgets::field(
            ui,
            t,
            Id::unique("clone-url"),
            &mut f.url,
            "https://github.com/owner/repo.git",
            None,
            w,
            30.0,
            false,
        );
        if std::mem::take(&mut f.focus) {
            r.request_focus();
        }
        if f.url != before && !f.name_edited {
            f.name = f
                .url
                .trim_end_matches('/')
                .rsplit(['/', ':'])
                .next()
                .unwrap_or("")
                .trim_end_matches(".git")
                .to_owned();
        }
        label(ui, t, "Parent folder");
        ui.horizontal(|ui| {
            widgets::field(
                ui,
                t,
                Id::unique("clone-parent"),
                &mut f.parent,
                "",
                Some(Icon::Folder),
                w - 88.0,
                30.0,
                false,
            );
            if Button::new("Browse…").show(ui, t).clicked() {
                browse = true;
            }
        });
        label(ui, t, "Folder name");
        let before = f.name.clone();
        widgets::field(
            ui,
            t,
            Id::unique("clone-name"),
            &mut f.name,
            "repo",
            None,
            w,
            30.0,
            false,
        );
        if f.name != before {
            f.name_edited = true;
        }
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(
                "Submodules are not cloned. The new repository opens in inspection mode until you trust it.",
            )
            .font(theme::sans(10.5))
            .color(t.text3),
        );
        let ready =
            !f.url.trim().is_empty() && !f.parent.trim().is_empty() && !f.name.trim().is_empty() && app.busy.is_none();
        result = buttons(ui, t, "Cancel", "Clone", ready, false);
    });
    if browse
        && let Some(folder) = rfd::FileDialog::new()
            .set_title("Choose the parent folder")
            .pick_folder()
    {
        f.parent = folder.to_string_lossy().into_owned();
    }
    match result {
        Some(true) => {
            let destination = std::path::Path::new(f.parent.trim()).join(f.name.trim());
            app.clone_repo(f.url.trim().to_owned(), destination.to_string_lossy().into_owned());
        }
        Some(false) => {}
        None if closed => {}
        None => app.overlay = Overlay::Clone(f),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    Appearance,
    General,
    Tools,
    Updates,
}
impl SettingsTab {
    const ALL: [Self; 4] = [Self::Appearance, Self::General, Self::Tools, Self::Updates];
    fn title(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::General => "General",
            Self::Tools => "Git & tools",
            Self::Updates => "Updates",
        }
    }
    fn icon(self) -> Icon {
        match self {
            Self::Appearance => Icon::Sun,
            Self::General => Icon::Settings,
            Self::Tools => Icon::Branch,
            Self::Updates => Icon::Cloud,
        }
    }
}

fn settings_dialog(app: &mut App, ctx: &egui::Context, t: &Theme, mut p: Box<Preferences>) {
    let mut result = None;
    let mut git_settings = false;
    let mut check_now = false;
    let mut open_update = false;
    // The open tab lives in egui memory: it survives frames and reopening the dialog
    // during this session, but is not a preference.
    let tab_id = Id::unique("settings-tab");
    let mut tab = ctx
        .data(|d| d.get_temp::<SettingsTab>(tab_id))
        .unwrap_or(SettingsTab::Appearance);
    let closed = dialog(ctx, t, "settings", "Preferences", 760.0, |ui| {
        let nav_w = 176.0;
        let gap = 20.0;
        let content_w = (ui.available_width() - nav_w - gap).max(240.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            // Tab list on the left.
            ui.allocate_ui_with_layout(vec2(nav_w, 0.0), egui::Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for item in SettingsTab::ALL {
                    let (r, response) = ui.allocate_exact_size(vec2(nav_w, 30.0), Sense::click());
                    let current = item == tab;
                    widgets::row_bg(ui, t, r, &response, current, t.accent_tint);
                    let fg = if current {
                        t.accent_text
                    } else if response.hovered() {
                        t.text1
                    } else {
                        t.text2
                    };
                    icons::paint(
                        ui.painter(),
                        Rect::from_min_size(pos2(r.left() + 10.0, r.center().y - 7.0), Vec2::splat(14.0)),
                        item.icon(),
                        if current { t.accent } else { fg },
                    );
                    ui.painter().text(
                        pos2(r.left() + 34.0, r.center().y),
                        Align2::LEFT_CENTER,
                        item.title(),
                        theme::medium(12.0),
                        fg,
                    );
                    if response.clicked() {
                        tab = item;
                    }
                }
            });
            ui.add_space(gap);
            // The selected tab's settings. A minimum height keeps the sheet from
            // jumping as tabs change.
            ui.allocate_ui_with_layout(vec2(content_w, 0.0), egui::Layout::top_down(Align::Min), |ui| {
                ui.set_width(content_w);
                ui.set_min_height(340.0);
                ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                let w = content_w;
                let row = |ui: &mut Ui, text: &str, add: &mut dyn FnMut(&mut Ui)| {
                    ui.allocate_ui_with_layout(vec2(w, 30.0), egui::Layout::left_to_right(Align::Center), |ui| {
                        ui.label(egui::RichText::new(text).color(t.text1));
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| add(ui));
                    });
                };
                ui.label(
                    egui::RichText::new(tab.title())
                        .font(theme::semibold(13.0))
                        .color(t.text1),
                );
                ui.add_space(4.0);
                match tab {
                    SettingsTab::Appearance => {
                        let theme_index = ["system", "light", "dark"]
                            .iter()
                            .position(|v| *v == p.theme)
                            .unwrap_or(0);
                        row(ui, "Theme", &mut |ui| {
                            if let Some(i) = widgets::segmented(
                                ui,
                                t,
                                Id::unique("pref-theme"),
                                &["System", "Light", "Dark"],
                                theme_index,
                            ) {
                                p.theme = ["system", "light", "dark"][i].into();
                            }
                        });
                        let density = usize::from(p.density == "comfortable");
                        row(ui, "Density", &mut |ui| {
                            if let Some(i) = widgets::segmented(
                                ui,
                                t,
                                Id::unique("pref-density"),
                                &["Compact", "Comfortable"],
                                density,
                            ) {
                                p.density = ["compact", "comfortable"][i].into();
                            }
                        });
                        let layout = usize::from(p.diff_layout == "split");
                        row(ui, "Diff layout", &mut |ui| {
                            if let Some(i) =
                                widgets::segmented(ui, t, Id::unique("pref-layout"), &["Unified", "Split"], layout)
                            {
                                p.diff_layout = ["unified", "split"][i].into();
                            }
                        });
                        row(ui, "Interface size", &mut |ui| {
                            widgets::slider(ui, t, Id::unique("pref-size"), &mut p.font_size, 10, 20, 160.0);
                            ui.add_space(10.0);
                            ui.label(egui::RichText::new(format!("{} px", p.font_size)).color(t.text2));
                        });
                        ui.add_space(4.0);
                        widgets::check(ui, t, &mut p.avatars, "Show author pictures from Gravatar and GitHub")
                            .on_hover_text("Sends a SHA-256 hash of each author's email address to gravatar.com.");
                    }
                    SettingsTab::General => {
                        row(ui, "Auto-fetch active repository", &mut |ui| {
                            ui.add(
                                egui::DragValue::new(&mut p.auto_fetch_minutes)
                                    .range(0..=1440)
                                    .suffix(" min"),
                            )
                            .on_hover_text("Set to 0 to turn off auto-fetch.");
                            if p.auto_fetch_minutes == 0 {
                                ui.label("Off");
                            }
                        });
                        let file_manager = if cfg!(windows) {
                            "Explorer"
                        } else if cfg!(target_os = "macos") {
                            "Finder"
                        } else {
                            "the file manager"
                        };
                        ui.add_space(4.0);
                        widgets::check(
                            ui,
                            t,
                            &mut p.open_in_file_manager,
                            &format!("Show “{}” in {file_manager}", crate::shell::MENU_LABEL),
                        );
                        if !p.hidden_warnings.is_empty() {
                            ui.add_space(8.0);
                            if Button::new(&format!(
                                "Show {} hidden notice{} again",
                                p.hidden_warnings.len(),
                                if p.hidden_warnings.len() == 1 { "" } else { "s" }
                            ))
                            .small()
                            .show(ui, t)
                            .clicked()
                            {
                                p.hidden_warnings.clear();
                            }
                        }
                    }
                    SettingsTab::Tools => {
                        label(ui, t, "Git executable");
                        widgets::field(
                            ui,
                            t,
                            Id::unique("pref-git"),
                            &mut p.git_path,
                            "git",
                            None,
                            w,
                            30.0,
                            false,
                        );
                        if !app.git_version.is_empty() {
                            ui.label(
                                egui::RichText::new(app.git_version.as_str())
                                    .font(theme::sans(10.5))
                                    .color(t.text3),
                            );
                        }
                        label(
                            ui,
                            t,
                            "Shell executable (blank: Git Bash / PowerShell on Windows, $SHELL elsewhere)",
                        );
                        widgets::field(ui, t, Id::unique("pref-shell"), &mut p.shell, "", None, w, 30.0, false);
                        label(ui, t, "Editor executable");
                        widgets::field(
                            ui,
                            t,
                            Id::unique("pref-editor"),
                            &mut p.editor,
                            "e.g. code",
                            None,
                            w,
                            30.0,
                            false,
                        );
                        ui.add_space(10.0);
                        git_settings = Button::new("Git settings…").show(ui, t).clicked();
                    }
                    SettingsTab::Updates => {
                        row(ui, "Version", &mut |ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} · {}",
                                    crate::updater::CURRENT,
                                    crate::updater::install_kind().describe()
                                ))
                                .color(t.text2),
                            );
                        });
                        open_update = super::updates::status(app, ui, t);
                        row(ui, "Channel", &mut |ui| {
                            use crate::updater::Channel;
                            widgets::choice(
                                ui,
                                t,
                                Id::unique("pref-channel"),
                                &mut p.updates.channel,
                                &[(Channel::Stable, "Stable"), (Channel::Prerelease, "Pre-release")],
                            );
                        });
                        row(ui, "When an update is found", &mut |ui| {
                            use crate::updater::Mode;
                            widgets::choice(
                                ui,
                                t,
                                Id::unique("pref-update-mode"),
                                &mut p.updates.mode,
                                &[(Mode::Notify, "Notify me"), (Mode::Download, "Download it")],
                            );
                        });
                        row(ui, "Check every", &mut |ui| {
                            ui.add(
                                egui::DragValue::new(&mut p.updates.interval_hours)
                                    .range(0..=720)
                                    .suffix(" h"),
                            )
                            .on_hover_text("Set to 0 to check only when asked.");
                            if p.updates.interval_hours == 0 {
                                ui.label("Manual");
                            }
                        });
                        if !p.updates.skipped.is_empty() {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(format!("Skipping version {}", p.updates.skipped))
                                        .color(t.text2),
                                );
                                if Button::new("Stop skipping").small().show(ui, t).clicked() {
                                    p.updates.skipped.clear();
                                }
                            });
                        }
                        ui.add_space(4.0);
                        if Button::new("Check for updates now").small().show(ui, t).clicked() {
                            check_now = true;
                        }
                    }
                }
            });
        });
        result = buttons(ui, t, "Cancel", "Save", !p.git_path.trim().is_empty(), false);
    });
    ctx.data_mut(|d| d.insert_temp(tab_id, tab));
    if git_settings {
        app.overlay = Overlay::GitSettings(Box::new(super::git_settings::Form::new(*p)));
        return;
    }
    if check_now {
        // Check from here, so unsaved preferences stay open.
        app.start_update_check(true, false);
    }
    if open_update {
        app.overlay = Overlay::Update;
        return;
    }
    match result {
        Some(true) => {
            let reload = p.git_path != app.prefs.git_path;
            // Sidebar sections may have been toggled while the dialog was open.
            p.sidebar_sections = app.prefs.sidebar_sections.clone();
            if p.open_in_file_manager != crate::shell::enabled()
                && let Err(error) = crate::shell::set_enabled(p.open_in_file_manager)
            {
                app.fail(error);
            }
            if app.save_preferences(*p) {
                app.sync_theme(ctx);
                if reload {
                    app.runner.request(
                        super::Tag::Bootstrap,
                        crate::model::Request::Bootstrap,
                        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
                        |v| Ok(super::Payload::Bootstrap(Box::new(super::backend::decode(v)?))),
                    );
                }
            }
        }
        Some(false) => {}
        None if closed => {}
        None => app.overlay = Overlay::Settings(p),
    }
}

fn branch_dialog(app: &mut App, ctx: &egui::Context, t: &Theme, mut f: BranchForm) {
    let mut result = None;
    let title = match f.action {
        "create" => "Create branch",
        "recover" => "Create recovery branch",
        "rename" => "Rename branch",
        "delete" => "Delete branch",
        "track" => "Check out remote branch",
        _ => "Branch",
    };
    let closed = dialog(ctx, t, "branch", title, 420.0, |ui| {
        let w = ui.available_width();
        match f.action {
            "create" | "recover" => {
                label(ui, t, "Branch name");
                let r = widgets::field(
                    ui,
                    t,
                    Id::unique("branch-name"),
                    &mut f.name,
                    "feature/my-change",
                    None,
                    w,
                    30.0,
                    false,
                );
                if std::mem::take(&mut f.focus) {
                    r.request_focus();
                }
                let from = if f.target.is_empty() {
                    "the current commit".to_owned()
                } else {
                    format!("commit {}", &f.target[..7.min(f.target.len())])
                };
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(if f.action == "recover" {
                        format!("Starts at {from}.")
                    } else {
                        format!("Starts at {from} and switches to it.")
                    })
                    .font(theme::sans(10.5))
                    .color(t.text3),
                );
                result = buttons(ui, t, "Cancel", "Create", !f.name.trim().is_empty(), false);
            }
            "rename" => {
                label(ui, t, &format!("New name for {}", f.name));
                let r = widgets::field(
                    ui,
                    t,
                    Id::unique("branch-target"),
                    &mut f.target,
                    "",
                    None,
                    w,
                    30.0,
                    false,
                );
                if std::mem::take(&mut f.focus) {
                    r.request_focus();
                }
                result = buttons(
                    ui,
                    t,
                    "Cancel",
                    "Rename",
                    !f.target.trim().is_empty() && f.target != f.name,
                    false,
                );
            }
            "delete" => {
                ui.label(egui::RichText::new(format!("Delete the local branch {}? Only fully merged branches can be deleted; the remote is not changed.", f.name)).color(t.text2));
                ui.add_space(6.0);
                super::widgets::check(ui, t, &mut f.confirmed, "I understand");
                result = buttons(ui, t, "Cancel", "Delete", f.confirmed, true);
            }
            _ => {
                let remote = f.name.strip_prefix("refs/remotes/").unwrap_or(&f.name);
                ui.label(egui::RichText::new(format!("Check out a local branch that tracks {remote}.")).color(t.text2));
                label(ui, t, "Local branch name");
                let r = widgets::field(
                    ui,
                    t,
                    Id::unique("branch-target"),
                    &mut f.target,
                    "local-branch-name",
                    None,
                    w,
                    30.0,
                    false,
                );
                if std::mem::take(&mut f.focus) {
                    r.request_focus();
                }
                result = buttons(ui, t, "Cancel", "Check out", !f.target.trim().is_empty(), false);
            }
        }
        if ui.input(|i| i.key_pressed(Key::Enter))
            && result.is_none()
            && f.action != "delete"
            && (f.action != "track" || !f.target.trim().is_empty())
        {
            result = Some(true);
        }
    });
    match result {
        Some(true) => {
            let (name, target) = (f.name.trim().to_owned(), f.target.trim().to_owned());
            app.branch(f.action, name, target);
        }
        Some(false) => {}
        None if closed => {}
        None => app.overlay = Overlay::Branch(f),
    }
}

fn identity_dialog(app: &mut App, ctx: &egui::Context, t: &Theme, mut f: IdentityForm) {
    let mut result = None;
    let closed = dialog(ctx, t, "identity", "Set your commit identity", 420.0, |ui| {
        let w = ui.available_width();
        ui.label(
            egui::RichText::new(
                "Git needs a name and email for commits. They are saved to this repository's local config.",
            )
            .color(t.text2),
        );
        label(ui, t, "Name");
        widgets::field(
            ui,
            t,
            Id::unique("identity-name"),
            &mut f.name,
            "Ada Lovelace",
            None,
            w,
            30.0,
            false,
        );
        label(ui, t, "Email");
        widgets::field(
            ui,
            t,
            Id::unique("identity-email"),
            &mut f.email,
            "ada@example.com",
            None,
            w,
            30.0,
            false,
        );
        result = buttons(
            ui,
            t,
            "Cancel",
            "Save",
            !f.name.trim().is_empty() && f.email.contains('@'),
            false,
        );
    });
    match result {
        Some(true) => {
            if !app.set_identity(f.name.trim().to_owned(), f.email.trim().to_owned()) {
                app.overlay = Overlay::Identity(f);
            }
        }
        Some(false) => {}
        None if closed => {}
        None => app.overlay = Overlay::Identity(f),
    }
}

fn gitignore_dialog(app: &mut App, ctx: &egui::Context, t: &Theme, mut f: GitignoreForm) {
    use crate::ignore_templates::{GROUPS, TEMPLATES};
    let mut result = None;
    let title = if f.exists {
        "Add to .gitignore"
    } else {
        "Create .gitignore"
    };
    let closed = dialog(ctx, t, "gitignore", title, 520.0, |ui| {
        let w = ui.available_width();
        ui.label(
            egui::RichText::new(if f.exists {
                "Choose the languages, frameworks and tools this project uses. Their rules are appended to the root .gitignore; rules it already has are skipped."
            } else {
                "Choose the languages, frameworks and tools this project uses. Their rules are combined into a new .gitignore at the repository root."
            })
            .color(t.text2),
        );
        ui.add_space(6.0);
        let r = widgets::field(
            ui,
            t,
            Id::unique("gitignore-query"),
            &mut f.query,
            "Filter templates",
            Some(Icon::Search),
            w,
            30.0,
            false,
        );
        if std::mem::take(&mut f.focus) {
            r.request_focus();
        }
        let q = f.query.trim().to_lowercase();
        let matches = |name: &str| q.is_empty() || name.to_lowercase().contains(&q);
        ui.add_space(4.0);
        egui::ScrollArea::vertical()
            .id_salt("gitignore-templates")
            .max_height(340.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let mut any = false;
                for group in GROUPS {
                    let items: Vec<_> = TEMPLATES
                        .iter()
                        .filter(|tpl| tpl.group == group && matches(tpl.name))
                        .collect();
                    if items.is_empty() {
                        continue;
                    }
                    any = true;
                    label(ui, t, group);
                    let col_w = (ui.available_width() - 8.0) / 3.0;
                    for row in items.chunks(3) {
                        ui.horizontal(|ui| {
                            for tpl in row {
                                ui.allocate_ui(vec2(col_w, 22.0), |ui| {
                                    let mut on = f.selected.contains(&tpl.name);
                                    if widgets::check(ui, t, &mut on, tpl.name).changed() {
                                        if on {
                                            f.selected.push(tpl.name);
                                        } else {
                                            f.selected.retain(|name| *name != tpl.name);
                                        }
                                    }
                                });
                            }
                        });
                    }
                    ui.add_space(4.0);
                }
                if !any {
                    ui.label(egui::RichText::new("No templates match this filter.").color(t.text3));
                }
            });
        ui.add_space(4.0);
        let summary = if f.selected.is_empty() {
            "Nothing selected yet".to_owned()
        } else {
            f.selected.join(", ")
        };
        ui.label(egui::RichText::new(summary).font(theme::sans(10.5)).color(t.text3));
        let primary = if f.exists { "Add rules" } else { "Create .gitignore" };
        result = buttons(
            ui,
            t,
            "Cancel",
            primary,
            !f.selected.is_empty() && app.busy.is_none(),
            false,
        );
    });
    match result {
        Some(true) => app.intents.push(Intent::IgnoreTemplates(
            f.selected.iter().map(|s| (*s).to_owned()).collect(),
        )),
        Some(false) => {}
        None if closed => {}
        None => app.overlay = Overlay::Gitignore(f),
    }
}

fn error_dialog(app: &mut App, ctx: &egui::Context, t: &Theme, error: AppError) {
    let title = match error.code.as_str() {
        "sshHostKey" => "SSH host key changed",
        "diverged" => "Branches have diverged",
        "locked" => "Repository is busy",
        "trust" => "Trust required",
        "stalePatch" => "The file changed",
        "gitUnavailable" => "Git is not available",
        _ => "Could not complete the action",
    };
    let mut dismiss = false;
    let mut extra = None;
    let closed = dialog(ctx, t, "error", title, 460.0, |ui| {
        ui.horizontal_top(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
            icons::paint(ui.painter(), r, Icon::Alert, t.danger);
            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                ui.add(
                    egui::Label::new(egui::RichText::new(error.message.trim()).color(t.text2))
                        .selectable(true)
                        .wrap(),
                );
            });
        });
        let action = match error.code.as_str() {
            "identity" => Some("Set identity…"),
            "gitUnavailable" => Some("Preferences…"),
            "trust" => Some("Trust repository"),
            _ => None,
        };
        ui.add_space(12.0);
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), 30.0),
            egui::Layout::right_to_left(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if Button::new("Dismiss").primary(true).show(ui, t).clicked() {
                    dismiss = true;
                }
                if let Some(action) = action
                    && Button::new(action).show(ui, t).clicked()
                {
                    extra = Some(error.code.clone());
                }
                if Button::new("Copy").show(ui, t).clicked() {
                    ui.ctx().copy_text(error.message.clone());
                }
            },
        );
    });
    if closed || dismiss || extra.is_some() {
        app.error = None;
    }
    match extra.as_deref() {
        Some("identity") => app.overlay = Overlay::identity(),
        Some("gitUnavailable") => app.overlay = Overlay::settings(app.prefs.clone()),
        Some("trust") => app.intents.push(Intent::Trust(true)),
        _ => {}
    }
    let _ = Color32::TRANSPARENT;
}
