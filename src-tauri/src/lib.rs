mod commands;
mod db;
mod git;
mod user_identity;

use std::path::PathBuf;
use std::sync::Mutex;
use tauri::image::Image;
use tauri::Manager;

pub struct AppState {
    pub db: Mutex<rusqlite::Connection>,
    pub current_repo: Mutex<Option<PathBuf>>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let resolver = app.path();
            let app_data = resolver.app_data_dir()?;
            std::fs::create_dir_all(&app_data)?;
            let db_path = app_data.join("gitcrow.db");
            let conn = db::open_and_migrate(&db_path).map_err(|e| -> Box<dyn std::error::Error> {
                e.into()
            })?;
            app.manage(AppState {
                db: Mutex::new(conn),
                current_repo: Mutex::new(None),
            });
            if let Some(win) = app.get_webview_window("main") {
                let icon_bytes_primary = include_bytes!("../../public/main-icon.png");
                let icon_bytes_fallback = include_bytes!("../icons/icon.png");
                let decoded = image::load_from_memory(icon_bytes_primary)
                    .or_else(|_| image::load_from_memory(icon_bytes_fallback));
                if let Ok(img) = decoded {
                    let rgba = img.into_rgba8();
                    let (w, h) = rgba.dimensions();
                    let icon = Image::new_owned(rgba.into_raw(), w, h);
                    let _ = win.set_icon(icon);
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_version,
            commands::health_check,
            commands::get_app_meta,
            commands::set_app_meta,
            commands::get_user_profile,
            commands::set_user_profile,
            commands::get_git_accounts,
            commands::set_git_accounts,
            commands::set_git_account_secret,
            commands::delete_git_account_secret,
            commands::get_local_accounts,
            commands::set_local_accounts,
            commands::debug_log,
            commands::get_ssh_keys,
            commands::generate_ssh_key,
            commands::quit_app,
            commands::open_git_bash_current_repo,
            commands::open_in_file_manager,
            commands::list_installed_editors,
            commands::open_in_editor,
            commands::git_cmds::git_get_current_repo,
            commands::git_cmds::git_open_repo,
            commands::git_cmds::git_clone_repo,
            commands::git_cmds::git_recent_repos,
            commands::git_cmds::git_close_repo,
            commands::git_cmds::git_status,
            commands::git_cmds::git_conflict_state,
            commands::git_cmds::git_stage,
            commands::git_cmds::git_unstage,
            commands::git_cmds::git_commit,
            commands::git_cmds::git_log,
            commands::git_cmds::git_file_history,
            commands::git_cmds::git_commit_graph,
            commands::git_cmds::git_show_commit,
            commands::git_cmds::git_commit_details,
            commands::git_cmds::git_commit_tree_at,
            commands::git_cmds::git_commit_changed_paths,
            commands::git_cmds::git_commit_file_patch,
            commands::git_cmds::git_read_file_at_commit,
            commands::git_cmds::git_list_branches,
            commands::git_cmds::git_list_tags,
            commands::git_cmds::git_list_stashes,
            commands::git_cmds::git_list_submodules,
            commands::git_cmds::git_checkout_local_branch,
            commands::git_cmds::git_checkout_detached,
            commands::git_cmds::git_create_branch_at,
            commands::git_cmds::git_create_tag,
            commands::git_cmds::git_create_stash,
            commands::git_cmds::git_stash_apply,
            commands::git_cmds::git_stash_pop,
            commands::git_cmds::git_stash_drop,
            commands::git_cmds::git_stash_show_patch,
            commands::git_cmds::git_add_submodule,
            commands::git_cmds::git_delete_local_branch,
            commands::git_cmds::git_rename_local_branch,
            commands::git_cmds::git_checkout_remote_track,
            commands::git_cmds::git_create_remote_branch,
            commands::git_cmds::git_delete_remote_branch,
            commands::git_cmds::git_prune_remote,
            commands::git_cmds::git_gitignore_exists,
            commands::git_cmds::git_create_gitignore,
            commands::git_cmds::git_ignore_path,
            commands::git_cmds::git_delete_local_tag,
            commands::git_cmds::git_delete_remote_tag,
            commands::git_cmds::git_cleanup_merged_local_branches,
            commands::git_cmds::git_merge_commit,
            commands::git_cmds::git_cherry_pick,
            commands::git_cmds::git_cherry_pick_continue,
            commands::git_cmds::git_cherry_pick_abort,
            commands::git_cmds::git_merge_abort,
            commands::git_cmds::git_reset_to_commit,
            commands::git_cmds::git_revert_commit,
            commands::git_cmds::git_suggest_ssh_url,
            commands::git_cmds::git_resolve_commit_identity,
            commands::git_cmds::git_rebase_onto,
            commands::git_cmds::git_rebase_continue,
            commands::git_cmds::git_rebase_abort,
            commands::git_cmds::git_fetch,
            commands::git_cmds::git_pull,
            commands::git_cmds::git_push,
            commands::git_cmds::git_discard_workdir,
            commands::git_cmds::git_delete_untracked_path,
            commands::git_cmds::git_tree,
            commands::git_cmds::git_diff,
            commands::git_cmds::git_preview_file,
            commands::git_cmds::git_unpushed_commits,
            commands::git_cmds::git_apply_patch_cached,
            commands::git_cmds::git_command_log_last_3_days,
            commands::git_cmds::git_undo_redo_state,
            commands::git_cmds::git_undo_last_action,
            commands::git_cmds::git_redo_last_action,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
