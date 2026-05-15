use crate::{db::AppDb, workspace};
use notify::{
    event::{CreateKind, ModifyKind, RemoveKind, RenameMode},
    Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher,
};
use serde::Serialize;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

const DEBOUNCE_WINDOW: Duration = Duration::from_millis(800);

#[derive(Debug, Clone, Serialize)]
pub struct WatchStatus {
    pub workspace_id: i64,
    pub path: String,
    pub active: bool,
}

#[derive(Debug)]
pub struct WorkspaceWatcher {
    pub workspace_id: i64,
    pub path: PathBuf,
    _watcher: RecommendedWatcher,
}

pub fn start_workspace_watcher(
    db: Arc<AppDb>,
    workspace_id: i64,
    workspace_path: PathBuf,
) -> Result<WorkspaceWatcher, String> {
    let pending = Arc::new(Mutex::new(HashMap::<PathBuf, Instant>::new()));
    let root = workspace_path.clone();
    let callback_db = Arc::clone(&db);
    let callback_pending = Arc::clone(&pending);

    let mut watcher = RecommendedWatcher::new(
        move |result: notify::Result<Event>| match result {
            Ok(event) => {
                if let Err(err) =
                    handle_event(&callback_db, workspace_id, &root, &callback_pending, event)
                {
                    eprintln!("LingShu watcher error: {err}");
                }
            }
            Err(err) => eprintln!("LingShu watcher error: {err}"),
        },
        Config::default(),
    )
    .map_err(|err| err.to_string())?;

    watcher
        .watch(&workspace_path, RecursiveMode::Recursive)
        .map_err(|err| err.to_string())?;

    Ok(WorkspaceWatcher {
        workspace_id,
        path: workspace_path,
        _watcher: watcher,
    })
}

fn handle_event(
    db: &Arc<AppDb>,
    workspace_id: i64,
    root: &Path,
    pending: &Arc<Mutex<HashMap<PathBuf, Instant>>>,
    event: Event,
) -> Result<(), String> {
    if !is_learning_event(&event.kind) {
        return Ok(());
    }

    for path in event.paths {
        if !workspace::should_index_path(&path) {
            continue;
        }

        if is_remove_event(&event.kind) {
            db.mark_file_unavailable(&path)?;
        } else if path.is_file() {
            schedule_learning(
                Arc::clone(db),
                workspace_id,
                root.to_path_buf(),
                path,
                Arc::clone(pending),
            )?;
        }
    }

    Ok(())
}

fn schedule_learning(
    db: Arc<AppDb>,
    workspace_id: i64,
    root: PathBuf,
    path: PathBuf,
    pending: Arc<Mutex<HashMap<PathBuf, Instant>>>,
) -> Result<(), String> {
    let scheduled_at = Instant::now();
    pending
        .lock()
        .map_err(|err| err.to_string())?
        .insert(path.clone(), scheduled_at);

    thread::spawn(move || {
        thread::sleep(DEBOUNCE_WINDOW);

        let should_run = pending
            .lock()
            .map(|mut pending| match pending.get(&path) {
                Some(last_seen) if *last_seen == scheduled_at => {
                    pending.remove(&path);
                    true
                }
                _ => false,
            })
            .unwrap_or(false);

        if should_run {
            if let Err(err) = workspace::index_file(&db, workspace_id, &root, &path) {
                eprintln!("LingShu self-learning failed for {}: {err}", path.display());
            }
        }
    });

    Ok(())
}

fn is_learning_event(kind: &EventKind) -> bool {
    matches!(
        kind,
        EventKind::Create(CreateKind::File)
            | EventKind::Create(CreateKind::Any)
            | EventKind::Modify(ModifyKind::Data(_))
            | EventKind::Modify(ModifyKind::Name(RenameMode::To))
            | EventKind::Modify(ModifyKind::Name(RenameMode::Both))
            | EventKind::Modify(ModifyKind::Any)
            | EventKind::Remove(RemoveKind::File)
            | EventKind::Any
    )
}

fn is_remove_event(kind: &EventKind) -> bool {
    matches!(kind, EventKind::Remove(RemoveKind::File) | EventKind::Remove(RemoveKind::Any))
}
