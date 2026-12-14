//! Undo for commits, amends, resets and branch deletions made in VijiGit.
//!
//! Each of them adds an entry to a short journal in the worktree's Git directory. An
//! entry is offered only while the repository is still where the operation left it, so
//! an entry overtaken by other work is skipped instead of rewriting that work.
use crate::{
    git::{Git, validate_oid},
    model::*,
    operations::{require_no_operation, save_recovery_ref},
};
use std::fs;
use uuid::Uuid;

const STATE: &str = "vijigit-undo.json";
const LIMIT: usize = 20;

fn state_path(git: &Git) -> Result<std::path::PathBuf> {
    let path = git.text(&["rev-parse", "--git-path", STATE], false)?;
    Ok(git.cwd.join(path.trim_end_matches(['\r', '\n'])))
}

/// Oldest first. An unreadable journal only means there is nothing to undo.
fn load(git: &Git) -> Result<Vec<UndoEntry>> {
    let path = state_path(git)?;
    if !fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file() && meta.len() <= 1024 * 1024) {
        return Ok(Vec::new());
    }
    Ok(serde_json::from_slice(&fs::read(path)?).unwrap_or_default())
}

fn save(git: &Git, entries: &[UndoEntry]) -> Result<()> {
    let json = serde_json::to_vec(entries).map_err(|e| AppError::new("undo", e.to_string()))?;
    fs::write(state_path(git)?, json)?;
    Ok(())
}

/// The operation already succeeded, so a journal that cannot be written is only logged.
fn record(git: &Git, action: impl FnOnce() -> Result<UndoAction>) {
    let result = action().and_then(|action| {
        let mut entries = load(git)?;
        entries.push(UndoEntry {
            id: Uuid::new_v4().to_string(),
            action,
        });
        let excess = entries.len().saturating_sub(LIMIT);
        save(git, &entries[excess..])
    });
    if let Err(error) = result {
        crate::log::warn(&format!("Undo was not recorded: [{}] {}", error.code, error.message));
    }
}

/// Record that `change` moved HEAD away from `before`, the status read just before it.
pub fn record_head(git: &Git, change: HeadChange, before: &Status) {
    record(git, || {
        let after = git.text(&["rev-parse", "--verify", "HEAD"], false)?.trim().to_owned();
        Ok(UndoAction::Head {
            change,
            branch: before.branch.clone(),
            // "(initial)" when there was no commit yet.
            before: validate_oid(&before.head).is_ok().then(|| before.head.clone()),
            after,
        })
    });
}

/// Save what a reset is about to drop: the staged changes for Mixed, and the working
/// copies of tracked files too for Hard. Nothing in the repository is touched.
pub fn snapshot(git: &Git, mode: ResetMode, status: &Status) -> Result<Option<String>> {
    let dropped = status.files.iter().any(|file| match mode {
        ResetMode::Soft => false,
        ResetMode::Mixed => staged(file),
        ResetMode::Hard => tracked(file),
    });
    if !dropped {
        return Ok(None);
    }
    let oid = git.text(
        &[
            "--no-literal-pathspecs",
            "stash",
            "create",
            "VijiGit: uncommitted changes before reset",
        ],
        true,
    )?;
    let oid = oid.trim();
    if oid.is_empty() {
        return Ok(None);
    }
    validate_oid(oid)?;
    save_recovery_ref(git, "reset-changes", oid)?;
    Ok(Some(oid.to_owned()))
}

/// Delete a merged branch, remembering its tip and upstream settings.
pub fn delete_branch(git: &Git, name: &str) -> Result<()> {
    let reference = format!("refs/heads/{name}");
    let oid = git
        .text(&["rev-parse", "--verify", "--end-of-options", &reference], false)?
        .trim()
        .to_owned();
    validate_oid(&oid)?;
    let prefix = format!("branch.{name}.");
    let config = git
        .text(&["config", "--local", "--list", "-z"], false)?
        .split_terminator('\0')
        .filter_map(|entry| entry.split_once('\n'))
        .filter(|(key, _)| branch_setting(key, &prefix))
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect();
    save_recovery_ref(git, "branch-delete", &oid)?;
    git.run(&["branch", "-d", "--", name], true, None)?;
    record(git, || {
        Ok(UndoAction::DeleteBranch {
            name: name.to_owned(),
            oid,
            config,
        })
    });
    Ok(())
}

/// `branch.a.` also starts the keys of a branch named `a.b`; variable names have no dot.
fn branch_setting(key: &str, prefix: &str) -> bool {
    key.strip_prefix(prefix)
        .is_some_and(|variable| !variable.is_empty() && !variable.contains('.'))
}

fn staged(file: &FileChange) -> bool {
    file.index != "." && file.index != "?"
}

fn tracked(file: &FileChange) -> bool {
    file.index != "?"
}

/// Whether the repository is still where this operation left it.
fn applies(git: &Git, action: &UndoAction, status: &Status) -> bool {
    match action {
        UndoAction::Head { branch, after, .. } => status.head == *after && status.branch == *branch,
        UndoAction::DeleteBranch { name, .. } => git
            .run(
                &["show-ref", "--verify", "--quiet", "--", &format!("refs/heads/{name}")],
                false,
                None,
            )
            .is_err(),
    }
}

/// Local changes that undoing would overwrite.
fn blocker(action: &UndoAction, status: &Status) -> Option<&'static str> {
    let UndoAction::Head {
        change: HeadChange::Reset { mode, .. },
        ..
    } = action
    else {
        return None;
    };
    match mode {
        ResetMode::Mixed if status.files.iter().any(staged) => {
            Some("Unstage your changes first. Undoing this reset replaces the index.")
        }
        ResetMode::Hard if status.files.iter().any(tracked) => {
            Some("Commit or stash your changes first. Undoing this reset replaces the working files.")
        }
        _ => None,
    }
}

