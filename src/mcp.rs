use crate::a2ui::{
    A2UI_MIME_TYPE, SURFACE_BOARD, SURFACE_COMPOSER, SURFACE_DETAIL, URI_BOARD, URI_COMPOSER,
    URI_DETAIL, board_template_messages, build_board_data_model, build_composer_data_model,
    build_detail_data_model, composer_template_messages, detail_template_messages,
    update_data_model_msg,
};
use crate::db::{DbError, TodoStore};
use crate::models::{CreateTicketInput, TicketFilter, TicketStatus, UpdateTicketInput};
use serde_json::{Value, json};
use std::str::FromStr;

pub const MCP_PROTOCOL_VERSION: &str = "2025-03-26";
pub const SERVER_NAME: &str = "tdwa";
pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");

pub struct McpCallOutcome {
    pub response: Option<Value>,
    pub mutated_db: bool,
}

fn ui_meta(uri: &str) -> Value {
    json!({
        "ui": {
            "resourceUri": uri,
            "mimeType": A2UI_MIME_TYPE
        },
        "org.a2ui/ui": {
            "resourceUri": uri,
            "mimeType": A2UI_MIME_TYPE
        }
    })
}

fn jsonrpc_result(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    })
}

fn jsonrpc_error(id: Value, code: i64, message: impl Into<String>) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message.into()
        }
    })
}

fn tool_success(summary: String, resource_uri: &str, a2ui_messages: Vec<Value>) -> Value {
    let a2ui_text =
        serde_json::to_string_pretty(&a2ui_messages).unwrap_or_else(|_| "[]".to_string());
    json!({
        "content": [
            {
                "type": "text",
                "text": summary
            },
            {
                "type": "resource",
                "resource": {
                    "uri": resource_uri,
                    "mimeType": A2UI_MIME_TYPE,
                    "text": a2ui_text
                }
            }
        ],
        "_meta": ui_meta(resource_uri),
        "isError": false
    })
}

fn tool_error(err: impl ToString) -> Value {
    json!({
        "content": [
            {
                "type": "text",
                "text": err.to_string()
            }
        ],
        "isError": true
    })
}

fn list_resources_result() -> Value {
    json!({
        "resources": [
            {
                "uri": URI_BOARD,
                "name": "Todo Board (A2UI v1.0)",
                "description": "Reusable A2UI v1.0 layout template for projects, status tabs (backlog/todo/in_progress/review/done), and ticket cards.",
                "mimeType": A2UI_MIME_TYPE
            },
            {
                "uri": URI_DETAIL,
                "name": "Ticket Detail (A2UI v1.0)",
                "description": "Reusable A2UI v1.0 layout template for inspecting and editing a single ticket's title, subtitle description, status, and markdown content.",
                "mimeType": A2UI_MIME_TYPE
            },
            {
                "uri": URI_COMPOSER,
                "name": "Ticket & Project Composer (A2UI v1.0)",
                "description": "Reusable A2UI v1.0 form layout template for creating new tickets and projects.",
                "mimeType": A2UI_MIME_TYPE
            }
        ]
    })
}

fn read_resource_result(uri: &str) -> Result<Value, String> {
    let payload = match uri {
        URI_BOARD => board_template_messages(),
        URI_DETAIL => detail_template_messages(),
        URI_COMPOSER => composer_template_messages(),
        _ => return Err(format!("Unknown A2UI resource URI: {uri}")),
    };
    let text = serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "[]".to_string());
    Ok(json!({
        "contents": [
            {
                "uri": uri,
                "mimeType": A2UI_MIME_TYPE,
                "text": text
            }
        ]
    }))
}

