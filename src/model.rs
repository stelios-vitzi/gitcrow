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
    pub oid: String,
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
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Preferences {
    pub density: String,
    pub font_size: u32,
    pub diff_layout: String,
    pub theme: String,
    pub git_path: String,
    pub shell: String,
    pub editor: String,
    pub sidebar_width: u32,
    pub detail_height: u32,
    pub window_width: u32,
    pub window_height: u32,
    pub window_maximized: bool,
    pub hidden_warnings: Vec<String>,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            density: "compact".into(),
            font_size: 12,
            diff_layout: "unified".into(),
            theme: "system".into(),
            git_path: "git".into(),
            shell: String::new(),
            editor: String::new(),
            sidebar_width: 216,
            detail_height: 0,
            window_width: 1440,
            window_height: 940,
            window_maximized: false,
            hidden_warnings: Vec::new(),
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
    Refs {
        repo: String,
    },
    CommitDetails {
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
    Commit {
        repo: String,
        subject: String,
        body: String,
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
    Clone {
        url: String,
        destination: String,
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
