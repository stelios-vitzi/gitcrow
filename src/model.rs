use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub code: String,
    pub message: String,
}
impl AppError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}
impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        Self::new("io", e.to_string())
    }
}
impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        Self::new("database", e.to_string())
    }
}
pub type Result<T> = std::result::Result<T, AppError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Repository {
    pub id: String,
    pub name: String,
    pub path: String,
    pub trusted: bool,
    pub bare: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    pub path: String,
    pub old_path: Option<String>,
    pub index: String,
    pub worktree: String,
    pub conflict: bool,
    #[serde(default)]
    pub submodule: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub head: String,
    pub branch: String,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub files: Vec<FileChange>,
    pub operation: Option<String>,
    #[serde(default)]
    pub operation_progress: Option<(u32, u32)>,
    /// The original commit that a paused interactive rebase is waiting for the user to split.
    #[serde(default)]
    pub split: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Integration {
    Merge,
    Rebase,
    CherryPick,
    Revert,
    /// `git am`, applying mailbox patches.
    Am,
}

impl Integration {
    pub fn can_skip(self) -> bool {
        self != Self::Merge
    }

    pub fn command(self) -> &'static str {
        match self {
            Self::Merge => "merge",
            Self::Rebase => "rebase",
            Self::CherryPick => "cherry-pick",
            Self::Revert => "revert",
            Self::Am => "am",
        }
    }

    pub fn in_progress(operation: Option<&str>) -> Option<Self> {
        match operation {
            Some("Merge in progress") => Some(Self::Merge),
            Some("Rebase in progress") => Some(Self::Rebase),
            Some("Cherry-pick in progress") => Some(Self::CherryPick),
            Some("Revert in progress") => Some(Self::Revert),
            Some("Patch application in progress") => Some(Self::Am),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RebaseAction {
    Pick,
    Reword,
    Squash,
    Fixup,
    /// Pause after the commit with its changes uncommitted, to commit them in parts.
    Split,
    Drop,
}

impl RebaseAction {
    /// Squash and Fixup meld into the previous commit, so they need one that is kept.
    pub fn melds(self) -> bool {
        matches!(self, Self::Squash | Self::Fixup)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RebaseEdit {
    pub oid: String,
    pub action: RebaseAction,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RebasePlan {
    pub head: String,
    pub branch: String,
    pub start: String,
    pub commits: Vec<Commit>,
    pub messages: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Comparison {
    pub base_count: usize,
    pub target_count: usize,
    pub base_only: Vec<Commit>,
    pub target_only: Vec<Commit>,
    pub files: Vec<ChangedFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlameLine {
    pub oid: String,
    pub author: String,
    pub text: String,
    /// The commit and path this line came from before `oid`, for re-blaming at the parent.
    #[serde(default)]
    pub previous: Option<(String, String)>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BlameOptions {
    /// `-w`
    pub ignore_whitespace: bool,
    /// `-M`: lines moved within the file.
    pub moves: bool,
    /// `-C`: lines moved or copied from other files in the same commit.
    pub copies: bool,
}

/// A commit in a file's history and the file's path at that commit (it follows renames).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileRevision {
    pub commit: Commit,
    pub path: String,
    pub status: String,
}

/// A commit that touched a line range, with that range's diff.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LineRevision {
    pub commit: Commit,
    pub diff: String,
}

/// History limits beyond the message search. Empty fields do not filter.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HistoryFilter {
    pub author: String,
    /// Any date Git understands (`2026-01-31`, `2 weeks ago`).
    pub since: String,
    pub until: String,
    /// A file or folder, relative to the repository root.
    pub path: String,
    /// Commits that add or remove this text (`-S`), or whose diff matches it as a regex (`-G`).
    pub content: String,
    pub content_regex: bool,
}

impl HistoryFilter {
    pub fn is_empty(&self) -> bool {
        [&self.author, &self.since, &self.until, &self.path, &self.content]
            .iter()
            .all(|value| value.trim().is_empty())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Worktree {
    pub path: String,
    pub oid: String,
    pub branch: Option<String>,
    pub main: bool,
    pub bare: bool,
    pub locked: bool,
    pub prunable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WorktreeStart {
    Existing { branch: String, oid: String },
    New { branch: String, oid: String },
    Detached { oid: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IntegrationStep {
    Continue,
    Skip,
    Abort,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StashAction {
    Apply,
    Pop,
    Drop,
}

/// Which changes `git stash push` saves.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StashMode {
    /// Staged and unstaged changes; the working tree returns to HEAD.
    #[default]
    All,
    /// Only staged changes (`--staged`); unstaged changes stay in place.
    Staged,
    /// Everything, but staged changes also stay in the index and working tree (`--keep-index`).
    KeepIndex,
}

/// The contents of one stash entry, compared with the commit it was created on.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StashDetails {
    pub base: String,
    pub changes: Vec<ChangedFile>,
    /// Paths whose staged version differs from the base.
    pub staged: Vec<String>,
    /// Untracked files saved with `--include-untracked`.
    pub untracked: Vec<ChangedFile>,
}

// ── Git Flow ─────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FlowKind {
    Feature,
    Bugfix,
    Release,
    Hotfix,
    Support,
}

impl FlowKind {
    pub const ALL: [Self; 5] = [Self::Feature, Self::Bugfix, Self::Release, Self::Hotfix, Self::Support];

    pub fn name(self) -> &'static str {
        match self {
            Self::Feature => "feature",
            Self::Bugfix => "bugfix",
            Self::Release => "release",
            Self::Hotfix => "hotfix",
            Self::Support => "support",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Feature => "Feature",
            Self::Bugfix => "Bugfix",
            Self::Release => "Release",
            Self::Hotfix => "Hotfix",
            Self::Support => "Support",
        }
    }

    /// Releases and hotfixes are merged into the main branch and tagged.
    pub fn tags(self) -> bool {
        matches!(self, Self::Release | Self::Hotfix)
    }

    /// Support branches are long-lived and have no finish step.
    pub fn finishes(self) -> bool {
        self != Self::Support
    }
}

/// Settings stored in the `gitflow.*` keys the git-flow CLI uses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowConfig {
    pub main: String,
    pub develop: String,
    pub feature: String,
    pub bugfix: String,
    pub release: String,
    pub hotfix: String,
    pub support: String,
    pub version_tag: String,
}

impl Default for FlowConfig {
    fn default() -> Self {
        Self {
            main: "main".into(),
            develop: "develop".into(),
            feature: "feature/".into(),
            bugfix: "bugfix/".into(),
            release: "release/".into(),
            hotfix: "hotfix/".into(),
            support: "support/".into(),
            version_tag: String::new(),
        }
    }
}

impl FlowConfig {
    pub fn prefix(&self, kind: FlowKind) -> &str {
        match kind {
            FlowKind::Feature => &self.feature,
            FlowKind::Bugfix => &self.bugfix,
            FlowKind::Release => &self.release,
            FlowKind::Hotfix => &self.hotfix,
            FlowKind::Support => &self.support,
        }
    }

    /// The flow branch type and short name of a local branch, if it uses a flow prefix.
    pub fn classify<'a>(&self, branch: &'a str) -> Option<(FlowKind, &'a str)> {
        FlowKind::ALL.into_iter().find_map(|kind| {
            let prefix = self.prefix(kind);
            let name = branch.strip_prefix(prefix).filter(|_| !prefix.is_empty())?;
            (!name.is_empty()).then_some((kind, name))
        })
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FlowFinishOptions {
    /// Annotated tag message for releases and hotfixes.
    pub tag_message: String,
    pub keep_branch: bool,
    /// Push the updated branches (and tag) to this remote when set.
    pub push_remote: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum FlowStep {
    Checkout { branch: String },
    Merge { source: String, message: String },
    Tag { name: String, message: String },
    Delete { branch: String },
    Push { remote: String, refs: Vec<String> },
}

impl FlowStep {
    pub fn describe(&self) -> String {
        let short = |name: &str| {
            name.strip_prefix("refs/heads/")
                .or_else(|| name.strip_prefix("refs/tags/"))
                .unwrap_or(name)
                .to_owned()
        };
        match self {
            Self::Checkout { branch } => format!("Switch to {branch}"),
            Self::Merge { source, .. } => format!("Merge {}", short(source)),
            Self::Tag { name, .. } => format!("Tag {name}"),
            Self::Delete { branch } => format!("Delete {branch}"),
            Self::Push { remote, refs } => format!(
                "Push {} to {remote}",
                refs.iter().map(|r| short(r)).collect::<Vec<_>>().join(", ")
            ),
        }
    }
}

/// A finish that is running or paused. Saved in the Git directory so it survives restarts.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowProgress {
    pub kind: FlowKind,
    pub name: String,
    pub branch: String,
    pub steps: Vec<FlowStep>,
    /// Index of the first step that has not completed.
    pub next: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowStatus {
    pub config: Option<FlowConfig>,
    pub pending: Option<FlowProgress>,
}

// ── Submodules, LFS, bisect, patches ─────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SubmoduleState {
    /// Checked out at the commit the superproject records.
    Current,
    Uninitialized,
    /// Checked out at a different commit than the superproject records.
    Modified,
    Conflict,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Submodule {
    pub name: String,
    pub path: String,
    pub oid: String,
    pub state: SubmoduleState,
    pub describe: String,
    pub url: String,
    pub branch: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SubmoduleAction {
    Init,
    Update { recursive: bool },
    Sync { recursive: bool },
    Deinit { force: bool },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LfsPattern {
    pub pattern: String,
    pub source: String,
    pub lockable: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LfsFile {
    pub oid: String,
    pub path: String,
    pub downloaded: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LfsStatus {
    /// `git lfs` is installed on this machine.
    pub available: bool,
    pub version: String,
    /// The LFS filters are configured for this repository (or globally).
    pub installed: bool,
    pub patterns: Vec<LfsPattern>,
    pub files: Vec<LfsFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LfsAction {
    Install,
    Track(String),
    Untrack(String),
    Fetch,
    Pull,
    Prune,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BisectState {
    pub active: bool,
    pub bad: Option<String>,
    pub good: Vec<String>,
    pub skipped: Vec<String>,
    pub log: String,
    /// Set once Git has identified the first bad commit.
    pub first_bad: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BisectVerdict {
    Good,
    Bad,
    Skip,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum BisectAction {
    Start {
        bad: String,
        good: Vec<String>,
    },
    /// Mark `oid`, or the checked-out commit when `None`.
    Mark {
        verdict: BisectVerdict,
        oid: Option<String>,
    },
    Reset,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchPreview {
    pub stat: String,
    pub applies: bool,
    pub error: Option<String>,
    /// A `git format-patch` mailbox, which can be applied as commits.
    pub mailbox: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PatchMode {
    WorkingTree,
    Index,
    ThreeWay,
    /// `git am`: recreate the commits.
    Mailbox,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RemoteChange {
    Add(String),
    SetUrl(String),
    Remove,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum TagAction {
    Create { commit: String, message: Option<String> },
    Delete { expected_oid: String },
    Push { expected_oid: String, remote: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecoveryEntry {
    pub selector: String,
    pub oid: String,
    pub subject: String,
}

/// How HEAD moved, and so how to move it back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum HeadChange {
    Commit,
    Amend,
    Reset {
        mode: ResetMode,
        /// A stash commit (not in the stash list) with the uncommitted changes it dropped.
        changes: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum UndoAction {
    Head {
        change: HeadChange,
        branch: String,
        /// `None` when the branch had no commits yet.
        before: Option<String>,
        after: String,
    },
    DeleteBranch {
        name: String,
        oid: String,
        /// The `branch.<name>.*` settings Git removes with the branch.
        config: Vec<(String, String)>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UndoEntry {
    pub id: String,
    pub action: UndoAction,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UndoPreview {
    pub entry: UndoEntry,
    /// Subject of the commit that is undone, or that the branch returns to.
    pub subject: String,
    /// The commit is already on a remote-tracking branch.
    pub published: bool,
    /// Why it cannot be undone yet.
    pub blocked: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConflictVersion {
    pub text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Conflict {
    pub fingerprint: String,
    pub base: Option<ConflictVersion>,
    pub ours: Option<ConflictVersion>,
    pub theirs: Option<ConflictVersion>,
    pub result: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Resolution {
    Edit(String),
    Ours,
    Theirs,
    MarkResolved,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Commit {
    pub oid: String,
    pub parents: Vec<String>,
    pub subject: String,
    pub author: String,
    pub email: String,
    pub date: String,
    pub refs: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitRef {
    pub name: String,
    pub full_name: String,
    pub kind: String,
    pub current: bool,
    pub upstream: String,
    #[serde(default)]
    pub upstream_full: String,
    #[serde(default)]
    pub upstream_remote: String,
    #[serde(default)]
    pub upstream_ref: String,
    pub oid: String,
    #[serde(default)]
    pub peeled_oid: String,
    #[serde(default)]
    pub ahead: u32,
    #[serde(default)]
    pub behind: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangedFile {
    pub path: String,
    pub status: String,
    pub additions: Option<u32>,
    pub deletions: Option<u32>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hunk {
    pub index: u32,
    pub header: String,
    pub text: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Diff {
    pub text: String,
    pub fingerprint: String,
    pub hunks: Vec<Hunk>,
    pub partial: bool,
    pub binary: bool,
    /// Whitespace changes were left out, so the hunks cannot be applied as patches.
    pub ignore_whitespace: bool,
}
impl Hunk {
    /// The hunk as a patch of its own, for `git apply` (`reverse` for `--reverse`).
    /// Git starts looking for a hunk at its post-image line, which counts on the hunks
    /// before it being applied too. On its own, that position can match another copy of
    /// the same lines, so both sides get the line number of the side being patched.
    pub fn standalone(&self, reverse: bool) -> String {
        let moved = || {
            let (ranges, context) = self.text.strip_prefix("@@ -")?.split_once(" @@")?;
            let (old, new) = ranges.split_once(" +")?;
            let start = |range: &str| range.split(',').next().unwrap_or_default().to_owned();
            let count = |range: &str| range.split_once(',').map(|(_, n)| format!(",{n}")).unwrap_or_default();
            let line = start(if reverse { new } else { old });
            Some(format!("@@ -{line}{} +{line}{} @@{context}", count(old), count(new)))
        };
        moved().unwrap_or_else(|| self.text.clone())
    }
}

/// How a diff is computed. Hunks are numbered within a diff made with the same options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DiffOptions {
    pub ignore_whitespace: bool,
    /// Unchanged lines around each change.
    pub context: u32,
}
impl DiffOptions {
    /// More context than any file the viewer accepts has lines.
    pub const WHOLE_FILE: u32 = 100_000_000;
    /// The options that hunks shown with `context` lines are staged and discarded with.
    pub fn hunks(context: u32) -> Self {
        Self {
            ignore_whitespace: false,
            context,
        }
    }
}
impl Default for DiffOptions {
    fn default() -> Self {
        Self::hunks(3)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DiscardTarget {
    File,
    Untracked,
    /// One hunk of the unstaged diff with `context` lines around each change.
    Hunk {
        index: u32,
        context: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResetMode {
    Soft,
    Mixed,
    Hard,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IgnoreTarget {
    Path,
    Extension,
}

impl IgnoreTarget {
    pub fn extension(path: &str) -> Option<&str> {
        std::path::Path::new(path)
            .extension()?
            .to_str()
            .filter(|ext| !ext.is_empty())
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Preferences {
    pub density: String,
    pub font_size: u32,
    pub diff_layout: String,
    pub diff: DiffOptions,
    /// Local changes shown as a folder tree (default) or a flat list.
    pub changes_tree: bool,
    /// Sidebar sections the user has opened (branches, remotes, tags, stashes).
    /// They start closed.
    pub sidebar_sections: Vec<String>,
    pub theme: String,
    pub git_path: String,
    pub shell: String,
    pub editor: String,
    pub auto_fetch_minutes: u32,
    pub hidden_warnings: Vec<String>,
    pub https_hosts: Vec<String>,
    pub ssh_keys: std::collections::BTreeMap<String, String>,
    pub identities: Vec<IdentityProfile>,
    /// Load author pictures from Gravatar / GitHub (sends a hash of each author email).
    pub avatars: bool,
    pub updates: crate::updater::Settings,
    /// Mirrors whether "Open in GitCrow" is registered with the file manager; the
    /// registration itself lives in the OS, not in this record.
    #[serde(skip)]
    pub open_in_file_manager: bool,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IdentityProfile {
    pub label: String,
    pub name: String,
    pub email: String,
    pub signing_key: String,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            density: "compact".into(),
            font_size: 12,
            diff_layout: "unified".into(),
            diff: DiffOptions::default(),
            changes_tree: true,
            sidebar_sections: Vec::new(),
            theme: "system".into(),
            git_path: "git".into(),
            shell: String::new(),
            editor: String::new(),
            auto_fetch_minutes: 0,
            hidden_warnings: Vec::new(),
            https_hosts: Vec::new(),
            ssh_keys: Default::default(),
            identities: Vec::new(),
            avatars: false,
            updates: Default::default(),
            open_in_file_manager: false,
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub subject: String,
    pub body: String,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Request {
    Bootstrap,
    Open {
        path: String,
    },
    Close {
        repo: String,
    },
    Trust {
        repo: String,
        trusted: bool,
    },
    Status {
        repo: String,
    },
    History {
        repo: String,
        skip: u32,
        search: String,
        #[serde(default)]
        filter: HistoryFilter,
    },
    HistoryFrom {
        repo: String,
        oid: String,
        skip: u32,
        search: String,
        #[serde(default)]
        filter: HistoryFilter,
    },
    FileHistory {
        repo: String,
        oid: String,
        path: String,
        skip: u32,
    },
    LineHistory {
        repo: String,
        oid: String,
        path: String,
        start: u32,
        end: u32,
    },
    /// `oid` empty blames the working copy.
    Blame {
        repo: String,
        oid: String,
        path: String,
        #[serde(default)]
        options: BlameOptions,
    },
    RestoreFile {
        repo: String,
        oid: String,
        path: String,
        discard_changes: bool,
    },
    Compare {
        repo: String,
        base: String,
        target: String,
    },
    CompareDiff {
        repo: String,
        base: String,
        target: String,
        path: String,
        #[serde(default)]
        options: DiffOptions,
    },
    Refs {
        repo: String,
    },
    CommitDetails {
        repo: String,
        oid: String,
    },
    CommitMessage {
        repo: String,
        oid: String,
    },
    Tree {
        repo: String,
        oid: String,
    },
    Source {
        repo: String,
        oid: String,
        path: String,
    },
    Diff {
        repo: String,
        path: String,
        staged: bool,
        oid: Option<String>,
        #[serde(default)]
        options: DiffOptions,
    },
    Stage {
        repo: String,
        paths: Vec<String>,
        unstage: bool,
    },
    StageHunk {
        repo: String,
        path: String,
        staged: bool,
        index: u32,
        /// Context lines of the diff the hunk was picked from.
        context: u32,
        fingerprint: String,
    },
    PreviewDiscard {
        repo: String,
        path: String,
        target: DiscardTarget,
        diff_fingerprint: Option<String>,
    },
    Discard {
        repo: String,
        path: String,
        target: DiscardTarget,
        fingerprint: String,
    },
    Ignore {
        repo: String,
        path: String,
        target: IgnoreTarget,
        /// Also remove the now-ignored files from the index (they stay on disk).
        #[serde(default)]
        untrack: bool,
    },
    /// Append built-in .gitignore templates by name.
    IgnoreTemplates {
        repo: String,
        templates: Vec<String>,
    },
    Reset {
        repo: String,
        oid: String,
        head: String,
        branch: String,
        mode: ResetMode,
    },
    Commit {
        repo: String,
        subject: String,
        body: String,
    },
    Amend {
        repo: String,
        head: String,
        branch: String,
        message: String,
    },
    ApplyCommit {
        repo: String,
        kind: Integration,
        oid: String,
        head: String,
        branch: String,
        mainline: Option<u32>,
    },
    RebasePlan {
        repo: String,
        head: String,
        start: String,
    },
    InteractiveRebase {
        repo: String,
        head: String,
        branch: String,
        start: String,
        edits: Vec<RebaseEdit>,
    },
    Worktrees {
        repo: String,
    },
    AddWorktree {
        repo: String,
        path: String,
        start: WorktreeStart,
    },
    RemoveWorktree {
        repo: String,
        worktree: Worktree,
    },
    Branch {
        repo: String,
        action: String,
        name: String,
        target: String,
        /// Stash tracked changes around a switch or checkout and restore them afterwards.
        #[serde(default)]
        autostash: bool,
    },
    Remote {
        repo: String,
        action: String,
        remote: String,
        branch: String,
        /// Pull on a dirty tree with Git's `--autostash`.
        #[serde(default)]
        autostash: bool,
    },
    Fetch {
        repo: String,
        remote: String,
        automatic: bool,
    },
    PushBranch {
        repo: String,
        remote: String,
        source: String,
        destination: String,
        track: bool,
        #[serde(default)]
        expected_remote_tip: Option<String>,
        /// Also push every local tag (never forced).
        #[serde(default)]
        tags: bool,
    },
    ConfigureRemote {
        repo: String,
        name: String,
        change: RemoteChange,
    },
    Tag {
        repo: String,
        name: String,
        action: TagAction,
    },
    Integrate {
        repo: String,
        kind: Integration,
        target: String,
        head: String,
        /// Merge or rebase a dirty tree with Git's `--autostash`.
        #[serde(default)]
        autostash: bool,
    },
    IntegrationStep {
        repo: String,
        kind: Integration,
        step: IntegrationStep,
    },
    Conflict {
        repo: String,
        path: String,
    },
    Resolve {
        repo: String,
        path: String,
        fingerprint: String,
        resolution: Resolution,
    },
    Stashes {
        repo: String,
    },
    SaveStash {
        repo: String,
        message: String,
        include_untracked: bool,
        #[serde(default)]
        mode: StashMode,
        /// Stash only these paths; empty stashes every change.
        #[serde(default)]
        paths: Vec<String>,
    },
    UseStash {
        repo: String,
        action: StashAction,
        selector: String,
        oid: String,
        /// Restore the staged/unstaged split (`--index`).
        #[serde(default = "yes")]
        index: bool,
    },
    StashDetails {
        repo: String,
        oid: String,
    },
    StashDiff {
        repo: String,
        oid: String,
        path: String,
        untracked: bool,
        #[serde(default)]
        options: DiffOptions,
    },
    StashBranch {
        repo: String,
        selector: String,
        oid: String,
        branch: String,
    },
    FlowStatus {
        repo: String,
    },
    FlowInit {
        repo: String,
        config: FlowConfig,
    },
    FlowStart {
        repo: String,
        kind: FlowKind,
        name: String,
        /// Start point; empty uses develop (or main for hotfixes).
        base: String,
    },
    FlowFinish {
        repo: String,
        kind: FlowKind,
        name: String,
        options: FlowFinishOptions,
    },
    /// Continue a paused finish, or forget it (`abandon`) without undoing finished steps.
    FlowResume {
        repo: String,
        abandon: bool,
    },
    Reflog {
        repo: String,
    },
    /// The latest commit, amend, reset or branch deletion that can be undone, if any.
    UndoPreview {
        repo: String,
    },
    /// Undo the previewed entry.
    Undo {
        repo: String,
        id: String,
    },
    Clone {
        url: String,
        destination: String,
    },
    Init {
        path: String,
    },
    Identity {
        repo: String,
        name: String,
        email: String,
    },
    SavePreferences {
        preferences: Preferences,
    },
    Draft {
        repo: String,
        draft: Option<Draft>,
    },
    OpenExternal {
        repo: String,
        editor: bool,
        path: Option<String>,
    },
    Submodules {
        repo: String,
    },
    Submodule {
        repo: String,
        action: SubmoduleAction,
        /// Empty applies to every submodule.
        paths: Vec<String>,
    },
    AddSubmodule {
        repo: String,
        url: String,
        path: String,
    },
    Lfs {
        repo: String,
    },
    LfsAction {
        repo: String,
        action: LfsAction,
    },
    Bisect {
        repo: String,
    },
    BisectAction {
        repo: String,
        action: BisectAction,
    },
    /// Write the `count` commits ending at `oid` as mailbox patches into `directory`.
    FormatPatch {
        repo: String,
        oid: String,
        count: u32,
        directory: String,
    },
    /// Save the staged or unstaged changes to `file`.
    DiffPatch {
        repo: String,
        staged: bool,
        file: String,
    },
    PreviewPatch {
        repo: String,
        file: String,
    },
    ApplyPatch {
        repo: String,
        file: String,
        mode: PatchMode,
    },
    /// Open one file in the configured external diff (or merge) tool.
    ExternalTool {
        repo: String,
        merge: bool,
        path: String,
        staged: bool,
        oid: Option<String>,
    },
}
