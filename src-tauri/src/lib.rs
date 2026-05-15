mod ai;
mod db;
mod workspace;

use db::{AiSuggestion, AppDb, FileRecord, WorkspaceSummary};
use std::io;
use tauri::{Manager, State};

struct AppState {
    db: AppDb,
}

#[tauri::command]
fn scan_workspace(state: State<'_, AppState>, path: String) -> Result<WorkspaceSummary, String> {
    workspace::scan_workspace(&state.db, &path)
}

#[tauri::command]
fn search_files(
    state: State<'_, AppState>,
    query: String,
    limit: Option<i64>,
) -> Result<Vec<FileRecord>, String> {
    state.db.search_files(&query, limit.unwrap_or(80))
}

#[tauri::command]
fn get_file(state: State<'_, AppState>, file_id: i64) -> Result<Option<FileRecord>, String> {
    state.db.get_file(file_id)
}

#[tauri::command]
fn generate_suggestion(
    state: State<'_, AppState>,
    file_id: i64,
) -> Result<Option<AiSuggestion>, String> {
    let Some(file) = state.db.get_file(file_id)? else {
        return Ok(None);
    };
    let suggestion = ai::suggest_for_file(&file);
    state.db.save_suggestion(&suggestion)?;
    Ok(Some(suggestion))
}

#[tauri::command]
fn ask_question(state: State<'_, AppState>, question: String) -> Result<String, String> {
    let files = state.db.search_files(&question, 8)?;
    Ok(ai::answer_question(&question, &files))
}

#[tauri::command]
fn open_file(path: String) -> Result<(), String> {
    open::that(path).map_err(|err| err.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let app_data_dir = app.path().app_data_dir()?;
            let db = AppDb::open(app_data_dir).map_err(io::Error::other)?;
            app.manage(AppState { db });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            scan_workspace,
            search_files,
            get_file,
            generate_suggestion,
            ask_question,
            open_file
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
