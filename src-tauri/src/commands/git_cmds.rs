use crate::db;
use crate::git;
use crate::user_identity;
use crate::AppState;
use git2::{Oid, Repository, ResetType};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::process::Command;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, State};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitCommandLogEntry {
    pub command: String,
    pub user_name: String,
    pub run_at_ms: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitUndoRedoState {
    pub can_undo: bool,
    pub can_redo: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitUndoRedoResult {
    pub action_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum GitUndoAction {
    CommitCreate { pre_head: String, post_head: String },
    BranchCreate { name: String, target_oid: String },
    BranchDelete { name: String, target_oid: String },
    BranchRename { old_name: String, new_name: String },
    StagePaths { paths: Vec<String> },
    UnstagePaths { paths: Vec<String> },
    DiscardPaths { paths: Vec<String>, patch: String },
    MergeLike { pre_head: String, post_head: String },
    StashCreate { message: String, top_oid: String },
}

fn with_repo<T, F>(state: &AppState, f: F) -> Result<T, String>
where
    F: FnOnce(&Repository) -> Result<T, String>,
{
    let path_buf: PathBuf = {
        let guard = state.current_repo.lock().map_err(|e| e.to_string())?;
        guard
            .as_ref()
            .ok_or_else(|| "No repository open".to_string())?
            .clone()
    };
    let repo = git::open_repo(&path_buf)?;
    f(&repo)
}

fn current_repo_path(state: &AppState) -> Result<PathBuf, String> {
    let guard = state.current_repo.lock().map_err(|e| e.to_string())?;
    guard
        .as_ref()
        .ok_or_else(|| "No repository open".to_string())
        .cloned()
}

fn with_repo_conn<T, F>(state: &AppState, f: F) -> Result<T, String>
where
    F: FnOnce(&Repository, &Connection) -> Result<T, String>,
{
    let path_buf: PathBuf = {
        let guard = state.current_repo.lock().map_err(|e| e.to_string())?;
        guard
            .as_ref()
            .ok_or_else(|| "No repository open".to_string())?
            .clone()
    };
    let repo = git::open_repo(&path_buf)?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    f(&repo, &conn)
}

fn set_current(state: &AppState, path: PathBuf) -> Result<(), String> {
    let mut cur = state.current_repo.lock().map_err(|e| e.to_string())?;
    *cur = Some(path);
    Ok(())
}

fn current_user_for_log(conn: &Connection) -> String {
    db::get_meta(conn, user_identity::META_USER_NAME)
        .ok()
        .flatten()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(user_identity::machine_display_name)
}

fn log_git_command(state: &AppState, command: &str) {
    let Ok(conn) = state.db.lock() else {
        return;
    };
    let user = current_user_for_log(&conn);
    let _ = db::insert_git_command_log(&conn, command, &user);
}

fn repo_head_oid(repo: &Repository) -> Result<String, String> {
    let head = repo.head().map_err(|e| e.to_string())?;
    let c = head.peel_to_commit().map_err(|e| e.to_string())?;
    Ok(c.id().to_string())
}

fn stash_top_oid(repo: &Repository) -> Option<String> {
    let wd = repo.workdir()?;
    let out = Command::new("git")
        .current_dir(wd)
        .args(["rev-parse", "-q", "--verify", "refs/stash"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

fn record_action(state: &AppState, action: &GitUndoAction) -> Result<(), String> {
    let repo_path = current_repo_path(state)?
        .to_string_lossy()
        .to_string();
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let action_type = match action {
        GitUndoAction::CommitCreate { .. } => "commit_create",
        GitUndoAction::BranchCreate { .. } => "branch_create",
        GitUndoAction::BranchDelete { .. } => "branch_delete",
        GitUndoAction::BranchRename { .. } => "branch_rename",
        GitUndoAction::StagePaths { .. } => "stage_paths",
        GitUndoAction::UnstagePaths { .. } => "unstage_paths",
        GitUndoAction::DiscardPaths { .. } => "discard_paths",
        GitUndoAction::MergeLike { .. } => "merge_like",
        GitUndoAction::StashCreate { .. } => "stash_create",
    };
    let payload = serde_json::to_string(action).map_err(|e| e.to_string())?;
    db::insert_git_action(&conn, &repo_path, action_type, &payload).map_err(|e| e.to_string())?;
    Ok(())
}

fn reset_to(repo: &Repository, oid_hex: &str, kind: ResetType) -> Result<(), String> {
    let oid = Oid::from_str(oid_hex).map_err(|e| e.to_string())?;
    let obj = repo.find_object(oid, None).map_err(|e| e.to_string())?;
    repo.reset(&obj, kind, None).map_err(|e| e.to_string())
}

fn hard_reset_to(repo: &Repository, oid_hex: &str) -> Result<(), String> {
    reset_to(repo, oid_hex, ResetType::Hard)
}

fn soft_reset_to(repo: &Repository, oid_hex: &str) -> Result<(), String> {
    reset_to(repo, oid_hex, ResetType::Soft)
}

fn ensure_head(repo: &Repository, expected: &str, reason: &str) -> Result<(), String> {
    let cur = repo_head_oid(repo)?;
    if cur != expected {
        return Err(reason.to_string());
    }
    Ok(())
}

fn ensure_clean_worktree(repo: &Repository, reason: &str) -> Result<(), String> {
    let st = git::status_snapshot(repo)?;
    if !st.staged.is_empty() || !st.unstaged.is_empty() || !st.untracked.is_empty() {
        return Err(reason.to_string());
    }
    Ok(())
}

fn local_branch_tip_oid(repo: &Repository, name: &str) -> Result<String, String> {
    let b = repo
        .find_branch(name.trim(), git2::BranchType::Local)
        .map_err(|e| e.to_string())?;
    let c = b.get().peel_to_commit().map_err(|e| e.to_string())?;
    Ok(c.id().to_string())
}

fn apply_action(repo: &Repository, action: &GitUndoAction, undo: bool) -> Result<(), String> {
    match action {
        GitUndoAction::CommitCreate { pre_head, post_head } => {
            if undo {
                ensure_head(repo, post_head, "Cannot undo commit safely: HEAD moved.")?;
                // Non-destructive undo for commits: move HEAD back but keep index/worktree as-is.
                // This preserves any changes made after the commit.
                soft_reset_to(repo, pre_head)
            } else {
                ensure_head(repo, pre_head, "Cannot redo commit safely: HEAD moved.")?;
                ensure_clean_worktree(
                    repo,
                    "Cannot redo commit safely: local changes detected. Please commit/stash/discard first.",
                )?;
                hard_reset_to(repo, post_head)
            }
        }
        GitUndoAction::BranchCreate { name, target_oid } => {
            if undo {
                git::delete_local_branch(repo, name)
            } else {
                git::create_branch_at(repo, name, target_oid, false)
            }
        }
        GitUndoAction::BranchDelete { name, target_oid } => {
            if undo {
                git::create_branch_at(repo, name, target_oid, false)
            } else {
                git::delete_local_branch(repo, name)
            }
        }
        GitUndoAction::BranchRename { old_name, new_name } => {
            if undo {
                git::rename_local_branch(repo, new_name, old_name)
            } else {
                git::rename_local_branch(repo, old_name, new_name)
            }
        }
        GitUndoAction::StagePaths { paths } => {
            if undo {
                git::unstage_paths(repo, paths)
            } else {
                git::stage_paths(repo, paths)
            }
        }
        GitUndoAction::UnstagePaths { paths } => {
            if undo {
                git::stage_paths(repo, paths)
            } else {
                git::unstage_paths(repo, paths)
            }
        }
        GitUndoAction::DiscardPaths { paths, patch } => {
            if undo {
                let wd = repo.workdir().ok_or_else(|| "Bare repository is not supported".to_string())?;
                let mut child = Command::new("git")
                    .current_dir(wd)
                    .args(["apply", "-"])
                    .stdin(std::process::Stdio::piped())
                    .spawn()
                    .map_err(|e| e.to_string())?;
                if let Some(stdin) = child.stdin.as_mut() {
                    use std::io::Write as _;
                    stdin.write_all(patch.as_bytes()).map_err(|e| e.to_string())?;
                }
                let st = child.wait().map_err(|e| e.to_string())?;
                if st.success() {
                    Ok(())
                } else {
                    Err("Could not restore discarded changes.".to_string())
                }
            } else {
                git::discard_workdir_paths(repo, paths)
            }
        }
        GitUndoAction::MergeLike { pre_head, post_head } => {
            if undo {
                ensure_head(repo, post_head, "Cannot undo safely: HEAD moved.")?;
                hard_reset_to(repo, pre_head)
            } else {
                ensure_head(repo, pre_head, "Cannot redo safely: HEAD moved.")?;
                hard_reset_to(repo, post_head)
            }
        }
        GitUndoAction::StashCreate { message, top_oid } => {
            let wd = repo.workdir().ok_or_else(|| "Bare repository is not supported".to_string())?;
            if undo {
                let top = stash_top_oid(repo).unwrap_or_default();
                if &top != top_oid {
                    return Err("Cannot undo stash safely: stash stack changed.".to_string());
                }
                let st = Command::new("git")
                    .current_dir(wd)
                    .args(["stash", "drop", "stash@{0}"])
                    .status()
                    .map_err(|e| e.to_string())?;
                if st.success() { Ok(()) } else { Err("Could not drop latest stash.".to_string()) }
            } else {
                git::create_stash(repo, message)
            }
        }
    }
}

#[tauri::command]
pub fn git_get_current_repo(state: State<AppState>) -> Result<Option<String>, String> {
    let cur = state.current_repo.lock().map_err(|e| e.to_string())?;
    Ok(cur.as_ref().map(|p| p.to_string_lossy().to_string()))
}

#[tauri::command]
pub fn git_open_repo(state: State<AppState>, path: String) -> Result<git::RepoSummary, String> {
    let path = PathBuf::from(path.trim());
    let repo = git::open_repo(&path)?;
    let summary = git::repo_summary(&repo)?;
    set_current(&state, path.clone())?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::touch_recent_repo(&conn, &path.to_string_lossy()).map_err(|e| e.to_string())?;
    Ok(summary)
}

#[tauri::command]
pub fn git_clone_repo(
    state: State<AppState>,
    url: String,
    parent_dir: String,
) -> Result<git::RepoSummary, String> {
    let parent = PathBuf::from(parent_dir.trim());
    if !parent.is_dir() {
        return Err("Parent folder does not exist".to_string());
    }
    let dest = git::clone_repo(&url, &parent)?;
    let repo = git::open_repo(&dest)?;
    let summary = git::repo_summary(&repo)?;
    set_current(&state, dest.clone())?;
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    db::touch_recent_repo(&conn, &dest.to_string_lossy()).map_err(|e| e.to_string())?;
    Ok(summary)
}

#[tauri::command]
pub fn git_recent_repos(state: State<AppState>, limit: Option<i64>) -> Result<Vec<String>, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let lim = limit.unwrap_or(20).max(1) as usize;
    db::list_recent_repos(&conn, lim).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn git_close_repo(state: State<AppState>) -> Result<(), String> {
    let mut cur = state.current_repo.lock().map_err(|e| e.to_string())?;
    *cur = None;
    Ok(())
}

#[tauri::command]
pub fn git_status(state: State<AppState>) -> Result<git::GitStatusSnapshot, String> {
    with_repo(&state, |repo| git::status_snapshot(repo))
}

#[tauri::command]
pub fn git_conflict_state(state: State<AppState>) -> Result<git::GitConflictState, String> {
    with_repo(&state, |repo| git::conflict_state(repo))
}

#[tauri::command]
pub fn git_stage(state: State<AppState>, paths: Vec<String>) -> Result<(), String> {
    log_git_command(&state, "git add <paths...>");
    with_repo(&state, |repo| git::stage_paths(repo, &paths))?;
    if !paths.is_empty() {
        let _ = record_action(&state, &GitUndoAction::StagePaths { paths: paths.clone() });
    }
    Ok(())
}

#[tauri::command]
pub fn git_unstage(state: State<AppState>, paths: Vec<String>) -> Result<(), String> {
    log_git_command(&state, "git reset <paths...>");
    with_repo(&state, |repo| git::unstage_paths(repo, &paths))?;
    if !paths.is_empty() {
        let _ = record_action(&state, &GitUndoAction::UnstagePaths { paths: paths.clone() });
    }
    Ok(())
}

#[tauri::command]
pub fn git_commit(
    state: State<AppState>,
    subject: String,
    body: Option<String>,
) -> Result<String, String> {
    log_git_command(&state, "git commit -m <subject>");
    let pre = with_repo(&state, |repo| repo_head_oid(repo))?;
    let new_oid = with_repo_conn(&state, |repo, conn| git::commit(repo, subject, body, conn))?;
    let _ = record_action(
        &state,
        &GitUndoAction::CommitCreate {
            pre_head: pre,
            post_head: new_oid.clone(),
        },
    );
    Ok(new_oid)
}

#[tauri::command]
pub fn git_log(state: State<AppState>, limit: Option<usize>) -> Result<Vec<git::LogEntry>, String> {
    let lim = limit.unwrap_or(50).min(500);
    with_repo(&state, |repo| git::log(repo, lim))
}

#[tauri::command]
pub fn git_file_history(
    state: State<AppState>,
    path: String,
    limit: Option<usize>,
) -> Result<Vec<git::LogEntry>, String> {
    let lim = limit.unwrap_or(50).min(500);
    with_repo(&state, |repo| git::file_history(repo, &path, lim))
}

#[tauri::command]
pub fn git_commit_graph(
    state: State<AppState>,
    limit: Option<usize>,
) -> Result<Vec<git::GraphCommit>, String> {
    let lim = limit.unwrap_or(120).min(500);
    with_repo(&state, |repo| git::graph_commits(repo, lim))
}

#[tauri::command]
pub fn git_show_commit(state: State<AppState>, oid: String) -> Result<String, String> {
    with_repo(&state, |repo| git::commit_patch(repo, oid.trim()))
}

#[tauri::command]
pub fn git_commit_details(state: State<AppState>, oid: String) -> Result<git::CommitDetails, String> {
    with_repo(&state, |repo| git::commit_details(repo, oid.trim()))
}

#[tauri::command]
pub fn git_commit_tree_at(state: State<AppState>, oid: String) -> Result<Vec<git::TreeNode>, String> {
    with_repo(&state, |repo| git::commit_tree_at(repo, oid.trim()))
}

#[tauri::command]
pub fn git_commit_changed_paths(state: State<AppState>, oid: String) -> Result<Vec<String>, String> {
    with_repo(&state, |repo| git::commit_changed_paths(repo, oid.trim()))
}

#[tauri::command]
pub fn git_commit_file_patch(
    state: State<AppState>,
    oid: String,
    path: String,
) -> Result<String, String> {
    with_repo(&state, |repo| git::commit_file_patch(repo, oid.trim(), path.trim()))
}

#[tauri::command]
pub fn git_read_file_at_commit(
    state: State<AppState>,
    oid: String,
    path: String,
) -> Result<String, String> {
    with_repo(&state, |repo| git::read_file_at_commit(repo, oid.trim(), path.trim()))
}

#[tauri::command]
pub fn git_list_branches(state: State<AppState>) -> Result<Vec<git::BranchInfo>, String> {
    with_repo(&state, |repo| git::list_branches(repo))
}

#[tauri::command]
pub fn git_list_tags(state: State<AppState>) -> Result<Vec<String>, String> {
    with_repo(&state, |repo| git::list_tags(repo))
}

#[tauri::command]
pub fn git_list_stashes(state: State<AppState>) -> Result<Vec<String>, String> {
    with_repo(&state, |repo| git::list_stashes(repo))
}

#[tauri::command]
pub fn git_list_submodules(state: State<AppState>) -> Result<Vec<String>, String> {
    with_repo(&state, |repo| git::list_submodules(repo))
}

#[tauri::command]
pub fn git_checkout_local_branch(state: State<AppState>, name: String) -> Result<(), String> {
    log_git_command(&state, "git checkout <branch>");
    with_repo(&state, |repo| git::checkout_local_branch(repo, &name))
}

#[tauri::command]
pub fn git_checkout_detached(state: State<AppState>, oid: String) -> Result<(), String> {
    log_git_command(&state, "git checkout --detach <commit>");
    with_repo(&state, |repo| git::checkout_detached(repo, &oid))
}

#[tauri::command]
pub fn git_create_branch_at(
    state: State<AppState>,
    name: String,
    oid: String,
    checkout: bool,
) -> Result<(), String> {
    log_git_command(&state, "git branch <name> <commit>");
    with_repo(&state, |repo| git::create_branch_at(repo, &name, &oid, checkout))?;
    let _ = record_action(
        &state,
        &GitUndoAction::BranchCreate {
            name: name.clone(),
            target_oid: oid.clone(),
        },
    );
    Ok(())
}

#[tauri::command]
pub fn git_create_tag(state: State<AppState>, name: String) -> Result<(), String> {
    log_git_command(&state, "git tag <name>");
    with_repo(&state, |repo| git::create_tag_at_head(repo, &name))
}

#[tauri::command]
pub fn git_create_stash(state: State<AppState>, message: String) -> Result<(), String> {
    log_git_command(&state, "git stash push");
    with_repo(&state, |repo| git::create_stash(repo, &message))?;
    if let Ok(Some(top_oid)) = with_repo(&state, |repo| Ok(stash_top_oid(repo))) {
        let _ = record_action(
            &state,
            &GitUndoAction::StashCreate {
                message,
                top_oid,
            },
        );
    }
    Ok(())
}

#[tauri::command]
pub fn git_stash_apply(state: State<AppState>, stash_ref: String) -> Result<(), String> {
    log_git_command(&state, "git stash apply <stash>");
    with_repo(&state, |repo| git::stash_apply(repo, &stash_ref))
}

#[tauri::command]
pub fn git_stash_pop(state: State<AppState>, stash_ref: String) -> Result<(), String> {
    log_git_command(&state, "git stash pop <stash>");
    with_repo(&state, |repo| git::stash_pop(repo, &stash_ref))
}

#[tauri::command]
pub fn git_stash_drop(state: State<AppState>, stash_ref: String) -> Result<(), String> {
    log_git_command(&state, "git stash drop <stash>");
    with_repo(&state, |repo| git::stash_drop(repo, &stash_ref))
}

#[tauri::command]
pub fn git_stash_show_patch(state: State<AppState>, stash_ref: String) -> Result<String, String> {
    with_repo(&state, |repo| git::stash_show_patch(repo, &stash_ref))
}

#[tauri::command]
pub fn git_add_submodule(state: State<AppState>, url: String, path: String) -> Result<(), String> {
    log_git_command(&state, "git submodule add <url> <path>");
    with_repo(&state, |repo| git::add_submodule(repo, &url, &path))
}

#[tauri::command]
pub fn git_delete_local_branch(state: State<AppState>, name: String) -> Result<(), String> {
    log_git_command(&state, "git branch -d <name>");
    let target_oid = with_repo(&state, |repo| local_branch_tip_oid(repo, &name))?;
    with_repo(&state, |repo| git::delete_local_branch(repo, &name))?;
    let _ = record_action(
        &state,
        &GitUndoAction::BranchDelete {
            name: name.clone(),
            target_oid,
        },
    );
    Ok(())
}

#[tauri::command]
pub fn git_rename_local_branch(state: State<AppState>, old_name: String, new_name: String) -> Result<(), String> {
    log_git_command(&state, "git branch -m <old> <new>");
    with_repo(&state, |repo| git::rename_local_branch(repo, &old_name, &new_name))?;
    let _ = record_action(
        &state,
        &GitUndoAction::BranchRename {
            old_name: old_name.clone(),
            new_name: new_name.clone(),
        },
    );
    Ok(())
}

#[tauri::command]
pub fn git_checkout_remote_track(state: State<AppState>, remote_branch_name: String) -> Result<(), String> {
    log_git_command(&state, "git checkout <remote-branch>");
    with_repo(&state, |repo| git::checkout_remote_track(repo, &remote_branch_name))
}

#[tauri::command]
pub fn git_create_remote_branch(
    state: State<AppState>,
    remote: String,
    local_branch: String,
    remote_branch: String,
) -> Result<(), String> {
    log_git_command(&state, "git push -u <remote> <local>:<remote-branch>");
    with_repo(&state, |repo| git::create_remote_branch(repo, &remote, &local_branch, &remote_branch))
}

#[tauri::command]
pub fn git_delete_remote_branch(state: State<AppState>, remote_branch_name: String) -> Result<(), String> {
    log_git_command(&state, "git push <remote> --delete <branch>");
    with_repo(&state, |repo| git::delete_remote_branch(repo, &remote_branch_name))
}

#[tauri::command]
pub fn git_prune_remote(state: State<AppState>, remote: Option<String>) -> Result<(), String> {
    log_git_command(&state, "git fetch --prune");
    with_repo(&state, |repo| git::prune_remote(repo, remote.as_deref()))
}

#[tauri::command]
pub fn git_gitignore_exists(state: State<AppState>) -> Result<bool, String> {
    with_repo(&state, git::gitignore_exists)
}

#[tauri::command]
pub fn git_create_gitignore(state: State<AppState>) -> Result<(), String> {
    log_git_command(&state, "touch .gitignore");
    with_repo(&state, git::create_gitignore)
}

#[tauri::command]
pub fn git_ignore_path(state: State<AppState>, path: String, is_dir: bool) -> Result<(), String> {
    log_git_command(&state, "gitignore add <path>");
    with_repo(&state, |repo| git::add_gitignore_entry(repo, &path, is_dir))
}

#[tauri::command]
pub fn git_delete_local_tag(state: State<AppState>, name: String) -> Result<(), String> {
    log_git_command(&state, "git tag -d <tag>");
    with_repo(&state, |repo| git::delete_local_tag(repo, &name))
}

#[tauri::command]
pub fn git_delete_remote_tag(state: State<AppState>, remote: String, tag: String) -> Result<(), String> {
    log_git_command(&state, "git push <remote> :refs/tags/<tag>");
    with_repo(&state, |repo| git::delete_remote_tag(repo, &remote, &tag))
}

#[tauri::command]
pub fn git_cleanup_merged_local_branches(state: State<AppState>) -> Result<Vec<String>, String> {
    log_git_command(&state, "git branch --merged");
    with_repo(&state, git::cleanup_merged_local_branches)
}

#[tauri::command]
pub fn git_merge_commit(state: State<AppState>, oid: String) -> Result<(), String> {
    log_git_command(&state, "git merge <commit>");
    let pre = with_repo(&state, |repo| repo_head_oid(repo))?;
    with_repo_conn(&state, |repo, conn| git::merge_commit_into_head(repo, &oid, conn))?;
    let post = with_repo(&state, |repo| repo_head_oid(repo))?;
    let _ = record_action(
        &state,
        &GitUndoAction::MergeLike {
            pre_head: pre,
            post_head: post,
        },
    );
    Ok(())
}

#[tauri::command]
pub fn git_cherry_pick(state: State<AppState>, oid: String) -> Result<(), String> {
    log_git_command(&state, "git cherry-pick <commit>");
    let pre = with_repo(&state, |repo| repo_head_oid(repo))?;
    with_repo_conn(&state, |repo, conn| git::cherry_pick_commit(repo, &oid, conn))?;
    let post = with_repo(&state, |repo| repo_head_oid(repo))?;
    let _ = record_action(
        &state,
        &GitUndoAction::MergeLike {
            pre_head: pre,
            post_head: post,
        },
    );
    Ok(())
}

#[tauri::command]
pub fn git_suggest_ssh_url(url: String) -> Option<String> {
    user_identity::suggest_ssh_url(&url)
}

#[tauri::command]
pub fn git_resolve_commit_identity(
    state: State<AppState>,
) -> Result<user_identity::CommitIdentityPreview, String> {
    with_repo_conn(&state, |repo, conn| user_identity::resolve_commit_identity(conn, repo))
}

#[tauri::command]
pub fn git_rebase_onto(state: State<AppState>, onto_oid: String) -> Result<(), String> {
    log_git_command(&state, "git rebase <onto>");
    let pre = with_repo(&state, |repo| repo_head_oid(repo))?;
    with_repo(&state, |repo| git::rebase_onto_commit(repo, &onto_oid))?;
    let post = with_repo(&state, |repo| repo_head_oid(repo))?;
    let _ = record_action(
        &state,
        &GitUndoAction::MergeLike {
            pre_head: pre,
            post_head: post,
        },
    );
    Ok(())
}

#[tauri::command]
pub fn git_rebase_continue(state: State<AppState>) -> Result<(), String> {
    log_git_command(&state, "git rebase --continue");
    with_repo(&state, git::rebase_continue)
}

#[tauri::command]
pub fn git_rebase_abort(state: State<AppState>) -> Result<(), String> {
    log_git_command(&state, "git rebase --abort");
    with_repo(&state, git::rebase_abort)
}

#[tauri::command]
pub fn git_cherry_pick_continue(state: State<AppState>) -> Result<(), String> {
    log_git_command(&state, "git cherry-pick --continue");
    with_repo(&state, git::cherry_pick_continue)
}

#[tauri::command]
pub fn git_cherry_pick_abort(state: State<AppState>) -> Result<(), String> {
    log_git_command(&state, "git cherry-pick --abort");
    with_repo(&state, git::cherry_pick_abort)
}

#[tauri::command]
pub fn git_merge_abort(state: State<AppState>) -> Result<(), String> {
    log_git_command(&state, "git merge --abort");
    with_repo(&state, git::merge_abort)
}

#[tauri::command]
pub fn git_reset_to_commit(state: State<AppState>, oid: String, mode: String) -> Result<(), String> {
    log_git_command(&state, "git reset <mode> <commit>");
    with_repo(&state, |repo| git::reset_to_commit(repo, &oid, &mode))
}

#[tauri::command]
pub fn git_revert_commit(state: State<AppState>, oid: String) -> Result<(), String> {
    log_git_command(&state, "git revert <commit>");
    with_repo(&state, |repo| git::revert_commit(repo, &oid))
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitRemoteProgressEvent {
    pub operation: String,
    pub line: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub percent: Option<u8>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitRemoteOutcome {
    pub log: String,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitPullOptions {
    pub remote: Option<String>,
    pub branch: Option<String>,
    pub rebase: Option<bool>,
    pub autostash: Option<bool>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitPushOptions {
    pub remote: Option<String>,
    pub branch: Option<String>,
    pub force: Option<bool>,
    pub tags: Option<bool>,
}

fn run_remote_with_events(
    state: &AppState,
    app: &AppHandle,
    op: &'static str,
    pull: Option<&GitPullOptions>,
    push: Option<&GitPushOptions>,
) -> Result<GitRemoteOutcome, String> {
    let app = app.clone();
    let op_label = op.to_string();
    with_repo(state, |repo| {
        let pull_opts = pull.map(|o| git::PullRunOptions {
            remote: o.remote.clone(),
            branch: o.branch.clone(),
            rebase: o.rebase,
            autostash: o.autostash,
        });
        let push_opts = push.map(|o| git::PushRunOptions {
            remote: o.remote.clone(),
            branch: o.branch.clone(),
            force: o.force,
            tags: o.tags,
        });
        git::run_git_remote_progress(repo, op, pull_opts.as_ref(), push_opts.as_ref(), |line, pct| {
            let _ = app.emit(
                "git-remote-progress",
                GitRemoteProgressEvent {
                    operation: op_label.clone(),
                    line: line.to_string(),
                    percent: pct,
                },
            );
        })
        .map(|log| GitRemoteOutcome { log })
    })
}

#[tauri::command]
pub fn git_fetch(state: State<AppState>, app: AppHandle) -> Result<GitRemoteOutcome, String> {
    log_git_command(&state, "git fetch");
    run_remote_with_events(&state, &app, "fetch", None, None)
}

#[tauri::command]
pub fn git_pull(
    state: State<AppState>,
    app: AppHandle,
    options: Option<GitPullOptions>,
) -> Result<GitRemoteOutcome, String> {
    log_git_command(&state, "git pull");
    run_remote_with_events(&state, &app, "pull", options.as_ref(), None)
}

#[tauri::command]
pub fn git_push(
    state: State<AppState>,
    app: AppHandle,
    options: Option<GitPushOptions>,
) -> Result<GitRemoteOutcome, String> {
    log_git_command(&state, "git push");
    run_remote_with_events(&state, &app, "push", None, options.as_ref())
}

#[tauri::command]
pub fn git_discard_workdir(state: State<AppState>, paths: Vec<String>) -> Result<(), String> {
    log_git_command(&state, "git checkout -- <paths...>");
    let patch = with_repo(&state, |repo| {
        let mut all = String::new();
        for p in &paths {
            let d = git::diff_unstaged(repo, p)?;
            if !d.trim().is_empty() {
                all.push_str(&d);
                if !all.ends_with('\n') {
                    all.push('\n');
                }
            }
        }
        Ok(all)
    })?;
    with_repo(&state, |repo| git::discard_workdir_paths(repo, &paths))?;
    if !patch.trim().is_empty() {
        let _ = record_action(
            &state,
            &GitUndoAction::DiscardPaths {
                paths: paths.clone(),
                patch,
            },
        );
    }
    Ok(())
}

#[tauri::command]
pub fn git_delete_untracked_path(state: State<AppState>, path: String) -> Result<(), String> {
    log_git_command(&state, "rm <untracked>");
    with_repo(&state, |repo| git::delete_untracked_path(repo, &path))
}

#[tauri::command]
pub fn git_tree(state: State<AppState>) -> Result<Vec<git::TreeNode>, String> {
    with_repo(&state, |repo| git::head_tree_nodes(repo))
}

#[tauri::command]
pub fn git_diff(
    state: State<AppState>,
    path: String,
    staged: bool,
) -> Result<String, String> {
    with_repo(&state, |repo| {
        if staged {
            git::diff_staged(repo, &path)
        } else {
            git::diff_unstaged(repo, &path)
        }
    })
}

#[derive(serde::Serialize)]
pub struct FilePreview {
    pub text: String,
    pub source: String,
}

#[tauri::command]
pub fn git_preview_file(state: State<AppState>, path: String) -> Result<FilePreview, String> {
    with_repo(&state, |repo| {
        match git::read_workdir_file(repo, &path) {
            Ok(text) => Ok(FilePreview {
                text,
                source: "workdir".to_string(),
            }),
            Err(_) => {
                let head = git::read_head_file(repo, &path)?.unwrap_or_default();
                Ok(FilePreview {
                    text: head,
                    source: "head".to_string(),
                })
            }
        }
    })
}

#[tauri::command]
pub fn git_unpushed_commits(state: State<AppState>) -> Result<Vec<String>, String> {
    with_repo(&state, |repo| git::unpushed_commit_oids(repo))
}

#[tauri::command]
pub fn git_apply_patch_cached(state: State<AppState>, patch: String, reverse: bool) -> Result<(), String> {
    log_git_command(&state, "git apply --cached [--reverse] -");
    with_repo(&state, |repo| git::apply_patch_fragment_cached(repo, &patch, reverse))
}

#[tauri::command]
pub fn git_command_log_last_3_days(
    state: State<AppState>,
    limit: Option<i64>,
) -> Result<Vec<GitCommandLogEntry>, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let lim = limit.unwrap_or(500).clamp(1, 5000) as usize;
    let rows = db::list_git_command_log_recent(&conn, lim).map_err(|e| e.to_string())?;
    Ok(rows
        .into_iter()
        .map(|(command, user_name, run_at_ms)| GitCommandLogEntry {
            command,
            user_name,
            run_at_ms,
        })
        .collect())
}

#[tauri::command]
pub fn git_undo_redo_state(state: State<AppState>) -> Result<GitUndoRedoState, String> {
    let repo_path = current_repo_path(&state)?.to_string_lossy().to_string();
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    let can_undo = db::latest_undo_action(&conn, &repo_path)
        .map_err(|e| e.to_string())?
        .is_some();
    let can_redo = db::latest_redo_action(&conn, &repo_path)
        .map_err(|e| e.to_string())?
        .is_some();
    Ok(GitUndoRedoState { can_undo, can_redo })
}

#[tauri::command]
pub fn git_undo_last_action(state: State<AppState>) -> Result<GitUndoRedoResult, String> {
    let repo_path = current_repo_path(&state)?.to_string_lossy().to_string();
    let row = {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        db::latest_undo_action(&conn, &repo_path).map_err(|e| e.to_string())?
    }
    .ok_or_else(|| "Nothing to undo.".to_string())?;
    let action: GitUndoAction = serde_json::from_str(&row.payload_json).map_err(|e| e.to_string())?;
    with_repo(&state, |repo| apply_action(repo, &action, true))?;
    {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        db::mark_git_action_undone(&conn, row.id, true).map_err(|e| e.to_string())?;
    }
    Ok(GitUndoRedoResult {
        action_type: row.action_type,
    })
}

#[tauri::command]
pub fn git_redo_last_action(state: State<AppState>) -> Result<GitUndoRedoResult, String> {
    let repo_path = current_repo_path(&state)?.to_string_lossy().to_string();
    let row = {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        db::latest_redo_action(&conn, &repo_path).map_err(|e| e.to_string())?
    }
    .ok_or_else(|| "Nothing to redo.".to_string())?;
    let action: GitUndoAction = serde_json::from_str(&row.payload_json).map_err(|e| e.to_string())?;
    with_repo(&state, |repo| apply_action(repo, &action, false))?;
    {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        db::mark_git_action_undone(&conn, row.id, false).map_err(|e| e.to_string())?;
    }
    Ok(GitUndoRedoResult {
        action_type: row.action_type,
    })
}
