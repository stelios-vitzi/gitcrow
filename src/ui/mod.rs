//! Native desktop UI (egui on OpenGL). One process, no webview: the UI calls the
//! workspace directly on worker threads and repaints only on input or new data.
mod avatars;
mod backend;
mod diff;
mod flow;
mod git_settings;
mod graph;
mod highlight;
mod icons;
mod images;
mod logos;
mod overlays;
mod power;
mod terminal;
mod theme;
mod time;
mod tools;
mod tree;
mod updates;
mod views;
mod widgets;
mod workflows;

use crate::{model::*, workspace::Workspace};
use backend::{Msg, Payload, Runner, Tag, Then};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use theme::Theme;

const POLL: Duration = Duration::from_secs(4);
/// How often inactive tabs are checked for uncommitted changes.
const BACKGROUND_POLL: Duration = Duration::from_secs(20);
const PAGE: usize = 100;

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct WindowState {
    window_width: u32,
    window_height: u32,
    window_maximized: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            window_width: 1440,
            window_height: 940,
            window_maximized: false,
        }
    }
}

/// The repositories open as tabs, reopened on the next launch.
#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Session {
    open: Vec<String>,
    active: Option<String>,
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct PaneSizes {
    sidebar_width: Option<f32>,
    detail_height: Option<f32>,
    compact_detail_height: Option<f32>,
    commit_files_width: Option<f32>,
    commit_files_height: Option<f32>,
    changes_files_width: Option<f32>,
    changes_files_height: Option<f32>,
    changes_unstaged_height: Option<f32>,
    changes_composer_height: Option<f32>,
    terminal_height: Option<f32>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    History,
    Changes,
}

/// Tabs of the commit detail pane under the history graph.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DetailTab {
    Commit,
    Changes,
    Tree,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    All,
    Branches,
}

/// Folder, cursor and scroll state of a repository's file trees.
pub struct Trees {
    pub unstaged: tree::State,
    pub staged: tree::State,
    /// Files changed by the selected commit.
    pub commit: tree::State,
    /// Every file at the selected commit; folders start closed.
    pub snapshot: tree::State,
}

impl Default for Trees {
    fn default() -> Self {
        Self {
            unstaged: tree::State::default(),
            staged: tree::State::default(),
            commit: tree::State::default(),
            snapshot: tree::State::closed(),
        }
    }
}

pub struct Tab {
    pub info: Repository,
    pub status: Status,
    pub refs: Vec<GitRef>,
    pub remote_tips: HashSet<String>,
    pub remotes: Vec<String>,
    /// Remote name → host, for the provider logo next to its branches.
    pub remote_hosts: HashMap<String, String>,
    /// Uncommitted changes, kept current for background tabs too.
    pub dirty: bool,
    dirty_pending: bool,
    pub new_remote_commits: bool,
    last_fetch: Instant,
    pub stashes: Vec<RecoveryEntry>,
    pub flow: FlowStatus,
    pub commits: Vec<Commit>,
    pub times: Vec<i64>,
    pub graph: graph::Graph,
    pub has_more: bool,
    fingerprint: String,
    pub selected: Option<usize>,
    pub view: View,
    pub details: Option<backend::Details>,
    pub detail_tab: DetailTab,
    pub file: Option<(String, bool)>,
    pub doc: Option<diff::Doc>,
    pub source_mode: bool,
    pub query: String,
    pub history_anchor: Option<String>,
    pub compare_base: Option<String>,
    pub history_query: backend::HistoryQuery,
    query_changed: Option<Instant>,
    pub draft: Draft,
    draft_ready: bool,
    pub draft_dirty: Option<Instant>,
    /// The composer amends HEAD instead of creating a commit.
    pub amend: bool,
    pub loading: bool,
    pub detail_loading: bool,
    pub file_loading: bool,
    refresh_ticket: u64,
    detail_ticket: u64,
    file_ticket: u64,
    refresh_cancel: Arc<AtomicBool>,
    detail_cancel: Arc<AtomicBool>,
    file_cancel: Arc<AtomicBool>,
    pub terminal: Option<terminal::TermView>,
    pub scroll_to_selected: bool,
    pub open_groups: HashSet<String>,
    pub trees: Trees,
}

impl Tab {
    fn new(info: Repository) -> Self {
        Self {
            info,
            status: Status {
                head: String::new(),
                branch: String::new(),
                upstream: None,
                ahead: 0,
                behind: 0,
                files: Vec::new(),
                operation: None,
                operation_progress: None,
                split: None,
            },
            refs: Vec::new(),
            remote_tips: HashSet::new(),
            remotes: Vec::new(),
            remote_hosts: HashMap::new(),
            dirty: false,
            dirty_pending: false,
            new_remote_commits: false,
            last_fetch: Instant::now(),
            stashes: Vec::new(),
            flow: FlowStatus::default(),
            commits: Vec::new(),
            times: Vec::new(),
            graph: graph::layout(&[], None),
            has_more: false,
            fingerprint: String::new(),
            selected: None,
            view: View::History,
            details: None,
            detail_tab: DetailTab::Changes,
            file: None,
            doc: None,
            source_mode: false,
            query: String::new(),
            history_anchor: None,
            compare_base: None,
            history_query: Default::default(),
            query_changed: None,
            draft: Draft {
                subject: String::new(),
                body: String::new(),
            },
            draft_ready: false,
            draft_dirty: None,
            amend: false,
            loading: false,
            detail_loading: false,
            file_loading: false,
            refresh_ticket: 0,
            detail_ticket: 0,
            file_ticket: 0,
            refresh_cancel: Arc::new(AtomicBool::new(false)),
            detail_cancel: Arc::new(AtomicBool::new(false)),
            file_cancel: Arc::new(AtomicBool::new(false)),
            terminal: None,
            scroll_to_selected: false,
            open_groups: HashSet::from(["remote:origin".to_owned()]),
            trees: Trees::default(),
        }
    }
    pub fn can_write(&self) -> bool {
        self.info.trusted && !self.info.bare
    }
    /// Changes a stash without untracked files would save; these can block a switch or pull.
    pub fn has_tracked_changes(&self) -> bool {
        self.status.files.iter().any(|f| f.index != "?")
    }
    /// The Git Flow type and short name of the current branch.
    pub fn current_flow_branch(&self) -> Option<(FlowKind, &str)> {
        self.flow.config.as_ref()?.classify(&self.status.branch)
    }
    pub fn staged_files(&self) -> impl Iterator<Item = &FileChange> {
        self.status.files.iter().filter(|f| f.index != "." && f.index != "?")
    }
    pub fn unstaged_files(&self) -> impl Iterator<Item = &FileChange> {
        self.status.files.iter().filter(|f| f.worktree != "." || f.index == "?")
    }
    pub fn remote_branch<'a, 'b>(&'a self, reference: &'b GitRef) -> Option<(&'a str, &'b str)> {
        let name = reference.full_name.strip_prefix("refs/remotes/")?;
        self.remotes
            .iter()
            .filter_map(|remote| {
                let branch = name.strip_prefix(remote.as_str())?.strip_prefix('/')?;
                Some((remote.as_str(), branch))
            })
            .max_by_key(|(remote, _)| remote.len())
    }
    /// The hosting provider behind a remote, when its URL points at a recognised one.
    pub fn remote_logo(&self, remote: &str) -> Option<logos::Host> {
        self.remote_hosts
            .get(remote)
            .and_then(|host| logos::Host::from_host(host))
    }
    pub fn tracking_checkout(&self, reference: &GitRef, local: &str) -> Intent {
        let full_local = format!("refs/heads/{local}");
        if self
            .refs
            .iter()
            .any(|r| r.full_name == full_local && r.upstream_full != reference.full_name)
        {
            Intent::BranchDialog("track", reference.full_name.clone(), String::new())
        } else {
            Intent::TrackBranch(reference.full_name.clone(), local.to_owned())
        }
    }
    /// The File Tree tab lists every file at the commit instead of the changed ones.
    pub fn tree_mode(&self) -> bool {
        self.detail_tab == DetailTab::Tree
    }
    pub fn selected_commit(&self) -> Option<&Commit> {
        self.selected.and_then(|i| self.commits.get(i))
    }
    fn relayout(&mut self) {
        self.graph = graph::layout(&self.commits, self.selected);
    }
    fn cancel_reads(&mut self) {
        for flag in [&self.refresh_cancel, &self.detail_cancel, &self.file_cancel] {
            flag.store(true, Ordering::Relaxed);
        }
        self.refresh_ticket += 1;
        self.detail_ticket += 1;
        self.file_ticket += 1;
        self.loading = false;
        self.detail_loading = false;
        self.file_loading = false;
    }
}

