use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

pub struct AppDb {
    conn: Mutex<Connection>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceSummary {
    pub id: i64,
    pub path: String,
    pub name: String,
    pub file_count: i64,
    pub last_scanned_at: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileRecord {
    pub id: i64,
    pub workspace_id: i64,
    pub path: String,
    pub relative_path: String,
    pub original_name: String,
    pub extension: String,
    pub size: i64,
    pub modified_at: i64,
    pub first_seen_at: i64,
    pub status: String,
    pub excerpt: Option<String>,
    pub summary: Option<String>,
    pub category: Option<String>,
    pub suggested_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AiSuggestion {
    pub file_id: i64,
    pub summary: String,
    pub category: String,
    pub suggested_name: String,
    pub model_name: String,
    pub prompt_version: String,
    pub generated_at: i64,
}

#[derive(Debug, Clone)]
pub struct UpsertFileInput {
    pub workspace_id: i64,
    pub path: String,
    pub relative_path: String,
    pub original_name: String,
    pub extension: String,
    pub size: i64,
    pub modified_at: i64,
    pub content_hash: String,
    pub excerpt: Option<String>,
}

impl AppDb {
    pub fn open(app_data_dir: PathBuf) -> Result<Self, String> {
        fs::create_dir_all(&app_data_dir).map_err(|err| err.to_string())?;
        let db_path = app_data_dir.join("lingshu.db");
        let conn = Connection::open(db_path).map_err(|err| err.to_string())?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&self) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|err| err.to_string())?;
        conn.execute_batch(
            r#"
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS workspaces (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              path TEXT NOT NULL UNIQUE,
              name TEXT NOT NULL,
              created_at INTEGER NOT NULL,
              last_scanned_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS files (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              workspace_id INTEGER NOT NULL,
              path TEXT NOT NULL UNIQUE,
              relative_path TEXT NOT NULL,
              original_name TEXT NOT NULL,
              extension TEXT NOT NULL,
              size INTEGER NOT NULL,
              modified_at INTEGER NOT NULL,
              first_seen_at INTEGER NOT NULL,
              content_hash TEXT NOT NULL,
              status TEXT NOT NULL,
              last_indexed_at INTEGER NOT NULL,
              FOREIGN KEY(workspace_id) REFERENCES workspaces(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS file_contents (
              file_id INTEGER PRIMARY KEY,
              text_excerpt TEXT NOT NULL,
              indexed_at INTEGER NOT NULL,
              FOREIGN KEY(file_id) REFERENCES files(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS ai_suggestions (
              file_id INTEGER PRIMARY KEY,
              summary TEXT NOT NULL,
              category TEXT NOT NULL,
              suggested_name TEXT NOT NULL,
              model_name TEXT NOT NULL,
              prompt_version TEXT NOT NULL,
              generated_at INTEGER NOT NULL,
              FOREIGN KEY(file_id) REFERENCES files(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS learning_jobs (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              file_id INTEGER NOT NULL,
              job_type TEXT NOT NULL,
              status TEXT NOT NULL,
              error TEXT,
              created_at INTEGER NOT NULL,
              updated_at INTEGER NOT NULL,
              FOREIGN KEY(file_id) REFERENCES files(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS chat_sessions (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              workspace_id INTEGER NOT NULL,
              title TEXT NOT NULL,
              created_at INTEGER NOT NULL,
              updated_at INTEGER NOT NULL,
              FOREIGN KEY(workspace_id) REFERENCES workspaces(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS chat_messages (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              session_id INTEGER NOT NULL,
              role TEXT NOT NULL,
              content TEXT NOT NULL,
              model_name TEXT,
              prompt_version TEXT,
              created_at INTEGER NOT NULL,
              FOREIGN KEY(session_id) REFERENCES chat_sessions(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS chat_message_sources (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              message_id INTEGER NOT NULL,
              file_id INTEGER NOT NULL,
              quote TEXT,
              relevance_score REAL,
              FOREIGN KEY(message_id) REFERENCES chat_messages(id) ON DELETE CASCADE,
              FOREIGN KEY(file_id) REFERENCES files(id) ON DELETE CASCADE
            );

            CREATE INDEX IF NOT EXISTS idx_files_workspace ON files(workspace_id);
            CREATE INDEX IF NOT EXISTS idx_files_name ON files(original_name);
            CREATE INDEX IF NOT EXISTS idx_files_modified ON files(modified_at);
            CREATE INDEX IF NOT EXISTS idx_chat_messages_session ON chat_messages(session_id);
            "#,
        )
        .map_err(|err| err.to_string())
    }

    pub fn upsert_workspace(&self, path: &Path) -> Result<WorkspaceSummary, String> {
        let path_text = normalize_path(path);
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("工作区")
            .to_string();
        let now = now_ts();
        let conn = self.conn.lock().map_err(|err| err.to_string())?;
        conn.execute(
            r#"
            INSERT INTO workspaces(path, name, created_at, last_scanned_at)
            VALUES (?1, ?2, ?3, ?3)
            ON CONFLICT(path) DO UPDATE SET
              name = excluded.name,
              last_scanned_at = excluded.last_scanned_at
            "#,
            params![path_text, name, now],
        )
        .map_err(|err| err.to_string())?;

        let workspace_id = conn
            .query_row(
                "SELECT id FROM workspaces WHERE path = ?1",
                params![path_text],
                |row| row.get(0),
            )
            .map_err(|err| err.to_string())?;

        Ok(WorkspaceSummary {
            id: workspace_id,
            path: path_text,
            name,
            file_count: 0,
            last_scanned_at: now,
        })
    }

    pub fn upsert_file(&self, input: UpsertFileInput) -> Result<i64, String> {
        let now = now_ts();
        let conn = self.conn.lock().map_err(|err| err.to_string())?;
        conn.execute(
            r#"
            INSERT INTO files(
              workspace_id, path, relative_path, original_name, extension, size,
              modified_at, first_seen_at, content_hash, status, last_indexed_at
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'available', ?8)
            ON CONFLICT(path) DO UPDATE SET
              relative_path = excluded.relative_path,
              original_name = excluded.original_name,
              extension = excluded.extension,
              size = excluded.size,
              modified_at = excluded.modified_at,
              content_hash = excluded.content_hash,
              status = 'available',
              last_indexed_at = excluded.last_indexed_at
            "#,
            params![
                input.workspace_id,
                input.path,
                input.relative_path,
                input.original_name,
                input.extension,
                input.size,
                input.modified_at,
                now,
                input.content_hash
            ],
        )
        .map_err(|err| err.to_string())?;

        let file_id: i64 = conn
            .query_row("SELECT id FROM files WHERE path = ?1", params![input.path], |row| {
                row.get(0)
            })
            .map_err(|err| err.to_string())?;

        if let Some(excerpt) = input.excerpt {
            conn.execute(
                r#"
                INSERT INTO file_contents(file_id, text_excerpt, indexed_at)
                VALUES (?1, ?2, ?3)
                ON CONFLICT(file_id) DO UPDATE SET
                  text_excerpt = excluded.text_excerpt,
                  indexed_at = excluded.indexed_at
                "#,
                params![file_id, excerpt, now],
            )
            .map_err(|err| err.to_string())?;
        }

        conn.execute(
            r#"
            INSERT INTO learning_jobs(file_id, job_type, status, created_at, updated_at)
            VALUES (?1, 'refresh_suggestion', 'queued', ?2, ?2)
            "#,
            params![file_id, now],
        )
        .map_err(|err| err.to_string())?;

        Ok(file_id)
    }

    pub fn save_suggestion(&self, suggestion: &AiSuggestion) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|err| err.to_string())?;
        conn.execute(
            r#"
            INSERT INTO ai_suggestions(
              file_id, summary, category, suggested_name, model_name, prompt_version, generated_at
            )
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
            ON CONFLICT(file_id) DO UPDATE SET
              summary = excluded.summary,
              category = excluded.category,
              suggested_name = excluded.suggested_name,
              model_name = excluded.model_name,
              prompt_version = excluded.prompt_version,
              generated_at = excluded.generated_at
            "#,
            params![
                suggestion.file_id,
                suggestion.summary,
                suggestion.category,
                suggestion.suggested_name,
                suggestion.model_name,
                suggestion.prompt_version,
                suggestion.generated_at
            ],
        )
        .map_err(|err| err.to_string())?;
        conn.execute(
            r#"
            UPDATE learning_jobs
            SET status = 'completed', updated_at = ?2
            WHERE file_id = ?1 AND status = 'queued'
            "#,
            params![suggestion.file_id, suggestion.generated_at],
        )
        .map_err(|err| err.to_string())?;
        Ok(())
    }

    pub fn mark_file_unavailable(&self, path: &Path) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|err| err.to_string())?;
        conn.execute(
            r#"
            UPDATE files
            SET status = 'missing', last_indexed_at = ?2
            WHERE path = ?1
            "#,
            params![normalize_path(path), now_ts()],
        )
        .map_err(|err| err.to_string())?;
        Ok(())
    }

    pub fn get_file(&self, file_id: i64) -> Result<Option<FileRecord>, String> {
        let conn = self.conn.lock().map_err(|err| err.to_string())?;
        query_file_by_id(&conn, file_id)
    }

    pub fn search_files(&self, query: &str, limit: i64) -> Result<Vec<FileRecord>, String> {
        let pattern = format!("%{}%", query.trim());
        let conn = self.conn.lock().map_err(|err| err.to_string())?;
        let mut stmt = conn
            .prepare(
                r#"
                SELECT f.id, f.workspace_id, f.path, f.relative_path, f.original_name, f.extension,
                       f.size, f.modified_at, f.first_seen_at, f.status,
                       c.text_excerpt, s.summary, s.category, s.suggested_name
                FROM files f
                LEFT JOIN file_contents c ON c.file_id = f.id
                LEFT JOIN ai_suggestions s ON s.file_id = f.id
                WHERE f.status = 'available'
                  AND (
                    ?1 = '%%'
                    OR f.original_name LIKE ?1
                    OR f.relative_path LIKE ?1
                    OR c.text_excerpt LIKE ?1
                    OR s.summary LIKE ?1
                    OR s.category LIKE ?1
                    OR s.suggested_name LIKE ?1
                  )
                ORDER BY f.modified_at DESC
                LIMIT ?2
                "#,
            )
            .map_err(|err| err.to_string())?;

        let rows = stmt
            .query_map(params![pattern, limit], row_to_file)
            .map_err(|err| err.to_string())?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|err| err.to_string())
    }

    pub fn workspace_summary(&self, workspace_id: i64) -> Result<WorkspaceSummary, String> {
        let conn = self.conn.lock().map_err(|err| err.to_string())?;
        conn.query_row(
            r#"
            SELECT w.id, w.path, w.name, COUNT(f.id), w.last_scanned_at
            FROM workspaces w
            LEFT JOIN files f ON f.workspace_id = w.id AND f.status = 'available'
            WHERE w.id = ?1
            GROUP BY w.id
            "#,
            params![workspace_id],
            |row| {
                Ok(WorkspaceSummary {
                    id: row.get(0)?,
                    path: row.get(1)?,
                    name: row.get(2)?,
                    file_count: row.get(3)?,
                    last_scanned_at: row.get(4)?,
                })
            },
        )
        .map_err(|err| err.to_string())
    }
}

fn query_file_by_id(conn: &Connection, file_id: i64) -> Result<Option<FileRecord>, String> {
    conn.query_row(
        r#"
        SELECT f.id, f.workspace_id, f.path, f.relative_path, f.original_name, f.extension,
               f.size, f.modified_at, f.first_seen_at, f.status,
               c.text_excerpt, s.summary, s.category, s.suggested_name
        FROM files f
        LEFT JOIN file_contents c ON c.file_id = f.id
        LEFT JOIN ai_suggestions s ON s.file_id = f.id
        WHERE f.id = ?1
        "#,
        params![file_id],
        row_to_file,
    )
    .optional()
    .map_err(|err| err.to_string())
}

fn row_to_file(row: &rusqlite::Row<'_>) -> rusqlite::Result<FileRecord> {
    Ok(FileRecord {
        id: row.get(0)?,
        workspace_id: row.get(1)?,
        path: row.get(2)?,
        relative_path: row.get(3)?,
        original_name: row.get(4)?,
        extension: row.get(5)?,
        size: row.get(6)?,
        modified_at: row.get(7)?,
        first_seen_at: row.get(8)?,
        status: row.get(9)?,
        excerpt: row.get(10)?,
        summary: row.get(11)?,
        category: row.get(12)?,
        suggested_name: row.get(13)?,
    })
}

pub fn now_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default()
}

pub fn normalize_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}
