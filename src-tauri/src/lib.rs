mod ai;
mod db;
mod watcher;
mod workspace;

use db::{AiSuggestion, AppDb, FileRecord, WorkspaceSummary};
use std::{
    io,
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tauri::{Manager, State};
use watcher::{WatchStatus, WorkspaceWatcher};

struct AppState {
    db: Arc<AppDb>,
    watcher: Mutex<Option<WorkspaceWatcher>>,
}

#[tauri::command]
fn scan_workspace(state: State<'_, AppState>, path: String) -> Result<WorkspaceSummary, String> {
    let summary = workspace::scan_workspace(&state.db, &path)?;
    start_watcher(&state, summary.id, PathBuf::from(&path))?;
    Ok(summary)
}

#[tauri::command]
fn start_workspace_watcher(
    state: State<'_, AppState>,
    workspace_id: i64,
    path: String,
) -> Result<WatchStatus, String> {
    start_watcher(&state, workspace_id, PathBuf::from(path))
}

#[tauri::command]
fn watcher_status(state: State<'_, AppState>) -> Result<Option<WatchStatus>, String> {
    let watcher = state.watcher.lock().map_err(|err| err.to_string())?;
    Ok(watcher.as_ref().map(|watcher| WatchStatus {
        workspace_id: watcher.workspace_id,
        path: watcher.path.to_string_lossy().to_string(),
        active: true,
    }))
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

fn start_watcher(
    state: &State<'_, AppState>,
    workspace_id: i64,
    path: PathBuf,
) -> Result<WatchStatus, String> {
    let watcher = watcher::start_workspace_watcher(Arc::clone(&state.db), workspace_id, path)?;
    let status = WatchStatus {
        workspace_id: watcher.workspace_id,
        path: watcher.path.to_string_lossy().to_string(),
        active: true,
    };
    *state.watcher.lock().map_err(|err| err.to_string())? = Some(watcher);
    Ok(status)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let app_data_dir = app.path().app_data_dir()?;
            let db = AppDb::open(app_data_dir).map_err(io::Error::other)?;
            app.manage(AppState {
                db: Arc::new(db),
                watcher: Mutex::new(None),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            scan_workspace,
            start_workspace_watcher,
            watcher_status,
            search_files,
            get_file,
            generate_suggestion,
            ask_question,
            open_file
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
