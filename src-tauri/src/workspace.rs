use crate::{git::*, model::*, store::Store};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use uuid::Uuid;

pub struct Session {
    pub info: Mutex<Repository>,
    pub path: PathBuf,
    pub mutation: Arc<Mutex<()>>,
}
pub struct Workspace {
    pub store: Mutex<Store>,
    pub sessions: Mutex<HashMap<String, Arc<Session>>>,
    locks: Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>,
    pub prompt: Mutex<Option<crate::askpass::Prompt>>,
}
impl Workspace {
    pub fn new(database: &Path) -> Result<Self> {
        Ok(Self {
            store: Mutex::new(Store::open(database)?),
            sessions: Mutex::new(HashMap::new()),
            locks: Mutex::new(HashMap::new()),
            prompt: Mutex::new(None),
        })
    }
    pub fn session(&self, id: &str) -> Result<Arc<Session>> {
        self.sessions
            .lock()
            .unwrap()
            .get(id)
            .cloned()
            .ok_or_else(|| AppError::new("session", "This repository is closed. Open it again."))
    }
    pub fn git(&self, path: &Path, cancel: Arc<AtomicBool>, progress: Progress) -> Git {
        Git {
            executable: self.store.lock().unwrap().preferences().git_path,
            cwd: path.to_owned(),
            cancelled: cancel,
            progress,
            prompt: self.prompt.lock().unwrap().clone(),
        }
    }
    pub fn open(&self, path: &str) -> Result<Repository> {
        let selected = Path::new(path).canonicalize()?;
        let git = self.git(
            &selected,
            Arc::new(AtomicBool::new(false)),
            Arc::new(|_| {}),
        );
        let bare = git
            .text(&["rev-parse", "--is-bare-repository"], false)?
            .trim()
            == "true";
        let root = if bare {
            selected
        } else {
            PathBuf::from(git.text(&["rev-parse", "--show-toplevel"], false)?.trim())
        }
        .canonicalize()?;
        let path = root.to_string_lossy().into_owned();
        if let Some(s) = self
            .sessions
            .lock()
            .unwrap()
            .values()
            .find(|s| s.path == root)
        {
            return Ok(s.info.lock().unwrap().clone());
        }
        let trusted = self.store.lock().unwrap().trusted(&path);
        self.store.lock().unwrap().touch(&path, trusted)?;
        let common = git.text(&["rev-parse", "--git-common-dir"], false)?;
        let common = git.cwd.join(common.trim()).canonicalize()?;
        let mutation = self
            .locks
            .lock()
            .unwrap()
            .entry(common)
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone();
        let info = Repository {
            id: Uuid::new_v4().to_string(),
            name: root
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            path,
            trusted,
            bare,
        };
        self.sessions.lock().unwrap().insert(
            info.id.clone(),
            Arc::new(Session {
                info: Mutex::new(info.clone()),
                path: root,
                mutation,
            }),
        );
        Ok(info)
    }
    pub fn dispatch(
        &self,
        request: Request,
        cancel: Arc<AtomicBool>,
        progress: Progress,
    ) -> Result<Value> {
        match request {
            Request::Bootstrap => {
                let store = self.store.lock().unwrap();
                let prefs = store.preferences();
                let git = Git::new(prefs.git_path.clone(), std::env::current_dir()?);
                let version = git.text(&["--version"], false);
                let warning = version.as_ref().ok().and_then(|v| version_warning(v));
                Ok(
                    json!({"preferences":prefs,"recent":store.recent()?,"gitVersion":version.as_ref().ok(),"gitWarning":warning,"gitError":version.err()}),
                )
            }
            Request::Open { path } => Ok(json!(self.open(&path)?)),
            Request::Close { repo } => {
                self.sessions.lock().unwrap().remove(&repo);
                Ok(Value::Null)
            }
            Request::SavePreferences { preferences } => {
                self.store.lock().unwrap().save_preferences(&preferences)?;
                Ok(json!(preferences))
            }
            Request::Clone { url, destination } => {
                if url.starts_with('-')
                    || url.contains('\0')
                    || url.contains('\n')
                    || url.starts_with("ext::")
                {
                    return Err(AppError::new(
                        "url",
                        "Use an HTTPS, SSH or local repository URL.",
                    ));
                }
                // Never persist credentials in origin's URL.
                if let Some((scheme, rest)) = url.split_once("://")
                    && (!["https", "ssh", "file"].contains(&scheme)
                        || (scheme == "https"
                            && rest.split('/').next().unwrap_or("").contains('@')))
                {
                    return Err(AppError::new(
                        "url",
                        "Use HTTPS without embedded credentials, SSH, or a local path.",
                    ));
                }
                let dest = PathBuf::from(&destination);
                if !dest.is_absolute() {
                    return Err(AppError::new(
                        "destination",
                        "Choose an absolute destination directory.",
                    ));
                }
                let parent = dest.parent().filter(|p| p.is_dir()).ok_or_else(|| {
                    AppError::new(
                        "destination",
                        "Choose an existing parent folder and a new destination directory.",
                    )
                })?;
                if dest.exists() {
                    return Err(AppError::new(
                        "destination",
                        "The destination already exists. Choose a new directory.",
                    ));
                }
                let git = self.git(parent, cancel, progress);
                git.run(
                    &[
                        "-c",
                        "protocol.ext.allow=never",
                        "clone",
                        "--progress",
                        "--no-recurse-submodules",
                        "--",
                        &url,
                        &destination,
                    ],
                    true,
                    None,
                ).map_err(|mut error| {
                    if error.code == "cancelled" { error.message = "Clone cancelled. Inspect any partial destination before retrying, or choose a new directory.".into(); }
                    error
                })?;
                Ok(json!(self.open(&destination)?))
            }
            request => {
                let id = request_repo(&request)
                    .ok_or_else(|| AppError::new("request", "A repository is required."))?;
                let session = self.session(id)?;
                let git = self.git(&session.path, cancel.clone(), progress);
                let info = session.info.lock().unwrap().clone();
                let mutating = matches!(
                    request,
                    Request::Stage { .. }
                        | Request::StageHunk { .. }
                        | Request::Commit { .. }
                        | Request::Branch { .. }
                        | Request::Remote { .. }
                        | Request::Identity { .. }
                        | Request::OpenExternal { .. }
                );
                if mutating && !info.trusted {
                    return Err(AppError::new(
                        "trust",
                        "Trust this repository before running Git operations or opening tools.",
                    ));
                }
                if mutating && info.bare {
                    return Err(AppError::new(
                        "bare",
                        "Bare repositories are available for history inspection only.",
                    ));
                }
                let _guard = if mutating {
                    Some(session.mutation.lock().unwrap())
                } else {
                    None
                };
                if mutating && !session.info.lock().unwrap().trusted {
                    return Err(AppError::new(
                        "trust",
                        "Repository trust was revoked. The operation was not started.",
                    ));
                }
                if cancel.load(Ordering::Relaxed) {
                    return Err(AppError::new("cancelled", "Operation cancelled."));
                }
                match request {
                    Request::Trust { trusted, .. } => {
                        self.store.lock().unwrap().touch(&info.path, trusted)?;
                        session.info.lock().unwrap().trusted = trusted;
                        Ok(json!(session.info.lock().unwrap().clone()))
                    }
                    Request::Status { .. } => Ok(json!(git.status(info.bare)?)),
                    Request::History { skip, search, .. } => Ok(json!(git.history(skip, &search)?)),
                    Request::Refs { .. } => Ok(
                        json!({"refs":git.refs()?,"remotes":git.text(&["remote"], false)?.lines().collect::<Vec<_>>()}),
                    ),
                    Request::CommitDetails { oid, .. } => {
                        validate_oid(&oid)?;
                        let message = git.text(&["show", "-s", "--format=%B", &oid], false)?;
                        let parents =
                            git.text(&["rev-list", "--parents", "-n", "1", &oid], false)?;
                        let mut args = vec![
                            "diff-tree",
                            "--root",
                            "--no-commit-id",
                            "--name-only",
                            "-r",
                            "-z",
                        ];
                        if let Some(parent) = parents.split_whitespace().nth(1) {
                            args.push(parent);
                        }
                        args.push(&oid);
                        let data = git.run(&args, false, None)?;
                        let files = data
                            .split(|b| *b == 0)
                            .filter(|b| !b.is_empty())
                            .map(|b| String::from_utf8_lossy(b).into_owned())
                            .collect::<Vec<_>>();
                        Ok(json!({"message":message,"files":files}))
                    }
                    Request::Tree { oid, .. } => {
                        validate_oid(&oid)?;
                        let data =
                            git.run(&["ls-tree", "-r", "--name-only", "-z", &oid], false, None)?;
                        Ok(json!(
                            data.split(|b| *b == 0)
                                .filter(|b| !b.is_empty())
                                .map(|b| String::from_utf8_lossy(b).into_owned())
                                .collect::<Vec<_>>()
                        ))
                    }
                    Request::Source { oid, path, .. } => {
                        validate_path(&path)?;
                        let bytes = if oid.is_empty() {
                            read_worktree(&session.path, &path)?
                        } else {
                            validate_oid(&oid)?;
                            git.run(&["cat-file", "blob", &format!("{oid}:{path}")], false, None)?
                        };
                        if bytes.len() > 4 * 1024 * 1024 {
                            return Err(AppError::new(
                                "tooLarge",
                                "Source exceeds the 4 MiB viewer limit.",
                            ));
                        }
                        let binary = bytes.contains(&0) || std::str::from_utf8(&bytes).is_err();
                        Ok(
                            json!({"binary":binary,"text":if binary { String::new() } else { String::from_utf8_lossy(&bytes).into_owned() }}),
                        )
                    }
                    Request::Diff {
                        path, staged, oid, ..
                    } => Ok(json!(git.diff(&path, staged, oid.as_deref())?)),
                    Request::Stage { paths, unstage, .. } => {
                        for path in &paths {
                            validate_path(path)?;
                        }
                        if paths.is_empty() {
                            return Err(AppError::new("selection", "Select at least one file."));
                        }
                        let mut args = if unstage {
                            vec!["restore", "--staged", "--"]
                        } else {
                            vec!["add", "--all", "--"]
                        };
                        if unstage && git.text(&["rev-parse", "--verify", "HEAD"], false).is_err() {
                            args = vec!["rm", "--cached", "-r", "--ignore-unmatch", "--"];
                        }
                        args.extend(paths.iter().map(String::as_str));
                        git.run(&args, true, None)?;
                        Ok(Value::Null)
                    }
                    Request::StageHunk {
                        path,
                        staged,
                        index,
                        fingerprint,
                        ..
                    } => {
                        let diff = git.diff(&path, staged, None)?;
                        if diff.fingerprint != fingerprint {
                            return Err(AppError::new(
                                "stalePatch",
                                "This file changed. Refresh the diff and select the hunk again.",
                            ));
                        }
                        if !diff.partial {
                            return Err(AppError::new(
                                "partial",
                                "Stage binary, new, deleted and renamed files as a whole file.",
                            ));
                        }
                        let hunk = diff.hunks.get(index as usize).ok_or_else(|| {
                            AppError::new("stalePatch", "This hunk is no longer available.")
                        })?;
                        let header = diff.text.split("@@ ").next().unwrap_or_default();
                        let patch = format!("{header}{}", hunk.text);
                        let mut args = vec!["apply", "--cached", "--whitespace=nowarn"];
                        if staged {
                            args.push("--reverse");
                        }
                        let mut check = args.clone();
                        check.push("--check");
                        git.run(&check, true, Some(patch.as_bytes()))?;
                        // Re-read immediately before applying; Git also verifies index/context.
                        if git.diff(&path, staged, None)?.fingerprint != fingerprint {
                            return Err(AppError::new(
                                "stalePatch",
                                "The file changed while staging. Refresh and retry.",
                            ));
                        }
                        git.run(&args, true, Some(patch.as_bytes()))?;
                        Ok(Value::Null)
                    }
                    Request::Commit { subject, body, .. } => {
                        if subject.trim().is_empty() || subject.contains(['\n', '\r', '\0']) {
                            return Err(AppError::new(
                                "message",
                                "Enter a single-line commit subject.",
                            ));
                        }
                        let status = git.status(false)?;
                        if status.operation.is_some() || status.files.iter().any(|f| f.conflict) {
                            return Err(AppError::new(
                                "conflict",
                                "Finish or abort the in-progress operation in the terminal before committing.",
                            ));
                        }
                        git.run(
                            &["commit", "-F", "-"],
                            true,
                            Some(format!("{}\n\n{}", subject.trim(), body).as_bytes()),
                        )?;
                        self.store.lock().unwrap().draft(
                            &info.path,
                            Some(Draft {
                                subject: String::new(),
                                body: String::new(),
                            }),
                        )?;
                        Ok(Value::Null)
                    }
                    Request::Branch {
                        action,
                        name,
                        target,
                        ..
                    } => {
                        if action == "checkout" {
                            validate_oid(&name)?;
                        } else {
                            validate_ref(&git, &name)?;
                        }
                        match action.as_str() {
                            "create" => {
                                if target.is_empty() {
                                    git.run(&["switch", "-c", &name], true, None)?;
                                } else {
                                    validate_oid(&target)?;
                                    git.run(&["switch", "-c", &name, &target], true, None)?;
                                }
                            }
                            "checkout" => {
                                git.run(&["switch", "--detach", &name], true, None)?;
                            }
                            "switch" => {
                                git.run(&["switch", "--", &name], true, None)?;
                            }
                            "rename" => {
                                validate_ref(&git, &target)?;
                                git.run(&["branch", "-m", &name, &target], true, None)?;
                            }
                            "track" => {
                                validate_ref(&git, &target)?;
                                git.run(
                                    &["switch", "-c", &target, "--track", "--", &name],
                                    true,
                                    None,
                                )?;
                            }
                            "delete" => {
                                git.run(&["branch", "-d", "--", &name], true, None)?;
                            }
                            _ => return Err(AppError::new("action", "Unknown branch action.")),
                        }
                        Ok(Value::Null)
                    }
                    Request::Remote {
                        action,
                        remote,
                        branch,
                        ..
                    } => {
                        let remotes = git.text(&["remote"], false)?;
                        if !remotes.lines().any(|r| r == remote) {
                            return Err(AppError::new("remote", "Select a configured remote."));
                        }
                        if !branch.is_empty() {
                            validate_ref(&git, &branch)?;
                        }
                        match action.as_str() {
                            "fetch" => {
                                git.run(
                                    &[
                                        "fetch",
                                        "--progress",
                                        "--no-recurse-submodules",
                                        "--",
                                        &remote,
                                    ],
                                    true,
                                    None,
                                )?;
                            }
                            "pull" => {
                                let status = git.status(false)?;
                                if !status.files.is_empty() {
                                    return Err(AppError::new(
                                        "dirty",
                                        "Commit or stash your changes before pulling.",
                                    ));
                                }
                                if status.upstream.is_none() {
                                    return Err(AppError::new(
                                        "upstream",
                                        "Set an upstream before pulling.",
                                    ));
                                }
                                git.run(
                                    &["pull", "--ff-only", "--no-recurse-submodules", "--progress"],
                                    true,
                                    None,
                                )?;
                            }
                            "push" => {
                                let mut args = vec!["push", "--progress", "--", &remote];
                                if !branch.is_empty() {
                                    args.push(&branch);
                                }
                                git.run(&args, true, None)?;
                            }
                            "upstream" => {
                                if branch.is_empty() {
                                    return Err(AppError::new(
                                        "upstream",
                                        "Choose a remote branch.",
                                    ));
                                }
                                git.run(
                                    &["branch", "--set-upstream-to", &format!("{remote}/{branch}")],
                                    true,
                                    None,
                                )?;
                            }
                            _ => return Err(AppError::new("action", "Unknown remote action.")),
                        }
                        Ok(Value::Null)
                    }
                    Request::Identity { name, email, .. } => {
                        if name.trim().is_empty()
                            || !email.contains('@')
                            || name.contains(['\n', '\0'])
                            || email.contains(['\n', '\0'])
                        {
                            return Err(AppError::new(
                                "identity",
                                "Enter a name and valid email address.",
                            ));
                        }
                        git.run(&["config", "--local", "user.name", &name], true, None)?;
                        git.run(&["config", "--local", "user.email", &email], true, None)?;
                        Ok(Value::Null)
                    }
                    Request::Draft { draft, .. } => {
                        Ok(json!(self.store.lock().unwrap().draft(&info.path, draft)?))
                    }
                    Request::OpenExternal { editor, path, .. } => {
                        let prefs = self.store.lock().unwrap().preferences();
                        if editor {
                            if prefs.editor.is_empty() {
                                return Err(AppError::new(
                                    "editor",
                                    "Set an editor executable in Settings.",
                                ));
                            }
                            let selected = if let Some(p) = path {
                                validate_path(&p)?;
                                let resolved = session.path.join(p).canonicalize()?;
                                if !resolved.starts_with(&session.path) {
                                    return Err(AppError::new(
                                        "invalidPath",
                                        "File is outside this repository.",
                                    ));
                                }
                                resolved
                            } else {
                                session.path.clone()
                            };
                            let mut c = Command::new(prefs.editor);
                            hidden(&mut c);
                            c.current_dir(&session.path).arg(selected).spawn()?;
                        } else {
                            crate::terminal::external(&session.path, &prefs.shell)?;
                        }
                        Ok(Value::Null)
                    }
                    _ => Err(AppError::new("request", "Unsupported request.")),
                }
            }
        }
    }
}
fn validate_ref(git: &Git, name: &str) -> Result<()> {
    if name.is_empty() || name.starts_with('-') || name.contains('\0') {
        return Err(AppError::new("branch", "Enter a valid branch name."));
    }
    git.run(&["check-ref-format", "--branch", name], false, None)?;
    Ok(())
}
fn request_repo(request: &Request) -> Option<&str> {
    match request {
        Request::Close { repo }
        | Request::Trust { repo, .. }
        | Request::Status { repo }
        | Request::History { repo, .. }
        | Request::Refs { repo }
        | Request::CommitDetails { repo, .. }
        | Request::Tree { repo, .. }
        | Request::Source { repo, .. }
        | Request::Diff { repo, .. }
        | Request::Stage { repo, .. }
        | Request::StageHunk { repo, .. }
        | Request::Commit { repo, .. }
        | Request::Branch { repo, .. }
        | Request::Remote { repo, .. }
        | Request::Identity { repo, .. }
        | Request::Draft { repo, .. }
        | Request::OpenExternal { repo, .. } => Some(repo),
        _ => None,
    }
}