/// Everything a view can ask for; applied after the frame's UI is built.
pub enum Intent {
    /// Show an error raised while building a dialog.
    Fail(AppError),
    OpenDialog,
    /// The tab bar's + chooser: open, clone or initialize.
    AddRepository,
    CloneDialog,
    OpenPath(String),
    Activate(usize),
    CloseTab(usize),
    SetView(View),
    /// Select a commit and scroll it into view (keyboard, jumps).
    Select(usize),
    /// Select a commit clicked in the history list, leaving the scroll position alone.
    SelectInPlace(usize),
    JumpToCommit(String),
    AllHistory,
    SetCompareBase(String),
    Power(Box<power::Dialog>),
    PowerLoad(Box<power::Load>),
    /// Open a dialog that needs no repository data first.
    Workflow(Box<workflows::Workflow>),
    /// Load repository data, then open the dialog it belongs to.
    LoadWorkflow(Box<workflows::Load>),
    SetHistoryQuery(backend::HistoryQuery),
    /// Open the stash dialog with only these paths selected (all when empty).
    StashPaths(Vec<String>),
    /// Run a mutation straight from a menu.
    Mutate(&'static str, Request, Then),
    LoadFile(String, bool),
    SetDetailTab(DetailTab),
    SetSource(bool),
    SetLayout(diff::Layout),
    /// Change the diff options and reload the diff on screen; a dialog showing a diff
    /// passes the load that reopens it.
    SetDiffOptions(DiffOptions, Option<Box<workflows::Load>>),
    FindInDiff,
    SetChangesTree(bool),
    /// Open or close a sidebar section; remembered in preferences.
    ToggleSidebarSection(&'static str),
    Stage(Vec<String>, bool),
    StageHunk(u32),
    DiscardFile(String, DiscardTarget),
    DiscardHunk(u32),
    /// Add a .gitignore rule; `true` also stops tracking the matching files.
    Ignore(String, IgnoreTarget, bool),
    /// Open the template picker (true when the repository already has a .gitignore).
    GitignoreDialog(bool),
    IgnoreTemplates(Vec<String>),
    Commit,
    /// Toggle amending HEAD from the commit composer.
    SetAmend(bool),
    BranchDialog(&'static str, String, String),
    CreateTag(String),
    DeleteTag(GitRef),
    PushTag(GitRef),
    Switch(String),
    TrackBranch(String, String),
    Checkout(String),
    Fetch,
    Pull,
    Push,
    Integrate,
    ResolveConflict(String),
    Stashes,
    Reflog,
    /// Review and undo the latest commit, amend, reset or branch deletion.
    Undo,
    Remotes,
    Init,
    Trust(bool),
    External(bool, Option<String>),
    Palette(Scope),
    Settings,
    CopyDiagnostics,
    OpenLogFolder,
    /// Open the update dialog, checking first when nothing is known yet.
    Updates,
    ToggleTheme,
    ToggleTerminal,
    Refresh,
    More,
    Copy(String, String),
    HideWarning(String),
    Sidebar(bool),
    Minimize,
    Maximize,
    Close,
}

pub struct Busy {
    label: String,
    progress: String,
    cancel: Arc<AtomicBool>,
}

pub struct Toast {
    text: String,
    at: Instant,
    /// Offers Undo while this repository's tab is active.
    undo: Option<String>,
}

impl Toast {
    /// A toast with a button stays long enough to reach it.
    fn seconds(&self) -> f32 {
        if self.undo.is_some() { 7.0 } else { 2.6 }
    }
}

pub struct App {
    runner: Runner,
    logo: Option<egui::TextureHandle>,
    vijitek_logo: Option<egui::TextureHandle>,
    /// Names of last session's tabs while they reopen, and which one was active; the
    /// repository layout is shown as a placeholder meanwhile instead of the welcome page.
    restoring: Option<(Vec<String>, Option<usize>)>,
    t: Theme,
    dark: Option<bool>,
    zoom: f32,
    prefs: Preferences,
    recent: Vec<String>,
    git_version: String,
    git_warning: Option<String>,
    tabs: Vec<Tab>,
    active: Option<usize>,
    busy: Option<Busy>,
    log: Vec<String>,
    error: Option<AppError>,
    toast: Option<Toast>,
    overlay: overlays::Overlay,
    prompt: Option<overlays::PromptState>,
    terminal_open: bool,
    panes: PaneSizes,
    panes_dirty: Option<Instant>,
    bottom_log: bool,
    sidebar_sheet: bool,
    last_poll: Instant,
    last_background_poll: Instant,
    focused: bool,
    window: WindowState,
    intents: Vec<Intent>,
    /// Keeps this window registered as the running instance.
    _instance: Option<crate::instance::Guard>,
    updates: updates::Updates,
}

pub fn run() {
    let dir = crate::data_dir();
    if let Err(error) = crate::store::adopt_old_data(&dir) {
        rfd::MessageDialog::new()
            .set_title("GitCrow")
            .set_description(format!(
                "Could not move your preferences from VijiGit, the app's old name. Close VijiGit and try again. ({error})"
            ))
            .set_level(rfd::MessageLevel::Error)
            .show();
        return;
    }
    // `gitcrow <path>` from a terminal or the file manager opens a tab in the running window.
    let target = std::env::args_os()
        .nth(1)
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_dir());
    if crate::instance::forward(&dir, target.as_deref()) {
        return;
    }
    let workspace = crate::store::private_data_dir(&dir).and_then(|()| Workspace::new(&dir.join("gitcrow.sqlite")));
    crate::log::init(&crate::log::dir());
    let workspace = match workspace {
        Ok(w) => Arc::new(w),
        Err(e) => {
            rfd::MessageDialog::new()
                .set_title("GitCrow")
                .set_description(format!("Could not open preferences: {}", e.message))
                .set_level(rfd::MessageLevel::Error)
                .show();
            return;
        }
    };
    let backup = workspace
        .store
        .lock()
        .unwrap()
        .recovery_backup()
        .map(std::path::Path::to_owned);
    if let Some(backup) = backup {
        rfd::MessageDialog::new()
            .set_title("GitCrow recovered its preferences database")
            .set_description(format!(
                "GitCrow created a new preferences database after finding corruption. The previous database is backed up at {}.",
                backup.display(),
            ))
            .set_level(rfd::MessageLevel::Warning)
            .show();
    }
    let window = workspace.store.lock().unwrap().ui_state(None, "window");
    let (window, window_error): (WindowState, _) = match window {
        Ok(state) => (state.unwrap_or_default(), None),
        Err(error) => (WindowState::default(), Some(error)),
    };
    let icon = image::load_from_memory(include_bytes!("../../assets/icons/128x128.png"))
        .ok()
        .map(|img| {
            let img = img.into_rgba8();
            let (width, height) = img.dimensions();
            egui::IconData {
                rgba: img.into_raw(),
                width,
                height,
            }
        });
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("GitCrow")
        .with_app_id("dev.gitcrow.desktop")
        .with_inner_size([
            window.window_width.clamp(480, 3840) as f32,
            window.window_height.clamp(560, 2160) as f32,
        ])
        .with_min_inner_size([480.0, 560.0])
        .with_maximized(window.window_maximized);
    if cfg!(target_os = "macos") {
        // Keep the native traffic lights; content extends under a transparent title bar.
        viewport = viewport
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false);
    } else {
        viewport = viewport.with_decorations(false);
    }
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        multisampling: 0,
        depth_buffer: 0,
        stencil_buffer: 0,
        centered: true,
        ..Default::default()
    };
    let result = eframe::run_native(
        "GitCrow",
        options,
        Box::new(move |cc| Ok(Box::new(App::new(cc, workspace, window, window_error)))),
    );
    if let Err(e) = result {
        rfd::MessageDialog::new()
            .set_title("GitCrow")
            .set_description(format!(
                "GitCrow could not start its window: {e}. OpenGL 2.0 or newer is required."
            ))
            .set_level(rfd::MessageLevel::Error)
            .show();
    }
}

