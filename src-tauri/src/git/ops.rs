use crate::user_identity;
use git2::{
    build::{CheckoutBuilder, RepoBuilder},
    BranchType, CherrypickOptions, Diff, DiffFormat, DiffOptions, FetchOptions, Oid, Repository,
    ResetType, Sort, Status, StatusOptions,
};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::thread;

#[derive(Debug, Serialize)]
pub struct RepoSummary {
    pub path: String,
    pub branch: String,
}

#[derive(Debug, Serialize)]
pub struct FileEntry {
    pub path: String,
    pub label: String,
}

#[derive(Debug, Serialize)]
pub struct GitStatusSnapshot {
    pub branch: String,
    pub staged: Vec<FileEntry>,
    pub unstaged: Vec<FileEntry>,
    pub untracked: Vec<FileEntry>,
    pub conflicts: Vec<FileEntry>,
}

#[derive(Debug, Serialize)]
pub struct GitConflictState {
    pub has_conflicts: bool,
    pub in_progress_operation: Option<String>,
    pub conflicted_paths: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct LogEntry {
    pub id: String,
    pub summary: String,
    pub body: String,
    pub author: String,
    pub time_unix: i64,
}

#[derive(Debug, Serialize)]
pub struct GraphCommit {
    pub id: String,
    pub parents: Vec<String>,
    pub summary: String,
    pub author: String,
    pub time_unix: i64,
    /// Branch ref names (local or remote) whose tip is this commit, e.g. `main`, `origin/main`.
    pub ref_names: Vec<String>,
    /// Whether this commit is the current `HEAD` (checked out).
    pub is_head: bool,
}

#[derive(Debug, Serialize)]
pub struct BranchInfo {
    pub name: String,
    pub is_head: bool,
    pub is_remote: bool,
}

pub fn list_tags(repo: &Repository) -> Result<Vec<String>, String> {
    let names = repo.tag_names(None).map_err(|e| e.to_string())?;
    let mut out = names
        .iter()
        .flatten()
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>();
    out.sort();
    out.dedup();
    Ok(out)
}

pub fn list_stashes(repo: &Repository) -> Result<Vec<String>, String> {
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository is not supported".to_string())?;
    let mut cmd = Command::new("git");
    cmd.current_dir(wd).args(["stash", "list", "--pretty=%gd %s"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("Could not run git stash list: {e}"))?;
    if !out.status.success() {
        return Err(format_git_cli_failure(&["stash", "list"], &out));
    }
    let mut rows = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect::<Vec<_>>();
    rows.sort();
    Ok(rows)
}

pub fn list_submodules(repo: &Repository) -> Result<Vec<String>, String> {
    let mut out = repo
        .submodules()
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|s| s.path().to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>();
    out.sort();
    out.dedup();
    Ok(out)
}

/// Local and remote branch names (locals first, then remotes; each group sorted by name only so
/// order stays stable when `HEAD` changes).
pub fn list_branches(repo: &Repository) -> Result<Vec<BranchInfo>, String> {
    let head_shorthand = repo
        .head()
        .ok()
        .and_then(|h| h.shorthand().map(|s| s.to_string()));

    let mut locals = Vec::new();
    let mut remotes = Vec::new();

    for bt in [BranchType::Local, BranchType::Remote] {
        let branches = repo.branches(Some(bt)).map_err(|e| e.to_string())?;
        for entry in branches {
            let (branch, _) = entry.map_err(|e| e.to_string())?;
            let name = branch
                .name()
                .map_err(|e| e.to_string())?
                .unwrap_or("")
                .to_string();
            if name.is_empty() {
                continue;
            }
            let is_head = bt == BranchType::Local
                && head_shorthand
                    .as_ref()
                    .map(|h| h == &name)
                    .unwrap_or(false);
            let info = BranchInfo {
                name,
                is_head,
                is_remote: bt == BranchType::Remote,
            };
            if bt == BranchType::Local {
                locals.push(info);
            } else {
                remotes.push(info);
            }
        }
    }

    locals.sort_by(|a, b| a.name.cmp(&b.name));
    remotes.sort_by(|a, b| a.name.cmp(&b.name));
    locals.extend(remotes);
    Ok(locals)
}

/// Run `git` in the repo working tree (same behavior as the Git CLI). Used for checkouts so the
/// working directory matches the target branch/commit — libgit2 `checkout_head` + `SAFE` can leave
/// files on disk that were removed on the branch you switch to (they may show as untracked).
fn run_git_in_workdir(wd: &Path, args: &[&str]) -> Result<(), String> {
    let mut cmd = Command::new("git");
    cmd.current_dir(wd).args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("Could not run git (is it installed and on PATH?): {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    Err(format_git_cli_failure(args, &out))
}

fn format_git_cli_failure(args: &[&str], out: &Output) -> String {
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let detail = if !stderr.is_empty() {
        stderr
    } else if !stdout.is_empty() {
        stdout
    } else {
        return format!("git {} failed ({})", args.join(" "), out.status);
    };
    format!("git {} failed: {detail}", args.join(" "))
}

pub fn checkout_local_branch(repo: &Repository, name: &str) -> Result<(), String> {
    let n = name.trim();
    if n.is_empty() {
        return Err("Branch name is empty".to_string());
    }
    if repo.find_branch(n, BranchType::Local).is_err() {
        return Err(format!("No local branch named \"{n}\""));
    }
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository is not supported".to_string())?;
    run_git_in_workdir(wd, &["checkout", n])
}

/// Check out a specific commit (detached HEAD).
pub fn checkout_detached(repo: &Repository, oid_hex: &str) -> Result<(), String> {
    let oid = oid_hex.trim();
    if oid.is_empty() {
        return Err("Commit id is empty".to_string());
    }
    Oid::from_str(oid).map_err(|e| e.to_string())?;
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository is not supported".to_string())?;
    run_git_in_workdir(wd, &["checkout", "--detach", oid])
}

/// Create a branch at `oid_hex`. Optionally check it out.
pub fn create_branch_at(
    repo: &Repository,
    branch_name: &str,
    oid_hex: &str,
    checkout: bool,
) -> Result<(), String> {
    let name = branch_name.trim();
    if name.is_empty() {
        return Err("Branch name is empty".to_string());
    }
    let oid = Oid::from_str(oid_hex.trim()).map_err(|e| e.to_string())?;
    let commit = repo.find_commit(oid).map_err(|e| e.to_string())?;
    repo.branch(name, &commit, false).map_err(|e| e.to_string())?;
    if checkout {
        checkout_local_branch(repo, name)?;
    }
    Ok(())
}

pub fn create_tag_at_head(repo: &Repository, tag_name: &str) -> Result<(), String> {
    let name = tag_name.trim();
    if name.is_empty() {
        return Err("Tag name is empty".to_string());
    }
    let head = repo.head().map_err(|e| e.to_string())?;
    let commit = head.peel_to_commit().map_err(|e| e.to_string())?;
    repo.tag_lightweight(name, commit.as_object(), false)
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn create_stash(repo: &Repository, message: &str) -> Result<(), String> {
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository is not supported".to_string())?;
    let msg = message.trim();
    if msg.is_empty() {
        run_git_in_workdir(wd, &["stash", "push"])
    } else {
        run_git_in_workdir(wd, &["stash", "push", "-m", msg])
    }
}

fn repo_gitignore_path(repo: &Repository) -> Result<PathBuf, String> {
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository is not supported".to_string())?;
    Ok(wd.join(".gitignore"))
}

pub fn gitignore_exists(repo: &Repository) -> Result<bool, String> {
    Ok(repo_gitignore_path(repo)?.exists())
}

pub fn create_gitignore(repo: &Repository) -> Result<(), String> {
    let p = repo_gitignore_path(repo)?;
    if p.exists() {
        return Ok(());
    }
    std::fs::write(&p, "").map_err(|e| e.to_string())
}

pub fn add_gitignore_entry(repo: &Repository, target_path: &str, is_dir: bool) -> Result<(), String> {
    let p = repo_gitignore_path(repo)?;
    if !p.exists() {
        std::fs::write(&p, "").map_err(|e| e.to_string())?;
    }
    let raw = target_path.trim();
    if raw.is_empty() {
        return Err("Path is empty".to_string());
    }
    let mut entry = raw.replace('\\', "/");
    while entry.starts_with("./") {
        entry = entry[2..].to_string();
    }
    while entry.starts_with('/') {
        entry = entry[1..].to_string();
    }
    if is_dir && !entry.ends_with('/') {
        entry.push('/');
    }
    if !is_dir && entry.ends_with('/') {
        entry.pop();
    }
    if entry.is_empty() {
        return Err("Path is invalid".to_string());
    }

    let existing = std::fs::read_to_string(&p).unwrap_or_default();
    let mut present = false;
    for ln in existing.lines() {
        let s = ln.trim();
        if s == entry {
            present = true;
            break;
        }
    }
    if present {
        return Ok(());
    }

    let mut out = existing;
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(&entry);
    out.push('\n');
    std::fs::write(&p, out).map_err(|e| e.to_string())
}

fn normalize_stash_ref(raw: &str) -> Result<String, String> {
    let t = raw.trim();
    if t.is_empty() {
        return Err("Stash reference is empty".to_string());
    }
    if let Some((left, _)) = t.split_once(':') {
        return normalize_stash_ref(left);
    }
    if t.starts_with("stash@{") && t.ends_with('}') {
        return Ok(t.to_string());
    }
    if t.chars().all(|c| c.is_ascii_digit()) {
        return Ok(format!("stash@{{{t}}}"));
    }
    Err("Invalid stash reference".to_string())
}

pub fn stash_apply(repo: &Repository, stash_ref: &str) -> Result<(), String> {
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository is not supported".to_string())?;
    let rf = normalize_stash_ref(stash_ref)?;
    run_git_in_workdir(wd, &["stash", "apply", rf.as_str()])
}

pub fn stash_pop(repo: &Repository, stash_ref: &str) -> Result<(), String> {
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository is not supported".to_string())?;
    let rf = normalize_stash_ref(stash_ref)?;
    run_git_in_workdir(wd, &["stash", "pop", rf.as_str()])
}

pub fn stash_drop(repo: &Repository, stash_ref: &str) -> Result<(), String> {
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository is not supported".to_string())?;
    let rf = normalize_stash_ref(stash_ref)?;
    run_git_in_workdir(wd, &["stash", "drop", rf.as_str()])
}

pub fn stash_show_patch(repo: &Repository, stash_ref: &str) -> Result<String, String> {
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository is not supported".to_string())?;
    let rf = normalize_stash_ref(stash_ref)?;
    let out = Command::new("git")
        .current_dir(wd)
        .args(["stash", "show", "-p", rf.as_str()])
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_string());
    }
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
    Err(if err.is_empty() {
        "Could not show stash patch.".to_string()
    } else {
        err
    })
}

pub fn add_submodule(repo: &Repository, url: &str, path: &str) -> Result<(), String> {
    let u = url.trim();
    let p = path.trim();
    if u.is_empty() {
        return Err("Submodule URL is empty".to_string());
    }
    if p.is_empty() {
        return Err("Submodule path is empty".to_string());
    }
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository is not supported".to_string())?;
    run_git_in_workdir(wd, &["submodule", "add", u, p])
}

pub fn delete_local_branch(repo: &Repository, name: &str) -> Result<(), String> {
    let mut branch = repo
        .find_branch(name.trim(), BranchType::Local)
        .map_err(|e| e.to_string())?;
    branch.delete().map_err(|e| e.to_string())?;
    Ok(())
}

/// Rename `refs/heads/old` to `refs/heads/new` (updates HEAD if needed).
pub fn rename_local_branch(repo: &Repository, old_name: &str, new_name: &str) -> Result<(), String> {
    let old = old_name.trim();
    let new_n = new_name.trim();
    if new_n.is_empty() {
        return Err("New branch name is empty".to_string());
    }
    let mut reference = repo
        .find_reference(&format!("refs/heads/{old}"))
        .map_err(|e| e.to_string())?;
    reference
        .rename(
            &format!("refs/heads/{new_n}"),
            true,
            "branch rename",
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Create or switch to a local branch tracking `remote_branch_name` (e.g. `origin/main`).
pub fn checkout_remote_track(repo: &Repository, remote_branch_name: &str) -> Result<(), String> {
    let full = remote_branch_name.trim();
    let mut parts = full.splitn(2, '/');
    let remote = parts.next().unwrap_or("");
    let branch_only = parts.next().ok_or_else(|| {
        "Remote branch must look like remote/name (e.g. origin/main)".to_string()
    })?;
    if remote.is_empty() || branch_only.is_empty() {
        return Err("Invalid remote branch name".to_string());
    }

    let rb = repo
        .find_branch(full, BranchType::Remote)
        .map_err(|e| e.to_string())?;
    let commit = rb.get().peel_to_commit().map_err(|e| e.to_string())?;

    if repo
        .find_branch(branch_only, BranchType::Local)
        .is_ok()
    {
        checkout_local_branch(repo, branch_only)?;
        let mut local = repo
            .find_branch(branch_only, BranchType::Local)
            .map_err(|e| e.to_string())?;
        local.set_upstream(Some(full)).map_err(|e| e.to_string())?;
        return Ok(());
    }

    repo
        .branch(branch_only, &commit, false)
        .map_err(|e| e.to_string())?;
    let mut local = repo
        .find_branch(branch_only, BranchType::Local)
        .map_err(|e| e.to_string())?;
    local.set_upstream(Some(full)).map_err(|e| e.to_string())?;
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository is not supported".to_string())?;
    run_git_in_workdir(wd, &["checkout", branch_only])?;
    Ok(())
}

pub fn create_remote_branch(
    repo: &Repository,
    remote: &str,
    local_branch: &str,
    remote_branch: &str,
) -> Result<(), String> {
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository is not supported".to_string())?;
    let r = remote.trim();
    let local = local_branch.trim();
    let remote_name = remote_branch.trim();
    if r.is_empty() || local.is_empty() || remote_name.is_empty() {
        return Err("Remote, local branch, and remote branch are required.".to_string());
    }
    let spec = format!("{local}:{remote_name}");
    run_git_in_workdir(wd, &["push", "-u", r, spec.as_str()])
}

pub fn delete_remote_branch(repo: &Repository, remote_branch_name: &str) -> Result<(), String> {
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository is not supported".to_string())?;
    let full = remote_branch_name.trim();
    let mut parts = full.splitn(2, '/');
    let remote = parts.next().unwrap_or("").trim();
    let branch = parts.next().unwrap_or("").trim();
    if remote.is_empty() || branch.is_empty() {
        return Err("Remote branch must look like remote/name (e.g. origin/feature)".to_string());
    }
    run_git_in_workdir(wd, &["push", remote, "--delete", branch])
}

pub fn prune_remote(repo: &Repository, remote: Option<&str>) -> Result<(), String> {
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository is not supported".to_string())?;
    if let Some(r) = remote.map(str::trim).filter(|s| !s.is_empty()) {
        run_git_in_workdir(wd, &["fetch", "--prune", r])
    } else {
        run_git_in_workdir(wd, &["fetch", "--prune", "--all"])
    }
}

pub fn delete_local_tag(repo: &Repository, name: &str) -> Result<(), String> {
    let tag = name.trim();
    if tag.is_empty() {
        return Err("Tag name is empty".to_string());
    }
    repo.tag_delete(tag).map_err(|e| e.to_string())
}

pub fn delete_remote_tag(repo: &Repository, remote: &str, tag: &str) -> Result<(), String> {
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository is not supported".to_string())?;
    let r = remote.trim();
    let t = tag.trim();
    if r.is_empty() || t.is_empty() {
        return Err("Remote and tag are required.".to_string());
    }
    let spec = format!(":refs/tags/{t}");
    run_git_in_workdir(wd, &["push", r, spec.as_str()])
}

pub fn cleanup_merged_local_branches(repo: &Repository) -> Result<Vec<String>, String> {
    let head = repo.head().map_err(|e| e.to_string())?;
    let current = head
        .shorthand()
        .ok_or_else(|| "Could not determine current branch".to_string())?
        .to_string();
    let current_oid = head
        .target()
        .ok_or_else(|| "Could not determine current branch tip".to_string())?;
    let mut removed: Vec<String> = Vec::new();
    let it = repo
        .branches(Some(BranchType::Local))
        .map_err(|e| e.to_string())?;
    for row in it {
        let (mut branch, _) = row.map_err(|e| e.to_string())?;
        let Some(name) = branch.name().map_err(|e| e.to_string())?.map(str::to_string) else {
            continue;
        };
        if name == current {
            continue;
        }
        let low = name.to_lowercase();
        if low == "main" || low == "master" || low == "develop" || low == "development" {
            continue;
        }
        let Some(branch_oid) = branch.get().target() else {
            continue;
        };
        let is_merged = repo
            .graph_descendant_of(current_oid, branch_oid)
            .unwrap_or(false);
        if is_merged {
            if branch.delete().is_ok() {
                removed.push(name);
            }
        }
    }
    Ok(removed)
}

/// After writing a new `HEAD` commit from an in-memory merge, sync index + working tree (like `git reset --hard`).
fn reset_head_to_commit(repo: &Repository, commit_id: Oid) -> Result<(), String> {
    let obj = repo.find_object(commit_id, None).map_err(|e| e.to_string())?;
    repo
        .reset(&obj, ResetType::Hard, None)
        .map_err(|e| e.to_string())
}

/// Merge `their` commit into the current branch (two-parent merge commit if needed).
pub fn merge_commit_into_head(repo: &Repository, oid_hex: &str, conn: &Connection) -> Result<(), String> {
    let oid = Oid::from_str(oid_hex.trim()).map_err(|e| e.to_string())?;
    let their = repo.find_commit(oid).map_err(|e| e.to_string())?;
    let head = repo.head().map_err(|e| e.to_string())?;
    let our = head.peel_to_commit().map_err(|e| e.to_string())?;
    if our.id() == their.id() {
        return Err("Already at this commit — nothing to merge.".to_string());
    }
    let mut index = repo
        .merge_commits(&our, &their, None)
        .map_err(|e| e.to_string())?;
    if index.has_conflicts() {
        return Err(
            "Merge has conflicts. Resolve them in a terminal or abort with git merge --abort."
                .to_string(),
        );
    }
    let tree_id = index.write_tree_to(repo).map_err(|e| e.to_string())?;
    let tree = repo.find_tree(tree_id).map_err(|e| e.to_string())?;
    let sig = user_identity::resolve_commit_signature(conn, repo)?;
    let short = oid_hex.trim();
    let short7 = short.chars().take(7).collect::<String>();
    let msg = format!("Merge commit {short7}");
    let new_oid = repo
        .commit(
            Some("HEAD"),
            &sig,
            &sig,
            &msg,
            &tree,
            &[&our, &their],
        )
        .map_err(|e| e.to_string())?;
    reset_head_to_commit(repo, new_oid)?;
    Ok(())
}

/// Cherry-pick a single commit onto the current branch.
pub fn cherry_pick_commit(repo: &Repository, oid_hex: &str, conn: &Connection) -> Result<(), String> {
    let oid = Oid::from_str(oid_hex.trim()).map_err(|e| e.to_string())?;
    let commit = repo.find_commit(oid).map_err(|e| e.to_string())?;
    let mut opts = CherrypickOptions::new();
    repo
        .cherrypick(&commit, Some(&mut opts))
        .map_err(|e| e.to_string())?;
    let mut index = repo.index().map_err(|e| e.to_string())?;
    if index.has_conflicts() {
        return Err(
            "Cherry-pick has conflicts. Resolve them in a terminal or abort with git cherry-pick --abort."
                .to_string(),
        );
    }
    let tree_id = index.write_tree_to(repo).map_err(|e| e.to_string())?;
    let tree = repo.find_tree(tree_id).map_err(|e| e.to_string())?;
    let head = repo.head().map_err(|e| e.to_string())?;
    let parent = head.peel_to_commit().map_err(|e| e.to_string())?;
    let sig = user_identity::resolve_commit_signature(conn, repo)?;
    let msg = format!(
        "{}",
        commit.message().unwrap_or("cherry-pick").trim()
    );
    let new_oid = repo
        .commit(Some("HEAD"), &sig, &sig, &msg, &tree, &[&parent])
        .map_err(|e| e.to_string())?;
    reset_head_to_commit(repo, new_oid)?;
    Ok(())
}

/// Rebase the current branch onto `onto_oid` (requires `git` on PATH).
pub fn rebase_onto_commit(repo: &Repository, onto_oid: &str) -> Result<(), String> {
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository".to_string())?;
    let st = Command::new("git")
        .current_dir(wd)
        .args(["rebase", onto_oid.trim()])
        .status()
        .map_err(|e| format!("Could not run git rebase (is Git installed?): {e}"))?;
    if !st.success() {
        return Err(
            "Rebase failed. If conflicts appeared, fix them or run git rebase --abort in a terminal."
                .to_string(),
        );
    }
    Ok(())
}

pub fn rebase_continue(repo: &Repository) -> Result<(), String> {
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository is not supported".to_string())?;
    run_git_in_workdir(wd, &["rebase", "--continue"])
}

pub fn rebase_abort(repo: &Repository) -> Result<(), String> {
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository is not supported".to_string())?;
    run_git_in_workdir(wd, &["rebase", "--abort"])
}

pub fn cherry_pick_continue(repo: &Repository) -> Result<(), String> {
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository is not supported".to_string())?;
    run_git_in_workdir(wd, &["cherry-pick", "--continue"])
}

pub fn cherry_pick_abort(repo: &Repository) -> Result<(), String> {
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository is not supported".to_string())?;
    run_git_in_workdir(wd, &["cherry-pick", "--abort"])
}

pub fn merge_abort(repo: &Repository) -> Result<(), String> {
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository is not supported".to_string())?;
    run_git_in_workdir(wd, &["merge", "--abort"])
}

pub fn reset_to_commit(repo: &Repository, oid_hex: &str, mode: &str) -> Result<(), String> {
    let oid = Oid::from_str(oid_hex.trim()).map_err(|e| e.to_string())?;
    let obj = repo.find_object(oid, None).map_err(|e| e.to_string())?;
    let kind = match mode.trim().to_lowercase().as_str() {
        "soft" => ResetType::Soft,
        "mixed" => ResetType::Mixed,
        "hard" => ResetType::Hard,
        _ => return Err("Invalid reset mode. Expected soft, mixed, or hard.".to_string()),
    };
    repo.reset(&obj, kind, None).map_err(|e| e.to_string())
}

pub fn revert_commit(repo: &Repository, oid_hex: &str) -> Result<(), String> {
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository is not supported".to_string())?;
    let target = oid_hex.trim();
    if target.is_empty() {
        return Err("Commit id is empty".to_string());
    }
    run_git_in_workdir(wd, &["revert", "--no-edit", target])
}

fn parse_git_progress_percent(line: &str) -> Option<u8> {
    let bytes = line.as_bytes();
    let mut i = 0usize;
    let mut last: Option<u8> = None;
    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'%' {
            if let Ok(n) = line[start..i].parse::<u16>() {
                if n <= 100 {
                    last = Some(n as u8);
                }
            }
            i += 1;
            continue;
        }
        i = start + 1;
    }
    last
}

/// True when `HEAD` is a local branch with no configured upstream (`@{u}`).
fn push_needs_set_upstream(repo: &Repository) -> Result<bool, String> {
    let head = match repo.head() {
        Ok(h) => h,
        Err(_) => return Ok(false),
    };
    if !head.is_branch() {
        return Ok(false);
    }
    let Some(name) = head.shorthand() else {
        return Ok(false);
    };
    let branch = repo
        .find_branch(name, BranchType::Local)
        .map_err(|e| e.to_string())?;
    Ok(branch.upstream().is_err())
}

/// Remote to use for the first push of the current branch (`branch.<name>.remote`, else `origin`).
fn push_default_remote_name(repo: &Repository) -> Result<String, String> {
    let head = repo.head().map_err(|e| e.to_string())?;
    let name = head
        .shorthand()
        .ok_or_else(|| "Could not read current branch".to_string())?;
    let cfg = repo.config().map_err(|e| e.to_string())?;
    let key = format!("branch.{name}.remote");
    match cfg.get_string(&key) {
        Ok(s) if !s.trim().is_empty() => Ok(s),
        _ => Ok("origin".to_string()),
    }
}

fn build_git_remote_cmd_args(
    repo: &Repository,
    op: &str,
    pull: Option<&PullRunOptions>,
    push: Option<&PushRunOptions>,
) -> Result<Vec<String>, String> {
    match op {
        "fetch" => Ok(vec!["fetch".into(), "--progress".into()]),
        "pull" => {
            let mut args = vec!["pull".into(), "--progress".into()];
            if let Some(o) = pull {
                if o.rebase.unwrap_or(false) {
                    args.push("--rebase".into());
                }
                if o.autostash.unwrap_or(false) {
                    args.push("--autostash".into());
                }
                if let Some(r) = o.remote.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
                    args.push(r.to_string());
                    if let Some(b) = o.branch.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
                        args.push(b.to_string());
                    }
                }
            }
            Ok(args)
        }
        "push" => {
            let mut args = vec!["push".into(), "--progress".into()];
            if let Some(o) = push {
                if o.force.unwrap_or(false) {
                    args.push("--force-with-lease".into());
                }
                if o.tags.unwrap_or(false) {
                    args.push("--tags".into());
                }
                if let Some(r) = o.remote.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
                    args.push(r.to_string());
                    if let Some(b) = o.branch.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
                        args.push(b.to_string());
                    }
                    return Ok(args);
                }
            }
            if push_needs_set_upstream(repo)? {
                args.push("--set-upstream".into());
                args.push(push_default_remote_name(repo)?);
                args.push("HEAD".into());
            }
            Ok(args)
        }
        _ => Err("Invalid remote operation".to_string()),
    }
}

