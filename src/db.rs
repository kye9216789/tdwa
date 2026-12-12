use crate::models::{
    CreateTicketInput, Project, ProjectSummary, Ticket, TicketFilter, TicketStatus,
    UpdateTicketInput, normalize_project_key,
};
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, params};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DbError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("Validation error: {0}")]
    Validation(String),
    #[error("Not found: {0}")]
    NotFound(String),
    #[error("Conflict: {0}")]
    Conflict(String),
}

pub type DbResult<T> = Result<T, DbError>;

#[derive(Debug, Clone)]
pub struct TodoStore {
    path: PathBuf,
}

impl TodoStore {
    pub fn open(path: impl AsRef<Path>) -> DbResult<Self> {
        let path_buf = path.as_ref().to_path_buf();
        if let Some(parent) = path_buf.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|e| DbError::Validation(format!("Failed to create db directory: {e}")))?;
        }
        let store = Self { path: path_buf };
        store.init_schema()?;
        Ok(store)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn uploads_dir(&self) -> PathBuf {
        let base = self
            .path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        base.join("uploads")
    }

    pub fn store_local_image(&self, source_path: &Path) -> DbResult<String> {
        if !source_path.is_file() {
            return Err(DbError::NotFound(format!(
                "Image file not found: {}",
                source_path.display()
            )));
        }
        let ext = source_path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(
            ext.as_str(),
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg"
        ) {
            return Err(DbError::Validation(format!(
                "Unsupported image extension '.{ext}'. Allowed: png, jpg, jpeg, gif, webp, svg"
            )));
        }

        let uploads = self.uploads_dir();
        std::fs::create_dir_all(&uploads)
            .map_err(|e| DbError::Validation(format!("Failed to create uploads directory: {e}")))?;

        let raw_stem = source_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("image");
        let safe_stem: String = raw_stem
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .take(48)
            .collect();
        let stem = if safe_stem.is_empty() {
            "image".to_string()
        } else {
            safe_stem
        };
        let ts = Utc::now().timestamp_millis();
        let filename = format!("{ts}_{stem}.{ext}");
        let dest = uploads.join(&filename);
        std::fs::copy(source_path, &dest)
            .map_err(|e| DbError::Validation(format!("Failed to copy image file: {e}")))?;

        Ok(format!("/api/uploads/{filename}"))
    }

    fn connect(&self) -> DbResult<Connection> {
        let conn = Connection::open(&self.path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "busy_timeout", 5000)?;
        Ok(conn)
    }

    fn init_schema(&self) -> DbResult<()> {
        let conn = self.connect()?;
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS projects (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                key TEXT NOT NULL UNIQUE,
                name TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                next_ticket_seq INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS tickets (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                ticket_number TEXT NOT NULL UNIQUE,
                status TEXT NOT NULL CHECK (status IN ('backlog', 'todo', 'in_progress', 'review', 'done')),
                title TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                content TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_tickets_project_status
                ON tickets(project_id, status);

            CREATE INDEX IF NOT EXISTS idx_tickets_number
                ON tickets(ticket_number);
            "#,
        )?;
        Ok(())
    }

    pub fn open_watcher_connection(&self) -> DbResult<Connection> {
        self.connect()
    }

    pub fn create_project(&self, key: &str, name: &str, description: &str) -> DbResult<Project> {
        let key = normalize_project_key(key).map_err(DbError::Validation)?;
        let name = name.trim();
        if name.is_empty() {
            return Err(DbError::Validation("Project name cannot be empty".into()));
        }
        let now = Utc::now().to_rfc3339();
        let conn = self.connect()?;

        let exists: Option<i64> = conn
            .query_row(
                "SELECT id FROM projects WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()?;
        if exists.is_some() {
            return Err(DbError::Conflict(format!(
                "Project with key '{key}' already exists"
            )));
        }

        conn.execute(
            "INSERT INTO projects (key, name, description, next_ticket_seq, created_at, updated_at)
             VALUES (?1, ?2, ?3, 1, ?4, ?5)",
            params![key, name, description.trim(), now, now],
        )?;

        let id = conn.last_insert_rowid();
        Ok(Project {
            id,
            key,
            name: name.to_string(),
            description: description.trim().to_string(),
            next_ticket_seq: 1,
            created_at: now.clone(),
            updated_at: now,
        })
    }

    #[allow(dead_code)]
    pub fn get_project(&self, key: &str) -> DbResult<Project> {
        let key = normalize_project_key(key).map_err(DbError::Validation)?;
        let conn = self.connect()?;
        conn.query_row(
            "SELECT id, key, name, description, next_ticket_seq, created_at, updated_at
             FROM projects WHERE key = ?1",
            params![key],
            |row| {
                Ok(Project {
                    id: row.get(0)?,
                    key: row.get(1)?,
                    name: row.get(2)?,
                    description: row.get(3)?,
                    next_ticket_seq: row.get(4)?,
                    created_at: row.get(5)?,
                    updated_at: row.get(6)?,
                })
            },
        )
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("Project '{key}' not found")))
    }

    pub fn list_projects(&self) -> DbResult<Vec<ProjectSummary>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT
                p.id,
                p.key,
                p.name,
                p.description,
                COUNT(t.id) AS total_tickets,
                COALESCE(SUM(CASE WHEN t.status = 'backlog' THEN 1 ELSE 0 END), 0) AS backlog,
                COALESCE(SUM(CASE WHEN t.status = 'todo' THEN 1 ELSE 0 END), 0) AS todo,
                COALESCE(SUM(CASE WHEN t.status = 'in_progress' THEN 1 ELSE 0 END), 0) AS in_progress,
                COALESCE(SUM(CASE WHEN t.status = 'review' THEN 1 ELSE 0 END), 0) AS review,
                COALESCE(SUM(CASE WHEN t.status = 'done' THEN 1 ELSE 0 END), 0) AS done,
                p.created_at,
                p.updated_at
            FROM projects p
            LEFT JOIN tickets t ON t.project_id = p.id
            GROUP BY p.id
            ORDER BY p.key ASC
            "#,
        )?;

        let rows = stmt.query_map([], |row| {
            Ok(ProjectSummary {
                id: row.get(0)?,
                key: row.get(1)?,
                name: row.get(2)?,
                description: row.get(3)?,
                total_tickets: row.get(4)?,
                backlog: row.get(5)?,
                todo: row.get(6)?,
                in_progress: row.get(7)?,
                review: row.get(8)?,
                done: row.get(9)?,
                created_at: row.get(10)?,
                updated_at: row.get(11)?,
            })
        })?;

        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn delete_project(&self, key: &str) -> DbResult<()> {
        let key = normalize_project_key(key).map_err(DbError::Validation)?;
        let conn = self.connect()?;
        let affected = conn.execute("DELETE FROM projects WHERE key = ?1", params![key])?;
        if affected == 0 {
            return Err(DbError::NotFound(format!("Project '{key}' not found")));
        }
        Ok(())
    }

    pub fn create_ticket(&self, input: CreateTicketInput) -> DbResult<Ticket> {
        let project_key = normalize_project_key(&input.project_key).map_err(DbError::Validation)?;
        let title = input.title.trim();
        if title.is_empty() {
            return Err(DbError::Validation("Ticket title cannot be empty".into()));
        }
        let status = input.status.unwrap_or(TicketStatus::Backlog);
        let now = Utc::now().to_rfc3339();

        let mut conn = self.connect()?;
        let tx = conn.transaction()?;

        let (project_id, project_name, seq): (i64, String, i64) = tx
            .query_row(
                "SELECT id, name, next_ticket_seq FROM projects WHERE key = ?1",
                params![project_key],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?
            .ok_or_else(|| DbError::NotFound(format!("Project '{project_key}' not found")))?;

        let ticket_number = format!("{project_key}-{seq}");

        tx.execute(
            "UPDATE projects SET next_ticket_seq = ?1, updated_at = ?2 WHERE id = ?3",
            params![seq + 1, now, project_id],
        )?;

        tx.execute(
            "INSERT INTO tickets (project_id, ticket_number, status, title, description, content, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                project_id,
                ticket_number,
                status.as_str(),
                title,
                input.description.trim(),
                input.content,
                now,
                now
            ],
        )?;

        let id = tx.last_insert_rowid();
        tx.commit()?;

        Ok(Ticket {
            id,
            project_id,
            project_key,
            project_name,
            ticket_number,
            status,
            title: title.to_string(),
            description: input.description.trim().to_string(),
            content: input.content,
            created_at: now.clone(),
            updated_at: now,
        })
    }

    pub fn get_ticket(&self, ticket_number: &str) -> DbResult<Ticket> {
        let number = ticket_number.trim().to_ascii_uppercase();
        let conn = self.connect()?;
        conn.query_row(
            r#"
            SELECT
                t.id, t.project_id, p.key, p.name, t.ticket_number,
                t.status, t.title, t.description, t.content, t.created_at, t.updated_at
            FROM tickets t
            INNER JOIN projects p ON p.id = t.project_id
            WHERE UPPER(t.ticket_number) = ?1
            "#,
            params![number],
            row_to_ticket,
        )
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("Ticket '{number}' not found")))
    }

    pub fn list_tickets(&self, filter: &TicketFilter) -> DbResult<Vec<Ticket>> {
        let conn = self.connect()?;
        let mut sql = String::from(
            r#"
            SELECT
                t.id, t.project_id, p.key, p.name, t.ticket_number,
                t.status, t.title, t.description, t.content, t.created_at, t.updated_at
            FROM tickets t
            INNER JOIN projects p ON p.id = t.project_id
            WHERE 1 = 1
            "#,
        );

        let mut bind_values: Vec<String> = Vec::new();
        if let Some(ref raw_key) = filter.project_key {
            let trimmed = raw_key.trim();
            if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("ALL") {
                let normalized = normalize_project_key(trimmed).map_err(DbError::Validation)?;
                bind_values.push(normalized);
                sql.push_str(&format!(" AND p.key = ?{}", bind_values.len()));
            }
        }
        if let Some(status) = filter.status {
            bind_values.push(status.as_str().to_string());
            sql.push_str(&format!(" AND t.status = ?{}", bind_values.len()));
        }
        sql.push_str(" ORDER BY t.id DESC");

        let mut stmt = conn.prepare(&sql)?;
        let rows = match bind_values.len() {
            0 => stmt.query_map([], row_to_ticket)?,
            1 => stmt.query_map(params![bind_values[0]], row_to_ticket)?,
            2 => stmt.query_map(params![bind_values[0], bind_values[1]], row_to_ticket)?,
            _ => unreachable!(),
        };

        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn update_ticket(&self, ticket_number: &str, input: UpdateTicketInput) -> DbResult<Ticket> {
        let existing = self.get_ticket(ticket_number)?;
        let new_title = match input.title {
            Some(t) => {
                let trimmed = t.trim().to_string();
                if trimmed.is_empty() {
                    return Err(DbError::Validation("Ticket title cannot be empty".into()));
                }
                trimmed
            }
            None => existing.title,
        };
        let new_description = input
            .description
            .map(|d| d.trim().to_string())
            .unwrap_or(existing.description);
        let new_content = input.content.unwrap_or(existing.content);
        let new_status = input.status.unwrap_or(existing.status);
        let now = Utc::now().to_rfc3339();

        let conn = self.connect()?;
        conn.execute(
            "UPDATE tickets
             SET title = ?1, description = ?2, content = ?3, status = ?4, updated_at = ?5
             WHERE id = ?6",
            params![
                new_title,
                new_description,
                new_content,
                new_status.as_str(),
                now,
                existing.id
            ],
        )?;

        self.get_ticket(&existing.ticket_number)
    }

    pub fn transition_ticket_status(
        &self,
        ticket_number: &str,
        status: TicketStatus,
    ) -> DbResult<Ticket> {
        self.update_ticket(
            ticket_number,
            UpdateTicketInput {
                status: Some(status),
                ..Default::default()
            },
        )
    }

    pub fn delete_ticket(&self, ticket_number: &str) -> DbResult<Ticket> {
        let existing = self.get_ticket(ticket_number)?;
        let conn = self.connect()?;
        conn.execute("DELETE FROM tickets WHERE id = ?1", params![existing.id])?;
        Ok(existing)
    }

    pub fn seed_demo_data(&self) -> DbResult<bool> {
        if !self.list_projects()?.is_empty() {
            return Ok(false);
        }
        self.create_project(
            "APP",
            "Agent Todo App",
            "Core A2UI + SQLite collaborative task tracker",
        )?;
        self.create_project(
            "OPS",
            "Automation & Infra",
            "MCP tooling, local workflows, and agent pipelines",
        )?;

        self.create_ticket(CreateTicketInput {
            project_key: "APP".into(),
            title: "Design SQLite schema and monotonic ticket numbers".into(),
            description: "Projects + tickets with per-project sequence counter".into(),
            content: "## Requirements\n- Separate `projects` and `tickets` tables\n- Ticket numbers follow `{PROJECT_KEY}-{SEQ}` (e.g. `APP-1`)\n- Enable SQLite WAL mode for concurrent stdio MCP + HTTP viewer access".into(),
            status: Some(TicketStatus::Done),
        })?;
        self.create_ticket(CreateTicketInput {
            project_key: "APP".into(),
            title: "Expose A2UI v1.0 surfaces over MCP".into(),
            description: "Publish a2ui:// resources and updateDataModel tool responses".into(),
            content: "## Surfaces\n1. `todo_board` (`a2ui://todo-board`)\n2. `ticket_detail` (`a2ui://ticket-detail`)\n3. `todo_composer` (`a2ui://todo-composer`)\n\nAll components strictly use the A2UI v1.0 Basic Catalog.".into(),
            status: Some(TicketStatus::InProgress),
        })?;
        self.create_ticket(CreateTicketInput {
            project_key: "APP".into(),
            title: "Add agent triage workflow for backlog tickets".into(),
            description: "Allow AI agents to break down backlog tickets into subtasks".into(),
            content: "Agents should inspect backlog items via `list_tickets`, enrich `content` with implementation plans, and move ready tickets to `todo`.".into(),
            status: Some(TicketStatus::Backlog),
        })?;
        self.create_ticket(CreateTicketInput {
            project_key: "OPS".into(),
            title: "Connect MCP server to local AI coding assistant".into(),
            description: "Register tdwa mcp command in MCP client config".into(),
            content: "Configure stdio transport with `tdwa mcp --db ./data/todo.db` or Streamable HTTP at `http://127.0.0.1:3100/mcp`.".into(),
            status: Some(TicketStatus::Todo),
        })?;
        self.create_ticket(CreateTicketInput {
            project_key: "OPS".into(),
            title: "Review A2UI Basic Catalog validation checks".into(),
            description: "Verify required fields and action event payloads".into(),
            content: "Ensure form submissions (`create_ticket`, `update_ticket`, `create_project`) reject empty titles/keys cleanly.".into(),
            status: Some(TicketStatus::Review),
        })?;

        Ok(true)
    }
}

