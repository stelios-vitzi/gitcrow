use crate::{flow, git::*, history_tools, model::*, operations, rewrite, stash, store::Store, tools, undo, worktrees};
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
        let prefs = self.store.lock().unwrap().preferences();
        Git {
            executable: prefs.git_path,
            cwd: path.to_owned(),
            cancelled: cancel,
            progress,
            prompt: self.prompt.lock().unwrap().clone(),
            https_hosts: prefs.https_hosts,
            ssh_keys: prefs.ssh_keys,
        }
    }
    pub fn open(&self, path: &str) -> Result<Repository> {
        let selected = Path::new(path).canonicalize()?;
        let git = self.git(&selected, Arc::new(AtomicBool::new(false)), Arc::new(|_| {}));
        let bare = git.text(&["rev-parse", "--is-bare-repository"], false)?.trim() == "true";
        let root = if bare {
            selected
        } else {
            PathBuf::from(git.text(&["rev-parse", "--show-toplevel"], false)?.trim())
        }
        .canonicalize()?;
        let path = root.to_string_lossy().into_owned();
        if let Some(s) = self.sessions.lock().unwrap().values().find(|s| s.path == root) {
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
            name: root.file_name().unwrap_or_default().to_string_lossy().into_owned(),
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
    pub fn git_config(
        &self,
        repo: Option<&str>,
        key: crate::settings::ConfigKey,
        edit: Option<Option<&str>>,
    ) -> Result<Option<String>> {
        let session = repo.map(|id| self.session(id)).transpose()?;
        let _guard = session.as_ref().map(|s| s.mutation.lock().unwrap());
        let cwd = if let Some(session) = &session {
            let info = session.info.lock().unwrap();
            if edit.is_some() && (!info.trusted || info.bare) {
                return Err(AppError::new(
                    "trust",
                    "Open a trusted working repository to edit its local config.",
                ));
            }
            session.path.clone()
        } else {
            std::env::current_dir()?
        };
        let scope = if repo.is_some() { "--local" } else { "--global" };
        let git = self.git(&cwd, Arc::new(AtomicBool::new(false)), Arc::new(|_| {}));
        if let Some(value) = edit {
            key.write(&git, scope, value)?;
        }
        crate::settings::read(&git, scope, key.name())
    }

    /// Both versions of a file for an image comparison, read without filters.
    pub fn file_versions(
        &self,
        repo: &str,
        path: &str,
        staged: bool,
        oid: Option<&str>,
        cancel: Arc<AtomicBool>,
    ) -> Result<tools::Versions> {
        let session = self.session(repo)?;
        let git = self.git(&session.path, cancel, Arc::new(|_| {}));
        if oid.is_none() && session.info.lock().unwrap().bare {
            return Err(AppError::new("bare", "Bare repositories have no working tree."));
        }
        tools::file_versions(&git, path, staged, oid)
    }

    pub fn apply_identity_profile(&self, repo: &str, profile: &IdentityProfile) -> Result<()> {
        let session = self.session(repo)?;
        let _guard = session.mutation.lock().unwrap();
        let info = session.info.lock().unwrap();
        if !info.trusted || info.bare {
            return Err(AppError::new(
                "trust",
                "Open a trusted working repository to apply an identity.",
            ));
        }
        drop(info);
        let git = self.git(&session.path, Arc::new(AtomicBool::new(false)), Arc::new(|_| {}));
        crate::settings::set_identity(&git, &profile.name, &profile.email, Some(profile))
    }
    pub fn dispatch(&self, request: Request, cancel: Arc<AtomicBool>, progress: Progress) -> Result<Value> {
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
            Request::Init { path } => {
                let root = Path::new(&path).canonicalize()?;
                if !root.is_dir()
                    || root.join(".git").exists()
                    || (root.join("HEAD").is_file() && root.join("objects").is_dir())
                {
                    return Err(AppError::new(
                        "init",
                        "Choose a folder that does not already contain a Git repository.",
                    ));
                }
                self.git(&root, cancel, progress)
                    .run(&["init", "--", "."], true, None)?;
                Ok(json!(self.open(&path)?))
            }
            Request::Close { repo } => {
                self.sessions.lock().unwrap().remove(&repo);
                Ok(Value::Null)
            }
            Request::SavePreferences { preferences } => {
                self.store.lock().unwrap().save_preferences(&preferences)?;
                Ok(json!(preferences))
            }
            Request::Clone { url, destination } => {
                validate_remote_url(&url)?;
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
                let id = request_repo(&request).ok_or_else(|| AppError::new("request", "A repository is required."))?;
                let session = self.session(id)?;
                let git = self.git(&session.path, cancel.clone(), progress);
                let info = session.info.lock().unwrap().clone();
                let mutating = matches!(
                    request,
                    Request::Stage { .. }
                        | Request::StageHunk { .. }
                        | Request::PreviewDiscard { .. }
                        | Request::Discard { .. }
                        | Request::Ignore { .. }
                        | Request::IgnoreTemplates { .. }
                        | Request::Reset { .. }
                        | Request::Undo { .. }
                        | Request::Fetch { .. }
                        | Request::Commit { .. }
                        | Request::Amend { .. }
                        | Request::ApplyCommit { .. }
                        | Request::InteractiveRebase { .. }
                        | Request::AddWorktree { .. }
                        | Request::RemoveWorktree { .. }
                        | Request::Branch { .. }
                        | Request::Remote { .. }
                        | Request::PushBranch { .. }
                        | Request::ConfigureRemote { .. }
                        | Request::Tag { .. }
                        | Request::Integrate { .. }
                        | Request::IntegrationStep { .. }
                        | Request::Resolve { .. }
                        | Request::SaveStash { .. }
                        | Request::UseStash { .. }
                        | Request::StashBranch { .. }
                        | Request::RestoreFile { .. }
                        | Request::FlowInit { .. }
                        | Request::FlowStart { .. }
                        | Request::FlowFinish { .. }
                        | Request::FlowResume { .. }
                        | Request::Identity { .. }
                        | Request::OpenExternal { .. }
                        | Request::Submodule { .. }
                        | Request::AddSubmodule { .. }
                        | Request::LfsAction { .. }
                        | Request::BisectAction { .. }
                        | Request::ApplyPatch { .. }
                        | Request::ExternalTool { .. }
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
                    Request::History {
                        skip, search, filter, ..
                    } => Ok(json!(git.history(skip, &search, &filter)?)),
                    Request::HistoryFrom {
                        oid,
                        skip,
                        search,
                        filter,
                        ..
                    } => {
                        validate_oid(&oid)?;
                        Ok(json!(git.log_filtered(&[&oid], skip, &search, &filter)?))
                    }
                    Request::FileHistory { oid, path, skip, .. } => {
                        Ok(json!(history_tools::file_history(&git, &oid, &path, skip)?))
                    }
                    Request::LineHistory {
                        oid, path, start, end, ..
                    } => Ok(json!(history_tools::line_history(&git, &oid, &path, start, end)?)),
                    Request::Blame { oid, path, options, .. } => {
                        if oid.is_empty() && (!info.trusted || info.bare) {
                            return Err(AppError::new(
                                "trust",
                                "Trust this repository to blame its working copy.",
                            ));
                        }
                        Ok(json!(history_tools::blame(&git, &oid, &path, options)?))
                    }
                    Request::RestoreFile {
                        oid,
                        path,
                        discard_changes,
                        ..
                    } => {
                        history_tools::restore_file(&git, &oid, &path, discard_changes)?;
                        Ok(Value::Null)
                    }
                    Request::Compare { base, target, .. } => Ok(json!(history_tools::compare(&git, &base, &target)?)),
                    Request::CompareDiff {
                        base,
                        target,
                        path,
                        options,
                        ..
                    } => Ok(json!(git.compare_diff(&path, &base, &target, options)?)),
                    Request::Refs { .. } => {
                        let (remotes, hosts) = crate::git::parse_remotes(&git.text(&["remote", "-v"], false)?);
                        Ok(json!({"refs":git.refs()?,"remotes":remotes,"hosts":hosts}))
                    }
                    Request::CommitDetails { oid, .. } => {
                        let message = git.commit_message(&oid)?;
                        let parents = git.text(&["rev-list", "--parents", "-n", "1", &oid], false)?;
                        let revisions = parents
                            .split_whitespace()
                            .nth(1)
                            .into_iter()
                            .chain([oid.as_str()])
                            .collect::<Vec<_>>();
                        let changes = history_tools::changed_files(&git, &revisions)?;
                        let files = changes.iter().map(|c| c.path.clone()).collect::<Vec<_>>();
                        let signature = crate::settings::signature(&git, &oid, info.trusted)
                            .unwrap_or("Signature could not be verified");
                        Ok(json!({"message":message,"files":files,"changes":changes,"signature":signature}))
                    }
                    Request::CommitMessage { oid, .. } => Ok(json!(git.commit_message(&oid)?)),
                    Request::Tree { oid, .. } => {
                        validate_oid(&oid)?;
                        let data = git.run(&["ls-tree", "-r", "--name-only", "-z", &oid], false, None)?;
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
                            return Err(AppError::new("tooLarge", "Source exceeds the 4 MiB viewer limit."));
                        }
                        let binary = bytes.contains(&0) || std::str::from_utf8(&bytes).is_err();
                        Ok(
                            json!({"binary":binary,"text":if binary { String::new() } else { String::from_utf8_lossy(&bytes).into_owned() }}),
                        )
                    }
                    Request::Diff {
                        path,
                        staged,
                        oid,
                        options,
                        ..
                    } => Ok(json!(git.diff_with(&path, staged, oid.as_deref(), options)?)),
                    Request::PreviewDiscard {
                        path,
                        target,
                        diff_fingerprint,
                        ..
                    } => {
                        let (fingerprint, _) =
                            operations::discard_snapshot(&git, &path, target, diff_fingerprint.as_deref())?;
                        Ok(json!(fingerprint))
                    }
                    Request::Discard {
                        path,
                        target,
                        fingerprint,
                        ..
                    } => {
                        operations::discard(&git, &path, target, &fingerprint)?;
                        Ok(Value::Null)
                    }
                    Request::Ignore {
                        path, target, untrack, ..
                    } => {
                        operations::ignore_and_untrack(&git, &path, target, untrack)?;
                        Ok(Value::Null)
                    }
                    Request::IgnoreTemplates { templates, .. } => {
                        Ok(json!(operations::add_ignore_templates(&git, &templates)?))
                    }
                    Request::Reset {
                        oid,
                        head,
                        branch,
                        mode,
                        ..
                    } => {
                        operations::reset(&git, &oid, &head, &branch, mode)?;
                        Ok(Value::Null)
                    }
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
                        context,
                        fingerprint,
                        ..
                    } => {
                        let options = DiffOptions::hunks(context);
                        let diff = git.diff_with(&path, staged, None, options)?;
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
                        let hunk = diff
                            .hunks
                            .get(index as usize)
                            .ok_or_else(|| AppError::new("stalePatch", "This hunk is no longer available."))?;
                        let header = diff.text.split("@@ ").next().unwrap_or_default();
                        let patch = format!("{header}{}", hunk.standalone(staged));
                        let mut args = vec!["apply", "--cached", "--whitespace=nowarn"];
                        if staged {
                            args.push("--reverse");
                        }
                        let mut check = args.clone();
                        check.push("--check");
                        git.run(&check, true, Some(patch.as_bytes()))?;
                        // Re-read immediately before applying; Git also verifies index/context.
                        if git.diff_with(&path, staged, None, options)?.fingerprint != fingerprint {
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
                            return Err(AppError::new("message", "Enter a single-line commit subject."));
                        }
                        let status = git.status(false)?;
                        let paused = status.operation.is_some() && status.split.is_none();
                        if paused || status.files.iter().any(|f| f.conflict) {
                            return Err(AppError::new(
                                "conflict",
                                "Finish or abort the in-progress operation before committing.",
                            ));
                        }
                        let mut command = git.command(true);
                        command.args(["commit", "-F", "-"]);
                        if let Some(oid) = &status.split {
                            rewrite::keep_author(&git, oid, &mut command)?;
                        }
                        let message = format!("{}\n\n{}", subject.trim(), body);
                        git.run_command(command, Some(message.as_bytes()))?;
                        if status.split.is_none() {
                            undo::record_head(&git, HeadChange::Commit, &status);
                        }
                        self.store.lock().unwrap().draft(
                            &info.path,
                            Some(Draft {
                                subject: String::new(),
                                body: String::new(),
                            }),
                        )?;
                        Ok(Value::Null)
                    }
                    Request::Amend {
                        head, branch, message, ..
                    } => {
                        rewrite::amend(&git, &head, &branch, &message)?;
                        Ok(Value::Null)
                    }
                    Request::ApplyCommit {
                        kind,
                        oid,
                        head,
                        branch,
                        mainline,
                        ..
                    } => {
                        rewrite::apply_commit(&git, kind, &oid, &head, &branch, mainline)?;
                        Ok(Value::Null)
                    }
                    Request::RebasePlan { head, start, .. } => Ok(json!(rewrite::plan(&git, &head, &start)?)),
                    Request::InteractiveRebase {
                        head,
                        branch,
                        start,
                        edits,
                        ..
                    } => {
                        rewrite::interactive(&git, &head, &branch, &start, &edits)?;
                        Ok(Value::Null)
                    }
                    Request::Worktrees { .. } => Ok(json!(worktrees::list(&git)?)),
                    Request::AddWorktree { path, start, .. } => {
                        worktrees::add(&git, &path, start)?;
                        Ok(Value::Null)
                    }
                    Request::RemoveWorktree { worktree, .. } => {
                        if let Ok(path) = Path::new(&worktree.path).canonicalize()
                            && self
                                .sessions
                                .lock()
                                .unwrap()
                                .values()
                                .any(|session| session.path == path)
                        {
                            return Err(AppError::new("worktree", "Close the worktree tab before removing it."));
                        }
                        worktrees::remove(&git, &worktree)?;
                        Ok(Value::Null)
                    }
                    Request::Branch {
                        action,
                        name,
                        target,
                        autostash,
                        ..
                    } => {
                        if action == "checkout" {
                            validate_oid(&name)?;
                        } else if action != "track" {
                            validate_ref(&git, &name)?;
                        }
                        if autostash && matches!(action.as_str(), "switch" | "checkout" | "track") {
                            let label = match action.as_str() {
                                "checkout" => format!("checking out {}", &name[..name.len().min(8)]),
                                "track" => format!("checking out {target}"),
                                _ => format!("switching to {name}"),
                            };
                            stash::around(&git, &label, || match action.as_str() {
                                "checkout" => git.run(&["switch", "--detach", &name], true, None).map(drop),
                                "track" => {
                                    validate_ref(&git, &target)?;
                                    operations::checkout_tracking(&git, &name, &target)
                                }
                                _ => git.run(&["switch", "--", &name], true, None).map(drop),
                            })?;
                            return Ok(Value::Null);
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
                            "recover" => {
                                validate_oid(&target)?;
                                git.run(&["branch", "--", &name, &target], true, None)?;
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
                                operations::checkout_tracking(&git, &name, &target)?;
                            }
                            "delete" => {
                                undo::delete_branch(&git, &name)?;
                            }
                            _ => return Err(AppError::new("action", "Unknown branch action.")),
                        }
                        Ok(Value::Null)
                    }
                    Request::Remote {
                        action,
                        remote,
                        branch,
                        autostash,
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
                                git.fetch(&remote, false)?;
                            }
                            "pull" => {
                                let status = git.status(false)?;
                                if autostash {
                                    operations::require_no_operation(&status)?;
                                } else if !status.files.is_empty() {
                                    return Err(AppError::new("dirty", "Commit or stash your changes before pulling."));
                                }
                                if status.upstream.is_none() {
                                    return Err(AppError::new("upstream", "Set an upstream before pulling."));
                                }
                                let stash = if autostash { "--autostash" } else { "--no-autostash" };
                                git.run(
                                    &["pull", "--ff-only", stash, "--no-recurse-submodules", "--progress"],
                                    true,
                                    None,
                                )?;
                            }
                            "push" => {
                                let source = if branch.is_empty() {
                                    git.status(false)?.branch
                                } else {
                                    branch
                                };
                                operations::push(&git, &remote, &source, &source, false, None, false)?;
                            }
                            "upstream" => {
                                if branch.is_empty() {
                                    return Err(AppError::new("upstream", "Choose a remote branch."));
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
                    Request::Fetch { remote, automatic, .. } => Ok(json!(operations::fetch(&git, &remote, automatic)?)),
                    Request::PushBranch {
                        remote,
                        source,
                        destination,
                        track,
                        expected_remote_tip,
                        tags,
                        ..
                    } => {
                        operations::push(
                            &git,
                            &remote,
                            &source,
                            &destination,
                            track,
                            expected_remote_tip.as_deref(),
                            tags,
                        )?;
                        Ok(Value::Null)
                    }
                    Request::ConfigureRemote { name, change, .. } => {
                        validate_ref(&git, &name)?;
                        match change {
                            RemoteChange::Add(url) => {
                                validate_remote_url(&url)?;
                                git.run(&["remote", "add", "--", &name, &url], true, None)?;
                            }
                            RemoteChange::SetUrl(url) => {
                                validate_remote_url(&url)?;
                                git.run(&["remote", "set-url", "--", &name, &url], true, None)?;
                            }
                            RemoteChange::Remove => {
                                git.run(&["remote", "remove", "--", &name], true, None)?;
                            }
                        }
                        Ok(Value::Null)
                    }
                    Request::Tag { name, action, .. } => {
                        operations::tag(&git, &name, action)?;
                        Ok(Value::Null)
                    }
                    Request::Integrate {
                        kind,
                        target,
                        head,
                        autostash,
                        ..
                    } => {
                        operations::integrate(&git, kind, &target, &head, autostash)?;
                        Ok(Value::Null)
                    }
                    Request::IntegrationStep { kind, step, .. } => {
                        operations::integration_step(&git, kind, step)?;
                        Ok(Value::Null)
                    }
                    Request::Conflict { path, .. } => Ok(json!(operations::conflict(&git, &path)?)),
                    Request::Resolve {
                        path,
                        fingerprint,
                        resolution,
                        ..
                    } => {
                        operations::resolve(&git, &path, &fingerprint, resolution)?;
                        Ok(Value::Null)
                    }
                    Request::Stashes { .. } => Ok(json!(operations::entries(&git, true)?)),
                    Request::SaveStash {
                        message,
                        include_untracked,
                        mode,
                        paths,
                        ..
                    } => {
                        stash::save(&git, &message, include_untracked, mode, &paths)?;
                        Ok(Value::Null)
                    }
                    Request::UseStash {
                        action,
                        selector,
                        oid,
                        index,
                        ..
                    } => {
                        stash::use_entry(&git, action, &selector, &oid, index)?;
                        Ok(Value::Null)
                    }
                    Request::StashDetails { oid, .. } => Ok(json!(stash::details(&git, &oid)?)),
                    Request::StashDiff {
                        oid,
                        path,
                        untracked,
                        options,
                        ..
                    } => Ok(json!(stash::diff(&git, &oid, &path, untracked, options)?)),
                    Request::StashBranch {
                        selector, oid, branch, ..
                    } => {
                        validate_ref(&git, &branch)?;
                        stash::branch(&git, &selector, &oid, &branch)?;
                        Ok(Value::Null)
                    }
                    Request::FlowStatus { .. } => Ok(json!(flow::status(&git)?)),
                    Request::FlowInit { config, .. } => {
                        flow::init(&git, &config)?;
                        Ok(Value::Null)
                    }
                    Request::FlowStart { kind, name, base, .. } => {
                        flow::start(&git, kind, &name, &base)?;
                        Ok(Value::Null)
                    }
                    Request::FlowFinish {
                        kind, name, options, ..
                    } => {
                        flow::finish(&git, kind, &name, &options)?;
                        Ok(Value::Null)
                    }
                    Request::FlowResume { abandon, .. } => {
                        flow::resume(&git, abandon)?;
                        Ok(Value::Null)
                    }
                    Request::Reflog { .. } => Ok(json!(operations::entries(&git, false)?)),
                    Request::UndoPreview { .. } => Ok(json!(undo::preview(&git)?)),
                    Request::Undo { id, .. } => Ok(json!(undo::undo(&git, &id)?)),
                    Request::Identity { name, email, .. } => {
                        crate::settings::set_identity(&git, &name, &email, None)?;
                        Ok(Value::Null)
                    }
                    Request::Draft { draft, .. } => Ok(json!(self.store.lock().unwrap().draft(&info.path, draft)?)),
                    Request::OpenExternal { editor, path, .. } => {
                        let prefs = self.store.lock().unwrap().preferences();
                        if editor {
                            if prefs.editor.is_empty() {
                                return Err(AppError::new("editor", "Set an editor executable in Settings."));
                            }
                            let selected = if let Some(p) = path {
                                validate_path(&p)?;
                                let resolved = session.path.join(p).canonicalize()?;
                                if !resolved.starts_with(&session.path) {
                                    return Err(AppError::new("invalidPath", "File is outside this repository."));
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
                    Request::Submodules { .. } => Ok(json!(tools::submodules(&git)?)),
                    Request::Submodule { action, paths, .. } => {
                        tools::submodule_action(&git, action, &paths)?;
                        Ok(Value::Null)
                    }
                    Request::AddSubmodule { url, path, .. } => {
                        validate_remote_url(&url)?;
                        tools::add_submodule(&git, &url, &path)?;
                        Ok(Value::Null)
                    }
                    Request::Lfs { .. } => Ok(json!(tools::lfs(&git)?)),
                    Request::LfsAction { action, .. } => Ok(json!(tools::lfs_action(&git, &action)?)),
                    Request::Bisect { .. } => Ok(json!(tools::bisect(&git)?)),
                    Request::BisectAction { action, .. } => Ok(json!(tools::bisect_action(&git, &action)?)),
                    Request::FormatPatch {
                        oid, count, directory, ..
                    } => Ok(json!(tools::format_patch(&git, &oid, count, &directory)?)),
                    Request::DiffPatch { staged, file, .. } => {
                        if info.bare {
                            return Err(AppError::new("bare", "Bare repositories have no working tree."));
                        }
                        Ok(json!(tools::diff_patch(&git, staged, &file)?))
                    }
                    Request::PreviewPatch { file, .. } => Ok(json!(tools::preview_patch(&git, &file)?)),
                    Request::ApplyPatch { file, mode, .. } => {
                        tools::apply_patch(&git, &file, mode)?;
                        Ok(Value::Null)
                    }
                    Request::ExternalTool {
                        merge,
                        path,
                        staged,
                        oid,
                        ..
                    } => {
                        tools::external_tool(&git, merge, &path, staged, oid.as_deref())?;
                        Ok(Value::Null)
                    }
                    _ => Err(AppError::new("request", "Unsupported request.")),
                }
            }
        }
    }
}
fn validate_remote_url(url: &str) -> Result<()> {
    let helper = url.split_once("::").is_some_and(|(name, _)| {
        !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"+.-".contains(&b))
    });
    let invalid = url.trim().is_empty() || url.starts_with('-') || url.contains(['\0', '\r', '\n']) || helper;
    let invalid_scheme = url.split_once("://").is_some_and(|(scheme, rest)| {
        !["https", "ssh", "file"].contains(&scheme)
            || (scheme == "https" && rest.split('/').next().unwrap_or("").contains('@'))
    });
    if invalid || invalid_scheme {
        return Err(AppError::new(
            "url",
            "Use HTTPS without embedded credentials, SSH, or a local path.",
        ));
    }
    Ok(())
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
        | Request::HistoryFrom { repo, .. }
        | Request::FileHistory { repo, .. }
        | Request::LineHistory { repo, .. }
        | Request::Blame { repo, .. }
        | Request::RestoreFile { repo, .. }
        | Request::StashDetails { repo, .. }
        | Request::StashDiff { repo, .. }
        | Request::StashBranch { repo, .. }
        | Request::FlowStatus { repo }
        | Request::FlowInit { repo, .. }
        | Request::FlowStart { repo, .. }
        | Request::FlowFinish { repo, .. }
        | Request::FlowResume { repo, .. }
        | Request::Compare { repo, .. }
        | Request::CompareDiff { repo, .. }
        | Request::RebasePlan { repo, .. }
        | Request::InteractiveRebase { repo, .. }
        | Request::Amend { repo, .. }
        | Request::ApplyCommit { repo, .. }
        | Request::Worktrees { repo }
        | Request::AddWorktree { repo, .. }
        | Request::RemoveWorktree { repo, .. }
        | Request::Refs { repo }
        | Request::CommitDetails { repo, .. }
        | Request::CommitMessage { repo, .. }
        | Request::Tree { repo, .. }
        | Request::Source { repo, .. }
        | Request::Diff { repo, .. }
        | Request::Stage { repo, .. }
        | Request::StageHunk { repo, .. }
        | Request::PreviewDiscard { repo, .. }
        | Request::Discard { repo, .. }
        | Request::Ignore { repo, .. }
        | Request::IgnoreTemplates { repo, .. }
        | Request::Reset { repo, .. }
        | Request::Fetch { repo, .. }
        | Request::Commit { repo, .. }
        | Request::Branch { repo, .. }
        | Request::Remote { repo, .. }
        | Request::PushBranch { repo, .. }
        | Request::ConfigureRemote { repo, .. }
        | Request::Tag { repo, .. }
        | Request::Integrate { repo, .. }
        | Request::IntegrationStep { repo, .. }
        | Request::Conflict { repo, .. }
        | Request::Resolve { repo, .. }
        | Request::Stashes { repo }
        | Request::SaveStash { repo, .. }
        | Request::UseStash { repo, .. }
        | Request::Reflog { repo }
        | Request::UndoPreview { repo }
        | Request::Undo { repo, .. }
        | Request::Identity { repo, .. }
        | Request::Draft { repo, .. }
        | Request::OpenExternal { repo, .. }
        | Request::Submodules { repo }
        | Request::Submodule { repo, .. }
        | Request::AddSubmodule { repo, .. }
        | Request::Lfs { repo }
        | Request::LfsAction { repo, .. }
        | Request::Bisect { repo }
        | Request::BisectAction { repo, .. }
        | Request::FormatPatch { repo, .. }
        | Request::DiffPatch { repo, .. }
        | Request::PreviewPatch { repo, .. }
        | Request::ApplyPatch { repo, .. }
        | Request::ExternalTool { repo, .. } => Some(repo),
        _ => None,
    }
}