/// Run fetch/pull/push with `--progress`. Reads **stdout and stderr** concurrently (avoids Windows pipe
/// deadlocks and captures messages Git writes to stdout, e.g. "Already up to date.").
/// Calls `on_line` for every line; stderr lines include a parsed percentage when present.
pub fn run_git_remote_progress<F>(
    repo: &Repository,
    op: &str,
    pull: Option<&PullRunOptions>,
    push: Option<&PushRunOptions>,
    mut on_line: F,
) -> Result<String, String>
where
    F: FnMut(&str, Option<u8>),
{
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository is not supported".to_string())?;

    let args = build_git_remote_cmd_args(repo, op, pull, push)?;

    let mut cmd = Command::new("git");
    cmd
        .current_dir(wd)
        .args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Could not run git (is it installed and on PATH?): {e}"))?;
    let stdout = child.stdout.take().ok_or_else(|| "git: no stdout pipe".to_string())?;
    let stderr = child.stderr.take().ok_or_else(|| "git: no stderr pipe".to_string())?;

    let (tx, rx) = mpsc::channel::<(bool, String)>();
    let tx_err = tx.clone();
    let tx_out = tx.clone();
    drop(tx);
    let h_stderr = thread::spawn(move || {
        let reader = BufReader::new(stderr);
        for line_res in reader.lines() {
            if let Ok(line) = line_res {
                let _ = tx_err.send((true, line));
            }
        }
    });
    let h_stdout = thread::spawn(move || {
        let reader = BufReader::new(stdout);
        for line_res in reader.lines() {
            if let Ok(line) = line_res {
                let _ = tx_out.send((false, line));
            }
        }
    });

    let mut full_log = String::new();
    while let Ok((is_stderr, line)) = rx.recv() {
        full_log.push_str(&line);
        full_log.push('\n');
        if is_stderr {
            let pct = parse_git_progress_percent(&line);
            on_line(&line, pct);
        } else {
            on_line(&line, None);
        }
    }

    h_stderr.join().map_err(|_| "git stderr reader panicked".to_string())?;
    h_stdout.join().map_err(|_| "git stdout reader panicked".to_string())?;

    let status = child.wait().map_err(|e| e.to_string())?;
    if status.success() {
        return Ok(full_log.trim_end().to_string());
    }

    let msg = if full_log.trim().is_empty() {
        format!("git {} failed ({status})", args.first().map(String::as_str).unwrap_or(op))
    } else {
        full_log.trim_end().to_string()
    };
    Err(msg)
}