fn list_tools_result() -> Value {
    let status_enum = json!(["backlog", "todo", "in_progress", "review", "done"]);

    json!({
        "tools": [
            {
                "name": "list_projects",
                "description": "List all todo projects with ticket counts per status (backlog, todo, in_progress, review, done) and return an A2UI board update.",
                "inputSchema": {
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                },
                "_meta": ui_meta(URI_BOARD)
            },
            {
                "name": "create_project",
                "description": "Create a new project for organizing tickets (ticket numbers use {KEY}-{SEQ}, e.g., APP-1).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "key": { "type": "string", "description": "Short uppercase project key (e.g. APP, CORE, OPS)" },
                        "name": { "type": "string", "description": "Human-readable project name" },
                        "description": { "type": "string", "description": "Optional project description/subtitle" }
                    },
                    "required": ["key", "name"],
                    "additionalProperties": false
                },
                "_meta": ui_meta(URI_BOARD)
            },
            {
                "name": "delete_project",
                "description": "Delete a project and all tickets belonging to it.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "key": { "type": "string", "description": "Project key to delete (e.g. APP)" }
                    },
                    "required": ["key"],
                    "additionalProperties": false
                },
                "_meta": ui_meta(URI_BOARD)
            },
            {
                "name": "list_tickets",
                "description": "List tickets optionally filtered by project_key and/or status, returning a text summary and A2UI v1.0 todo_board updateDataModel.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "project_key": { "type": "string", "description": "Filter by project key (or omit/'ALL' for all projects)" },
                        "status": { "type": "string", "enum": status_enum, "description": "Filter by status" }
                    },
                    "additionalProperties": false
                },
                "_meta": ui_meta(URI_BOARD)
            },
            {
                "name": "get_ticket",
                "description": "Get full details of a ticket by ticket_number (e.g. APP-1), including title, description (subtitle), markdown content, and A2UI ticket_detail updateDataModel.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "ticket_number": { "type": "string", "description": "Ticket identifier such as APP-1" }
                    },
                    "required": ["ticket_number"],
                    "additionalProperties": false
                },
                "_meta": ui_meta(URI_DETAIL)
            },
            {
                "name": "create_ticket",
                "description": "Create a new ticket in a project with auto-assigned monotonic ticket_number, status, title, description (subtitle), and content.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "project_key": { "type": "string", "description": "Target project key (e.g. APP)" },
                        "title": { "type": "string", "description": "Ticket title" },
                        "description": { "type": "string", "description": "Short subtitle / summary" },
                        "content": { "type": "string", "description": "Detailed markdown content / specification" },
                        "status": { "type": "string", "enum": status_enum, "description": "Initial status (default: backlog)" }
                    },
                    "required": ["project_key", "title"],
                    "additionalProperties": false
                },
                "_meta": ui_meta(URI_DETAIL)
            },
            {
                "name": "update_ticket",
                "description": "Update a ticket's title, description (subtitle), content, and/or status by ticket_number.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "ticket_number": { "type": "string", "description": "Ticket identifier such as APP-1" },
                        "title": { "type": "string", "description": "New title" },
                        "description": { "type": "string", "description": "New description (subtitle)" },
                        "content": { "type": "string", "description": "New detailed markdown content" },
                        "status": { "type": "string", "enum": status_enum, "description": "New status" }
                    },
                    "required": ["ticket_number"],
                    "additionalProperties": false
                },
                "_meta": ui_meta(URI_DETAIL)
            },
            {
                "name": "transition_ticket_status",
                "description": "Move a ticket to a new status (backlog, todo, in_progress, review, done).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "ticket_number": { "type": "string", "description": "Ticket identifier such as APP-1" },
                        "status": { "type": "string", "enum": status_enum, "description": "Target status" }
                    },
                    "required": ["ticket_number", "status"],
                    "additionalProperties": false
                },
                "_meta": ui_meta(URI_BOARD)
            },
            {
                "name": "delete_ticket",
                "description": "Permanently delete a ticket by ticket_number.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "ticket_number": { "type": "string", "description": "Ticket identifier such as APP-1" }
                    },
                    "required": ["ticket_number"],
                    "additionalProperties": false
                },
                "_meta": ui_meta(URI_BOARD)
            },
            {
                "name": "render_a2ui_board",
                "description": "Return a complete self-contained A2UI v1.0 surface stream (createSurface + updateComponents + updateDataModel) for the todo board and composer, ready to feed directly into any A2UI MessageProcessor.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "project_key": { "type": "string", "description": "Optional project key filter" }
                    },
                    "additionalProperties": false
                },
                "_meta": ui_meta(URI_BOARD)
            },
            {
                "name": "attach_local_image",
                "description": "Copy a local image file (png, jpg, jpeg, gif, webp, svg) into TDWA's uploads folder served at /api/uploads/..., returning its Markdown embed. If ticket_number is provided, appends the image directly to that ticket's Markdown content.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "source_path": { "type": "string", "description": "Absolute or relative local path to the image file" },
                        "ticket_number": { "type": "string", "description": "Optional ticket identifier (e.g. APP-1) to append the image Markdown to" },
                        "alt": { "type": "string", "description": "Optional image alt text / caption" }
                    },
                    "required": ["source_path"],
                    "additionalProperties": false
                },
                "_meta": ui_meta(URI_DETAIL)
            }
        ]
    })
}

