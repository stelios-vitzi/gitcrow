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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Integration {
    Merge,
    Rebase,
    CherryPick,
    Revert,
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
        }
    }

    pub fn in_progress(operation: Option<&str>) -> Option<Self> {
        match operation {
            Some("Merge in progress") => Some(Self::Merge),
            Some("Rebase in progress") => Some(Self::Rebase),
            Some("Cherry-pick in progress") => Some(Self::CherryPick),
            Some("Revert in progress") => Some(Self::Revert),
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
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DiscardTarget {
    File,
    Untracked,
    Hunk(u32),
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
    /// Local changes shown as a folder tree (default) or a flat list.
    pub changes_tree: bool,
    pub theme: String,
    pub git_path: String,
    pub shell: String,
    pub editor: String,
    pub auto_fetch_minutes: u32,
    pub hidden_warnings: Vec<String>,
    pub https_hosts: Vec<String>,
    pub ssh_keys: std::collections::BTreeMap<String, String>,
    pub identities: Vec<IdentityProfile>,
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
            changes_tree: true,
            theme: "system".into(),
            git_path: "git".into(),
            shell: String::new(),
            editor: String::new(),
            auto_fetch_minutes: 0,
            hidden_warnings: Vec::new(),
            https_hosts: Vec::new(),
            ssh_keys: Default::default(),
            identities: Vec::new(),
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub subject: String,
    pub body: String,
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
    },
    HistoryFrom {
        repo: String,
        oid: String,
        skip: u32,
        search: String,
    },
    FileHistory {
        repo: String,
        oid: String,
        path: String,
        skip: u32,
    },
    Blame {
        repo: String,
        oid: String,
        path: String,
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
    },
    Remote {
        repo: String,
        action: String,
        remote: String,
        branch: String,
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
    },
    UseStash {
        repo: String,
        action: StashAction,
        selector: String,
        oid: String,
    },
    Reflog {
        repo: String,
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
}
