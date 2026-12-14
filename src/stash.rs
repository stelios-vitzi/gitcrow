//! Stash entries: saving (whole tree, staged only, selected paths), inspecting,
//! applying, branching, and stashing around a branch switch.
use crate::{
    git::{Git, validate_oid, validate_path},
    history_tools::changed_files,
    model::*,
};

fn require_no_operation(status: &Status, doing: &str) -> Result<()> {
    if status.operation.is_some() || status.files.iter().any(|f| f.conflict) {
        return Err(AppError::new(
            "operation",
            format!("Finish the current operation and resolve conflicts before {doing}."),
        ));
    }
    Ok(())
}

/// Tracked changes, i.e. what a stash without `--include-untracked` would save.
fn has_tracked_changes(status: &Status) -> bool {
    status.files.iter().any(|f| f.index != "?")
}

pub fn save(git: &Git, message: &str, include_untracked: bool, mode: StashMode, paths: &[String]) -> Result<()> {
    let status = git.status(false)?;
    require_no_operation(&status, "stashing")?;
    if status.head == "(initial)" {
        return Err(AppError::new(
            "stash",
            "Create the first commit before stashing changes.",
        ));
    }
    if mode == StashMode::Staged && include_untracked {
        return Err(AppError::new(
            "stash",
            "Untracked files cannot be stashed together with staged-only changes.",
        ));
    }
    for path in paths {
        validate_path(path)?;
    }
    let selected = |file: &FileChange| {
        paths.is_empty()
            || paths
                .iter()
                .any(|p| *p == file.path || file.old_path.as_deref() == Some(p.as_str()))
    };
    let available = status.files.iter().filter(|f| selected(f)).any(|f| match mode {
        StashMode::Staged => f.index != "." && f.index != "?",
        _ => include_untracked || f.index != "?",
    });
    if !available {
        return Err(AppError::new("stash", "There are no selected changes to stash."));
    }
    // Stash uses its own pathspecs when cleaning the untracked files it just saved,
    // so selected paths are passed as explicit literal pathspecs.
    let mut args = vec!["--no-literal-pathspecs".to_owned(), "stash".into(), "push".into()];
    if include_untracked {
        args.push("--include-untracked".into());
    }
    match mode {
        StashMode::All => {}
        StashMode::Staged => args.push("--staged".into()),
        StashMode::KeepIndex => args.push("--keep-index".into()),
    }
    if !message.trim().is_empty() {
        args.extend(["--message".into(), message.trim().into()]);
    }
    if !paths.is_empty() {
        args.push("--".into());
        args.extend(paths.iter().map(|p| format!(":(top,literal){p}")));
    }
    let mut command = git.command(true);
    command.args(&args);
    git.run_command(command, None)?;
    Ok(())
}

fn valid_selector(selector: &str) -> bool {
    selector
        .strip_prefix("stash@{")
        .and_then(|s| s.strip_suffix('}'))
        .is_some_and(|index| !index.is_empty() && index.bytes().all(|b| b.is_ascii_digit()))
}

/// The selector still names the entry the user picked.
fn matches(git: &Git, selector: &str, oid: &str) -> bool {
    valid_selector(selector)
        && git
            .text(&["rev-parse", "--verify", "--end-of-options", selector], false)
            .is_ok_and(|current| current.trim() == oid)
}

fn stale() -> AppError {
    AppError::new("stale", "The stash list changed. Reopen it and select the entry again.")
}

fn apply(git: &Git, oid: &str, index: bool) -> Result<()> {
    let mut args = vec!["--no-literal-pathspecs", "stash", "apply"];
    if index {
        args.push("--index");
    }
    args.push(oid);
    git.run(&args, true, None).map(drop).map_err(|error| {
        if error.code == "git" && git.status(false).is_ok_and(|s| s.files.iter().any(|f| f.conflict)) {
            AppError::new(
                "conflict",
                "The stash was kept. Resolve the working tree conflicts before continuing.",
            )
        } else if index && error.message.contains("--index") {
            AppError::new(
                "stash",
                "The staged changes in this stash no longer apply to the index. Apply it without restoring staged changes.",
            )
        } else {
            error
        }
    })
}

pub fn use_entry(git: &Git, action: StashAction, selector: &str, oid: &str, index: bool) -> Result<()> {
    validate_oid(oid)?;
    if !matches!(action, StashAction::Drop) {
        require_no_operation(&git.status(false)?, "applying a stash")?;
    }
    if !matches(git, selector, oid) {
        return Err(stale());
    }
    if !matches!(action, StashAction::Drop) {
        apply(git, oid, index)?;
        if matches!(action, StashAction::Apply) {
            return Ok(());
        }
        if !matches(git, selector, oid) {
            return Err(AppError::new(
                "stale",
                "The stash was applied. The stash list changed, so no entry was dropped.",
            ));
        }
    }
    git.run(&["stash", "drop", selector], true, None)?;
    Ok(())
}

