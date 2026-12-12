use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TicketStatus {
    Backlog,
    Todo,
    InProgress,
    Review,
    Done,
}

impl TicketStatus {
    pub const ALL: [TicketStatus; 5] = [
        TicketStatus::Backlog,
        TicketStatus::Todo,
        TicketStatus::InProgress,
        TicketStatus::Review,
        TicketStatus::Done,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            TicketStatus::Backlog => "backlog",
            TicketStatus::Todo => "todo",
            TicketStatus::InProgress => "in_progress",
            TicketStatus::Review => "review",
            TicketStatus::Done => "done",
        }
    }

    pub fn display_label(&self) -> &'static str {
        match self {
            TicketStatus::Backlog => "Backlog",
            TicketStatus::Todo => "Todo",
            TicketStatus::InProgress => "In Progress",
            TicketStatus::Review => "Review",
            TicketStatus::Done => "Done",
        }
    }
}

impl fmt::Display for TicketStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for TicketStatus {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let normalized = s.trim().to_ascii_lowercase().replace(['-', ' '], "_");
        match normalized.as_str() {
            "backlog" => Ok(TicketStatus::Backlog),
            "todo" | "to_do" => Ok(TicketStatus::Todo),
            "in_progress" | "inprogress" | "doing" => Ok(TicketStatus::InProgress),
            "review" | "in_review" => Ok(TicketStatus::Review),
            "done" | "completed" => Ok(TicketStatus::Done),
            _ => Err(format!(
                "Invalid status '{s}'. Expected one of: backlog, todo, in_progress, review, done"
            )),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub id: i64,
    pub key: String,
    pub name: String,
    pub description: String,
    pub next_ticket_seq: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectSummary {
    pub id: i64,
    pub key: String,
    pub name: String,
    pub description: String,
    pub total_tickets: i64,
    pub backlog: i64,
    pub todo: i64,
    pub in_progress: i64,
    pub review: i64,
    pub done: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ticket {
    pub id: i64,
    pub project_id: i64,
    pub project_key: String,
    pub project_name: String,
    pub ticket_number: String,
    pub status: TicketStatus,
    pub title: String,
    pub description: String,
    pub content: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default)]
pub struct CreateTicketInput {
    pub project_key: String,
    pub title: String,
    pub description: String,
    pub content: String,
    pub status: Option<TicketStatus>,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateTicketInput {
    pub title: Option<String>,
    pub description: Option<String>,
    pub content: Option<String>,
    pub status: Option<TicketStatus>,
}

#[derive(Debug, Clone, Default)]
pub struct TicketFilter {
    pub project_key: Option<String>,
    pub status: Option<TicketStatus>,
}

pub fn normalize_project_key(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().to_ascii_uppercase();
    if trimmed.is_empty() || trimmed.len() > 16 {
        return Err("Project key must be 1..=16 characters".to_string());
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
    {
        return Err(
            "Project key must contain only ASCII letters, digits, or underscores".to_string(),
        );
    }
    if !trimmed
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_uppercase())
    {
        return Err("Project key must start with an ASCII letter".to_string());
    }
    Ok(trimmed)
}
