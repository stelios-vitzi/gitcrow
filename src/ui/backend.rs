//! Runs workspace requests off the UI thread. Every read carries a ticket and a cancel
//! flag: replaced reads are cancelled (terminating their Git subprocess) and stale
//! results are discarded by ticket so a late reply never overwrites a newer selection.
use crate::{git::Progress, model::*, workspace::Workspace};
use eframe::egui;
use serde::{Deserialize, de::DeserializeOwned};
use std::sync::{
    Arc,
    atomic::AtomicBool,
    mpsc::{Receiver, Sender, channel},
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub preferences: Preferences,
    pub recent: Vec<String>,
    pub git_version: Option<String>,
    pub git_warning: Option<String>,
    pub git_error: Option<AppError>,
}

#[derive(Deserialize)]
pub struct RefsData {
    pub refs: Vec<GitRef>,
    pub remotes: Vec<String>,
    /// Remote name → host of its fetch URL (no credentials), for provider logos.
    #[serde(default)]
    pub hosts: std::collections::HashMap<String, String>,
}

pub struct Refreshed {
    pub status: Status,
    pub refs: RefsData,
    pub history: Option<Vec<Commit>>,
    pub stashes: Vec<RecoveryEntry>,
    pub flow: FlowStatus,
}

/// What the history list shows: a message search plus optional filters.
#[derive(Clone, Default, PartialEq)]
pub struct HistoryQuery {
    pub search: String,
    pub filter: HistoryFilter,
}

impl HistoryQuery {
    pub fn is_empty(&self) -> bool {
        self.search.trim().is_empty() && self.filter.is_empty()
    }
}

#[derive(Deserialize)]
pub struct Details {
    pub message: String,
    pub changes: Vec<ChangedFile>,
    pub signature: String,
    #[serde(skip)]
    pub tree: Option<Vec<String>>,
}

#[derive(Deserialize)]
pub struct Source {
    pub binary: bool,
    pub text: String,
}

pub enum Payload {
    Bootstrap(Box<Bootstrap>),
    Repo(Repository),
    /// Last session's tabs in their saved order, and the id of the one that was active.
    Restore(Vec<Repository>, Option<String>),
    Refresh(Box<Refreshed>),
    History(Vec<Commit>),
    Details(Box<Details>),
    Diff(Box<Diff>),
    /// A binary image's diff with both versions decoded.
    ImageDiff(Box<Diff>, Box<super::images::Pair>),
    Source(Box<Source>),
    Draft(Draft),
    Workflow(Box<super::workflows::Workflow>),
    Fetched(bool),
    UpdateFound(Option<Box<crate::updater::Update>>),
    UpdateFile(std::path::PathBuf),
    UpdateAfter(crate::updater::After),
    /// What Git printed, for actions that report a result.
    Text(String),
    /// Whether a background tab has uncommitted changes.
    Dirty(bool),
    Unit,
}

#[derive(Clone)]
pub enum Then {
    Refresh,
    Activate,
    Pull,
    Fetch {
        repo: String,
        automatic: bool,
    },
    Integration,
    Resolve(Box<super::workflows::ConflictForm>),
    Stashes,
    Worktrees,
    /// Put an undone commit's message back into an empty composer.
    Undone {
        repo: String,
    },
    /// Reopen a tools dialog, showing Git's output.
    Tool(Box<super::tools::Load>),
    /// Clear the composer if it still holds the committed subject.
    Committed {
        repo: String,
        subject: String,
    },
}

#[derive(Clone)]
pub enum Tag {
    Bootstrap,
    /// Background status check for an inactive tab.
    Dirty {
        repo: String,
    },
    Open,
    Restore,
    Workflow(uuid::Uuid),
    Refresh {
        repo: String,
        ticket: u64,
    },
    More {
        repo: String,
        ticket: u64,
    },
    Details {
        repo: String,
        ticket: u64,
    },
    File {
        repo: String,
        ticket: u64,
        path: String,
    },
    DraftLoaded {
        repo: String,
    },
    /// HEAD's message, loaded into the composer when amend is switched on.
    AmendMessage {
        repo: String,
        head: String,
    },
    /// The message of the commit being split, loaded into an empty composer.
    SplitMessage {
        repo: String,
        oid: String,
    },
    Trust {
        repo: String,
    },
    Mutation {
        label: String,
        toast: Option<String>,
        /// The repository whose toast offers to undo this.
        undo: Option<String>,
        then: Then,
    },
    Quiet,
    UpdateCheck {
        manual: bool,
    },
    UpdateDownload,
    UpdateInstall,
}

pub enum Msg {
    Done {
        tag: Tag,
        result: Result<Payload>,
    },
    Progress {
        text: String,
    },
    Prompt {
        id: String,
        text: String,
        reply: Sender<Option<String>>,
    },
    Dismiss {
        id: String,
    },
    /// Another launch asked this window to open a repository.
    OpenPath(String),
}

