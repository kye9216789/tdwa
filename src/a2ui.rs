use crate::db::{DbResult, TodoStore};
use crate::models::{
    CreateTicketInput, ProjectSummary, Ticket, TicketFilter, TicketStatus, UpdateTicketInput,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::str::FromStr;

pub const A2UI_VERSION: &str = "1.0";
pub const A2UI_MIME_TYPE: &str = "application/a2ui+json";
pub const BASIC_CATALOG_ID: &str =
    "https://a2ui.org/specification/v1_0/catalogs/basic/catalog.json";

pub const SURFACE_BOARD: &str = "todo_board";
pub const SURFACE_DETAIL: &str = "ticket_detail";
pub const SURFACE_COMPOSER: &str = "todo_composer";

pub const URI_BOARD: &str = "a2ui://todo-board";
pub const URI_DETAIL: &str = "a2ui://ticket-detail";
pub const URI_COMPOSER: &str = "a2ui://todo-composer";

#[derive(Debug, Clone, Default)]
pub struct ViewState {
    pub active_project: String, // "ALL" or project key
    pub selected_ticket: Option<String>,
    pub notice: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct A2uiActionEnvelope {
    pub version: Option<String>,
    pub action: A2uiActionPayload,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct A2uiActionPayload {
    pub name: String,
    pub surface_id: String,
    pub source_component_id: Option<String>,
    pub timestamp: Option<String>,
    #[serde(default)]
    pub context: Value,
}

pub fn create_surface_msg(surface_id: &str) -> Value {
    json!({
        "version": A2UI_VERSION,
        "createSurface": {
            "surfaceId": surface_id,
            "catalogId": BASIC_CATALOG_ID,
            "sendDataModel": false
        }
    })
}

pub fn update_components_msg(surface_id: &str, components: Value) -> Value {
    json!({
        "version": A2UI_VERSION,
        "updateComponents": {
            "surfaceId": surface_id,
            "components": components
        }
    })
}

pub fn update_data_model_msg(surface_id: &str, path: &str, value: Value) -> Value {
    json!({
        "version": A2UI_VERSION,
        "updateDataModel": {
            "surfaceId": surface_id,
            "path": path,
            "value": value
        }
    })
}

pub fn delete_surface_msg(surface_id: &str) -> Value {
    json!({
        "version": A2UI_VERSION,
        "deleteSurface": {
            "surfaceId": surface_id
        }
    })
}

/// Static reusable A2UI v1.0 layout template for `a2ui://todo-board`.
pub fn board_template_messages() -> Vec<Value> {
    let components = json!([
        {
            "id": "root",
            "component": "Column",
            "children": [
                "board_header_card",
                "project_bar_card",
                "status_tabs"
            ]
        },
        {
            "id": "board_header_card",
            "component": "Card",
            "child": "board_header_col"
        },
        {
            "id": "board_header_col",
            "component": "Column",
            "children": [
                "board_header_row",
                "board_summary_text",
                "board_notice_text"
            ]
        },
        {
            "id": "board_header_row",
            "component": "Row",
            "justify": "spaceBetween",
            "align": "center",
            "children": [
                "board_title_text",
                "board_header_actions"
            ]
        },
        {
            "id": "board_title_text",
            "component": "Text",
            "text": { "@path": "/headerTitle" },
            "variant": "body"
        },
        {
            "id": "board_header_actions",
            "component": "Row",
            "children": [
                "refresh_board_btn"
            ]
        },
        {
            "id": "refresh_board_btn",
            "component": "Button",
            "child": "refresh_board_label",
            "variant": "default",
            "action": {
                "event": {
                    "name": "refresh_board",
                    "context": {}
                }
            }
        },
        {
            "id": "refresh_board_label",
            "component": "Text",
            "text": "Refresh"
        },
        {
            "id": "board_summary_text",
            "component": "Text",
            "text": { "@path": "/summaryLine" },
            "variant": "caption"
        },
        {
            "id": "board_notice_text",
            "component": "Text",
            "text": { "@path": "/notice" },
            "variant": "caption"
        },
        {
            "id": "project_bar_card",
            "component": "Card",
            "child": "project_bar_col"
        },
        {
            "id": "project_bar_col",
            "component": "Column",
            "children": [
                "project_bar_label",
                "project_filter_list"
            ]
        },
        {
            "id": "project_bar_label",
            "component": "Text",
            "text": { "@path": "/activeProjectLabel" },
            "variant": "caption"
        },
        {
            "id": "project_filter_list",
            "component": "List",
            "direction": "horizontal",
            "children": {
                "path": "/projectFilters",
                "componentId": "project_filter_btn_tpl"
            }
        },
        {
            "id": "project_filter_btn_tpl",
            "component": "Button",
            "child": "project_filter_btn_label_tpl",
            "variant": "default",
            "action": {
                "event": {
                    "name": "filter_project",
                    "context": {
                        "projectKey": { "@path": "key" }
                    }
                }
            }
        },
        {
            "id": "project_filter_btn_label_tpl",
            "component": "Text",
            "text": { "@path": "label" }
        },
        {
            "id": "status_tabs",
            "component": "Tabs",
            "tabs": [
                {
                    "title": {
                        "@call": "formatString",
                        "args": { "value": "All (${/counts/all})" }
                    },
                    "child": "list_all"
                },
                {
                    "title": {
                        "@call": "formatString",
                        "args": { "value": "Backlog (${/counts/backlog})" }
                    },
                    "child": "list_backlog"
                },
                {
                    "title": {
                        "@call": "formatString",
                        "args": { "value": "Todo (${/counts/todo})" }
                    },
                    "child": "list_todo"
                },
                {
                    "title": {
                        "@call": "formatString",
                        "args": { "value": "In Progress (${/counts/in_progress})" }
                    },
                    "child": "list_in_progress"
                },
                {
                    "title": {
                        "@call": "formatString",
                        "args": { "value": "Review (${/counts/review})" }
                    },
                    "child": "list_review"
                },
                {
                    "title": {
                        "@call": "formatString",
                        "args": { "value": "Done (${/counts/done})" }
                    },
                    "child": "list_done"
                }
            ]
        },
        {
            "id": "list_all",
            "component": "List",
            "direction": "vertical",
            "children": {
                "path": "/tickets/all",
                "componentId": "ticket_card_tpl"
            }
        },
        {
            "id": "list_backlog",
            "component": "List",
            "direction": "vertical",
            "children": {
                "path": "/tickets/backlog",
                "componentId": "ticket_card_tpl"
            }
        },
        {
            "id": "list_todo",
            "component": "List",
            "direction": "vertical",
            "children": {
                "path": "/tickets/todo",
                "componentId": "ticket_card_tpl"
            }
        },
        {
            "id": "list_in_progress",
            "component": "List",
            "direction": "vertical",
            "children": {
                "path": "/tickets/in_progress",
                "componentId": "ticket_card_tpl"
            }
        },
        {
            "id": "list_review",
            "component": "List",
            "direction": "vertical",
            "children": {
                "path": "/tickets/review",
                "componentId": "ticket_card_tpl"
            }
        },
        {
            "id": "list_done",
            "component": "List",
            "direction": "vertical",
            "children": {
                "path": "/tickets/done",
                "componentId": "ticket_card_tpl"
            }
        },
        {
            "id": "ticket_card_tpl",
            "component": "Card",
            "child": "ticket_card_col_tpl"
        },
        {
            "id": "ticket_card_col_tpl",
            "component": "Column",
            "children": [
                "ticket_card_header_tpl",
                "ticket_card_subtitle_tpl",
                "ticket_card_meta_tpl",
                "ticket_card_divider_tpl",
                "ticket_card_actions_tpl"
            ]
        },
        {
            "id": "ticket_card_header_tpl",
            "component": "Text",
            "text": { "@path": "headerMarkdown" },
            "variant": "body"
        },
        {
            "id": "ticket_card_subtitle_tpl",
            "component": "Text",
            "text": { "@path": "description" },
            "variant": "caption"
        },
        {
            "id": "ticket_card_meta_tpl",
            "component": "Text",
            "text": { "@path": "metaLine" },
            "variant": "caption"
        },
        {
            "id": "ticket_card_divider_tpl",
            "component": "Divider",
            "axis": "horizontal"
        },
        {
            "id": "ticket_card_actions_tpl",
            "component": "Row",
            "justify": "start",
            "align": "center",
            "children": [
                "btn_open_tpl",
                "btn_move_backlog_tpl",
                "btn_move_todo_tpl",
                "btn_move_in_progress_tpl",
                "btn_move_review_tpl",
                "btn_move_done_tpl"
            ]
        },
        {
            "id": "btn_open_tpl",
            "component": "Button",
            "child": "lbl_open_tpl",
            "variant": "primary",
            "action": {
                "event": {
                    "name": "open_ticket",
                    "context": {
                        "ticketNumber": { "@path": "ticketNumber" }
                    }
                }
            }
        },
        {
            "id": "lbl_open_tpl",
            "component": "Text",
            "text": "Open"
        },
        {
            "id": "btn_move_backlog_tpl",
            "component": "Button",
            "child": "lbl_move_backlog_tpl",
            "variant": "borderless",
            "action": {
                "event": {
                    "name": "set_ticket_status",
                    "context": {
                        "ticketNumber": { "@path": "ticketNumber" },
                        "status": "backlog"
                    }
                }
            }
        },
        {
            "id": "lbl_move_backlog_tpl",
            "component": "Text",
            "text": "Backlog"
        },
        {
            "id": "btn_move_todo_tpl",
            "component": "Button",
            "child": "lbl_move_todo_tpl",
            "variant": "borderless",
            "action": {
                "event": {
                    "name": "set_ticket_status",
                    "context": {
                        "ticketNumber": { "@path": "ticketNumber" },
                        "status": "todo"
                    }
                }
            }
        },
        {
            "id": "lbl_move_todo_tpl",
            "component": "Text",
            "text": "Todo"
        },
        {
            "id": "btn_move_in_progress_tpl",
            "component": "Button",
            "child": "lbl_move_in_progress_tpl",
            "variant": "borderless",
            "action": {
                "event": {
                    "name": "set_ticket_status",
                    "context": {
                        "ticketNumber": { "@path": "ticketNumber" },
                        "status": "in_progress"
                    }
                }
            }
        },
        {
            "id": "lbl_move_in_progress_tpl",
            "component": "Text",
            "text": "In Progress"
        },
        {
            "id": "btn_move_review_tpl",
            "component": "Button",
            "child": "lbl_move_review_tpl",
            "variant": "borderless",
            "action": {
                "event": {
                    "name": "set_ticket_status",
                    "context": {
                        "ticketNumber": { "@path": "ticketNumber" },
                        "status": "review"
                    }
                }
            }
        },
        {
            "id": "lbl_move_review_tpl",
            "component": "Text",
            "text": "Review"
        },
        {
            "id": "btn_move_done_tpl",
            "component": "Button",
            "child": "lbl_move_done_tpl",
            "variant": "borderless",
            "action": {
                "event": {
                    "name": "set_ticket_status",
                    "context": {
                        "ticketNumber": { "@path": "ticketNumber" },
                        "status": "done"
                    }
                }
            }
        },
        {
            "id": "lbl_move_done_tpl",
            "component": "Text",
            "text": "Done"
        }
    ]);

    vec![
        create_surface_msg(SURFACE_BOARD),
        update_components_msg(SURFACE_BOARD, components),
    ]
}

/// Static reusable A2UI v1.0 layout template for `a2ui://ticket-detail`.
pub fn detail_template_messages() -> Vec<Value> {
    let components = json!([
        {
            "id": "root",
            "component": "Card",
            "child": "detail_col"
        },
        {
            "id": "detail_col",
            "component": "Column",
            "children": [
                "detail_header_row",
                "detail_meta_text",
                "detail_divider_top",
                "detail_content_preview",
                "detail_divider_mid",
                "detail_edit_heading",
                "detail_title_input",
                "detail_description_input",
                "detail_status_picker",
                "detail_content_input",
                "detail_action_row"
            ]
        },
        {
            "id": "detail_header_row",
            "component": "Row",
            "justify": "spaceBetween",
            "align": "center",
            "children": [
                "detail_heading_text",
                "detail_close_btn"
            ]
        },
        {
            "id": "detail_heading_text",
            "component": "Text",
            "text": { "@path": "/headingMarkdown" },
            "variant": "body"
        },
        {
            "id": "detail_close_btn",
            "component": "Button",
            "child": "detail_close_label",
            "variant": "borderless",
            "action": {
                "event": {
                    "name": "close_detail",
                    "context": {}
                }
            }
        },
        {
            "id": "detail_close_label",
            "component": "Text",
            "text": "Close"
        },
        {
            "id": "detail_meta_text",
            "component": "Text",
            "text": { "@path": "/metaLine" },
            "variant": "caption"
        },
        {
            "id": "detail_divider_top",
            "component": "Divider",
            "axis": "horizontal"
        },
        {
            "id": "detail_content_preview",
            "component": "Text",
            "text": { "@path": "/contentMarkdown" },
            "variant": "body"
        },
        {
            "id": "detail_divider_mid",
            "component": "Divider",
            "axis": "horizontal"
        },
        {
            "id": "detail_edit_heading",
            "component": "Text",
            "text": "#### Edit Ticket",
            "variant": "body"
        },
        {
            "id": "detail_title_input",
            "component": "TextField",
            "label": "Title",
            "value": { "@path": "/form/title" },
            "placeholder": "Ticket title",
            "variant": "shortText",
            "@checks": [
                {
                    "condition": {
                        "@call": "required",
                        "args": { "value": { "@path": "/form/title" } }
                    },
                    "message": "Title is required."
                }
            ]
        },
        {
            "id": "detail_description_input",
            "component": "TextField",
            "label": "Description (Subtitle)",
            "value": { "@path": "/form/description" },
            "placeholder": "One-line subtitle",
            "variant": "shortText"
        },
        {
            "id": "detail_status_picker",
            "component": "ChoicePicker",
            "label": "Status",
            "variant": "mutuallyExclusive",
            "displayStyle": "chips",
            "value": { "@path": "/form/status" },
            "options": status_options_json()
        },
        {
            "id": "detail_content_input",
            "component": "TextField",
            "label": "Content (Markdown)",
            "value": { "@path": "/form/content" },
            "placeholder": "Detailed notes, acceptance criteria, or agent context...",
            "variant": "longText"
        },
        {
            "id": "detail_action_row",
            "component": "Row",
            "justify": "spaceBetween",
            "align": "center",
            "children": [
                "detail_save_btn",
                "detail_delete_btn"
            ]
        },
        {
            "id": "detail_save_btn",
            "component": "Button",
            "child": "detail_save_label",
            "variant": "primary",
            "action": {
                "event": {
                    "name": "update_ticket",
                    "context": {
                        "ticketNumber": { "@path": "/ticketNumber" },
                        "title": { "@path": "/form/title" },
                        "description": { "@path": "/form/description" },
                        "content": { "@path": "/form/content" },
                        "status": { "@path": "/form/status" }
                    }
                }
            }
        },
        {
            "id": "detail_save_label",
            "component": "Text",
            "text": "Save Changes"
        },
        {
            "id": "detail_delete_btn",
            "component": "Button",
            "child": "detail_delete_label",
            "variant": "default",
            "action": {
                "event": {
                    "name": "delete_ticket",
                    "context": {
                        "ticketNumber": { "@path": "/ticketNumber" }
                    }
                }
            }
        },
        {
            "id": "detail_delete_label",
            "component": "Text",
            "text": "Delete Ticket"
        }
    ]);

    vec![
        create_surface_msg(SURFACE_DETAIL),
        update_components_msg(SURFACE_DETAIL, components),
    ]
}

/// Static reusable A2UI v1.0 layout template for `a2ui://todo-composer`.
pub fn composer_template_messages() -> Vec<Value> {
    let components = json!([
        {
            "id": "root",
            "component": "Card",
            "child": "composer_col"
        },
        {
            "id": "composer_col",
            "component": "Column",
            "children": [
                "composer_heading",
                "composer_tabs"
            ]
        },
        {
            "id": "composer_heading",
            "component": "Text",
            "text": "### Create Ticket / Project",
            "variant": "body"
        },
        {
            "id": "composer_tabs",
            "component": "Tabs",
            "tabs": [
                {
                    "title": "New Ticket",
                    "child": "new_ticket_col"
                },
                {
                    "title": "New Project",
                    "child": "new_project_col"
                }
            ]
        },
        {
            "id": "new_ticket_col",
            "component": "Column",
            "children": [
                "available_projects_hint",
                "new_ticket_project_input",
                "new_ticket_title_input",
                "new_ticket_description_input",
                "new_ticket_status_picker",
                "new_ticket_content_input",
                "new_ticket_submit_btn"
            ]
        },
        {
            "id": "available_projects_hint",
            "component": "Text",
            "text": { "@path": "/availableProjectsHint" },
            "variant": "caption"
        },
        {
            "id": "new_ticket_project_input",
            "component": "TextField",
            "label": "Project Key",
            "value": { "@path": "/ticketForm/projectKey" },
            "placeholder": "e.g. APP",
            "variant": "shortText",
            "@checks": [
                {
                    "condition": {
                        "@call": "required",
                        "args": { "value": { "@path": "/ticketForm/projectKey" } }
                    },
                    "message": "Project key is required."
                }
            ]
        },
        {
            "id": "new_ticket_title_input",
            "component": "TextField",
            "label": "Title",
            "value": { "@path": "/ticketForm/title" },
            "placeholder": "What needs to be done?",
            "variant": "shortText",
            "@checks": [
                {
                    "condition": {
                        "@call": "required",
                        "args": { "value": { "@path": "/ticketForm/title" } }
                    },
                    "message": "Title is required."
                }
            ]
        },
        {
            "id": "new_ticket_description_input",
            "component": "TextField",
            "label": "Description (Subtitle)",
            "value": { "@path": "/ticketForm/description" },
            "placeholder": "Brief subtitle / summary",
            "variant": "shortText"
        },
        {
            "id": "new_ticket_status_picker",
            "component": "ChoicePicker",
            "label": "Initial Status",
            "variant": "mutuallyExclusive",
            "displayStyle": "chips",
            "value": { "@path": "/ticketForm/status" },
            "options": status_options_json()
        },
        {
            "id": "new_ticket_content_input",
            "component": "TextField",
            "label": "Content (Markdown)",
            "value": { "@path": "/ticketForm/content" },
            "placeholder": "Detailed specification, links, acceptance criteria...",
            "variant": "longText"
        },
        {
            "id": "new_ticket_submit_btn",
            "component": "Button",
            "child": "new_ticket_submit_label",
            "variant": "primary",
            "action": {
                "event": {
                    "name": "create_ticket",
                    "context": {
                        "projectKey": { "@path": "/ticketForm/projectKey" },
                        "title": { "@path": "/ticketForm/title" },
                        "description": { "@path": "/ticketForm/description" },
                        "content": { "@path": "/ticketForm/content" },
                        "status": { "@path": "/ticketForm/status" }
                    }
                }
            }
        },
        {
            "id": "new_ticket_submit_label",
            "component": "Text",
            "text": "Create Ticket"
        },
        {
            "id": "new_project_col",
            "component": "Column",
            "children": [
                "new_project_key_input",
                "new_project_name_input",
                "new_project_desc_input",
                "new_project_submit_btn"
            ]
        },
        {
            "id": "new_project_key_input",
            "component": "TextField",
            "label": "Project Key",
            "value": { "@path": "/projectForm/key" },
            "placeholder": "Uppercase key (e.g. WEB, API)",
            "variant": "shortText",
            "@checks": [
                {
                    "condition": {
                        "@call": "required",
                        "args": { "value": { "@path": "/projectForm/key" } }
                    },
                    "message": "Project key is required."
                }
            ]
        },
        {
            "id": "new_project_name_input",
            "component": "TextField",
            "label": "Project Name",
            "value": { "@path": "/projectForm/name" },
            "placeholder": "Human-readable project name",
            "variant": "shortText",
            "@checks": [
                {
                    "condition": {
                        "@call": "required",
                        "args": { "value": { "@path": "/projectForm/name" } }
                    },
                    "message": "Project name is required."
                }
            ]
        },
        {
            "id": "new_project_desc_input",
            "component": "TextField",
            "label": "Description",
            "value": { "@path": "/projectForm/description" },
            "placeholder": "What is this project about?",
            "variant": "shortText"
        },
        {
            "id": "new_project_submit_btn",
            "component": "Button",
            "child": "new_project_submit_label",
            "variant": "primary",
            "action": {
                "event": {
                    "name": "create_project",
                    "context": {
                        "key": { "@path": "/projectForm/key" },
                        "name": { "@path": "/projectForm/name" },
                        "description": { "@path": "/projectForm/description" }
                    }
                }
            }
        },
        {
            "id": "new_project_submit_label",
            "component": "Text",
            "text": "Create Project"
        }
    ]);

    vec![
        create_surface_msg(SURFACE_COMPOSER),
        update_components_msg(SURFACE_COMPOSER, components),
    ]
}

fn status_options_json() -> Value {
    json!(
        TicketStatus::ALL
            .iter()
            .map(|s| json!({
                "label": s.display_label(),
                "value": s.as_str()
            }))
            .collect::<Vec<_>>()
    )
}

fn ticket_to_board_item(ticket: &Ticket) -> Value {
    let subtitle = if ticket.description.is_empty() {
        "(No description)".to_string()
    } else {
        ticket.description.clone()
    };
    let short_updated = ticket.updated_at.get(..19).unwrap_or(&ticket.updated_at);
    json!({
        "ticketNumber": ticket.ticket_number,
        "projectKey": ticket.project_key,
        "status": ticket.status.as_str(),
        "title": ticket.title,
        "description": subtitle,
        "headerMarkdown": format!("**{}** · {}", ticket.ticket_number, ticket.title),
        "metaLine": format!(
            "Project: {} ({}) · Status: {} · Updated: {}",
            ticket.project_key,
            ticket.project_name,
            ticket.status.display_label(),
            short_updated
        )
    })
}

pub fn build_board_data_model(
    store: &TodoStore,
    active_project: Option<&str>,
    notice: &str,
) -> DbResult<Value> {
    let projects = store.list_projects()?;
    let active_key = match active_project {
        Some(k) if !k.trim().is_empty() && !k.eq_ignore_ascii_case("ALL") => {
            k.trim().to_ascii_uppercase()
        }
        _ => "ALL".to_string(),
    };

    let filter = TicketFilter {
        project_key: if active_key == "ALL" {
            None
        } else {
            Some(active_key.clone())
        },
        status: None,
    };
    let tickets = store.list_tickets(&filter)?;

    let mut all_items = Vec::new();
    let mut backlog_items = Vec::new();
    let mut todo_items = Vec::new();
    let mut in_progress_items = Vec::new();
    let mut review_items = Vec::new();
    let mut done_items = Vec::new();

    for t in &tickets {
        let item = ticket_to_board_item(t);
        all_items.push(item.clone());
        match t.status {
            TicketStatus::Backlog => backlog_items.push(item),
            TicketStatus::Todo => todo_items.push(item),
            TicketStatus::InProgress => in_progress_items.push(item),
            TicketStatus::Review => review_items.push(item),
            TicketStatus::Done => done_items.push(item),
        }
    }

    let total_all_projects: i64 = projects.iter().map(|p| p.total_tickets).sum();
    let mut project_filters = vec![json!({
        "key": "ALL",
        "label": if active_key == "ALL" {
            format!("[ALL ({total_all_projects})]")
        } else {
            format!("ALL ({total_all_projects})")
        }
    })];
    for p in &projects {
        let label = if active_key == p.key {
            format!("[{} · {} ({})]", p.key, p.name, p.total_tickets)
        } else {
            format!("{} · {} ({})", p.key, p.name, p.total_tickets)
        };
        project_filters.push(json!({
            "key": p.key,
            "label": label
        }));
    }

    let active_project_label = if active_key == "ALL" {
        format!("Projects ({}) — showing all tickets", projects.len())
    } else if let Some(proj) = projects.iter().find(|p| p.key == active_key) {
        format!(
            "Active project: {} ({}) — {}",
            proj.key, proj.name, proj.description
        )
    } else {
        format!("Active project filter: {active_key}")
    };

    let summary_line = format!(
        "Total: {} · Backlog: {} · Todo: {} · In Progress: {} · Review: {} · Done: {}",
        all_items.len(),
        backlog_items.len(),
        todo_items.len(),
        in_progress_items.len(),
        review_items.len(),
        done_items.len()
    );

    Ok(json!({
        "headerTitle": "## TDWA — ToDo With Agent",
        "activeProject": active_key,
        "activeProjectLabel": active_project_label,
        "summaryLine": summary_line,
        "notice": if notice.is_empty() {
            "Synced with local SQLite via A2UI v1.0".to_string()
        } else {
            notice.to_string()
        },
        "projectFilters": project_filters,
        "counts": {
            "all": all_items.len(),
            "backlog": backlog_items.len(),
            "todo": todo_items.len(),
            "in_progress": in_progress_items.len(),
            "review": review_items.len(),
            "done": done_items.len()
        },
        "tickets": {
            "all": all_items,
            "backlog": backlog_items,
            "todo": todo_items,
            "in_progress": in_progress_items,
            "review": review_items,
            "done": done_items
        }
    }))
}

pub fn build_detail_data_model(ticket: &Ticket) -> Value {
    let content_preview = if ticket.content.trim().is_empty() {
        "_No detailed content yet._".to_string()
    } else {
        ticket.content.clone()
    };
    json!({
        "ticketNumber": ticket.ticket_number,
        "projectKey": ticket.project_key,
        "headingMarkdown": format!("### [{}] {}", ticket.ticket_number, ticket.title),
        "metaLine": format!(
            "Project: {} ({}) · Status: {} · Created: {} · Updated: {}",
            ticket.project_key,
            ticket.project_name,
            ticket.status.display_label(),
            ticket.created_at.get(..19).unwrap_or(&ticket.created_at),
            ticket.updated_at.get(..19).unwrap_or(&ticket.updated_at)
        ),
        "contentMarkdown": content_preview,
        "form": {
            "title": ticket.title,
            "description": ticket.description,
            "content": ticket.content,
            "status": [ticket.status.as_str()]
        }
    })
}

pub fn build_composer_data_model(
    projects: &[ProjectSummary],
    default_project_key: Option<&str>,
) -> Value {
    let fallback_key = default_project_key
        .filter(|k| !k.is_empty() && !k.eq_ignore_ascii_case("ALL"))
        .map(|s| s.to_string())
        .or_else(|| projects.first().map(|p| p.key.clone()))
        .unwrap_or_default();

    let hint = if projects.is_empty() {
        "No projects yet — switch to the 'New Project' tab to create one first.".to_string()
    } else {
        let keys: Vec<String> = projects
            .iter()
            .map(|p| format!("{} ({})", p.key, p.name))
            .collect();
        format!("Available projects: {}", keys.join(", "))
    };

    json!({
        "availableProjectsHint": hint,
        "ticketForm": {
            "projectKey": fallback_key,
            "title": "",
            "description": "",
            "content": "",
            "status": ["backlog"]
        },
        "projectForm": {
            "key": "",
            "name": "",
            "description": ""
        }
    })
}

/// Full initial A2UI v1.0 message stream for a newly connected renderer.
pub fn build_initial_messages(store: &TodoStore, view: &ViewState) -> DbResult<Vec<Value>> {
    let projects = store.list_projects()?;
    let active_proj = if view.active_project.is_empty() {
        None
    } else {
        Some(view.active_project.as_str())
    };

    let mut msgs = Vec::new();
    msgs.extend(board_template_messages());
    msgs.push(update_data_model_msg(
        SURFACE_BOARD,
        "/",
        build_board_data_model(store, active_proj, &view.notice)?,
    ));

    msgs.extend(composer_template_messages());
    msgs.push(update_data_model_msg(
        SURFACE_COMPOSER,
        "/",
        build_composer_data_model(&projects, active_proj),
    ));

    if let Some(ref ticket_num) = view.selected_ticket
        && let Ok(ticket) = store.get_ticket(ticket_num)
    {
        msgs.extend(detail_template_messages());
        msgs.push(update_data_model_msg(
            SURFACE_DETAIL,
            "/",
            build_detail_data_model(&ticket),
        ));
    }

    Ok(msgs)
}

/// Live data-only refresh messages when the underlying SQLite database changes.
pub fn build_refresh_messages(store: &TodoStore, view: &ViewState) -> DbResult<Vec<Value>> {
    let projects = store.list_projects()?;
    let active_proj = if view.active_project.is_empty() {
        None
    } else {
        Some(view.active_project.as_str())
    };

    let mut msgs = vec![
        update_data_model_msg(
            SURFACE_BOARD,
            "/",
            build_board_data_model(store, active_proj, &view.notice)?,
        ),
        update_data_model_msg(
            SURFACE_COMPOSER,
            "/availableProjectsHint",
            build_composer_data_model(&projects, active_proj)["availableProjectsHint"].clone(),
        ),
    ];

    if let Some(ref ticket_num) = view.selected_ticket {
        match store.get_ticket(ticket_num) {
            Ok(ticket) => {
                msgs.push(update_data_model_msg(
                    SURFACE_DETAIL,
                    "/",
                    build_detail_data_model(&ticket),
                ));
            }
            Err(_) => {
                msgs.push(delete_surface_msg(SURFACE_DETAIL));
            }
        }
    }

    Ok(msgs)
}

fn extract_str(ctx: &Value, key: &str) -> String {
    ctx.get(key)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

fn extract_status(ctx: &Value, key: &str) -> Option<TicketStatus> {
    let val = ctx.get(key)?;
    if let Some(s) = val.as_str() {
        return TicketStatus::from_str(s).ok();
    }
    if let Some(arr) = val.as_array()
        && let Some(first) = arr.first().and_then(|v| v.as_str())
    {
        return TicketStatus::from_str(first).ok();
    }
    None
}

/// Processes an inbound A2UI `renderer_to_agent` `action` and returns the resulting A2UI v1.0 messages.
pub fn handle_action(
    store: &TodoStore,
    view: &mut ViewState,
    payload: &A2uiActionPayload,
) -> Vec<Value> {
    let ctx = &payload.context;
    let mut msgs = Vec::new();

    let result: Result<(), String> = (|| {
        match payload.name.as_str() {
            "refresh_board" => {
                view.notice = "Board refreshed from SQLite.".into();
            }
            "filter_project" => {
                let key = extract_str(ctx, "projectKey");
                view.active_project = if key.is_empty() { "ALL".into() } else { key };
                view.notice = format!("Filtered board to project: {}", view.active_project);
            }
            "open_ticket" => {
                let ticket_number = extract_str(ctx, "ticketNumber");
                let ticket = store
                    .get_ticket(&ticket_number)
                    .map_err(|e| e.to_string())?;
                let was_open = view.selected_ticket.is_some();
                view.selected_ticket = Some(ticket.ticket_number.clone());
                view.notice = format!("Opened {}", ticket.ticket_number);
                if !was_open {
                    msgs.extend(detail_template_messages());
                }
                msgs.push(update_data_model_msg(
                    SURFACE_DETAIL,
                    "/",
                    build_detail_data_model(&ticket),
                ));
            }
            "close_detail" => {
                view.selected_ticket = None;
                view.notice = "Closed ticket detail.".into();
                msgs.push(delete_surface_msg(SURFACE_DETAIL));
            }
            "set_ticket_status" => {
                let ticket_number = extract_str(ctx, "ticketNumber");
                let status = extract_status(ctx, "status")
                    .ok_or_else(|| "Missing or invalid status".to_string())?;
                let updated = store
                    .transition_ticket_status(&ticket_number, status)
                    .map_err(|e| e.to_string())?;
                view.notice = format!(
                    "Moved {} to {}",
                    updated.ticket_number,
                    updated.status.display_label()
                );
                if view.selected_ticket.as_deref() == Some(updated.ticket_number.as_str()) {
                    msgs.push(update_data_model_msg(
                        SURFACE_DETAIL,
                        "/",
                        build_detail_data_model(&updated),
                    ));
                }
            }
            "create_ticket" => {
                let project_key = extract_str(ctx, "projectKey");
                let title = extract_str(ctx, "title");
                let description = extract_str(ctx, "description");
                let content = extract_str(ctx, "content");
                let status = extract_status(ctx, "status");
                let created = store
                    .create_ticket(CreateTicketInput {
                        project_key,
                        title,
                        description,
                        content,
                        status,
                    })
                    .map_err(|e| e.to_string())?;
                let was_open = view.selected_ticket.is_some();
                view.notice = format!(
                    "Created ticket {}: {}",
                    created.ticket_number, created.title
                );
                view.selected_ticket = Some(created.ticket_number.clone());
                let projects = store.list_projects().map_err(|e| e.to_string())?;
                msgs.push(update_data_model_msg(
                    SURFACE_COMPOSER,
                    "/",
                    build_composer_data_model(&projects, Some(&created.project_key)),
                ));
                if !was_open {
                    msgs.extend(detail_template_messages());
                }
                msgs.push(update_data_model_msg(
                    SURFACE_DETAIL,
                    "/",
                    build_detail_data_model(&created),
                ));
            }
            "update_ticket" => {
                let ticket_number = extract_str(ctx, "ticketNumber");
                let title = extract_str(ctx, "title");
                let description = extract_str(ctx, "description");
                let content = extract_str(ctx, "content");
                let status = extract_status(ctx, "status");
                let updated = store
                    .update_ticket(
                        &ticket_number,
                        UpdateTicketInput {
                            title: Some(title),
                            description: Some(description),
                            content: Some(content),
                            status,
                        },
                    )
                    .map_err(|e| e.to_string())?;
                view.notice = format!("Saved {}", updated.ticket_number);
                msgs.push(update_data_model_msg(
                    SURFACE_DETAIL,
                    "/",
                    build_detail_data_model(&updated),
                ));
            }
            "delete_ticket" => {
                let ticket_number = extract_str(ctx, "ticketNumber");
                let deleted = store
                    .delete_ticket(&ticket_number)
                    .map_err(|e| e.to_string())?;
                view.notice = format!("Deleted {}", deleted.ticket_number);
                if view.selected_ticket.as_deref() == Some(deleted.ticket_number.as_str()) {
                    view.selected_ticket = None;
                    msgs.push(delete_surface_msg(SURFACE_DETAIL));
                }
            }
            "create_project" => {
                let key = extract_str(ctx, "key");
                let name = extract_str(ctx, "name");
                let description = extract_str(ctx, "description");
                let proj = store
                    .create_project(&key, &name, &description)
                    .map_err(|e| e.to_string())?;
                view.active_project = proj.key.clone();
                view.notice = format!("Created project {} ({})", proj.key, proj.name);
                let projects = store.list_projects().map_err(|e| e.to_string())?;
                msgs.push(update_data_model_msg(
                    SURFACE_COMPOSER,
                    "/",
                    build_composer_data_model(&projects, Some(&proj.key)),
                ));
            }
            other => {
                return Err(format!("Unknown action '{other}'"));
            }
        }
        Ok(())
    })();

    if let Err(err) = result {
        view.notice = format!("Error: {err}");
    }

    let active_proj = if view.active_project.is_empty() {
        None
    } else {
        Some(view.active_project.as_str())
    };
    if let Ok(board_data) = build_board_data_model(store, active_proj, &view.notice) {
        msgs.push(update_data_model_msg(SURFACE_BOARD, "/", board_data));
    }

    msgs
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn temp_store(tag: &str) -> TodoStore {
        let path = std::env::temp_dir().join(format!(
            "tdwa_a2ui_{tag}_{}.db",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        TodoStore::open(path).expect("open store")
    }

    fn is_uax31_ascii_id(id: &str) -> bool {
        let mut chars = id.chars();
        match chars.next() {
            Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
            _ => return false,
        }
        chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    }

    #[test]
    fn templates_conform_to_v1_conventions() {
        for (surface, msgs) in [
            (SURFACE_BOARD, board_template_messages()),
            (SURFACE_DETAIL, detail_template_messages()),
            (SURFACE_COMPOSER, composer_template_messages()),
        ] {
            assert_eq!(msgs.len(), 2);
            assert_eq!(msgs[0]["version"], "1.0");
            assert_eq!(msgs[0]["createSurface"]["surfaceId"], surface);
            assert_eq!(msgs[0]["createSurface"]["catalogId"], BASIC_CATALOG_ID);

            let comps = msgs[1]["updateComponents"]["components"]
                .as_array()
                .expect("components array");
            assert!(comps.iter().any(|c| c["id"] == "root"));
            for c in comps {
                let id = c["id"].as_str().expect("component id");
                assert!(
                    is_uax31_ascii_id(id),
                    "Component id '{id}' in '{surface}' must be a valid UAX #31 identifier"
                );
                if c["component"] == "Text"
                    && let Some(variant) = c.get("variant").and_then(|v| v.as_str())
                {
                    assert!(
                        variant == "body" || variant == "caption",
                        "v1.0 Text.variant must be 'body' or 'caption', got '{variant}'"
                    );
                }
            }
        }
    }

    #[test]
    fn action_reducer_avoids_duplicate_create_surface_on_reopen() {
        let store = temp_store("actions");
        let mut view = ViewState {
            active_project: "ALL".into(),
            selected_ticket: None,
            notice: String::new(),
        };

        // Create project + two tickets via actions
        handle_action(
            &store,
            &mut view,
            &A2uiActionPayload {
                name: "create_project".into(),
                surface_id: SURFACE_COMPOSER.into(),
                source_component_id: None,
                timestamp: None,
                context: json!({ "key": "UI", "name": "UI Tests", "description": "" }),
            },
        );
        let c1 = handle_action(
            &store,
            &mut view,
            &A2uiActionPayload {
                name: "create_ticket".into(),
                surface_id: SURFACE_COMPOSER.into(),
                source_component_id: None,
                timestamp: None,
                context: json!({
                    "projectKey": "UI",
                    "title": "First",
                    "description": "Sub 1",
                    "content": "# Hello",
                    "status": ["todo"]
                }),
            },
        );
        // First ticket opens detail surface via createSurface
        assert!(c1.iter().any(|m| m.get("createSurface").is_some()));

        let c2 = handle_action(
            &store,
            &mut view,
            &A2uiActionPayload {
                name: "create_ticket".into(),
                surface_id: SURFACE_COMPOSER.into(),
                source_component_id: None,
                timestamp: None,
                context: json!({
                    "projectKey": "UI",
                    "title": "Second",
                    "description": "Sub 2",
                    "content": "# World",
                    "status": ["backlog"]
                }),
            },
        );
        // Detail surface was already open -> must NOT emit duplicate createSurface
        assert!(!c2.iter().any(|m| m.get("createSurface").is_some()));

        // Opening another ticket while detail is open also avoids duplicate createSurface
        let open_msgs = handle_action(
            &store,
            &mut view,
            &A2uiActionPayload {
                name: "open_ticket".into(),
                surface_id: SURFACE_BOARD.into(),
                source_component_id: None,
                timestamp: None,
                context: json!({ "ticketNumber": "UI-1" }),
            },
        );
        assert!(!open_msgs.iter().any(|m| m.get("createSurface").is_some()));

        // Closing emits deleteSurface
        let close_msgs = handle_action(
            &store,
            &mut view,
            &A2uiActionPayload {
                name: "close_detail".into(),
                surface_id: SURFACE_DETAIL.into(),
                source_component_id: None,
                timestamp: None,
                context: json!({}),
            },
        );
        assert!(close_msgs.iter().any(|m| m.get("deleteSurface").is_some()));

        let _ = std::fs::remove_file(store.path());
    }
}