/// The base, index and untracked-files parents of a stash commit.
fn parents(git: &Git, oid: &str) -> Result<Vec<String>> {
    validate_oid(oid)?;
    let line = git.text(&["rev-list", "--parents", "-n", "1", oid, "--"], false)?;
    let parents = line.split_whitespace().skip(1).map(str::to_owned).collect::<Vec<_>>();
    if parents.len() < 2
        || !git
            .text(&["stash", "list", "--format=%H"], false)?
            .lines()
            .any(|l| l == oid)
    {
        return Err(stale());
    }
    Ok(parents)
}

pub fn details(git: &Git, oid: &str) -> Result<StashDetails> {
    let parents = parents(git, oid)?;
    let changes = changed_files(git, &[&parents[0], oid])?;
    let staged = changed_files(git, &[&parents[0], &parents[1]])?
        .into_iter()
        .map(|c| c.path)
        .collect();
    let untracked = match parents.get(2) {
        Some(untracked) => changed_files(git, &[untracked])?,
        None => Vec::new(),
    };
    Ok(StashDetails {
        base: parents[0].clone(),
        changes,
        staged,
        untracked,
    })
}

pub fn diff(git: &Git, oid: &str, path: &str, untracked: bool, options: DiffOptions) -> Result<Diff> {
    let parents = parents(git, oid)?;
    if untracked {
        let commit = parents
            .get(2)
            .ok_or_else(|| AppError::new("stash", "This stash has no untracked files."))?;
        let empty = git.text(&["hash-object", "-t", "tree", "--stdin"], false)?;
        git.compare_diff(path, empty.trim(), commit, options)
    } else {
        git.compare_diff(path, &parents[0], oid, options)
    }
}

/// `git stash branch`: a new branch at the stash's base, with the stash applied and dropped.
pub fn branch(git: &Git, selector: &str, oid: &str, name: &str) -> Result<()> {
    validate_oid(oid)?;
    let status = git.status(false)?;
    require_no_operation(&status, "creating a branch from a stash")?;
    if has_tracked_changes(&status) {
        return Err(AppError::new(
            "dirty",
            "Commit or stash local changes before creating a branch from a stash.",
        ));
    }
    if !matches(git, selector, oid) {
        return Err(stale());
    }
    git.run(&["check-ref-format", "--branch", name], false, None)?;
    if git
        .run(
            &["show-ref", "--verify", "--quiet", "--", &format!("refs/heads/{name}")],
            false,
            None,
        )
        .is_ok()
    {
        return Err(AppError::new("branch", "A branch with this name already exists."));
    }
    git.run(
        &["--no-literal-pathspecs", "stash", "branch", name, selector],
        true,
        None,
    )
    .map_err(|error| {
        if git.status(false).is_ok_and(|s| s.files.iter().any(|f| f.conflict)) {
            AppError::new(
                "conflict",
                "The branch was created but the stash did not apply cleanly. It was kept; resolve the conflicts.",
            )
        } else {
            error
        }
    })?;
    Ok(())
}

/// Run `change` (a switch or checkout) with tracked changes stashed, then restore them.
/// If restoring conflicts, the stash is kept so nothing is lost.
pub fn around(git: &Git, label: &str, change: impl FnOnce() -> Result<()>) -> Result<()> {
    let status = git.status(false)?;
    require_no_operation(&status, "switching")?;
    if !has_tracked_changes(&status) {
        return change();
    }
    let tip = || {
        git.text(&["rev-parse", "--verify", "--quiet", "refs/stash"], false)
            .ok()
    };
    let before = tip();
    let message = format!("VijiGit: autostash before {label}");
    git.run(
        &["--no-literal-pathspecs", "stash", "push", "--message", &message],
        true,
        None,
    )?;
    let Some(stash) = tip().filter(|after| Some(after) != before.as_ref()) else {
        return change();
    };
    let stash = stash.trim().to_owned();
    let restore = |index: bool| -> Result<()> {
        // Prefer the staged/unstaged split; fall back to a plain apply when the index differs.
        apply(git, &stash, index).or_else(|error| {
            if index && error.code == "stash" {
                apply(git, &stash, false)
            } else {
                Err(error)
            }
        })?;
        if matches(git, "stash@{0}", &stash) {
            git.run(&["stash", "drop", "stash@{0}"], true, None)?;
        }
        Ok(())
    };
    if let Err(error) = change() {
        restore(true).map_err(|_| {
            AppError::new(
                &error.code,
                format!(
                    "{} Your changes are saved in the stash “{message}”.",
                    error.message.trim()
                ),
            )
        })?;
        return Err(error);
    }
    restore(true).map_err(|error| {
        if error.code == "conflict" {
            AppError::new(
                "conflict",
                format!(
                    "Switched, but your stashed changes conflict here. They are kept in the stash “{message}”; resolve the conflicts."
                ),
            )
        } else {
            error
        }
    })
}