impl App {
    fn new(
        cc: &eframe::CreationContext<'_>,
        workspace: Arc<Workspace>,
        window: WindowState,
        window_error: Option<AppError>,
    ) -> Self {
        let ctx = cc.egui_ctx.clone();
        ctx.set_fonts(theme::fonts());
        let texture = |name: &str, bytes: &[u8]| {
            image::load_from_memory(bytes).ok().map(|image| {
                let rgba = image.into_rgba8();
                ctx.load_texture(
                    name,
                    egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], &rgba),
                    egui::TextureOptions::LINEAR,
                )
            })
        };
        let logo = texture("gitcrow-logo", include_bytes!("../../assets/icons/logo.png"));
        let vijitek_logo = texture("vijitek-logo", include_bytes!("../../assets/icons/vijitek.png"));
        let runner = Runner::new(workspace.clone(), ctx.clone());
        install_prompt(&workspace, &runner);
        let instance = {
            let (tx, ctx) = (runner.tx.clone(), ctx.clone());
            crate::instance::listen(&crate::data_dir(), move |request| {
                if let crate::instance::Request::Open(path) = request {
                    let _ = tx.send(Msg::OpenPath(path));
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                ctx.request_repaint();
            })
        };
        let (prefs, panes) = {
            let store = workspace.store.lock().unwrap();
            (store.preferences(), store.ui_state(None, "panes"))
        };
        let (panes, panes_error) = match panes {
            Ok(state) => (state.unwrap_or_default(), None),
            Err(error) => (PaneSizes::default(), Some(error)),
        };
        let mut app = Self {
            runner,
            logo,
            vijitek_logo,
            restoring: None,
            t: Theme::light(),
            dark: None,
            zoom: 0.0,
            prefs,
            recent: Vec::new(),
            git_version: String::new(),
            git_warning: None,
            tabs: Vec::new(),
            active: None,
            busy: None,
            log: Vec::new(),
            error: window_error.or(panes_error),
            toast: None,
            overlay: overlays::Overlay::None,
            prompt: None,
            terminal_open: false,
            panes,
            panes_dirty: None,
            bottom_log: false,
            sidebar_sheet: false,
            last_poll: Instant::now(),
            last_background_poll: Instant::now(),
            focused: true,
            window,
            intents: Vec::new(),
            _instance: instance,
            updates: Default::default(),
        };
        app.sync_theme(&ctx);
        app.runner.request(
            Tag::Bootstrap,
            Request::Bootstrap,
            Arc::new(AtomicBool::new(false)),
            |v| Ok(Payload::Bootstrap(Box::new(backend::decode(v)?))),
        );
        app.restore_session();
        // `gitcrow <path>` opens that repository.
        if let Some(path) = std::env::args_os().nth(1).map(std::path::PathBuf::from)
            && path.is_dir()
        {
            app.open_path(path.to_string_lossy().into_owned());
        }
        app
    }

    fn paint_logo(&self, painter: &egui::Painter, rect: egui::Rect) {
        if let Some(logo) = &self.logo {
            painter.image(
                logo.id(),
                rect,
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                self.t.accent_text,
            );
        }
    }

    fn sync_theme(&mut self, ctx: &egui::Context) {
        let dark = match self.prefs.theme.as_str() {
            "light" => false,
            "dark" => true,
            _ => ctx.system_theme().is_none_or(|t| t == egui::Theme::Dark),
        };
        if self.dark != Some(dark) {
            self.dark = Some(dark);
            self.t = if dark { Theme::dark() } else { Theme::light() };
            theme::apply(ctx, &self.t);
        }
        let zoom = self.prefs.font_size.clamp(10, 20) as f32 / 12.0;
        if (zoom - self.zoom).abs() > f32::EPSILON {
            self.zoom = zoom;
            ctx.set_zoom_factor(zoom);
        }
    }

    pub fn tab(&self) -> Option<&Tab> {
        self.active.and_then(|i| self.tabs.get(i))
    }
    fn tab_mut(&mut self) -> Option<&mut Tab> {
        self.active.and_then(|i| self.tabs.get_mut(i))
    }
    fn tab_by_id(&mut self, id: &str) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.info.id == id)
    }

    /// Version, platform, Git and recent log lines, for pasting into a bug report.
    /// Repository paths are left out; log lines may still name files.
    fn diagnostics(&self) -> String {
        let mut text = format!(
            "GitCrow {}
Platform: {} {} ({})
Git: {}
",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            std::env::consts::FAMILY,
            if self.git_version.is_empty() {
                "not found"
            } else {
                &self.git_version
            },
        );
        if let Some(warning) = &self.git_warning {
            text.push_str(&format!(
                "Git warning: {warning}
"
            ));
        }
        let trusted = self.tabs.iter().filter(|t| t.info.trusted).count();
        text.push_str(&format!(
            "Open repositories: {} ({trusted} trusted)
Theme: {}, interface size {} px
",
            self.tabs.len(),
            self.prefs.theme,
            self.prefs.font_size
        ));
        if let Some(tab) = self.tab() {
            text.push_str(&format!(
                "Active repository: bare={} operation={}
",
                tab.info.bare,
                tab.status.operation.as_deref().unwrap_or("none")
            ));
        }
        text.push_str(
            "
Recent log:
",
        );
        text.push_str(&crate::log::tail(16 * 1024));
        text
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast {
            text: text.into(),
            at: Instant::now(),
            undo: None,
        });
    }

    fn fail(&mut self, error: AppError) {
        if error.code == "cancelled" {
            return;
        }
        crate::log::error(&format!("[{}] {}", error.code, error.message));
        if error.code == "identity" {
            self.overlay = overlays::Overlay::identity();
        }
        self.error = Some(error);
    }

    // ── Message pump ───────────────────────────────────────────────

    fn pump(&mut self) {
        while let Ok(msg) = self.runner.rx.try_recv() {
            match msg {
                Msg::Progress { text } => {
                    let line = text
                        .split(['\r', '\n'])
                        .map(str::trim)
                        .rfind(|l| !l.is_empty())
                        .unwrap_or("")
                        .to_owned();
                    if !line.is_empty() {
                        if self.log.len() >= 200 {
                            self.log.remove(0);
                        }
                        self.log.push(line.clone());
                        if let Some(busy) = &mut self.busy {
                            busy.progress = line;
                        }
                    }
                }
                Msg::Prompt { id, text, reply } => {
                    self.prompt = Some(overlays::PromptState::new(id, text, reply));
                }
                Msg::Dismiss { id } => {
                    if self.prompt.as_ref().is_some_and(|p| p.id == id) {
                        self.prompt = None;
                    }
                }
                Msg::Done { tag, result } => self.done(tag, result),
                Msg::OpenPath(path) => self.open_path(path),
            }
        }
    }

    fn done(&mut self, tag: Tag, result: Result<Payload>) {
        match tag {
            Tag::UpdateCheck { .. } | Tag::UpdateDownload | Tag::UpdateInstall => self.update_done(tag, result),
            Tag::Workflow(ticket) => {
                if matches!(self.overlay, overlays::Overlay::Workflow(workflows::Workflow::Loading(id, _)) if id == ticket)
                {
                    self.overlay = match result {
                        Ok(Payload::Workflow(workflow)) => overlays::Overlay::Workflow(*workflow),
                        Err(error) => {
                            self.fail(error);
                            overlays::Overlay::None
                        }
                        _ => overlays::Overlay::None,
                    };
                }
            }
            Tag::Bootstrap => match result {
                Ok(Payload::Bootstrap(b)) => {
                    self.prefs = b.preferences;
                    avatars::set_enabled(self.prefs.avatars);
                    self.start_updates();
                    self.recent = b.recent;
                    self.git_version = b.git_version.unwrap_or_default().trim().to_owned();
                    self.git_warning = b.git_warning;
                    if let Some(e) = b.git_error {
                        self.fail(e);
                    }
                }
                Err(e) => self.fail(e),
                _ => {}
            },
            Tag::Open => match result {
                Ok(Payload::Repo(repo)) => self.add_tab(repo),
                Err(e) => self.fail(e),
                _ => {}
            },
            Tag::Restore => {
                self.restoring = None;
                if let Ok(Payload::Restore(repos, active)) = result {
                    self.restore_tabs(repos, active);
                    self.poll_background();
                }
            }
            Tag::Refresh { repo, ticket } => {
                let Some(tab) = self.tab_by_id(&repo) else {
                    return;
                };
                if tab.refresh_ticket != ticket {
                    return;
                }
                tab.loading = false;
                match result {
                    Ok(Payload::Refresh(data)) => self.apply_refresh(&repo, *data),
                    Err(e) => self.fail(e),
                    _ => {}
                }
            }
            Tag::Dirty { repo } => {
                let active = self.tab().map(|tab| tab.info.id.clone());
                let Some(tab) = self.tab_by_id(&repo) else {
                    return;
                };
                tab.dirty_pending = false;
                // The active tab's own refresh is fresher; failures leave the last known state.
                if let Ok(Payload::Dirty(dirty)) = result
                    && active.as_deref() != Some(repo.as_str())
                {
                    tab.dirty = dirty;
                }
            }
            Tag::More { repo, ticket } => {
                let Some(tab) = self.tab_by_id(&repo) else {
                    return;
                };
                if tab.refresh_ticket != ticket {
                    return;
                }
                tab.loading = false;
                match result {
                    Ok(Payload::History(rows)) => {
                        tab.has_more = rows.len() == PAGE;
                        tab.times.extend(rows.iter().map(|c| time::parse(&c.date)));
                        tab.commits.extend(rows);
                        tab.relayout();
                    }
                    Err(e) => self.fail(e),
                    _ => {}
                }
            }
            Tag::Details { repo, ticket } => {
                let Some(tab) = self.tab_by_id(&repo) else {
                    return;
                };
                if tab.detail_ticket != ticket {
                    return;
                }
                tab.detail_loading = false;
                match result {
                    Ok(Payload::Details(details)) => {
                        let paths = details
                            .tree
                            .clone()
                            .unwrap_or_else(|| details.changes.iter().map(|c| c.path.clone()).collect());
                        let keep = tab.file.as_ref().map(|f| f.0.clone()).filter(|p| paths.contains(p));
                        tab.details = Some(*details);
                        tab.file = None;
                        tab.doc = None;
                        if let Some(path) = keep.or_else(|| paths.first().cloned()) {
                            self.load_file(path, false, false);
                        }
                    }
                    Err(e) => self.fail(e),
                    _ => {}
                }
            }
            Tag::File { repo, ticket, path } => {
                let Some(tab) = self.tab_by_id(&repo) else {
                    return;
                };
                if tab.file_ticket != ticket {
                    return;
                }
                tab.file_loading = false;
                match result {
                    Ok(Payload::Diff(diff)) => {
                        if tab.doc.as_ref().is_none_or(|d| {
                            d.fingerprint != diff.fingerprint
                                || d.source
                                || d.ignore_whitespace != diff.ignore_whitespace
                        }) {
                            tab.doc = Some(diff::Doc::from_diff(&path, *diff));
                        }
                    }
                    Ok(Payload::ImageDiff(diff, pair)) => {
                        let mut doc = diff::Doc::from_diff(&path, *diff);
                        doc.image = Some(pair);
                        tab.doc = Some(doc);
                    }
                    Ok(Payload::Source(source)) => {
                        let mut doc = diff::Doc::from_source(&path, source.text, source.binary);
                        doc.line_history = tab.view == View::History;
                        tab.doc = Some(doc);
                    }
                    Err(e) => {
                        tab.doc = None;
                        self.fail(e);
                    }
                    _ => {}
                }
            }
            Tag::DraftLoaded { repo } => {
                if let Some(tab) = self.tab_by_id(&repo) {
                    match result {
                        Ok(Payload::Draft(draft)) => {
                            tab.draft = draft;
                            tab.draft_ready = true;
                        }
                        Err(e) => {
                            tab.draft_ready = true;
                            self.fail(e);
                        }
                        _ => {}
                    }
                }
            }
            Tag::AmendMessage { repo, head } => {
                if let Some(tab) = self.tab_by_id(&repo) {
                    match result {
                        // Fill the composer only if it is still amending the same, untouched HEAD.
                        Ok(Payload::Draft(draft))
                            if tab.amend
                                && tab.status.head == head
                                && tab.draft.subject.trim().is_empty()
                                && tab.draft.body.trim().is_empty() =>
                        {
                            tab.draft = draft;
                            tab.draft_dirty = Some(Instant::now());
                        }
                        Err(e) => self.fail(e),
                        _ => {}
                    }
                }
            }
            Tag::SplitMessage { repo, oid } => {
                if let Some(tab) = self.tab_by_id(&repo)
                    && let Ok(Payload::Draft(draft)) = result
                    && tab.status.split == Some(oid)
                    && tab.draft.subject.trim().is_empty()
                    && tab.draft.body.trim().is_empty()
                {
                    tab.draft = draft;
                    tab.draft_dirty = Some(Instant::now());
                }
            }
            Tag::Trust { repo } => match result {
                Ok(Payload::Repo(info)) => {
                    if let Some(tab) = self.tab_by_id(&repo) {
                        tab.info = info;
                        if !tab.info.trusted {
                            tab.terminal = None;
                        }
                    }
                    self.refresh(true);
                    if self.repo_id().as_deref() == Some(&repo) {
                        self.details();
                    }
                }
                Err(e) => self.fail(e),
                _ => {}
            },
            Tag::Mutation {
                label,
                toast,
                undo,
                then,
            } => {
                self.busy = None;
                match result {
                    Ok(payload) => {
                        self.log.push(format!("{label} completed"));
                        crate::log::info(&format!("{label} completed"));
                        if let Some(text) = toast {
                            self.toast(text);
                            if let Some(toast) = &mut self.toast {
                                toast.undo = undo;
                            }
                        }
                        match (then, payload) {
                            (Then::Fetch { repo, automatic }, Payload::Fetched(new_commits)) => {
                                if new_commits {
                                    if let Some(tab) = self.tab_by_id(&repo) {
                                        tab.new_remote_commits = true;
                                    }
                                    self.toast("New remote commits fetched");
                                }
                                self.refresh(!automatic);
                            }
                            (Then::Activate, Payload::Repo(repo)) => self.add_tab(repo),
                            (Then::Resolve(_), _) => {
                                self.overlay = overlays::Overlay::Workflow(workflows::Workflow::integration());
                                self.refresh(true);
                            }
                            (Then::Stashes, _) => {
                                self.load_workflow(workflows::Load::Stashes(Vec::new()));
                                self.refresh(true);
                            }
                            (Then::Tool(load), payload) => {
                                let note = match payload {
                                    Payload::Text(text) => Some(text),
                                    _ => None,
                                };
                                self.load_workflow(workflows::Load::Tools(Box::new(load.noted(note))));
                                self.refresh(true);
                            }
                            (Then::Worktrees, _) => {
                                self.load_workflow(workflows::Load::Power(Box::new(power::Load::Worktrees)));
                                self.refresh(true);
                            }
                            (Then::Undone { repo }, Payload::Draft(draft)) => {
                                if let Some(tab) = self.tab_by_id(&repo)
                                    && tab.draft.subject.trim().is_empty()
                                    && tab.draft.body.trim().is_empty()
                                {
                                    tab.draft = draft;
                                    tab.draft_dirty = Some(Instant::now());
                                }
                                self.refresh(true);
                            }
                            (Then::Committed { repo, subject }, _) => {
                                if let Some(tab) = self.tab_by_id(&repo)
                                    && tab.draft.subject == subject
                                {
                                    tab.draft = Draft {
                                        subject: String::new(),
                                        body: String::new(),
                                    };
                                    // An amend leaves the saved draft in place; save the cleared one.
                                    tab.draft_dirty = tab.amend.then(Instant::now);
                                    tab.amend = false;
                                }
                                self.refresh(true);
                            }
                            _ => self.refresh(true),
                        }
                    }
                    Err(e) => {
                        self.log.push(format!("{label} failed: {}", e.message));
                        crate::log::warn(&format!("{label} failed: [{}] {}", e.code, e.message));
                        match then {
                            Then::Fetch { automatic: true, .. } => {}
                            Then::Tool(load) if e.code != "conflict" => {
                                self.fail(e);
                                if !matches!(*load, tools::Load::Patch(_)) {
                                    self.load_workflow(workflows::Load::Tools(load));
                                }
                            }
                            Then::Integration | Then::Stashes | Then::Tool(_) if e.code == "conflict" => {
                                self.toast(e.message);
                                self.overlay = overlays::Overlay::Workflow(workflows::Workflow::integration());
                            }
                            Then::Pull if e.code == "diverged" => {
                                self.toast("Branches diverged. Choose Merge or Rebase to integrate the upstream.");
                                self.overlay = overlays::Overlay::Workflow(workflows::Workflow::integration());
                            }
                            Then::Resolve(mut form) => {
                                form.error = Some(e.message);
                                self.overlay = overlays::Overlay::Workflow(workflows::Workflow::Conflict(form));
                            }
                            _ => self.fail(e),
                        }
                        self.refresh(false);
                    }
                }
            }
            Tag::Quiet => {
                if let Err(e) = result {
                    self.fail(e);
                }
            }
        }
    }

    fn apply_refresh(&mut self, repo: &str, data: backend::Refreshed) {
        let Some(tab) = self.tab_by_id(repo) else {
            return;
        };
        tab.fingerprint = backend::fingerprint(&data.status, &data.refs.refs);
        let split = data
            .status
            .split
            .clone()
            .filter(|oid| tab.status.split.as_ref() != Some(oid));
        tab.status = data.status;
        if split.is_some() {
            tab.amend = false;
        }
        tab.refs = data.refs.refs;
        tab.remote_tips = tab
            .refs
            .iter()
            .filter(|r| r.kind == "remote")
            .map(|r| r.oid.clone())
            .collect();
        tab.remotes = data.refs.remotes;
        tab.remote_hosts = data.refs.hosts;
        tab.stashes = data.stashes;
        tab.flow = data.flow;
        tab.dirty = !tab.status.files.is_empty();
        let mut reselect = None;
        if let Some(history) = data.history {
            let previous = tab.selected_commit().map(|c| c.oid.clone());
            tab.has_more = history.len() == PAGE;
            tab.times = history.iter().map(|c| time::parse(&c.date)).collect();
            tab.commits = history;
            tab.selected = previous.and_then(|oid| tab.commits.iter().position(|c| c.oid == oid));
            if tab.selected.is_none() && tab.view == View::History && !tab.commits.is_empty() {
                reselect = Some(0);
            }
            tab.relayout();
        }
        // Keep the open file current: in Local changes, follow it between staged/unstaged.
        let mut reload = None;
        if let Some((path, staged)) = tab.file.clone() {
            if tab.view == View::Changes {
                match tab.status.files.iter().find(|f| f.path == path) {
                    None => {
                        tab.file = None;
                        tab.doc = None;
                    }
                    Some(f) => {
                        let staged = if staged && (f.index == "." || f.index == "?") {
                            false
                        } else if !staged && f.worktree == "." {
                            true
                        } else {
                            staged
                        };
                        reload = Some((path, staged));
                    }
                }
            }
        } else if tab.view == View::Changes
            && let Some(first) = tab.unstaged_files().next().or(tab.status.files.first())
        {
            reload = Some((first.path.clone(), first.worktree == "."));
        }
        if let Some(index) = reselect {
            self.select(index, true);
        } else if let Some((path, staged)) = reload {
            self.load_file(path, staged, true);
        }
        if let Some(oid) = split {
            self.begin_split(repo, oid);
        }
    }

    /// A rebase paused to split `oid`: show its changes and offer its message.
    fn begin_split(&mut self, repo: &str, oid: String) {
        if self.repo_id().as_deref() == Some(repo) {
            self.set_view(View::Changes);
            self.toast(format!(
                "Splitting {}. Commit its changes in parts, then choose Review to continue.",
                &oid[..7.min(oid.len())]
            ));
        }
        self.load_message(
            Tag::SplitMessage {
                repo: repo.to_owned(),
                oid: oid.clone(),
            },
            repo.to_owned(),
            oid,
        );
    }

    // ── Actions ────────────────────────────────────────────────────

    fn add_tab(&mut self, repo: Repository) {
        self.recent.retain(|p| p != &repo.path);
        self.recent.insert(0, repo.path.clone());
        self.recent.truncate(15);
        let index = match self.tabs.iter().position(|t| t.info.id == repo.id) {
            Some(i) => i,
            None => {
                self.tabs.push(Tab::new(repo));
                self.tabs.len() - 1
            }
        };
        self.activate(index);
    }

    /// Reopens last session's tabs in the background; repositories that are gone are skipped.
    fn restore_session(&mut self) {
        let session = self
            .runner
            .workspace
            .store
            .lock()
            .unwrap()
            .ui_state::<Session>(None, "session");
        let Ok(Some(session)) = session else {
            return;
        };
        if session.open.is_empty() {
            return;
        }
        let names = session
            .open
            .iter()
            .map(|path| {
                std::path::Path::new(path)
                    .file_name()
                    .map_or_else(|| path.clone(), |name| name.to_string_lossy().into_owned())
            })
            .collect();
        let active = session
            .active
            .as_ref()
            .and_then(|a| session.open.iter().position(|p| p == a));
        self.restoring = Some((names, active));
        self.runner.spawn(
            Tag::Restore,
            Arc::new(AtomicBool::new(false)),
            false,
            Box::new(move |ws, cancel, _| {
                // Open the active repository last so it stays first in the recent list.
                let active = session.active.and_then(|a| session.open.iter().position(|p| *p == a));
                let mut order: Vec<usize> = (0..session.open.len()).filter(|i| Some(*i) != active).collect();
                order.extend(active);
                let mut opened: Vec<(usize, Repository)> = order
                    .into_iter()
                    .filter_map(|i| {
                        let path = session.open[i].clone();
                        backend::call::<Repository>(ws, Request::Open { path }, &cancel)
                            .ok()
                            .map(|repo| (i, repo))
                    })
                    .collect();
                opened.sort_by_key(|(i, _)| *i);
                let active = active
                    .and_then(|a| opened.iter().find(|(i, _)| *i == a))
                    .map(|(_, repo)| repo.id.clone());
                Ok(Payload::Restore(
                    opened.into_iter().map(|(_, repo)| repo).collect(),
                    active,
                ))
            }),
        );
    }

    fn restore_tabs(&mut self, repos: Vec<Repository>, active: Option<String>) {
        // Restored tabs go before any opened meanwhile (e.g. from the command line),
        // which keep focus.
        let restored: Vec<Tab> = repos
            .into_iter()
            .filter(|repo| !self.tabs.iter().any(|t| t.info.id == repo.id))
            .map(Tab::new)
            .collect();
        let count = restored.len();
        self.tabs.splice(0..0, restored);
        if let Some(a) = &mut self.active {
            *a += count;
            self.save_session();
            return;
        }
        let target = active
            .and_then(|id| self.tabs.iter().position(|t| t.info.id == id))
            .or((!self.tabs.is_empty()).then_some(0));
        match target {
            Some(index) => self.activate(index),
            None => self.save_session(),
        }
    }

    fn save_session(&self) {
        let session = Session {
            open: self.tabs.iter().map(|t| t.info.path.clone()).collect(),
            active: self.tab().map(|t| t.info.path.clone()),
        };
        let _ = self
            .runner
            .workspace
            .store
            .lock()
            .unwrap()
            .save_ui_state(None, "session", &session);
    }

    fn activate(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        if let Some(current) = self.active
            && current != index
        {
            self.save_draft(current);
            if let Some(tab) = self.tabs.get_mut(current) {
                tab.cancel_reads();
            }
        }
        self.active = Some(index);
        self.save_session();
        self.sidebar_sheet = false;
        let tab = &mut self.tabs[index];
        if !tab.draft_ready {
            let repo = tab.info.id.clone();
            self.runner.request(
                Tag::DraftLoaded { repo: repo.clone() },
                Request::Draft { repo, draft: None },
                Arc::new(AtomicBool::new(false)),
                |v| Ok(Payload::Draft(backend::decode(v)?)),
            );
        }
        self.refresh(true);
    }

    fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.save_draft(index);
        let mut tab = self.tabs.remove(index);
        tab.cancel_reads();
        let repo = tab.info.id.clone();
        drop(tab);
        self.runner.request(
            Tag::Quiet,
            Request::Close { repo },
            Arc::new(AtomicBool::new(false)),
            |_| Ok(Payload::Unit),
        );
        self.active = match self.active {
            Some(a) if a == index => None,
            Some(a) if a > index => Some(a - 1),
            other => other,
        };
        if self.active.is_none() && !self.tabs.is_empty() {
            self.activate(self.tabs.len() - 1);
        } else {
            self.save_session();
        }
    }

    fn save_draft(&mut self, index: usize) {
        let Some(tab) = self.tabs.get_mut(index) else {
            return;
        };
        if !tab.draft_ready {
            return;
        }
        tab.draft_dirty = None;
        self.runner.request(
            Tag::Quiet,
            Request::Draft {
                repo: tab.info.id.clone(),
                draft: Some(tab.draft.clone()),
            },
            Arc::new(AtomicBool::new(false)),
            |_| Ok(Payload::Unit),
        );
    }

    fn refresh(&mut self, include_history: bool) {
        let Some(tab) = self.tab_mut() else {
            return;
        };
        tab.refresh_cancel.store(true, Ordering::Relaxed);
        tab.refresh_cancel = Arc::new(AtomicBool::new(false));
        tab.refresh_ticket += 1;
        tab.loading = true;
        let (repo, query, previous) = (tab.info.id.clone(), tab.history_query.clone(), tab.fingerprint.clone());
        let anchor = tab.history_anchor.clone();
        let ticket = tab.refresh_ticket;
        let cancel = tab.refresh_cancel.clone();
        self.runner.spawn(
            Tag::Refresh {
                repo: repo.clone(),
                ticket,
            },
            cancel,
            false,
            Box::new(move |ws, cancel, _| {
                backend::refresh(
                    ws,
                    &repo,
                    &query,
                    anchor.as_deref(),
                    &previous,
                    include_history,
                    &cancel,
                )
                .map(|r| Payload::Refresh(Box::new(r)))
            }),
        );
        self.last_poll = Instant::now();
    }

    /// Check inactive tabs for uncommitted changes so their tab can show it.
    fn poll_background(&mut self) {
        self.last_background_poll = Instant::now();
        let active = self.active;
        for (i, tab) in self.tabs.iter_mut().enumerate() {
            if Some(i) == active || tab.dirty_pending || tab.info.bare {
                continue;
            }
            tab.dirty_pending = true;
            let repo = tab.info.id.clone();
            self.runner.request(
                Tag::Dirty { repo: repo.clone() },
                Request::Status { repo },
                Arc::new(AtomicBool::new(false)),
                |v| Ok(Payload::Dirty(!backend::decode::<Status>(v)?.files.is_empty())),
            );
        }
    }

    fn more(&mut self) {
        let Some(tab) = self.tab_mut() else {
            return;
        };
        if tab.loading || !tab.has_more {
            return;
        }
        tab.loading = true;
        let request = backend::history_request(
            &tab.info.id,
            tab.commits.len() as u32,
            &tab.history_query,
            tab.history_anchor.as_deref(),
        );
        let tag = Tag::More {
            repo: tab.info.id.clone(),
            ticket: tab.refresh_ticket,
        };
        let cancel = tab.refresh_cancel.clone();
        self.runner
            .request(tag, request, cancel, |v| Ok(Payload::History(backend::decode(v)?)));
    }

    fn select(&mut self, index: usize, reveal: bool) {
        let Some(tab) = self.tab_mut() else {
            return;
        };
        if index >= tab.commits.len() {
            return;
        }
        tab.view = View::History;
        if tab.selected != Some(index) {
            tab.selected = Some(index);
            tab.relayout();
            tab.source_mode = false;
        }
        tab.scroll_to_selected = reveal;
        self.details();
    }

    fn history_from(&mut self, anchor: Option<String>) {
        let Some(tab) = self.tab_mut() else { return };
        if let Some(index) = anchor
            .as_ref()
            .and_then(|oid| tab.commits.iter().position(|commit| &commit.oid == oid))
        {
            self.select(index, true);
            return;
        }
        tab.cancel_reads();
        tab.history_anchor = anchor;
        tab.query.clear();
        tab.history_query = Default::default();
        tab.query_changed = None;
        tab.view = View::History;
        tab.selected = None;
        tab.commits.clear();
        tab.details = None;
        tab.file = None;
        tab.doc = None;
        tab.relayout();
        self.refresh(true);
    }

    fn details(&mut self) {
        let Some(tab) = self.tab_mut() else {
            return;
        };
        let Some(commit) = tab.selected_commit() else {
            return;
        };
        let oid = commit.oid.clone();
        tab.file_cancel.store(true, Ordering::Relaxed);
        tab.file_ticket += 1;
        tab.detail_cancel.store(true, Ordering::Relaxed);
        tab.detail_cancel = Arc::new(AtomicBool::new(false));
        tab.detail_ticket += 1;
        tab.detail_loading = true;
        tab.doc = None;
        let (repo, ticket, tree) = (tab.info.id.clone(), tab.detail_ticket, tab.tree_mode());
        let cancel = tab.detail_cancel.clone();
        self.runner.spawn(
            Tag::Details {
                repo: repo.clone(),
                ticket,
            },
            cancel,
            false,
            Box::new(move |ws, cancel, _| {
                let mut details: backend::Details = backend::call(
                    ws,
                    Request::CommitDetails {
                        repo: repo.clone(),
                        oid: oid.clone(),
                    },
                    &cancel,
                )?;
                if tree {
                    details.tree = Some(backend::call(ws, Request::Tree { repo, oid }, &cancel)?);
                }
                Ok(Payload::Details(Box::new(details)))
            }),
        );
    }

    fn load_file(&mut self, path: String, staged: bool, quiet: bool) {
        let options = self.prefs.diff;
        let Some(tab) = self.tab_mut() else {
            return;
        };
        tab.file_cancel.store(true, Ordering::Relaxed);
        tab.file_cancel = Arc::new(AtomicBool::new(false));
        tab.file_ticket += 1;
        let changed = tab.file.as_ref() != Some(&(path.clone(), staged));
        tab.file = Some((path.clone(), staged));
        if changed && !quiet {
            tab.doc = None;
        }
        tab.file_loading = true;
        let oid = (tab.view == View::History)
            .then(|| tab.selected_commit().map(|c| c.oid.clone()))
            .flatten();
        let repo = tab.info.id.clone();
        let tag = Tag::File {
            repo: repo.clone(),
            ticket: tab.file_ticket,
            path: path.clone(),
        };
        // In snapshot mode, unchanged files have no diff: show their source.
        let source = tab.source_mode
            || (tab.tree_mode()
                && tab
                    .details
                    .as_ref()
                    .is_some_and(|d| !d.changes.iter().any(|c| c.path == path)));
        let cancel = tab.file_cancel.clone();
        if source {
            self.runner.request(
                tag,
                Request::Source {
                    repo,
                    oid: oid.unwrap_or_default(),
                    path,
                },
                cancel.clone(),
                |v| Ok(Payload::Source(Box::new(backend::decode(v)?))),
            );
        } else if images::is_image(&path) {
            // Decode both versions only when the diff changed; polling reloads keep the textures.
            let previous = tab
                .doc
                .as_ref()
                .filter(|d| d.image.is_some() && d.path == path)
                .map(|d| d.fingerprint.clone());
            let ctx = self.runner.ctx.clone();
            self.runner.spawn(
                tag,
                cancel,
                false,
                Box::new(move |ws, cancel, _| {
                    let diff: Diff = backend::call(
                        ws,
                        Request::Diff {
                            repo: repo.clone(),
                            path: path.clone(),
                            staged,
                            oid: oid.clone(),
                            options,
                        },
                        &cancel,
                    )?;
                    if !diff.binary || previous.as_deref() == Some(diff.fingerprint.as_str()) {
                        return Ok(Payload::Diff(Box::new(diff)));
                    }
                    let (old, new) = ws.file_versions(&repo, &path, staged, oid.as_deref(), cancel)?;
                    let pair = images::Pair::decode(&ctx, &path, old, new);
                    Ok(Payload::ImageDiff(Box::new(diff), Box::new(pair)))
                }),
            );
        } else {
            self.runner.request(
                tag,
                Request::Diff {
                    repo,
                    path,
                    staged,
                    oid,
                    options,
                },
                cancel.clone(),
                |v| Ok(Payload::Diff(Box::new(backend::decode(v)?))),
            );
        }
    }

    fn set_view(&mut self, view: View) {
        let Some(tab) = self.tab_mut() else {
            return;
        };
        if view == View::Changes && tab.info.bare {
            return;
        }
        tab.view = view;
        tab.detail_cancel.store(true, Ordering::Relaxed);
        tab.file_cancel.store(true, Ordering::Relaxed);
        tab.detail_ticket += 1;
        tab.file_ticket += 1;
        tab.file = None;
        tab.doc = None;
        tab.source_mode = false;
        match view {
            View::Changes => {
                let first = tab
                    .unstaged_files()
                    .next()
                    .or(tab.status.files.first())
                    .map(|f| (f.path.clone(), f.worktree == "."));
                if let Some((path, staged)) = first {
                    self.load_file(path, staged, false);
                }
            }
            View::History => {
                let index = tab.selected.or((!tab.commits.is_empty()).then_some(0));
                if let Some(index) = index {
                    self.select(index, true);
                }
            }
        }
    }

    /// Writes run one at a time with progress and cancellation.
    fn mutate(&mut self, label: &str, request: Request, toast: Option<String>, then: Then) {
        if self.busy.is_some() {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.busy = Some(Busy {
            label: label.to_owned(),
            progress: String::new(),
            cancel: cancel.clone(),
        });
        self.error = None;
        self.log.push(format!("{label}…"));
        crate::log::info(&format!("{label} started"));
        let activate = matches!(then, Then::Activate);
        let fetch = matches!(then, Then::Fetch { .. });
        let text = matches!(then, Then::Tool(_));
        let undone = matches!(then, Then::Undone { .. });
        let undo = match &request {
            // Parts of a split are not in the undo journal.
            Request::Commit { .. } if self.tab().is_some_and(|tab| tab.status.split.is_some()) => None,
            Request::Commit { repo, .. } | Request::Amend { repo, .. } | Request::Reset { repo, .. } => {
                Some(repo.clone())
            }
            Request::Branch { repo, action, .. } if action == "delete" => Some(repo.clone()),
            _ => None,
        };
        self.runner.spawn(
            Tag::Mutation {
                label: label.to_owned(),
                toast,
                undo,
                then,
            },
            cancel,
            true,
            Box::new(move |ws, cancel, progress| {
                let value = ws.dispatch(request, cancel, progress)?;
                if activate {
                    Ok(Payload::Repo(backend::decode(value)?))
                } else if fetch {
                    Ok(Payload::Fetched(backend::decode(value)?))
                } else if text {
                    Ok(Payload::Text(value.as_str().unwrap_or_default().to_owned()))
                } else if undone {
                    let draft: Option<Draft> = backend::decode(value)?;
                    Ok(draft.map_or(Payload::Unit, Payload::Draft))
                } else {
                    Ok(Payload::Unit)
                }
            }),
        );
    }

    fn repo_id(&self) -> Option<String> {
        self.tab().map(|t| t.info.id.clone())
    }

    fn load_workflow(&mut self, target: workflows::Load) {
        let Some(repo) = self.repo_id() else { return };
        let ticket = uuid::Uuid::new_v4();
        let cancel = Arc::new(AtomicBool::new(false));
        self.overlay = overlays::Overlay::Workflow(workflows::Workflow::Loading(ticket, cancel.clone()));
        self.runner.spawn(
            Tag::Workflow(ticket),
            cancel,
            false,
            Box::new(move |ws, cancel, _| {
                target
                    .run(ws, repo, &cancel)
                    .map(|workflow| Payload::Workflow(Box::new(workflow)))
            }),
        );
    }

    fn stage(&mut self, paths: Vec<String>, unstage: bool) {
        let Some(tab) = self.tab() else {
            return;
        };
        if !tab.can_write() || paths.is_empty() {
            return;
        }
        // Renames move as a pair: include the old path so both sides of the rename change.
        let mut all = Vec::new();
        for path in paths {
            if !unstage
                && tab
                    .status
                    .files
                    .iter()
                    .any(|f| f.old_path.as_deref() == Some(&path) && f.index == "R")
            {
                continue;
            }
            if let Some(old) = tab
                .status
                .files
                .iter()
                .find(|f| f.path == path)
                .and_then(|f| (unstage || f.index != "R").then_some(f.old_path.clone()).flatten())
            {
                all.push(old);
            }
            all.push(path);
        }
        all.dedup();
        let count = all.len();
        let repo = tab.info.id.clone();
        let label = if unstage { "Unstage" } else { "Stage" };
        self.mutate(
            &format!("{label} {count} file{}", if count == 1 { "" } else { "s" }),
            Request::Stage {
                repo,
                paths: all,
                unstage,
            },
            None,
            Then::Refresh,
        );
    }

    fn stage_hunk(&mut self, index: u32) {
        let Some(tab) = self.tab() else {
            return;
        };
        let (Some((path, staged)), Some(doc)) = (tab.file.clone(), tab.doc.as_ref()) else {
            return;
        };
        let request = Request::StageHunk {
            repo: tab.info.id.clone(),
            path,
            staged,
            index,
            context: self.prefs.diff.context,
            fingerprint: doc.fingerprint.clone(),
        };
        self.mutate(
            if staged { "Unstage hunk" } else { "Stage hunk" },
            request,
            None,
            Then::Refresh,
        );
    }

    /// Turn amend mode on or off; turning it on loads HEAD's message into an empty composer.
    fn set_amend(&mut self, on: bool) {
        let Some(index) = self.active else {
            return;
        };
        let tab = &mut self.tabs[index];
        tab.amend = on;
        if !on
            || tab.status.head.is_empty()
            || !tab.draft.subject.trim().is_empty()
            || !tab.draft.body.trim().is_empty()
        {
            return;
        }
        let repo = tab.info.id.clone();
        let head = tab.status.head.clone();
        self.load_message(
            Tag::AmendMessage {
                repo: repo.clone(),
                head: head.clone(),
            },
            repo,
            head,
        );
    }

    /// Load a commit message as a composer draft.
    fn load_message(&self, tag: Tag, repo: String, oid: String) {
        self.runner.request(
            tag,
            Request::CommitMessage { repo, oid },
            Arc::new(AtomicBool::new(false)),
            |v| {
                let message: String = backend::decode(v)?;
                let message = message.trim_end();
                let (subject, body) = message.split_once('\n').unwrap_or((message, ""));
                Ok(Payload::Draft(Draft {
                    subject: subject.trim().to_owned(),
                    body: body.trim_start_matches(['\n', '\r']).to_owned(),
                }))
            },
        );
    }

    pub fn can_commit(&self) -> bool {
        self.tab().is_some_and(|t| {
            t.can_write()
                && self.busy.is_none()
                && if t.amend {
                    !t.status.head.is_empty()
                } else {
                    t.staged_files().next().is_some()
                }
                && !t.draft.subject.trim().is_empty()
                && (t.status.operation.is_none() || (t.status.split.is_some() && !t.amend))
                && !t.status.files.iter().any(|f| f.conflict)
        })
    }

    fn commit(&mut self) {
        if !self.can_commit() {
            return;
        }
        let Some(index) = self.active else {
            return;
        };
        self.save_draft(index);
        let tab = &self.tabs[index];
        let then = Then::Committed {
            repo: tab.info.id.clone(),
            subject: tab.draft.subject.clone(),
        };
        if tab.amend {
            let body = tab.draft.body.trim_end();
            let mut message = tab.draft.subject.trim().to_owned();
            if !body.is_empty() {
                message.push_str("\n\n");
                message.push_str(body);
            }
            message.push('\n');
            let head = tab.status.head.clone();
            let toast = format!("Amended {}", &head[..7.min(head.len())]);
            let request = Request::Amend {
                repo: tab.info.id.clone(),
                head,
                branch: tab.status.branch.clone(),
                message,
            };
            self.mutate("Amend", request, Some(toast), then);
            return;
        }
        let count = tab.staged_files().count();
        let toast = format!(
            "Committed {count} file{} to {}",
            if count == 1 { "" } else { "s" },
            if tab.status.split.is_some() {
                "the split"
            } else {
                &tab.status.branch
            }
        );
        let request = Request::Commit {
            repo: tab.info.id.clone(),
            subject: tab.draft.subject.clone(),
            body: tab.draft.body.clone(),
        };
        self.mutate("Commit", request, Some(toast), then);
    }

    pub fn branch(&mut self, action: &str, name: String, target: String) {
        self.branch_with(action, name, target, false);
    }

    /// Switch, check out or track; with `autostash`, tracked changes are stashed around it.
    fn branch_with(&mut self, action: &str, name: String, target: String, autostash: bool) {
        let Some(repo) = self.repo_id() else {
            return;
        };
        let label = match action {
            "create" | "recover" => format!("Create branch {name}"),
            "switch" => format!("Switch to {name}"),
            "rename" => format!("Rename {name}"),
            "delete" => format!("Delete {name}"),
            "track" => format!("Check out {}", name.strip_prefix("refs/remotes/").unwrap_or(&name)),
            "checkout" => format!("Check out {}", &name[..7.min(name.len())]),
            _ => "Update branch".into(),
        };
        let toast = match action {
            "recover" => Some(format!("Created branch {name}")),
            "create" => Some(format!("Switched to new branch {name}")),
            "track" => Some(format!("Switched to {target}")),
            "switch" => Some(format!("Switched to {name}")),
            "delete" => Some(format!("Deleted {name}")),
            "rename" => Some(format!("Renamed to {target}")),
            "checkout" => Some(format!("Checked out {}", &name[..7.min(name.len())])),
            _ => None,
        };
        self.mutate(
            &label,
            Request::Branch {
                repo,
                action: action.into(),
                name,
                target,
                autostash,
            },
            toast,
            // A conflicting restore keeps the stash and lists the conflicted files.
            if autostash { Then::Integration } else { Then::Refresh },
        );
    }

    /// Before a switch, checkout or pull on a dirty tree, offer to stash the changes.
    fn offer_autostash(&mut self, target: workflows::AutostashTarget) {
        let Some(tab) = self.tab() else { return };
        if !tab.can_write() {
            return;
        }
        if tab.has_tracked_changes() {
            self.overlay = overlays::Overlay::Workflow(workflows::Workflow::Autostash(target));
            return;
        }
        self.run_autostash_target(target, false);
    }

    pub(super) fn run_autostash_target(&mut self, target: workflows::AutostashTarget, autostash: bool) {
        match target {
            workflows::AutostashTarget::Switch(name) => self.branch_with("switch", name, String::new(), autostash),
            workflows::AutostashTarget::Track(reference, local) => {
                self.branch_with("track", reference, local, autostash)
            }
            workflows::AutostashTarget::Checkout(oid) => self.branch_with("checkout", oid, String::new(), autostash),
            workflows::AutostashTarget::Pull(remote) => self.remote_with("pull", remote, String::new(), autostash),
        }
    }

    fn default_remote(&self) -> Option<String> {
        let tab = self.tab()?;
        if let Some(branch) = tab.refs.iter().find(|r| r.current)
            && tab.remotes.contains(&branch.upstream_remote)
        {
            return Some(branch.upstream_remote.clone());
        }
        tab.remotes
            .iter()
            .find(|r| *r == "origin")
            .or(tab.remotes.first())
            .cloned()
    }

    pub fn remote(&mut self, action: &str, remote: String, branch: String) {
        self.remote_with(action, remote, branch, false);
    }

    fn remote_with(&mut self, action: &str, remote: String, branch: String, autostash: bool) {
        let Some(tab) = self.tab() else {
            return;
        };
        let repo = tab.info.id.clone();
        let (label, toast) = match action {
            "pull" => ("Pull".to_owned(), "Pulled with fast-forward".to_owned()),
            _ => ("Set upstream".to_owned(), format!("Tracking {remote}/{branch}")),
        };
        self.mutate(
            &label,
            Request::Remote {
                repo,
                action: action.into(),
                remote,
                branch,
                autostash,
            },
            Some(toast),
            if action == "pull" { Then::Pull } else { Then::Refresh },
        );
    }

    fn fetch(&mut self, remote: String, automatic: bool) {
        if self.busy.is_some() {
            return;
        }
        let Some(tab) = self.tab_mut().filter(|tab| tab.can_write()) else {
            return;
        };
        tab.last_fetch = Instant::now();
        if !automatic {
            tab.new_remote_commits = false;
        }
        let repo = tab.info.id.clone();
        let toast = (!automatic).then(|| format!("Fetched {remote}"));
        self.mutate(
            if automatic { "Auto-fetch" } else { "Fetch" },
            Request::Fetch {
                repo: repo.clone(),
                remote,
                automatic,
            },
            toast,
            Then::Fetch { repo, automatic },
        );
    }

    fn push(&mut self) {
        let Some(tab) = self.tab() else {
            return;
        };
        if tab.remotes.is_empty() {
            self.fail(AppError::new(
                "remote",
                "This repository has no remotes. Add one in the terminal with git remote add.",
            ));
            return;
        }
        self.overlay = overlays::Overlay::Workflow(workflows::Workflow::push(
            tab,
            self.default_remote().unwrap_or_default(),
        ));
    }

    fn trust(&mut self, trusted: bool) {
        let Some(repo) = self.repo_id() else {
            return;
        };
        if !trusted && let Some(tab) = self.tab_mut() {
            tab.terminal = None;
        }
        self.runner.request(
            Tag::Trust { repo: repo.clone() },
            Request::Trust { repo, trusted },
            Arc::new(AtomicBool::new(false)),
            |v| Ok(Payload::Repo(backend::decode(v)?)),
        );
    }

    fn external(&mut self, editor: bool, path: Option<String>) {
        let Some(repo) = self.repo_id() else {
            return;
        };
        self.runner.request(
            Tag::Quiet,
            Request::OpenExternal { repo, editor, path },
            Arc::new(AtomicBool::new(false)),
            |_| Ok(Payload::Unit),
        );
    }

    pub fn save_preferences(&mut self, prefs: Preferences) -> bool {
        let result = self.runner.workspace.store.lock().unwrap().save_preferences(&prefs);
        match result {
            Ok(()) => {
                avatars::set_enabled(prefs.avatars);
                self.prefs = prefs;
                true
            }
            Err(e) => {
                self.fail(e);
                false
            }
        }
    }

    fn open_dialog(&mut self) {
        if let Some(folder) = rfd::FileDialog::new().set_title("Open a Git repository").pick_folder() {
            self.open_path(folder.to_string_lossy().into_owned());
        }
    }

    fn open_path(&mut self, path: String) {
        self.runner.request(
            Tag::Open,
            Request::Open { path },
            Arc::new(AtomicBool::new(false)),
            |v| Ok(Payload::Repo(backend::decode(v)?)),
        );
    }

    pub fn clone_repo(&mut self, url: String, destination: String) {
        self.mutate(
            "Clone repository",
            Request::Clone { url, destination },
            Some("Cloned repository".into()),
            Then::Activate,
        );
    }

    pub fn set_identity(&mut self, name: String, email: String) -> bool {
        let Some(repo) = self.repo_id() else {
            return false;
        };
        let result = self.runner.workspace.dispatch(
            Request::Identity { repo, name, email },
            Arc::new(AtomicBool::new(false)),
            Arc::new(|_| {}),
        );
        match result {
            Ok(_) => {
                self.error = None;
                self.toast("Saved identity for this repository");
                true
            }
            Err(e) => {
                self.fail(e);
                false
            }
        }
    }

    fn toggle_terminal(&mut self, ctx: &egui::Context) {
        self.terminal_open = !self.terminal_open;
        if !self.terminal_open {
            return;
        }
        self.bottom_log = false;
        let workspace = self.runner.workspace.clone();
        let Some(tab) = self.tab_mut() else {
            return;
        };
        if tab.terminal.as_ref().is_some_and(|t| t.alive()) || !tab.can_write() {
            return;
        }
        match terminal::TermView::start(workspace, &tab.info.id, ctx.clone()) {
            Ok(view) => tab.terminal = Some(view),
            Err(e) => self.fail(e),
        }
    }

    fn apply(&mut self, ctx: &egui::Context, intent: Intent) {
        match intent {
            Intent::OpenDialog => self.open_dialog(),
            Intent::AddRepository => self.overlay = overlays::Overlay::AddRepository,
            Intent::CloneDialog => self.overlay = overlays::Overlay::clone_form(),
            Intent::OpenPath(path) => self.open_path(path),
            Intent::Activate(i) => self.activate(i),
            Intent::CloseTab(i) => self.close_tab(i),
            Intent::SetView(view) => {
                self.sidebar_sheet = false;
                self.set_view(view);
            }
            Intent::Select(i) => self.select(i, true),
            Intent::SelectInPlace(i) => self.select(i, false),
            Intent::JumpToCommit(oid) => self.history_from(Some(oid)),
            Intent::AllHistory => self.history_from(None),
            Intent::SetCompareBase(oid) => {
                let short = oid[..oid.len().min(8)].to_owned();
                if let Some(tab) = self.tab_mut() {
                    tab.compare_base = Some(oid);
                }
                self.toast(format!("Comparison base set to {short}"));
            }
            Intent::Power(form) => self.overlay = overlays::Overlay::Workflow(workflows::Workflow::Power(form)),
            Intent::PowerLoad(load) => self.load_workflow(workflows::Load::Power(load)),
            Intent::Workflow(workflow) => self.overlay = overlays::Overlay::Workflow(*workflow),
            Intent::Fail(error) => self.fail(error),
            Intent::Mutate(label, request, then) => self.mutate(label, request, None, then),
            Intent::LoadWorkflow(load) => self.load_workflow(*load),
            Intent::StashPaths(paths) => self.load_workflow(workflows::Load::Stashes(paths)),
            Intent::SetHistoryQuery(query) => {
                if let Some(tab) = self.tab_mut() {
                    if tab.history_query == query {
                        return;
                    }
                    tab.cancel_reads();
                    tab.query = query.search.clone();
                    tab.query_changed = None;
                    tab.history_query = query;
                    tab.selected = None;
                    tab.commits.clear();
                    tab.details = None;
                    tab.file = None;
                    tab.doc = None;
                    tab.view = View::History;
                    tab.relayout();
                    self.refresh(true);
                }
            }
            Intent::LoadFile(path, staged) => self.load_file(path, staged, false),
            Intent::SetDetailTab(detail) => {
                if let Some(tab) = self.tab_mut() {
                    let reload = (detail == DetailTab::Tree) != tab.tree_mode();
                    tab.detail_tab = detail;
                    if reload {
                        // The other file list belongs to another listing: drop its selection.
                        tab.file = None;
                        tab.doc = None;
                        tab.source_mode = false;
                        self.details();
                    }
                }
            }
            Intent::SetSource(source) => {
                if let Some(tab) = self.tab_mut() {
                    tab.source_mode = source;
                    if let Some((path, staged)) = tab.file.clone() {
                        tab.doc = None;
                        self.load_file(path, staged, false);
                    }
                }
            }
            Intent::ToggleSidebarSection(section) => {
                let mut prefs = self.prefs.clone();
                if let Some(i) = prefs.sidebar_sections.iter().position(|s| s == section) {
                    prefs.sidebar_sections.remove(i);
                } else {
                    prefs.sidebar_sections.push(section.to_owned());
                }
                self.save_preferences(prefs);
            }
            Intent::SetChangesTree(tree) => {
                let mut prefs = self.prefs.clone();
                prefs.changes_tree = tree;
                self.save_preferences(prefs);
            }
            Intent::SetDiffOptions(options, dialog) => {
                let mut prefs = self.prefs.clone();
                prefs.diff = options;
                if self.save_preferences(prefs) {
                    if let Some(tab) = self.tab()
                        && let Some((path, staged)) = tab.file.clone()
                    {
                        self.load_file(path, staged, true);
                    }
                    if let Some(load) = dialog {
                        self.load_workflow(*load);
                    }
                }
            }
            Intent::FindInDiff => diff::find(&self.runner.ctx, egui::LayerId::background(), false),
            Intent::SetLayout(layout) => {
                let mut prefs = self.prefs.clone();
                prefs.diff_layout = if layout == diff::Layout::Split {
                    "split"
                } else {
                    "unified"
                }
                .into();
                self.save_preferences(prefs);
                if let Some(tab) = self.tab_mut()
                    && tab.source_mode
                {
                    tab.source_mode = false;
                    if let Some((path, staged)) = tab.file.clone() {
                        self.load_file(path, staged, false);
                    }
                }
            }
            Intent::Stage(paths, unstage) => self.stage(paths, unstage),
            Intent::StageHunk(i) => self.stage_hunk(i),
            Intent::DiscardFile(path, target) => {
                self.load_workflow(workflows::Load::Discard(path, target, None));
            }
            Intent::DiscardHunk(index) => {
                if let Some(tab) = self.tab()
                    && let Some((path, false)) = &tab.file
                    && let Some(doc) = &tab.doc
                    && doc.partial
                {
                    self.load_workflow(workflows::Load::Discard(
                        path.clone(),
                        DiscardTarget::Hunk {
                            index,
                            context: self.prefs.diff.context,
                        },
                        Some(doc.fingerprint.clone()),
                    ));
                }
            }
            Intent::Ignore(path, target, untrack) => {
                if let Some(repo) = self.repo_id() {
                    self.mutate(
                        "Add .gitignore rule",
                        Request::Ignore {
                            repo,
                            path,
                            target,
                            untrack,
                        },
                        Some(if untrack {
                            "Added rule to .gitignore and stopped tracking".into()
                        } else {
                            "Added rule to .gitignore".into()
                        }),
                        Then::Refresh,
                    );
                }
            }
            Intent::GitignoreDialog(exists) => self.overlay = overlays::Overlay::gitignore(exists),
            Intent::IgnoreTemplates(templates) => {
                if let Some(repo) = self.repo_id() {
                    self.mutate(
                        "Add .gitignore templates",
                        Request::IgnoreTemplates { repo, templates },
                        Some("Updated .gitignore".into()),
                        Then::Refresh,
                    );
                }
            }
            Intent::Commit => self.commit(),
            Intent::SetAmend(on) => self.set_amend(on),
            Intent::BranchDialog(action, name, target) => {
                self.overlay = overlays::Overlay::branch(action, name, target)
            }
            Intent::CreateTag(commit) => {
                if let Some(tab) = self.tab_mut() {
                    tab.open_groups.insert("tags".into());
                }
                self.overlay = overlays::Overlay::Workflow(workflows::Workflow::create_tag(commit));
            }
            Intent::DeleteTag(tag) => self.overlay = overlays::Overlay::Workflow(workflows::Workflow::DeleteTag(tag)),
            Intent::PushTag(tag) => {
                self.overlay = overlays::Overlay::Workflow(workflows::Workflow::PushTag(tag, String::new()));
            }
            Intent::Switch(name) => self.offer_autostash(workflows::AutostashTarget::Switch(name)),
            Intent::TrackBranch(reference, local) => {
                self.offer_autostash(workflows::AutostashTarget::Track(reference, local))
            }
            Intent::Checkout(oid) => self.offer_autostash(workflows::AutostashTarget::Checkout(oid)),
            Intent::Fetch => {
                if let Some(remote) = self.default_remote() {
                    self.fetch(remote, false);
                } else {
                    self.fail(AppError::new("remote", "This repository has no remotes."));
                }
            }
            Intent::Pull => {
                if let Some(remote) = self.default_remote() {
                    self.offer_autostash(workflows::AutostashTarget::Pull(remote));
                }
            }
            Intent::Push => self.push(),
            Intent::Integrate => self.overlay = overlays::Overlay::Workflow(workflows::Workflow::integration()),
            Intent::ResolveConflict(path) => self.load_workflow(workflows::Load::Conflict(path)),
            Intent::Stashes => self.load_workflow(workflows::Load::Stashes(Vec::new())),
            Intent::Reflog => self.load_workflow(workflows::Load::Reflog),
            Intent::Undo => {
                if self.busy.is_none() && self.tab().is_some_and(Tab::can_write) {
                    self.toast = None;
                    self.load_workflow(workflows::Load::Undo);
                }
            }
            Intent::Remotes => self.overlay = overlays::Overlay::Workflow(workflows::Workflow::remotes()),
            Intent::Init => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Choose a folder to initialize")
                    .pick_folder()
                {
                    self.mutate(
                        "Initialize repository",
                        Request::Init {
                            path: path.to_string_lossy().into_owned(),
                        },
                        None,
                        Then::Activate,
                    );
                }
            }
            Intent::Trust(trusted) => self.trust(trusted),
            Intent::External(editor, path) => self.external(editor, path),
            Intent::Palette(scope) => self.overlay = overlays::Overlay::palette(scope),
            Intent::Settings => {
                let mut prefs = self.prefs.clone();
                prefs.open_in_file_manager = crate::shell::enabled();
                self.overlay = overlays::Overlay::settings(prefs);
            }
            Intent::Updates => {
                if matches!(self.updates.phase, updates::Phase::Idle) {
                    self.check_updates(true);
                } else {
                    self.overlay = overlays::Overlay::Update;
                }
            }
            Intent::CopyDiagnostics => {
                let text = self.diagnostics();
                self.apply(ctx, Intent::Copy(text, "Copied diagnostics".into()));
            }
            Intent::OpenLogFolder => {
                if let Err(e) = open_folder(&crate::log::dir()) {
                    self.fail(e);
                }
            }
            Intent::ToggleTheme => {
                let mut prefs = self.prefs.clone();
                prefs.theme = if self.t.dark { "light" } else { "dark" }.into();
                self.save_preferences(prefs);
                self.sync_theme(ctx);
            }
            Intent::ToggleTerminal => self.toggle_terminal(ctx),
            Intent::Refresh => self.refresh(true),
            Intent::More => self.more(),
            Intent::Copy(text, toast) => {
                ctx.copy_text(text);
                self.toast(toast);
            }
            Intent::HideWarning(key) => {
                let mut prefs = self.prefs.clone();
                if !prefs.hidden_warnings.contains(&key) {
                    prefs.hidden_warnings.push(key);
                    self.save_preferences(prefs);
                }
            }
            Intent::Sidebar(open) => self.sidebar_sheet = open,
            Intent::Minimize => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
            Intent::Maximize => {
                let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
            }
            Intent::Close => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }

    // ── Per-frame housekeeping ─────────────────────────────────────

    fn tick(&mut self, ctx: &egui::Context) {
        self.tick_updates(ctx);
        let now = Instant::now();
        // Debounced history search and draft autosave.
        if let Some(index) = self.active {
            let tab = &mut self.tabs[index];
            if let Some(at) = tab.query_changed {
                if now - at >= Duration::from_millis(250) {
                    tab.query_changed = None;
                    tab.history_query.search = tab.query.trim().to_owned();
                    tab.selected = None;
                    self.refresh(true);
                } else {
                    ctx.request_repaint_after(Duration::from_millis(250) - (now - at));
                }
            }
            let tab = &mut self.tabs[index];
            if let Some(at) = tab.draft_dirty {
                if now - at >= Duration::from_millis(450) {
                    self.save_draft(index);
                } else {
                    ctx.request_repaint_after(Duration::from_millis(450) - (now - at));
                }
            }
        }
        // Status/refs polling while the window has focus; a full refresh on refocus.
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if focused && !self.focused && self.busy.is_none() {
            self.refresh(true);
            self.poll_background();
        }
        self.focused = focused;
        if focused && self.active.is_some() {
            let idle = self.busy.is_none() && self.tab().is_some_and(|t| !t.loading);
            if idle && now - self.last_poll >= POLL {
                self.refresh(false);
            }
            if now - self.last_background_poll >= BACKGROUND_POLL {
                self.poll_background();
            }
            ctx.request_repaint_after(POLL);
        }
        if self.prefs.auto_fetch_minutes > 0
            && let Some(tab) = self.tab().filter(|tab| tab.can_write())
            && let Some(remote) = self.default_remote()
        {
            let interval = Duration::from_secs(u64::from(self.prefs.auto_fetch_minutes) * 60);
            let remaining = interval.saturating_sub(now.saturating_duration_since(tab.last_fetch));
            if !remaining.is_zero() {
                ctx.request_repaint_after(remaining);
            } else if !tab.loading
                && self.busy.is_none()
                && self.prompt.is_none()
                && matches!(self.overlay, overlays::Overlay::None)
            {
                self.fetch(remote, true);
            } else {
                ctx.request_repaint_after(POLL);
            }
        }
        if let Some(toast) = &self.toast {
            let age = now - toast.at;
            if age.as_secs_f32() > toast.seconds() {
                self.toast = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(16));
            }
        }
        // Remember the window size for the next launch.
        ctx.input(|i| {
            let vp = i.viewport();
            let maximized = vp.maximized.unwrap_or(false);
            if let Some(rect) = vp.inner_rect
                && !maximized
                && !vp.minimized.unwrap_or(false)
            {
                self.window.window_width = rect.width().round() as u32;
                self.window.window_height = rect.height().round() as u32;
            }
            self.window.window_maximized = maximized;
        });
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers};
        let overlay_open = !matches!(self.overlay, overlays::Overlay::None) || self.prompt.is_some();
        let mut intents = Vec::new();
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::COMMAND, Key::K) {
                if matches!(self.overlay, overlays::Overlay::Palette(_)) {
                    self.overlay = overlays::Overlay::None;
                } else if !overlay_open {
                    intents.push(Intent::Palette(Scope::All));
                }
            }
            if overlay_open {
                return;
            }
            if i.consume_key(Modifiers::COMMAND, Key::O) {
                intents.push(Intent::OpenDialog);
            }
            if i.consume_key(Modifiers::COMMAND, Key::Comma) {
                intents.push(Intent::Settings);
            }
            if i.consume_key(Modifiers::COMMAND, Key::Enter) {
                intents.push(Intent::Commit);
            }
            if i.consume_key(Modifiers::COMMAND, Key::Backtick) {
                intents.push(Intent::ToggleTerminal);
            }
            if i.consume_key(Modifiers::NONE, Key::F5) || i.consume_key(Modifiers::COMMAND, Key::R) {
                intents.push(Intent::Refresh);
            }
            if i.consume_key(Modifiers::COMMAND, Key::W)
                && let Some(a) = self.active
            {
                intents.push(Intent::CloseTab(a));
            }
            // Escape also closes the find bar, which is drawn later.
            if self.sidebar_sheet && i.consume_key(Modifiers::NONE, Key::Escape) {
                self.sidebar_sheet = false;
            }
        });
        // Text fields and the terminal keep their own Ctrl+Z.
        if !overlay_open
            && !ctx.egui_wants_keyboard_input()
            && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z))
        {
            intents.push(Intent::Undo);
        }
        // Arrow keys walk history when no text field or terminal has the keyboard.
        if !overlay_open
            && !ctx.egui_wants_keyboard_input()
            && let Some(tab) = self.tab()
            && tab.view == View::History
        {
            let len = tab.commits.len();
            let current = tab.selected;
            ctx.input_mut(|i| {
                if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                    let next = current.map_or(0, |c| (c + 1).min(len.saturating_sub(1)));
                    if len > 0 {
                        intents.push(Intent::Select(next));
                    }
                }
                if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                    let next = current.map_or(0, |c| c.saturating_sub(1));
                    if len > 0 {
                        intents.push(Intent::Select(next));
                    }
                }
            });
        }
        self.intents.extend(intents);
    }

    fn save_panes(&mut self) {
        if self.panes_dirty.take().is_some() {
            let result = self
                .runner
                .workspace
                .store
                .lock()
                .unwrap()
                .save_ui_state(None, "panes", &self.panes);
            if let Err(error) = result {
                self.fail(error);
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = &ui.ctx().clone();
        self.pump();
        self.sync_theme(ctx);
        self.tick(ctx);
        self.shortcuts(ctx);
        let previous_panes = self.panes;
        views::frame(self, ui);
        if self.panes != previous_panes {
            self.panes_dirty = Some(Instant::now());
        }
        if let Some(changed) = self.panes_dirty {
            let remaining = Duration::from_millis(220).saturating_sub(changed.elapsed());
            if remaining.is_zero() {
                self.save_panes();
            } else {
                ctx.request_repaint_after(remaining);
            }
        }
        overlays::show(self, ctx);
        let intents = std::mem::take(&mut self.intents);
        for intent in intents {
            self.apply(ctx, intent);
        }
        if self.busy.is_some()
            || self
                .tabs
                .iter()
                .any(|t| t.loading || t.file_loading || t.detail_loading)
        {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.t.canvas.to_normalized_gamma_f32()
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_panes();
        let _ = self
            .runner
            .workspace
            .store
            .lock()
            .unwrap()
            .save_ui_state(None, "window", &self.window);
        // Persist drafts synchronously: the process is about to end.
        for tab in &self.tabs {
            if tab.draft_ready {
                let _ = self
                    .runner
                    .workspace
                    .store
                    .lock()
                    .unwrap()
                    .draft(&tab.info.path, Some(tab.draft.clone()));
            }
        }
        for tab in &self.tabs {
            tab.refresh_cancel.store(true, Ordering::Relaxed);
            tab.detail_cancel.store(true, Ordering::Relaxed);
            tab.file_cancel.store(true, Ordering::Relaxed);
        }
        if let Some(busy) = &self.busy {
            busy.cancel.store(true, Ordering::Relaxed);
        }
        self.tabs.clear();
    }
}

/// Credential prompts from Git's askpass helper surface as a modal; the worker waits
/// for the answer (or cancellation / a four-minute timeout).
fn install_prompt(workspace: &Arc<Workspace>, runner: &Runner) {
    let tx = std::sync::Mutex::new(runner.tx.clone());
    let ctx = runner.ctx.clone();
    *workspace.prompt.lock().unwrap() = Some(Arc::new(move |text: String, cancelled: Arc<AtomicBool>| {
        let id = uuid::Uuid::new_v4().to_string();
        let (reply, receiver) = std::sync::mpsc::channel();
        let tx = tx.lock().unwrap().clone();
        let _ = tx.send(Msg::Prompt {
            id: id.clone(),
            text: crate::git::redact(&text),
            reply,
        });
        ctx.request_repaint();
        let deadline = Instant::now() + Duration::from_secs(240);
        let result = loop {
            if cancelled.load(Ordering::Relaxed) || Instant::now() > deadline {
                break Err(AppError::new("cancelled", "Credential request cancelled."));
            }
            match receiver.recv_timeout(Duration::from_millis(100)) {
                Ok(Some(value)) if !value.contains(['\r', '\n', '\0']) => break Ok(value),
                Ok(_) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    break Err(AppError::new("cancelled", "Credential request cancelled."));
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            }
        };
        let _ = tx.send(Msg::Dismiss { id });
        ctx.request_repaint();
        result
    }));
}

/// Show a folder in the platform file manager.
fn open_folder(path: &std::path::Path) -> Result<()> {
    std::fs::create_dir_all(path)?;
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut command = std::process::Command::new(program);
    command.arg(path);
    crate::git::hidden(&mut command);
    command
        .spawn()
        .map_err(|e| AppError::new("io", format!("Could not open {}: {e}", path.display())))?;
    Ok(())
}
