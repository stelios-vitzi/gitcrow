use crate::{
    git::{Git, validate_oid},
    model::{AppError, Result, Worktree, WorktreeStart},
};
use std::path::{Component, Path};

pub fn list(git: &Git) -> Result<Vec<Worktree>> {
    let data = git.run(&["worktree", "list", "--porcelain", "-z"], false, None)?;
    let mut worktrees = Vec::<Worktree>::new();
    for field in data.split(|b| *b == 0) {
        if let Some(path) = field.strip_prefix(b"worktree ") {
            worktrees.push(Worktree {
                path: std::str::from_utf8(path)
                    .map_err(|_| AppError::new("worktree", "A worktree path is not valid UTF-8."))?
                    .into(),
                oid: String::new(),
                branch: None,
                main: worktrees.is_empty(),
                bare: false,
                locked: false,
                prunable: false,
            });
        } else if let Some(worktree) = worktrees.last_mut() {
            let line = String::from_utf8_lossy(field);
            let (field, value) = line.split_once(' ').unwrap_or((&line, ""));
            match field {
                "HEAD" => worktree.oid = value.into(),
                "branch" => worktree.branch = Some(value.trim_start_matches("refs/heads/").into()),
                "bare" => worktree.bare = true,
                "locked" => worktree.locked = true,
                "prunable" => worktree.prunable = true,
                _ => {}
            }
        }
    }
    Ok(worktrees)
}

pub fn add(git: &Git, path: &str, start: WorktreeStart) -> Result<()> {
    let target = Path::new(path);
    if !target.is_absolute()
        || path.contains('\0')
        || target
            .components()
            .any(|c| matches!(c, Component::ParentDir) || c.as_os_str().eq_ignore_ascii_case(".git"))
    {
        return Err(AppError::new(
            "worktree",
            "Enter an absolute path for the new worktree.",
        ));
    }
    let branch_ref = |branch: &str| -> Result<String> {
        if branch.starts_with('-') {
            return Err(AppError::new("branch", "Enter a valid local branch name."));
        }
        let full_ref = format!("refs/heads/{branch}");
        git.run(&["check-ref-format", &full_ref], false, None)?;
        Ok(full_ref)
    };
    let args = ["worktree", "add", "--no-guess-remote"];
    match start {
        WorktreeStart::Existing { branch, oid } => {
            validate_oid(&oid)?;
            let full_ref = branch_ref(&branch)?;
            let tip = git.text(&["show-ref", "--verify", "--hash", "--", &full_ref], false)?;
            if tip.trim() != oid {
                return Err(AppError::new("stale", "The branch tip changed. Refresh and try again."));
            }
            git.run(&[&args[..], &["--", path, &branch]].concat(), true, None)?;
        }
        WorktreeStart::New { branch, oid } => {
            validate_oid(&oid)?;
            branch_ref(&branch)?;
            git.run(&[&args[..], &["-b", &branch, "--", path, &oid]].concat(), true, None)?;
        }
        WorktreeStart::Detached { oid } => {
            validate_oid(&oid)?;
            git.run(&[&args[..], &["--detach", "--", path, &oid]].concat(), true, None)?;
        }
    }
    Ok(())
}

pub fn remove(git: &Git, expected: &Worktree) -> Result<()> {
    let current = list(git)?
        .into_iter()
        .find(|w| w.path == expected.path && w.oid == expected.oid && w.branch == expected.branch)
        .ok_or_else(|| AppError::new("stale", "The selected worktree changed. Refresh and try again."))?;
    if current.main || current.locked || current.prunable || current.bare {
        return Err(AppError::new(
            "worktree",
            "Select an available, unlocked linked worktree.",
        ));
    }
    let path = Path::new(&current.path).canonicalize()?;
    if git.cwd.canonicalize()? == path {
        return Err(AppError::new(
            "worktree",
            "Switch to another worktree before removing this one.",
        ));
    }
    let mut linked = git.clone();
    linked.cwd = path;
    let status = linked.status(false)?;
    crate::operations::require_clean(&status)?;
    let ignored = linked.run(
        &["ls-files", "--others", "--ignored", "--exclude-standard", "-z"],
        false,
        None,
    )?;
    if !ignored.is_empty() {
        return Err(AppError::new(
            "dirty",
            "Move or remove ignored files before removing this worktree.",
        ));
    }
    git.run(&["worktree", "remove", "--", &current.path], true, None)?;
    Ok(())
}
