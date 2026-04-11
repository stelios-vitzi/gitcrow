mod commands;
mod db;
#[allow(dead_code)]
mod git;

use std::sync::Mutex;
use tauri::Manager;

pub struct AppState {
    pub db: Mutex<rusqlite::Connection>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let resolver = app.path();
            let app_data = resolver.app_data_dir()?;
            std::fs::create_dir_all(&app_data)?;
            let db_path = app_data.join("vijigit.db");
            let conn = db::open_and_migrate(&db_path).map_err(|e| -> Box<dyn std::error::Error> {
                e.into()
            })?;
            app.manage(AppState {
                db: Mutex::new(conn),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_version,
            commands::health_check,
            commands::get_app_meta,
            commands::set_app_meta,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
