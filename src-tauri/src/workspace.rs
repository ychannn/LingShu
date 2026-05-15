use crate::{
    ai,
    db::{normalize_path, AppDb, UpsertFileInput, WorkspaceSummary},
};
use std::{
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};
use walkdir::{DirEntry, WalkDir};

const MAX_EXCERPT_BYTES: usize = 256 * 1024;

pub fn scan_workspace(db: &AppDb, workspace_path: &str) -> Result<WorkspaceSummary, String> {
    let root = PathBuf::from(workspace_path);
    if !root.exists() {
        return Err("工作区路径不存在".to_string());
    }
    if !root.is_dir() {
        return Err("工作区必须是文件夹".to_string());
    }

    let workspace = db.upsert_workspace(&root)?;

    for entry in WalkDir::new(&root)
        .follow_links(false)
        .into_iter()
        .filter_entry(should_enter)
    {
        let entry = entry.map_err(|err| err.to_string())?;
        if !entry.file_type().is_file() {
            continue;
        }

        index_file(db, workspace.id, &root, entry.path())?;
    }

    db.workspace_summary(workspace.id)
}

pub fn index_file(db: &AppDb, workspace_id: i64, root: &Path, path: &Path) -> Result<(), String> {
    if !should_index_path(path) {
        return Ok(());
    }

    let metadata = fs::metadata(path).map_err(|err| err.to_string())?;
    if !metadata.is_file() {
        return Ok(());
    }

    let original_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_string();
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let relative_path = path
        .strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/");
    let modified_at = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default();
    let excerpt = read_text_excerpt(path, &extension)?;
    let content_hash = content_fingerprint(path, metadata.len(), modified_at, excerpt.as_deref());

    let file_id = db.upsert_file(UpsertFileInput {
        workspace_id,
        path: normalize_path(path),
        relative_path,
        original_name,
        extension,
        size: metadata.len() as i64,
        modified_at,
        content_hash,
        excerpt,
    })?;

    if let Some(file) = db.get_file(file_id)? {
        let suggestion = ai::suggest_for_file(&file);
        db.save_suggestion(&suggestion)?;
    }

    Ok(())
}

fn should_enter(entry: &DirEntry) -> bool {
    let file_name = entry.file_name().to_string_lossy();
    !is_ignored_name(file_name.as_ref())
}

pub fn should_index_path(path: &Path) -> bool {
    !path
        .components()
        .filter_map(|component| component.as_os_str().to_str())
        .any(is_ignored_name)
}

fn is_ignored_name(name: &str) -> bool {
    matches!(
        name,
        ".git" | "node_modules" | "target" | "dist" | ".next" | ".turbo"
    )
}

fn read_text_excerpt(path: &Path, extension: &str) -> Result<Option<String>, String> {
    if !is_text_extension(extension) {
        return Ok(None);
    }

    let bytes = fs::read(path).map_err(|err| err.to_string())?;
    let excerpt = if bytes.len() > MAX_EXCERPT_BYTES {
        &bytes[..MAX_EXCERPT_BYTES]
    } else {
        &bytes
    };

    Ok(Some(String::from_utf8_lossy(excerpt).to_string()))
}

fn is_text_extension(extension: &str) -> bool {
    matches!(
        extension,
        "txt"
            | "md"
            | "json"
            | "csv"
            | "toml"
            | "yaml"
            | "yml"
            | "rs"
            | "ts"
            | "tsx"
            | "js"
            | "jsx"
            | "css"
            | "html"
            | "py"
            | "go"
            | "java"
            | "c"
            | "cpp"
            | "h"
            | "hpp"
            | "xml"
            | "sql"
            | "log"
    )
}

fn content_fingerprint(path: &Path, size: u64, modified_at: i64, excerpt: Option<&str>) -> String {
    let mut hasher = DefaultHasher::new();
    normalize_path(path).hash(&mut hasher);
    size.hash(&mut hasher);
    modified_at.hash(&mut hasher);
    if let Some(excerpt) = excerpt {
        excerpt.hash(&mut hasher);
    }
    format!("{:x}", hasher.finish())
}