fn row_to_ticket(row: &rusqlite::Row<'_>) -> rusqlite::Result<Ticket> {
    let status_str: String = row.get(5)?;
    let status = TicketStatus::from_str(&status_str).unwrap_or(TicketStatus::Backlog);
    Ok(Ticket {
        id: row.get(0)?,
        project_id: row.get(1)?,
        project_key: row.get(2)?,
        project_name: row.get(3)?,
        ticket_number: row.get(4)?,
        status,
        title: row.get(6)?,
        description: row.get(7)?,
        content: row.get(8)?,
        created_at: row.get(9)?,
        updated_at: row.get(10)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(name: &str) -> TodoStore {
        let path = std::env::temp_dir().join(format!(
            "tdwa_test_{name}_{}.db",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        TodoStore::open(path).expect("open store")
    }

    #[test]
    fn project_and_ticket_lifecycle() {
        let store = temp_store("lifecycle");
        let proj = store
            .create_project("demo", "Demo Project", "Subtitle")
            .expect("create project");
        assert_eq!(proj.key, "DEMO");

        let fetched_proj = store.get_project("demo").expect("get project");
        assert_eq!(fetched_proj.key, "DEMO");

        let t1 = store
            .create_ticket(CreateTicketInput {
                project_key: "demo".into(),
                title: "First task".into(),
                description: "Short subtitle".into(),
                content: "Detailed markdown body".into(),
                status: None,
            })
            .expect("create t1");
        assert_eq!(t1.ticket_number, "DEMO-1");
        assert_eq!(t1.status, TicketStatus::Backlog);

        let t2 = store
            .create_ticket(CreateTicketInput {
                project_key: "DEMO".into(),
                title: "Second task".into(),
                description: "Subtitle 2".into(),
                content: "Body 2".into(),
                status: Some(TicketStatus::InProgress),
            })
            .expect("create t2");
        assert_eq!(t2.ticket_number, "DEMO-2");
        assert_eq!(t2.status, TicketStatus::InProgress);

        let moved = store
            .transition_ticket_status("demo-1", TicketStatus::Review)
            .expect("transition");
        assert_eq!(moved.status, TicketStatus::Review);

        let updated = store
            .update_ticket(
                "DEMO-1",
                UpdateTicketInput {
                    title: Some("First task updated".into()),
                    description: Some("Updated subtitle".into()),
                    content: Some("Updated content".into()),
                    status: Some(TicketStatus::Done),
                },
            )
            .expect("update");
        assert_eq!(updated.title, "First task updated");
        assert_eq!(updated.status, TicketStatus::Done);

        // Delete DEMO-1 and verify next ticket is still monotonic DEMO-3
        store.delete_ticket("DEMO-1").expect("delete");
        let t3 = store
            .create_ticket(CreateTicketInput {
                project_key: "DEMO".into(),
                title: "Third task".into(),
                description: "".into(),
                content: "".into(),
                status: Some(TicketStatus::Todo),
            })
            .expect("create t3");
        assert_eq!(t3.ticket_number, "DEMO-3");

        let projects = store.list_projects().expect("list projects");
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].total_tickets, 2);
        assert_eq!(projects[0].todo, 1);
        assert_eq!(projects[0].in_progress, 1);

        let _ = std::fs::remove_file(store.path());
    }

    #[test]
    fn validation_and_cascade_and_image_upload() {
        let store = temp_store("validation");

        // Invalid project keys & empty name
        assert!(store.create_project("", "Name", "").is_err());
        assert!(store.create_project("1BAD", "Name", "").is_err());
        assert!(store.create_project("BAD-KEY", "Name", "").is_err());
        assert!(store.create_project("OK", "   ", "").is_err());

        store
            .create_project("CORE", "Core Engine", "Math & Geometry")
            .expect("create CORE");
        // Duplicate project key -> Conflict
        assert!(matches!(
            store.create_project("core", "Dup", ""),
            Err(DbError::Conflict(_))
        ));

        // Status string normalization
        assert_eq!(
            TicketStatus::from_str("in progress").unwrap(),
            TicketStatus::InProgress
        );
        assert_eq!(
            TicketStatus::from_str("in-progress").unwrap(),
            TicketStatus::InProgress
        );
        assert!(TicketStatus::from_str("invalid_state").is_err());

        // Filter by project and status
        store
            .create_ticket(CreateTicketInput {
                project_key: "CORE".into(),
                title: "A".into(),
                description: "".into(),
                content: "".into(),
                status: Some(TicketStatus::Todo),
            })
            .unwrap();
        store
            .create_ticket(CreateTicketInput {
                project_key: "CORE".into(),
                title: "B".into(),
                description: "".into(),
                content: "".into(),
                status: Some(TicketStatus::Done),
            })
            .unwrap();

        let only_done = store
            .list_tickets(&TicketFilter {
                project_key: Some("CORE".into()),
                status: Some(TicketStatus::Done),
            })
            .unwrap();
        assert_eq!(only_done.len(), 1);
        assert_eq!(only_done[0].ticket_number, "CORE-2");

        // Image upload validation: reject unsupported extension & missing file
        let bad_file = std::env::temp_dir().join("tdwa_bad_ext.txt");
        std::fs::write(&bad_file, "hello").unwrap();
        assert!(matches!(
            store.store_local_image(&bad_file),
            Err(DbError::Validation(_))
        ));
        let _ = std::fs::remove_file(&bad_file);
        assert!(matches!(
            store.store_local_image(Path::new("/tmp/tdwa_nonexistent_file_12345.png")),
            Err(DbError::NotFound(_))
        ));

        // Valid image copy + filename sanitization
        let good_file = std::env::temp_dir().join("tdwa plot (v1).png");
        std::fs::write(&good_file, [0x89, 0x50, 0x4E, 0x47]).unwrap();
        let url = store.store_local_image(&good_file).expect("store png");
        assert!(url.starts_with("/api/uploads/"));
        assert!(url.ends_with("_tdwa_plot__v1_.png"));
        let _ = std::fs::remove_file(&good_file);
        let _ = std::fs::remove_dir_all(store.uploads_dir());

        // Cascade delete project removes its tickets
        store.delete_project("CORE").expect("delete project");
        assert!(
            store
                .list_tickets(&TicketFilter::default())
                .unwrap()
                .is_empty()
        );

        let _ = std::fs::remove_file(store.path());
    }
}