/// The most recent operation that can still be undone.
pub fn preview(git: &Git) -> Result<Option<UndoPreview>> {
    let status = git.status(false)?;
    require_no_operation(&status)?;
    let Some(entry) = load(git)?
        .into_iter()
        .rev()
        .find(|entry| applies(git, &entry.action, &status))
    else {
        return Ok(None);
    };
    let (shown, moved) = match &entry.action {
        UndoAction::Head {
            change: HeadChange::Reset { .. },
            before: Some(before),
            ..
        } => (before, None),
        UndoAction::Head { after, .. } => (after, Some(after)),
        UndoAction::DeleteBranch { oid, .. } => (oid, None),
    };
    let subject = git.commit_message(shown)?.lines().next().unwrap_or_default().to_owned();
    // Only a commit that leaves the branch matters to people who already fetched it.
    let published = match moved {
        Some(oid) => !git
            .text(&["for-each-ref", "--count=1", "--contains", oid, "refs/remotes"], false)?
            .trim()
            .is_empty(),
        None => false,
    };
    Ok(Some(UndoPreview {
        blocked: blocker(&entry.action, &status).map(str::to_owned),
        entry,
        subject,
        published,
    }))
}

/// Undo the entry shown by [`preview`]. Undoing a commit returns its message, so it can
/// go back into the composer.
pub fn undo(git: &Git, id: &str) -> Result<Option<Draft>> {
    let status = git.status(false)?;
    require_no_operation(&status)?;
    let mut entries = load(git)?;
    let index = entries
        .iter()
        .position(|entry| entry.id == id && applies(git, &entry.action, &status))
        .ok_or_else(|| AppError::new("stale", "The repository changed, so this can no longer be undone."))?;
    let action = entries[index].action.clone();
    if let Some(reason) = blocker(&action, &status) {
        return Err(AppError::new("dirty", reason));
    }
    // Runs once the main step is done: a failure after it must not offer the entry again.
    let mut finished = || {
        entries.remove(index);
        if let Err(error) = save(git, &entries) {
            crate::log::warn(&format!("Undo journal was not updated: {}", error.message));
        }
    };
    match action {
        UndoAction::Head {
            change, before, after, ..
        } => {
            validate_oid(&after)?;
            if let Some(before) = &before {
                validate_oid(before)?;
            }
            let draft = match change {
                HeadChange::Commit => Some(message(git, &after)?),
                _ => None,
            };
            // Keeps the undone state reachable from Recovery history.
            save_recovery_ref(git, "undo", &after)?;
            let Some(before) = before else {
                // The first commit: the branch is unborn again and the index stays staged.
                git.run(&["update-ref", "-d", "HEAD", &after], true, None)?;
                finished();
                return Ok(draft);
            };
            let reset = |mode: &str| git.run(&["reset", mode, "--no-recurse-submodules", &before, "--"], true, None);
            match change {
                HeadChange::Commit
                | HeadChange::Amend
                | HeadChange::Reset {
                    mode: ResetMode::Soft, ..
                } => {
                    reset("--soft")?;
                    finished();
                }
                HeadChange::Reset {
                    mode: ResetMode::Mixed,
                    changes,
                } => {
                    reset("--mixed")?;
                    finished();
                    if let Some(changes) = changes {
                        validate_oid(&changes)?;
                        // The second parent of a stash commit is the index; -i leaves the working files alone.
                        git.run(&["read-tree", "-i", "-m", &format!("{changes}^2")], true, None)
                            .map_err(|error| unrestored(&error))?;
                    }
                }
                HeadChange::Reset {
                    mode: ResetMode::Hard,
                    changes,
                } => {
                    // Unlike --hard, --keep refuses to overwrite files Git does not track.
                    reset("--keep")?;
                    finished();
                    if let Some(changes) = changes {
                        validate_oid(&changes)?;
                        git.run(
                            &["--no-literal-pathspecs", "stash", "apply", "--index", &changes],
                            true,
                            None,
                        )
                        .map_err(|error| unrestored(&error))?;
                    }
                }
            }
            Ok(draft)
        }
        UndoAction::DeleteBranch { name, oid, config } => {
            validate_oid(&oid)?;
            git.run(&["check-ref-format", "--branch", &name], false, None)?;
            git.run(&["branch", "--no-track", "--", &name, &oid], true, None)?;
            finished();
            let prefix = format!("branch.{name}.");
            for (key, value) in config.iter().filter(|(key, _)| branch_setting(key, &prefix)) {
                git.run(&["config", "--local", "--add", key, value], true, None)
                    .map_err(|error| {
                        AppError::new(
                            &error.code,
                            format!(
                                "{name} was restored, but not its upstream settings. {}",
                                error.message.trim()
                            ),
                        )
                    })?;
            }
            Ok(None)
        }
    }
}

fn unrestored(error: &AppError) -> AppError {
    AppError::new(
        &error.code,
        format!(
            "The reset was undone, but your uncommitted changes were not restored. They are saved in Recovery history. {}",
            error.message.trim()
        ),
    )
}

fn message(git: &Git, oid: &str) -> Result<Draft> {
    let message = git.commit_message(oid)?;
    let message = message.trim_end();
    let (subject, body) = message.split_once('\n').unwrap_or((message, ""));
    Ok(Draft {
        subject: subject.trim().to_owned(),
        body: body.trim_start_matches(['\n', '\r']).to_owned(),
    })
}