fn parse_optional_status(args: &Value, field: &str) -> Result<Option<TicketStatus>, String> {
    match args.get(field).and_then(|v| v.as_str()) {
        None => Ok(None),
        Some(raw) if raw.trim().is_empty() => Ok(None),
        Some(raw) => TicketStatus::from_str(raw).map(Some),
    }
}

fn call_tool(store: &TodoStore, name: &str, args: &Value) -> (Value, bool) {
    match name {
        "list_projects" => match store.list_projects() {
            Ok(projects) => {
                let mut lines = vec![format!("Projects ({}):", projects.len())];
                for p in &projects {
                    lines.push(format!(
                        "- {} ({}) — {} [total:{}, backlog:{}, todo:{}, in_progress:{}, review:{}, done:{}]",
                        p.key,
                        p.name,
                        p.description,
                        p.total_tickets,
                        p.backlog,
                        p.todo,
                        p.in_progress,
                        p.review,
                        p.done
                    ));
                }
                let board_data = build_board_data_model(store, None, "Listed projects")
                    .unwrap_or_else(|_| json!({}));
                let a2ui = vec![update_data_model_msg(SURFACE_BOARD, "/", board_data)];
                (tool_success(lines.join("\n"), URI_BOARD, a2ui), false)
            }
            Err(e) => (tool_error(e), false),
        },
        "create_project" => {
            let key = args.get("key").and_then(|v| v.as_str()).unwrap_or("");
            let proj_name = args.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let desc = args
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            match store.create_project(key, proj_name, desc) {
                Ok(p) => {
                    let summary =
                        format!("Created project {} ({}) — {}", p.key, p.name, p.description);
                    let board_data = build_board_data_model(store, Some(&p.key), &summary)
                        .unwrap_or_else(|_| json!({}));
                    let projects = store.list_projects().unwrap_or_default();
                    let a2ui = vec![
                        update_data_model_msg(SURFACE_BOARD, "/", board_data),
                        update_data_model_msg(
                            SURFACE_COMPOSER,
                            "/",
                            build_composer_data_model(&projects, Some(&p.key)),
                        ),
                    ];
                    (tool_success(summary, URI_BOARD, a2ui), true)
                }
                Err(e) => (tool_error(e), false),
            }
        }
        "delete_project" => {
            let key = args.get("key").and_then(|v| v.as_str()).unwrap_or("");
            match store.delete_project(key) {
                Ok(()) => {
                    let summary = format!("Deleted project {}", key.trim().to_ascii_uppercase());
                    let board_data =
                        build_board_data_model(store, None, &summary).unwrap_or_else(|_| json!({}));
                    let a2ui = vec![update_data_model_msg(SURFACE_BOARD, "/", board_data)];
                    (tool_success(summary, URI_BOARD, a2ui), true)
                }
                Err(e) => (tool_error(e), false),
            }
        }
        "list_tickets" => {
            let project_key = args
                .get("project_key")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let status = match parse_optional_status(args, "status") {
                Ok(s) => s,
                Err(e) => return (tool_error(e), false),
            };
            let filter = TicketFilter {
                project_key: project_key.clone(),
                status,
            };
            match store.list_tickets(&filter) {
                Ok(tickets) => {
                    let mut lines = vec![format!("Tickets ({}):", tickets.len())];
                    for t in &tickets {
                        lines.push(format!(
                            "- [{}] ({}) {} — {}",
                            t.ticket_number,
                            t.status.as_str(),
                            t.title,
                            t.description
                        ));
                    }
                    let board_data =
                        build_board_data_model(store, project_key.as_deref(), "Listed tickets")
                            .unwrap_or_else(|_| json!({}));
                    let a2ui = vec![update_data_model_msg(SURFACE_BOARD, "/", board_data)];
                    (tool_success(lines.join("\n"), URI_BOARD, a2ui), false)
                }
                Err(e) => (tool_error(e), false),
            }
        }
        "get_ticket" => {
            let number = args
                .get("ticket_number")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            match store.get_ticket(number) {
                Ok(t) => {
                    let summary = format!(
                        "[{}] ({}) {}\nProject: {} ({})\nDescription: {}\n\n{}",
                        t.ticket_number,
                        t.status.as_str(),
                        t.title,
                        t.project_key,
                        t.project_name,
                        t.description,
                        t.content
                    );
                    let a2ui = vec![update_data_model_msg(
                        SURFACE_DETAIL,
                        "/",
                        build_detail_data_model(&t),
                    )];
                    (tool_success(summary, URI_DETAIL, a2ui), false)
                }
                Err(e) => (tool_error(e), false),
            }
        }
        "create_ticket" => {
            let project_key = args
                .get("project_key")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let title = args
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let description = args
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let content = args
                .get("content")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let status = match parse_optional_status(args, "status") {
                Ok(s) => s,
                Err(e) => return (tool_error(e), false),
            };
            match store.create_ticket(CreateTicketInput {
                project_key,
                title,
                description,
                content,
                status,
            }) {
                Ok(t) => {
                    let summary = format!(
                        "Created ticket [{}] ({}) in {}: {}",
                        t.ticket_number,
                        t.status.as_str(),
                        t.project_key,
                        t.title
                    );
                    let board_data = build_board_data_model(store, Some(&t.project_key), &summary)
                        .unwrap_or_else(|_| json!({}));
                    let a2ui = vec![
                        update_data_model_msg(SURFACE_DETAIL, "/", build_detail_data_model(&t)),
                        update_data_model_msg(SURFACE_BOARD, "/", board_data),
                    ];
                    (tool_success(summary, URI_DETAIL, a2ui), true)
                }
                Err(e) => (tool_error(e), false),
            }
        }
        "update_ticket" => {
            let number = args
                .get("ticket_number")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let title = args
                .get("title")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let description = args
                .get("description")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let content = args
                .get("content")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let status = match parse_optional_status(args, "status") {
                Ok(s) => s,
                Err(e) => return (tool_error(e), false),
            };
            match store.update_ticket(
                number,
                UpdateTicketInput {
                    title,
                    description,
                    content,
                    status,
                },
            ) {
                Ok(t) => {
                    let summary = format!(
                        "Updated ticket [{}] ({}): {}",
                        t.ticket_number,
                        t.status.as_str(),
                        t.title
                    );
                    let board_data = build_board_data_model(store, Some(&t.project_key), &summary)
                        .unwrap_or_else(|_| json!({}));
                    let a2ui = vec![
                        update_data_model_msg(SURFACE_DETAIL, "/", build_detail_data_model(&t)),
                        update_data_model_msg(SURFACE_BOARD, "/", board_data),
                    ];
                    (tool_success(summary, URI_DETAIL, a2ui), true)
                }
                Err(e) => (tool_error(e), false),
            }
        }
        "transition_ticket_status" => {
            let number = args
                .get("ticket_number")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let status = match parse_optional_status(args, "status") {
                Ok(Some(s)) => s,
                Ok(None) => return (tool_error("Missing required field: status"), false),
                Err(e) => return (tool_error(e), false),
            };
            match store.transition_ticket_status(number, status) {
                Ok(t) => {
                    let summary = format!(
                        "Moved [{}] '{}' -> {}",
                        t.ticket_number,
                        t.title,
                        t.status.as_str()
                    );
                    let board_data = build_board_data_model(store, Some(&t.project_key), &summary)
                        .unwrap_or_else(|_| json!({}));
                    let a2ui = vec![
                        update_data_model_msg(SURFACE_BOARD, "/", board_data),
                        update_data_model_msg(SURFACE_DETAIL, "/", build_detail_data_model(&t)),
                    ];
                    (tool_success(summary, URI_BOARD, a2ui), true)
                }
                Err(e) => (tool_error(e), false),
            }
        }
        "delete_ticket" => {
            let number = args
                .get("ticket_number")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            match store.delete_ticket(number) {
                Ok(t) => {
                    let summary = format!("Deleted ticket [{}] ({})", t.ticket_number, t.title);
                    let board_data = build_board_data_model(store, Some(&t.project_key), &summary)
                        .unwrap_or_else(|_| json!({}));
                    let a2ui = vec![update_data_model_msg(SURFACE_BOARD, "/", board_data)];
                    (tool_success(summary, URI_BOARD, a2ui), true)
                }
                Err(e) => (tool_error(e), false),
            }
        }
        "render_a2ui_board" => {
            let project_key = args.get("project_key").and_then(|v| v.as_str());
            let build: Result<Vec<Value>, DbError> = (|| {
                let projects = store.list_projects()?;
                let board_data =
                    build_board_data_model(store, project_key, "Rendered full A2UI v1.0 board")?;
                let mut msgs = board_template_messages();
                msgs.push(update_data_model_msg(SURFACE_BOARD, "/", board_data));
                msgs.extend(composer_template_messages());
                msgs.push(update_data_model_msg(
                    SURFACE_COMPOSER,
                    "/",
                    build_composer_data_model(&projects, project_key),
                ));
                Ok(msgs)
            })();
            match build {
                Ok(msgs) => (
                    tool_success(
                        format!(
                            "Generated full A2UI v1.0 surface stream ({} messages) for todo_board and todo_composer.",
                            msgs.len()
                        ),
                        URI_BOARD,
                        msgs,
                    ),
                    false,
                ),
                Err(e) => (tool_error(e), false),
            }
        }
        "attach_local_image" => {
            let source = args
                .get("source_path")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let alt = args.get("alt").and_then(|v| v.as_str()).unwrap_or("image");
            let ticket_number = args
                .get("ticket_number")
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
                .filter(|s| !s.is_empty());

            let url = match store.store_local_image(std::path::Path::new(source)) {
                Ok(u) => u,
                Err(e) => return (tool_error(e), false),
            };
            let embed = format!("![{alt}]({url})");

            if let Some(number) = ticket_number {
                match store.get_ticket(number) {
                    Ok(existing) => {
                        let new_content = if existing.content.trim().is_empty() {
                            embed.clone()
                        } else {
                            format!("{}\n\n{embed}", existing.content.trim_end())
                        };
                        match store.update_ticket(
                            &existing.ticket_number,
                            UpdateTicketInput {
                                content: Some(new_content),
                                ..Default::default()
                            },
                        ) {
                            Ok(updated) => {
                                let summary = format!(
                                    "Attached image to [{}]: {embed}",
                                    updated.ticket_number
                                );
                                let board_data = build_board_data_model(
                                    store,
                                    Some(&updated.project_key),
                                    &summary,
                                )
                                .unwrap_or_else(|_| json!({}));
                                let a2ui = vec![
                                    update_data_model_msg(
                                        SURFACE_DETAIL,
                                        "/",
                                        build_detail_data_model(&updated),
                                    ),
                                    update_data_model_msg(SURFACE_BOARD, "/", board_data),
                                ];
                                (tool_success(summary, URI_DETAIL, a2ui), true)
                            }
                            Err(e) => (tool_error(e), false),
                        }
                    }
                    Err(e) => (tool_error(e), false),
                }
            } else {
                let summary = format!("Stored image at {url}\nMarkdown: {embed}");
                (tool_success(summary, URI_DETAIL, vec![]), false)
            }
        }
        unknown => (tool_error(format!("Unknown tool: {unknown}")), false),
    }
}

