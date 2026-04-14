use crate::db;
use crate::git;
use crate::user_identity;
use crate::AppState;
use git2::Repository;
use rusqlite::Connection;
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, State};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitCommandLogEntry {
    pub command: String,
    pub user_name: String,
    pub run_at_ms: i64,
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
pub fn git_stage(state: State<AppState>, paths: Vec<String>) -> Result<(), String> {
    log_git_command(&state, "git add <paths...>");
    with_repo(&state, |repo| git::stage_paths(repo, &paths))
}

#[tauri::command]
pub fn git_unstage(state: State<AppState>, paths: Vec<String>) -> Result<(), String> {
    log_git_command(&state, "git reset <paths...>");
    with_repo(&state, |repo| git::unstage_paths(repo, &paths))
}

#[tauri::command]
pub fn git_commit(
    state: State<AppState>,
    subject: String,
    body: Option<String>,
) -> Result<String, String> {
    log_git_command(&state, "git commit -m <subject>");
    with_repo_conn(&state, |repo, conn| git::commit(repo, subject, body, conn))
}

#[tauri::command]
pub fn git_log(state: State<AppState>, limit: Option<usize>) -> Result<Vec<git::LogEntry>, String> {
    let lim = limit.unwrap_or(50).min(500);
    with_repo(&state, |repo| git::log(repo, lim))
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
    with_repo(&state, |repo| git::create_branch_at(repo, &name, &oid, checkout))
}

#[tauri::command]
pub fn git_create_tag(state: State<AppState>, name: String) -> Result<(), String> {
    log_git_command(&state, "git tag <name>");
    with_repo(&state, |repo| git::create_tag_at_head(repo, &name))
}

#[tauri::command]
pub fn git_create_stash(state: State<AppState>, message: String) -> Result<(), String> {
    log_git_command(&state, "git stash push");
    with_repo(&state, |repo| git::create_stash(repo, &message))
}

#[tauri::command]
pub fn git_add_submodule(state: State<AppState>, url: String, path: String) -> Result<(), String> {
    log_git_command(&state, "git submodule add <url> <path>");
    with_repo(&state, |repo| git::add_submodule(repo, &url, &path))
}

#[tauri::command]
pub fn git_delete_local_branch(state: State<AppState>, name: String) -> Result<(), String> {
    log_git_command(&state, "git branch -d <name>");
    with_repo(&state, |repo| git::delete_local_branch(repo, &name))
}

#[tauri::command]
pub fn git_rename_local_branch(state: State<AppState>, old_name: String, new_name: String) -> Result<(), String> {
    log_git_command(&state, "git branch -m <old> <new>");
    with_repo(&state, |repo| git::rename_local_branch(repo, &old_name, &new_name))
}

#[tauri::command]
pub fn git_checkout_remote_track(state: State<AppState>, remote_branch_name: String) -> Result<(), String> {
    log_git_command(&state, "git checkout <remote-branch>");
    with_repo(&state, |repo| git::checkout_remote_track(repo, &remote_branch_name))
}

#[tauri::command]
pub fn git_merge_commit(state: State<AppState>, oid: String) -> Result<(), String> {
    log_git_command(&state, "git merge <commit>");
    with_repo_conn(&state, |repo, conn| git::merge_commit_into_head(repo, &oid, conn))
}

#[tauri::command]
pub fn git_cherry_pick(state: State<AppState>, oid: String) -> Result<(), String> {
    log_git_command(&state, "git cherry-pick <commit>");
    with_repo_conn(&state, |repo, conn| git::cherry_pick_commit(repo, &oid, conn))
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
    with_repo(&state, |repo| git::rebase_onto_commit(repo, &onto_oid))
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

fn run_remote_with_events(
    state: &AppState,
    app: &AppHandle,
    op: &'static str,
) -> Result<GitRemoteOutcome, String> {
    let app = app.clone();
    let op_label = op.to_string();
    with_repo(state, |repo| {
        git::run_git_remote_progress(repo, op, |line, pct| {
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
    run_remote_with_events(&state, &app, "fetch")
}

#[tauri::command]
pub fn git_pull(state: State<AppState>, app: AppHandle) -> Result<GitRemoteOutcome, String> {
    log_git_command(&state, "git pull");
    run_remote_with_events(&state, &app, "pull")
}

#[tauri::command]
pub fn git_push(state: State<AppState>, app: AppHandle) -> Result<GitRemoteOutcome, String> {
    log_git_command(&state, "git push");
    run_remote_with_events(&state, &app, "push")
}

#[tauri::command]
pub fn git_discard_workdir(state: State<AppState>, paths: Vec<String>) -> Result<(), String> {
    log_git_command(&state, "git checkout -- <paths...>");
    with_repo(&state, |repo| git::discard_workdir_paths(repo, &paths))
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