/// Restore working tree paths to match `HEAD` (discards unstaged edits to tracked files).
pub fn discard_workdir_paths(repo: &Repository, paths: &[String]) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let head = repo.head().map_err(|e| e.to_string())?;
    let tree = head.peel_to_tree().map_err(|e| e.to_string())?;
    let mut co = CheckoutBuilder::new();
    co.force();
    for p in paths {
        co.path(Path::new(p));
    }
    repo.checkout_tree(tree.as_object(), Some(&mut co))
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Delete an untracked file or empty directory from the working tree (caller must ensure it is untracked).
pub fn delete_untracked_path(repo: &Repository, path: &str) -> Result<(), String> {
    let root = repo
        .workdir()
        .ok_or_else(|| "No working directory".to_string())?;
    let p = root.join(path.trim());
    if !p.starts_with(root) {
        return Err("Invalid path".to_string());
    }
    if p.is_file() {
        std::fs::remove_file(&p).map_err(|e| e.to_string())?;
    } else if p.is_dir() {
        std::fs::remove_dir_all(&p).map_err(|e| e.to_string())?;
    } else {
        return Err("Path is not a file or directory".to_string());
    }
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct TreeNode {
    pub name: String,
    pub path: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children: Option<Vec<TreeNode>>,
}

pub fn open_repo(path: &Path) -> Result<Repository, String> {
    Repository::open(path).map_err(|e| e.to_string())
}

pub fn repo_name_from_url(url: &str) -> String {
    let url = url.trim();
    let without_git = url.strip_suffix(".git").unwrap_or(url);
    without_git
        .rsplit('/')
        .next()
        .unwrap_or("repo")
        .to_string()
}

pub fn clone_repo(url: &str, parent: &Path) -> Result<PathBuf, String> {
    let name = repo_name_from_url(url);
    let dest = parent.join(&name);
    if dest.exists() {
        return Err(format!("Path already exists: {}", dest.display()));
    }
    let fetch = FetchOptions::new();
    let mut builder = RepoBuilder::new();
    builder.fetch_options(fetch);
    builder.clone(url, &dest).map_err(|e| e.to_string())?;
    Ok(dest)
}

pub fn repo_summary(repo: &Repository) -> Result<RepoSummary, String> {
    let path = repo
        .workdir()
        .ok_or_else(|| "Bare repositories are not supported".to_string())?;
    let branch = head_branch(repo);
    Ok(RepoSummary {
        path: path.to_string_lossy().to_string(),
        branch,
    })
}

fn head_branch(repo: &Repository) -> String {
    repo.head()
        .ok()
        .and_then(|h| h.shorthand().map(|s| s.to_string()))
        .unwrap_or_else(|| "(no commits)".to_string())
}

fn label_index(st: Status) -> String {
    if st.is_index_new() {
        return "A".to_string();
    }
    if st.is_index_deleted() {
        return "D".to_string();
    }
    if st.is_index_renamed() {
        return "R".to_string();
    }
    if st.is_index_modified() {
        return "M".to_string();
    }
    "·".to_string()
}

fn label_wt(st: Status) -> String {
    if st.is_wt_new() {
        return "A".to_string();
    }
    if st.is_wt_deleted() {
        return "D".to_string();
    }
    if st.is_wt_renamed() {
        return "R".to_string();
    }
    if st.is_wt_modified() {
        return "M".to_string();
    }
    "·".to_string()
}

fn has_index_change(st: Status) -> bool {
    st.is_index_new()
        || st.is_index_modified()
        || st.is_index_deleted()
        || st.is_index_renamed()
        || st.is_index_typechange()
}

fn has_wt_change(st: Status) -> bool {
    st.is_wt_modified()
        || st.is_wt_deleted()
        || st.is_wt_renamed()
        || st.is_wt_typechange()
}

pub fn status_snapshot(repo: &Repository) -> Result<GitStatusSnapshot, String> {
    let branch = head_branch(repo);
    let mut opts = StatusOptions::new();
    opts.include_untracked(true);
    opts.include_ignored(false);
    opts.include_unmodified(false);

    let statuses = repo.statuses(Some(&mut opts)).map_err(|e| e.to_string())?;

    let mut staged = Vec::new();
    let mut unstaged = Vec::new();
    let mut untracked = Vec::new();
    let mut conflicts = Vec::new();

    for entry in statuses.iter() {
        let path = entry.path().unwrap_or("").to_string();
        let st = entry.status();

        if st == Status::WT_NEW {
            untracked.push(FileEntry {
                path,
                label: "??".to_string(),
            });
            continue;
        }

        if st.is_conflicted() {
            conflicts.push(FileEntry {
                path: path.clone(),
                label: "U".to_string(),
            });
        }

        if has_index_change(st) {
            staged.push(FileEntry {
                path: path.clone(),
                label: label_index(st),
            });
        }

        if has_wt_change(st) {
            unstaged.push(FileEntry {
                path,
                label: label_wt(st),
            });
        }
    }

    Ok(GitStatusSnapshot {
        branch,
        staged,
        unstaged,
        untracked,
        conflicts,
    })
}

pub fn conflict_state(repo: &Repository) -> Result<GitConflictState, String> {
    let st = status_snapshot(repo)?;
    let git_dir = repo.path();
    let in_progress_operation = if git_dir.join("MERGE_HEAD").exists() {
        Some("merge".to_string())
    } else if git_dir.join("CHERRY_PICK_HEAD").exists() {
        Some("cherry-pick".to_string())
    } else if git_dir.join("REBASE_HEAD").exists()
        || git_dir.join("rebase-merge").exists()
        || git_dir.join("rebase-apply").exists()
    {
        Some("rebase".to_string())
    } else {
        None
    };
    let conflicted_paths = st.conflicts.into_iter().map(|f| f.path).collect::<Vec<_>>();
    Ok(GitConflictState {
        has_conflicts: !conflicted_paths.is_empty(),
        in_progress_operation,
        conflicted_paths,
    })
}

fn diff_to_string(diff: &Diff) -> Result<String, String> {
    let mut buf = String::new();
    diff.print(DiffFormat::Patch, |_delta, _hunk, line| {
        let origin = line.origin();
        let content = std::str::from_utf8(line.content()).unwrap_or("");
        // libgit2 uses origin 'F' (file hdr) and 'H' (hunk hdr); content already has the full line text.
        // Pushing origin again would produce "Fdiff --git" / "H@@ ..." garbage in the UI.
        match origin {
            'F' | 'H' => buf.push_str(content),
            _ => {
                buf.push(origin);
                buf.push_str(content);
            }
        }
        true
    })
    .map_err(|e| e.to_string())?;
    Ok(buf)
}

pub fn diff_unstaged(repo: &Repository, path: &str) -> Result<String, String> {
    let mut opts = DiffOptions::new();
    opts.pathspec(path);
    let diff = repo
        .diff_index_to_workdir(None, Some(&mut opts))
        .map_err(|e| e.to_string())?;
    diff_to_string(&diff)
}

pub fn diff_staged(repo: &Repository, path: &str) -> Result<String, String> {
    let mut opts = DiffOptions::new();
    opts.pathspec(path);
    let head_tree = match repo.head() {
        Ok(h) => Some(h.peel_to_tree().map_err(|e| e.to_string())?),
        Err(_) => None,
    };
    let diff = match head_tree {
        Some(tree) => repo
            .diff_tree_to_index(Some(&tree), None, Some(&mut opts))
            .map_err(|e| e.to_string())?,
        None => repo
            .diff_tree_to_index(None, None, Some(&mut opts))
            .map_err(|e| e.to_string())?,
    };
    diff_to_string(&diff)
}

pub fn stage_paths(repo: &Repository, paths: &[String]) -> Result<(), String> {
    let mut index = repo.index().map_err(|e| e.to_string())?;
    for p in paths {
        let path = Path::new(p);
        match index.add_path(path) {
            Ok(_) => {}
            Err(add_err) if add_err.code() == git2::ErrorCode::NotFound => {
                // `git add <path>` on a deleted tracked file stages the deletion.
                index
                    .remove_path(path)
                    .map_err(|e| format!("stage {p}: {e}"))?;
            }
            Err(add_err) => return Err(format!("stage {p}: {add_err}")),
        }
    }
    index.write().map_err(|e| e.to_string())
}

pub fn unstage_paths(repo: &Repository, paths: &[String]) -> Result<(), String> {
    if repo.head().is_err() {
        let mut index = repo.index().map_err(|e| e.to_string())?;
        for p in paths {
            index.remove_path(Path::new(p)).map_err(|e| e.to_string())?;
        }
        return index.write().map_err(|e| e.to_string());
    }

    let head = repo.head().map_err(|e| e.to_string())?;
    let obj = head.peel(git2::ObjectType::Commit).map_err(|e| e.to_string())?;
    for p in paths {
        repo
            .reset_default(Some(&obj), [p.as_str()])
            .map_err(|e| format!("unstage {p}: {e}"))?;
    }
    Ok(())
}

pub fn commit(
    repo: &Repository,
    subject: String,
    body: Option<String>,
    conn: &Connection,
) -> Result<String, String> {
    let message = match body {
        Some(b) if !b.trim().is_empty() => format!("{subject}\n\n{b}"),
        _ => subject,
    };
    if message.trim().is_empty() {
        return Err("Commit message is empty".to_string());
    }

    let mut index = repo.index().map_err(|e| e.to_string())?;
    let tree_id = index.write_tree().map_err(|e| e.to_string())?;
    let tree = repo.find_tree(tree_id).map_err(|e| e.to_string())?;
    let sig = user_identity::resolve_commit_signature(conn, repo)?;

    let oid = if let Ok(head) = repo.head() {
        let tip = head.peel_to_commit().map_err(|e| e.to_string())?;
        repo
            .commit(Some("HEAD"), &sig, &sig, &message, &tree, &[&tip])
            .map_err(|e| e.to_string())?
    } else {
        repo
            .commit(Some("HEAD"), &sig, &sig, &message, &tree, &[])
            .map_err(|e| e.to_string())?
    };

    Ok(oid.to_string())
}

/// Map each tip OID to branch display names (locals + remotes).
fn ref_tips_to_names(repo: &Repository) -> Result<std::collections::HashMap<Oid, Vec<String>>, String> {
    use std::collections::HashMap;
    let mut m: HashMap<Oid, Vec<String>> = HashMap::new();
    for bt in [BranchType::Local, BranchType::Remote] {
        let branches = repo.branches(Some(bt)).map_err(|e| e.to_string())?;
        for entry in branches {
            let (b, _) = entry.map_err(|e| e.to_string())?;
            let name = b.name().map_err(|e| e.to_string())?.unwrap_or("");
            if name.is_empty() {
                continue;
            }
            let oid = b
                .get()
                .peel_to_commit()
                .map_err(|e| e.to_string())?
                .id();
            m.entry(oid).or_default().push(name.to_string());
        }
    }
    for v in m.values_mut() {
        v.sort();
        v.dedup();
    }
    Ok(m)
}

/// Topological walk (newest first) over the **union** of all branch histories, with full parent
/// edges and ref tips — the graph stays consistent when switching branches; only `is_head` moves.
pub fn graph_commits(repo: &Repository, limit: usize) -> Result<Vec<GraphCommit>, String> {
    let ref_names_by_tip = ref_tips_to_names(repo)?;
    let head_oid = repo.head().ok().and_then(|h| h.target());

    let mut revwalk = repo.revwalk().map_err(|e| e.to_string())?;
    revwalk
        .set_sorting(Sort::TOPOLOGICAL | Sort::TIME)
        .map_err(|e| e.to_string())?;

    let mut any_root = false;
    if let Some(oid) = head_oid {
        revwalk.push(oid).map_err(|e| e.to_string())?;
        any_root = true;
    }
    for oid in ref_names_by_tip.keys() {
        revwalk.push(*oid).map_err(|e| e.to_string())?;
        any_root = true;
    }

    if !any_root {
        return Ok(Vec::new());
    }

    let mut out = Vec::new();
    for (i, oid) in revwalk.enumerate() {
        if i >= limit {
            break;
        }
        let oid = oid.map_err(|e| e.to_string())?;
        let commit = repo.find_commit(oid).map_err(|e| e.to_string())?;
        let parents = (0..commit.parent_count())
            .filter_map(|idx| commit.parent_id(idx).ok().map(|o| o.to_string()))
            .collect();
        let ref_names = ref_names_by_tip
            .get(&oid)
            .cloned()
            .unwrap_or_default();
        let is_head = head_oid.map(|h| h == oid).unwrap_or(false);
        out.push(GraphCommit {
            id: oid.to_string(),
            parents,
            summary: commit.summary().unwrap_or("").to_string(),
            author: commit.author().name().unwrap_or("").to_string(),
            time_unix: commit.time().seconds(),
            ref_names,
            is_head,
        });
    }
    Ok(out)
}

fn commit_diff_against_first_parent<'a>(
    repo: &'a Repository,
    oid_hex: &str,
    diff_opts: Option<&mut DiffOptions>,
) -> Result<Diff<'a>, String> {
    let oid = Oid::from_str(oid_hex.trim()).map_err(|e| e.to_string())?;
    let commit = repo.find_commit(oid).map_err(|e| e.to_string())?;
    let tree = commit.tree().map_err(|e| e.to_string())?;
    let parent_tree = if commit.parent_count() > 0 {
        let p = commit.parent(0).map_err(|e| e.to_string())?;
        Some(p.tree().map_err(|e| e.to_string())?)
    } else {
        None
    };
    match parent_tree {
        Some(pt) => repo
            .diff_tree_to_tree(Some(&pt), Some(&tree), diff_opts)
            .map_err(|e| e.to_string()),
        None => repo
            .diff_tree_to_tree(None, Some(&tree), diff_opts)
            .map_err(|e| e.to_string()),
    }
}