pub fn handle_mcp_request(store: &TodoStore, req: &Value) -> McpCallOutcome {
    let id = req.get("id").cloned();
    let method = match req.get("method").and_then(|v| v.as_str()) {
        Some(m) => m,
        None => {
            return McpCallOutcome {
                response: id.map(|id| jsonrpc_error(id, -32600, "Invalid Request: missing method")),
                mutated_db: false,
            };
        }
    };

    // Notifications (no id) require no response.
    if method.starts_with("notifications/") || id.is_none() {
        return McpCallOutcome {
            response: None,
            mutated_db: false,
        };
    }

    let id = id.unwrap_or(Value::Null);
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    match method {
        "initialize" => McpCallOutcome {
            response: Some(jsonrpc_result(
                id,
                json!({
                    "protocolVersion": MCP_PROTOCOL_VERSION,
                    "capabilities": {
                        "tools": { "listChanged": false },
                        "resources": { "subscribe": false, "listChanged": false }
                    },
                    "serverInfo": {
                        "name": SERVER_NAME,
                        "version": SERVER_VERSION
                    },
                    "instructions": "TDWA (ToDo With Agent) MCP server backed by local SQLite and A2UI v1.0. Tools return both concise text and application/a2ui+json surface updates; static A2UI v1.0 templates are published at a2ui://todo-board, a2ui://ticket-detail, and a2ui://todo-composer."
                }),
            )),
            mutated_db: false,
        },
        "ping" => McpCallOutcome {
            response: Some(jsonrpc_result(id, json!({}))),
            mutated_db: false,
        },
        "resources/list" => McpCallOutcome {
            response: Some(jsonrpc_result(id, list_resources_result())),
            mutated_db: false,
        },
        "resources/read" => {
            let uri = params.get("uri").and_then(|v| v.as_str()).unwrap_or("");
            match read_resource_result(uri) {
                Ok(res) => McpCallOutcome {
                    response: Some(jsonrpc_result(id, res)),
                    mutated_db: false,
                },
                Err(msg) => McpCallOutcome {
                    response: Some(jsonrpc_error(id, -32602, msg)),
                    mutated_db: false,
                },
            }
        }
        "tools/list" => McpCallOutcome {
            response: Some(jsonrpc_result(id, list_tools_result())),
            mutated_db: false,
        },
        "tools/call" => {
            let tool_name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let (result, mutated) = call_tool(store, tool_name, &args);
            McpCallOutcome {
                response: Some(jsonrpc_result(id, result)),
                mutated_db: mutated,
            }
        }
        other => McpCallOutcome {
            response: Some(jsonrpc_error(
                id,
                -32601,
                format!("Method not found: {other}"),
            )),
            mutated_db: false,
        },
    }
}