pub struct Runner {
    pub workspace: Arc<Workspace>,
    pub tx: Sender<Msg>,
    pub rx: Receiver<Msg>,
    pub ctx: egui::Context,
}

pub type Job = Box<dyn FnOnce(&Workspace, Arc<AtomicBool>, Progress) -> Result<Payload> + Send>;

impl Runner {
    pub fn new(workspace: Arc<Workspace>, ctx: egui::Context) -> Self {
        let (tx, rx) = channel();
        Self { workspace, tx, rx, ctx }
    }

    pub fn spawn(&self, tag: Tag, cancel: Arc<AtomicBool>, report_progress: bool, job: Job) {
        let workspace = self.workspace.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let progress: Progress = if report_progress {
            let (tx, ctx) = (tx.clone(), ctx.clone());
            Arc::new(move |text: String| {
                let _ = tx.send(Msg::Progress { text });
                ctx.request_repaint();
            })
        } else {
            Arc::new(|_| {})
        };
        std::thread::Builder::new()
            .name("gitcrow-job".into())
            .stack_size(1024 * 1024)
            .spawn(move || {
                let result = job(&workspace, cancel, progress);
                let _ = tx.send(Msg::Done { tag, result });
                ctx.request_repaint();
            })
            .expect("spawn worker thread");
    }

    /// Dispatch a single request and decode its typed result.
    pub fn request(
        &self,
        tag: Tag,
        request: Request,
        cancel: Arc<AtomicBool>,
        decode: fn(serde_json::Value) -> Result<Payload>,
    ) {
        self.spawn(
            tag,
            cancel,
            false,
            Box::new(move |ws, cancel, progress| decode(ws.dispatch(request, cancel, progress)?)),
        );
    }
}

pub fn decode<T: DeserializeOwned>(value: serde_json::Value) -> Result<T> {
    serde_json::from_value(value).map_err(|e| AppError::new("decode", e.to_string()))
}

pub fn call<T: DeserializeOwned>(ws: &Workspace, request: Request, cancel: &Arc<AtomicBool>) -> Result<T> {
    decode(ws.dispatch(request, cancel.clone(), Arc::new(|_| {}))?)
}

/// Status, refs, stashes and Git Flow state in parallel; history too when asked for,
/// or when refs/HEAD moved.
pub fn refresh(
    ws: &Workspace,
    repo: &str,
    query: &HistoryQuery,
    anchor: Option<&str>,
    previous: &str,
    include_history: bool,
    cancel: &Arc<AtomicBool>,
) -> Result<Refreshed> {
    let history_request = || history_request(repo, 0, query, anchor);
    let (status, refs, history, stashes, flow) = std::thread::scope(|s| {
        let status = s.spawn(|| call::<Status>(ws, Request::Status { repo: repo.into() }, cancel));
        let refs = s.spawn(|| call::<RefsData>(ws, Request::Refs { repo: repo.into() }, cancel));
        let history = include_history.then(|| s.spawn(|| call::<Vec<Commit>>(ws, history_request(), cancel)));
        let stashes = s.spawn(|| call::<Vec<RecoveryEntry>>(ws, Request::Stashes { repo: repo.into() }, cancel));
        let flow = s.spawn(|| call::<FlowStatus>(ws, Request::FlowStatus { repo: repo.into() }, cancel));
        (
            status.join().unwrap(),
            refs.join().unwrap(),
            history.map(|h| h.join().unwrap()),
            stashes.join().unwrap(),
            flow.join().unwrap(),
        )
    });
    let (status, refs) = (status?, refs?);
    let history = match history {
        Some(h) => Some(h?),
        None if fingerprint(&status, &refs.refs) != previous => {
            Some(call::<Vec<Commit>>(ws, history_request(), cancel)?)
        }
        None => None,
    };
    Ok(Refreshed {
        status,
        refs,
        history,
        // Bare and unborn repositories have neither; that is not worth an error.
        stashes: stashes.unwrap_or_default(),
        flow: flow.unwrap_or_default(),
    })
}

pub fn history_request(repo: &str, skip: u32, query: &HistoryQuery, anchor: Option<&str>) -> Request {
    let (search, filter) = (query.search.clone(), query.filter.clone());
    match anchor {
        Some(oid) => Request::HistoryFrom {
            repo: repo.into(),
            oid: oid.into(),
            skip,
            search,
            filter,
        },
        None => Request::History {
            repo: repo.into(),
            skip,
            search,
            filter,
        },
    }
}

pub fn fingerprint(status: &Status, refs: &[GitRef]) -> String {
    let mut s = status.head.clone();
    for r in refs {
        s.push('\n');
        s.push_str(&r.full_name);
        s.push(' ');
        s.push_str(&r.oid);
    }
    s
}