/// Unified diff for a single commit vs its first parent (or empty tree for root).
pub fn commit_patch(repo: &Repository, oid_hex: &str) -> Result<String, String> {
    let diff = commit_diff_against_first_parent(repo, oid_hex, None)?;
    diff_to_string(&diff)
}

/// Paths changed in this commit vs its first parent (sorted, unique).
pub fn commit_changed_paths(repo: &Repository, oid_hex: &str) -> Result<Vec<String>, String> {
    let diff = commit_diff_against_first_parent(repo, oid_hex, None)?;
    let mut paths = Vec::new();
    diff.foreach(
        &mut |delta, _progress| {
            let p = delta
                .new_file()
                .path()
                .or_else(|| delta.old_file().path());
            if let Some(p) = p {
                if let Some(s) = p.to_str() {
                    paths.push(s.to_string());
                }
            }
            true
        },
        None,
        None,
        None,
    )
    .map_err(|e| e.to_string())?;
    paths.sort();
    paths.dedup();
    Ok(paths)
}

/// Unified diff for one path within a commit vs its first parent.
pub fn commit_file_patch(repo: &Repository, oid_hex: &str, path: &str) -> Result<String, String> {
    let mut opts = DiffOptions::new();
    opts.pathspec(path);
    let diff = commit_diff_against_first_parent(repo, oid_hex, Some(&mut opts))?;
    diff_to_string(&diff)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitDetails {
    pub id: String,
    pub summary: String,
    pub body: String,
    pub author: String,
    pub author_email: String,
    pub time_unix: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRunOptions {
    pub remote: Option<String>,
    pub branch: Option<String>,
    pub rebase: Option<bool>,
    pub autostash: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PushRunOptions {
    pub remote: Option<String>,
    pub branch: Option<String>,
    pub force: Option<bool>,
    pub tags: Option<bool>,
}

pub fn commit_details(repo: &Repository, oid_hex: &str) -> Result<CommitDetails, String> {
    let oid = Oid::from_str(oid_hex.trim()).map_err(|e| e.to_string())?;
    let commit = repo.find_commit(oid).map_err(|e| e.to_string())?;
    let author = commit.author();
    Ok(CommitDetails {
        id: oid.to_string(),
        summary: commit.summary().unwrap_or("").to_string(),
        body: commit.body().unwrap_or("").to_string(),
        author: author.name().unwrap_or("").to_string(),
        author_email: author.email().unwrap_or("").to_string(),
        time_unix: commit.time().seconds(),
    })
}

pub fn commit_tree_at(repo: &Repository, oid_hex: &str) -> Result<Vec<TreeNode>, String> {
    let oid = Oid::from_str(oid_hex.trim()).map_err(|e| e.to_string())?;
    let commit = repo.find_commit(oid).map_err(|e| e.to_string())?;
    let tree = commit.tree().map_err(|e| e.to_string())?;
    let mut count = 0usize;
    walk_tree(repo, &tree, "", &mut count)
}

pub fn read_file_at_commit(repo: &Repository, oid_hex: &str, path: &str) -> Result<String, String> {
    let oid = Oid::from_str(oid_hex.trim()).map_err(|e| e.to_string())?;
    let commit = repo.find_commit(oid).map_err(|e| e.to_string())?;
    let tree = commit.tree().map_err(|e| e.to_string())?;
    let entry = tree
        .get_path(Path::new(path.trim()))
        .map_err(|e| e.to_string())?;
    let obj = entry.to_object(repo).map_err(|e| e.to_string())?;
    let blob = obj
        .as_blob()
        .ok_or_else(|| "Not a regular file".to_string())?;
    Ok(String::from_utf8_lossy(blob.content()).to_string())
}

pub fn log(repo: &Repository, limit: usize) -> Result<Vec<LogEntry>, String> {
    if repo.head().is_err() {
        return Ok(Vec::new());
    }
    let mut revwalk = repo.revwalk().map_err(|e| e.to_string())?;
    revwalk.push_head().map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for (i, oid) in revwalk.enumerate() {
        if i >= limit {
            break;
        }
        let oid = oid.map_err(|e| e.to_string())?;
        let commit = repo.find_commit(oid).map_err(|e| e.to_string())?;
        out.push(LogEntry {
            id: oid.to_string(),
            summary: commit.summary().unwrap_or("").to_string(),
            body: commit.body().unwrap_or("").to_string(),
            author: commit.author().name().unwrap_or("").to_string(),
            time_unix: commit.time().seconds(),
        });
    }
    Ok(out)
}

/// Commit history for a specific path (newest first).
pub fn file_history(repo: &Repository, path: &str, limit: usize) -> Result<Vec<LogEntry>, String> {
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository is not supported".to_string())?;
    let p = path.trim();
    if p.is_empty() {
        return Ok(Vec::new());
    }
    let n = limit.max(1).min(500).to_string();
    let out = Command::new("git")
        .current_dir(wd)
        .args([
            "log",
            "--date-order",
            "--max-count",
            n.as_str(),
            "--format=%H%x1f%s%x1f%b%x1f%an%x1f%at",
            "--",
            p,
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "Could not read file history.".to_string()
        } else {
            err
        });
    }
    let mut rows = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let parts: Vec<&str> = line.split('\x1f').collect();
        if parts.len() < 5 {
            continue;
        }
        let time_unix = parts[4].trim().parse::<i64>().unwrap_or(0);
        rows.push(LogEntry {
            id: parts[0].to_string(),
            summary: parts[1].to_string(),
            body: parts[2].to_string(),
            author: parts[3].to_string(),
            time_unix,
        });
    }
    Ok(rows)
}

const MAX_TREE_NODES: usize = 4000;

pub fn head_tree_nodes(repo: &Repository) -> Result<Vec<TreeNode>, String> {
    let head = match repo.head() {
        Err(_) => return Ok(Vec::new()),
        Ok(h) => h,
    };
    let tree = head.peel_to_tree().map_err(|e| e.to_string())?;
    let mut count = 0usize;
    walk_tree(repo, &tree, "", &mut count)
}

fn walk_tree(
    repo: &Repository,
    tree: &git2::Tree,
    prefix: &str,
    budget: &mut usize,
) -> Result<Vec<TreeNode>, String> {
    if *budget >= MAX_TREE_NODES {
        return Ok(Vec::new());
    }
    let mut nodes = Vec::new();
    for entry in tree.iter() {
        if *budget >= MAX_TREE_NODES {
            break;
        }
        let name = entry.name().unwrap_or("");
        let full = if prefix.is_empty() {
            name.to_string()
        } else {
            format!("{prefix}/{name}")
        };
        let obj = entry.to_object(repo).map_err(|e| e.to_string())?;
        if let Some(sub) = obj.as_tree() {
            let children = walk_tree(repo, sub, &full, budget)?;
            nodes.push(TreeNode {
                name: name.to_string(),
                path: full.clone(),
                kind: "dir".to_string(),
                children: Some(children),
            });
        } else {
            *budget += 1;
            nodes.push(TreeNode {
                name: name.to_string(),
                path: full,
                kind: "file".to_string(),
                children: None,
            });
        }
    }
    Ok(nodes)
}

pub fn read_workdir_file(repo: &Repository, path: &str) -> Result<String, String> {
    let root = repo
        .workdir()
        .ok_or_else(|| "No working directory".to_string())?;
    let p = root.join(path);
    std::fs::read_to_string(&p).map_err(|e| e.to_string())
}

pub fn read_head_file(repo: &Repository, path: &str) -> Result<Option<String>, String> {
    let head = match repo.head() {
        Ok(h) => h,
        Err(_) => return Ok(None),
    };
    let tree = head.peel_to_tree().map_err(|e| e.to_string())?;
    let entry = match tree.get_path(Path::new(path)) {
        Ok(e) => e,
        Err(_) => return Ok(None),
    };
    let obj = entry.to_object(repo).map_err(|e| e.to_string())?;
    let blob = obj.as_blob().ok_or_else(|| "Not a file".to_string())?;
    Ok(Some(
        String::from_utf8_lossy(blob.content()).into_owned(),
    ))
}

/// Commits reachable from `HEAD` but not from `@{u}` (local-only / not pushed). Empty if no upstream.
pub fn unpushed_commit_oids(repo: &Repository) -> Result<Vec<String>, String> {
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository is not supported".to_string())?;
    let upstream_ok = Command::new("git")
        .current_dir(wd)
        .args(["rev-parse", "-q", "--verify", "@{u}"])
        .output()
        .map_err(|e| format!("Could not run git: {e}"))?;
    if !upstream_ok.status.success() {
        return Ok(vec![]);
    }
    let out = Command::new("git")
        .current_dir(wd)
        .args(["rev-list", "@{u}..HEAD"])
        .output()
        .map_err(|e| format!("Could not run git: {e}"))?;
    if !out.status.success() {
        return Ok(vec![]);
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect())
}

/// Apply a unified diff fragment to the index (`git apply --cached`). Use `reverse` to unstage a hunk from the staged diff.
pub fn apply_patch_fragment_cached(repo: &Repository, patch: &str, reverse: bool) -> Result<(), String> {
    if patch.trim().is_empty() {
        return Err("Empty patch".to_string());
    }
    let wd = repo
        .workdir()
        .ok_or_else(|| "Bare repository is not supported".to_string())?;
    let mut cmd = Command::new("git");
    cmd.current_dir(wd).args(["apply", "--cached", "-"]);
    if reverse {
        cmd.arg("--reverse");
    }
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Could not run git apply: {e}"))?;
    if let Some(mut sin) = child.stdin.take() {
        sin.write_all(patch.as_bytes())
            .map_err(|e| e.to_string())?;
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let detail = if !stderr.trim().is_empty() {
        stderr.trim().to_string()
    } else if !stdout.trim().is_empty() {
        stdout.trim().to_string()
    } else {
        "git apply failed".to_string()
    };
    Err(detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_name_from_https_url() {
        assert_eq!(
            repo_name_from_url("https://github.com/foo/bar.git"),
            "bar"
        );
    }
}