/// Runs the MCP server over stdin/stdout (line-delimited JSON-RPC 2.0).
pub fn run_stdio_mcp(store: TodoStore) -> std::io::Result<()> {
    use std::io::{self, BufRead, Write};

    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());

    for line in stdin.lock().lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parsed: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(err) => {
                let resp = jsonrpc_error(Value::Null, -32700, format!("Parse error: {err}"));
                writeln!(out, "{resp}")?;
                out.flush()?;
                continue;
            }
        };

        let outcome = handle_mcp_request(&store, &parsed);
        if let Some(resp) = outcome.response {
            writeln!(out, "{resp}")?;
            out.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    #[test]
    fn mcp_a2ui_flow() {
        let path = std::env::temp_dir().join(format!(
            "tdwa_mcp_{}.db",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let store = TodoStore::open(&path).expect("open");

        let init = handle_mcp_request(
            &store,
            &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
        );
        assert!(init.response.is_some());

        let res_read = handle_mcp_request(
            &store,
            &json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "resources/read",
                "params": { "uri": URI_BOARD }
            }),
        );
        let board_res_text = res_read.response.unwrap()["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
            .to_string();
        let board_msgs: Vec<Value> = serde_json::from_str(&board_res_text).unwrap();
        assert_eq!(board_msgs[0]["version"], "1.0");
        assert!(board_msgs[0].get("createSurface").is_some());

        let create_proj = handle_mcp_request(
            &store,
            &json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": {
                    "name": "create_project",
                    "arguments": { "key": "AI", "name": "AI Collab", "description": "Agent tasks" }
                }
            }),
        );
        assert!(create_proj.mutated_db);
        assert_eq!(create_proj.response.unwrap()["result"]["isError"], false);

        let create_ticket = handle_mcp_request(
            &store,
            &json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": {
                    "name": "create_ticket",
                    "arguments": {
                        "project_key": "AI",
                        "title": "Build A2UI board",
                        "description": "Render state purely via A2UI",
                        "content": "## Steps\n- SQLite\n- MCP\n- A2UI",
                        "status": "in_progress"
                    }
                }
            }),
        );
        let resp = create_ticket.response.unwrap();
        assert_eq!(resp["result"]["isError"], false);
        assert_eq!(
            resp["result"]["content"][1]["resource"]["mimeType"],
            A2UI_MIME_TYPE
        );
        assert!(
            resp["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("AI-1")
        );

        let img_path = std::env::temp_dir().join(format!(
            "tdwa_img_{}.svg",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::write(
            &img_path,
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"/>",
        )
        .unwrap();
        let attach = handle_mcp_request(
            &store,
            &json!({
                "jsonrpc": "2.0",
                "id": 5,
                "method": "tools/call",
                "params": {
                    "name": "attach_local_image",
                    "arguments": {
                        "source_path": img_path.to_string_lossy(),
                        "ticket_number": "AI-1",
                        "alt": "Test SVG"
                    }
                }
            }),
        );
        assert!(attach.mutated_db);
        let updated = store.get_ticket("AI-1").unwrap();
        assert!(updated.content.contains("![Test SVG](/api/uploads/"));
        let _ = std::fs::remove_file(img_path);
        let _ = std::fs::remove_dir_all(store.uploads_dir());

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn mcp_protocol_edges_and_all_tools_metadata() {
        let path = std::env::temp_dir().join(format!(
            "tdwa_mcp_edges_{}.db",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let store = TodoStore::open(&path).expect("open");

        // Notification returns None
        let notif = handle_mcp_request(
            &store,
            &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        );
        assert!(notif.response.is_none());

        // Ping works
        let ping = handle_mcp_request(
            &store,
            &json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }),
        );
        assert_eq!(ping.response.unwrap()["result"], json!({}));

        // Unknown resource URI returns JSON-RPC error -32602
        let bad_res = handle_mcp_request(
            &store,
            &json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "resources/read",
                "params": { "uri": "a2ui://does-not-exist" }
            }),
        );
        assert_eq!(bad_res.response.unwrap()["error"]["code"], -32602);

        // Every tool in tools/list has A2UI _meta bindings
        let tools_resp = handle_mcp_request(
            &store,
            &json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list" }),
        );
        let tools = tools_resp.response.unwrap()["result"]["tools"]
            .as_array()
            .unwrap()
            .clone();
        assert_eq!(tools.len(), 11);
        for tool in &tools {
            assert_eq!(tool["_meta"]["ui"]["mimeType"], A2UI_MIME_TYPE);
            assert_eq!(tool["_meta"]["org.a2ui/ui"]["mimeType"], A2UI_MIME_TYPE);
        }

        // render_a2ui_board returns complete surface stream
        let render = handle_mcp_request(
            &store,
            &json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": { "name": "render_a2ui_board", "arguments": {} }
            }),
        );
        let render_json = render.response.unwrap();
        assert_eq!(render_json["result"]["isError"], false);
        let msgs: Vec<Value> = serde_json::from_str(
            render_json["result"]["content"][1]["resource"]["text"]
                .as_str()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(msgs.len(), 6);

        // Unknown tool returns isError: true
        let bad_tool = handle_mcp_request(
            &store,
            &json!({
                "jsonrpc": "2.0",
                "id": 5,
                "method": "tools/call",
                "params": { "name": "nope", "arguments": {} }
            }),
        );
        assert_eq!(bad_tool.response.unwrap()["result"]["isError"], true);

        let _ = std::fs::remove_file(path);
    }
}
