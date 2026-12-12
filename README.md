<div align="center">

# TDWA

**ToDo With Agent — a zero-UI, agent-native task tracker built with Rust, SQLite, MCP, and A2UI v1.0.**

*Stop hand-coding task dashboards for AI workflows. Let SQLite own the state, MCP own the tools, and A2UI v1.0 own the interface.*

<p>
  <a href="https://github.com/kye9216789/tdwa/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/kye9216789/tdwa/actions/workflows/ci.yml/badge.svg" /></a>
  <img alt="Rust 2024" src="https://img.shields.io/badge/Rust-2024-000000?style=flat-square&logo=rust" />
  <img alt="A2UI v1.0" src="https://img.shields.io/badge/A2UI-v1.0-2563EB?style=flat-square" />
  <img alt="MCP 2025-03-26" src="https://img.shields.io/badge/MCP-stdio%20%2B%20HTTP-7C3AED?style=flat-square" />
  <img alt="SQLite WAL" src="https://img.shields.io/badge/SQLite-WAL-0F766E?style=flat-square&logo=sqlite&logoColor=white" />
</p>

<p>
  <a href="#why-tdwa">Why TDWA?</a> &middot;
  <a href="#architecture">Architecture</a> &middot;
  <a href="#quick-start">Quick Start</a> &middot;
  <a href="#connect-an-ai-agent">MCP Setup</a> &middot;
  <a href="#mcp-tools--a2ui-surfaces">Reference</a> &middot;
  <a href="./README.ko.md">한국어</a>
</p>

</div>

---

## Why TDWA?

Most todo apps are built for humans clicking through bespoke web UIs—with an AI integration bolted on afterward. **TDWA (*ToDo With Agent*) flips the model:**

- **Zero custom Todo UI.** The Rust backend emits declarative [A2UI v1.0](https://a2ui.org) Basic Catalog surfaces (`createSurface`, `updateComponents`, `updateDataModel`). The bundled web viewer contains **zero todo components**—it is a thin generic `<A2uiSurface />` host.
- **Agent-first via MCP (stdio + Streamable HTTP).** Every tool returns both a concise text summary for LLMs and an `application/a2ui+json` embedded resource with `_meta.ui` / `_meta["org.a2ui/ui"]` bindings.
- **Local-first SQLite with live cross-process sync.** Powered by bundled SQLite in `WAL` mode. When an external AI agent mutates `todo.db` over `stdio` MCP, the running HTTP server detects `PRAGMA data_version` changes and streams live `updateDataModel` diffs over SSE to any open A2UI viewer.
- **Real issue-tracker primitives.** Scoped projects, monotonic per-project ticket numbers (`APP-1`, `APP-2`, never reused on delete), 5-stage workflow (`backlog` → `todo` → `in_progress` → `review` → `done`), `title`, `description` (subtitle), and rich Markdown `content` with **GFM tables, KaTeX LaTeX math, Mermaid diagrams, and local/remote images** rendered via `@a2ui/react`'s official `MarkdownComponentContext`.

---

## Architecture

```mermaid
flowchart LR
  Agent["AI Agents<br/>(Claude · Cursor · Antigravity · Orca)"]
  Viewer["Thin A2UI Host Viewer<br/>(@a2ui/react + basicCatalog)"]

  subgraph Server["TDWA (Single Rust Binary: tdwa)"]
    MCP["MCP JSON-RPC 2.0<br/>(stdio & POST /mcp)"]
    A2UI["A2UI v1.0 Engine<br/>(Surfaces & Action Handler)"]
    SSE["Axum HTTP + SSE<br/>(/api/a2ui/events & /action)"]
  end

  DB[("Local SQLite<br/>(WAL + PRAGMA data_version)")]

  Agent <-->|"tools/call · resources/read<br/>text + application/a2ui+json"| MCP
  MCP <--> DB
  MCP --> A2UI
  DB -. "external write watcher" .-> SSE
  A2UI --> SSE
  SSE -->|"SSE: createSurface / updateDataModel"| Viewer
  Viewer -->|"POST /api/a2ui/action<br/>(renderer_to_agent)"| SSE
```

---

## Quick Start

### Prerequisites

- **Rust** (`cargo`, 1.85+ for Edition 2024)
- **Bun** (or Node.js 18+) to build the thin A2UI viewer

### 1. Build

```bash
# Build the single Rust binary (bundles SQLite — no system libsqlite required)
cargo build --release

# Build the zero-UI A2UI v1.0 Basic Catalog viewer
cd viewer && bun install && bun run build && cd ..
```

### 2. Run the Server & Live A2UI Viewer

```bash
# Start with an empty local SQLite database
./target/release/tdwa serve --db ./data/todo.db

# Or seed sample projects & tickets on first boot
./target/release/tdwa serve --db ./data/todo.db --seed
```

Open **[http://127.0.0.1:3100](http://127.0.0.1:3100)** to inspect and interact with the live A2UI v1.0 surfaces (including a toggleable **A2UI Protocol Log** drawer showing every wire message).

| Endpoint | Purpose |
| --- | --- |
| `GET /` | Thin `@a2ui/react` Basic Catalog host viewer |
| `POST /mcp` | Streamable HTTP MCP endpoint (`2025-03-26`) |
| `GET /api/a2ui/events` | Live A2UI v1.0 SSE stream (`event: a2ui`) |
| `GET /api/a2ui/surfaces` | Initial A2UI v1.0 surface bundle snapshot |
| `POST /api/a2ui/action` | Inbound `renderer_to_agent` A2UI action handler |
| `GET /api/uploads/<file>` | Local attached images served from `<db_dir>/uploads/` |
| `GET /api/health` | Health check and active DB path |

---

## Connect an AI Agent

TDWA supports both **Stdio** and **Streamable HTTP** MCP transports against the exact same SQLite database.

### Option A — Stdio MCP (Recommended)

Works even when `serve` is stopped, and automatically syncs live into the browser viewer whenever `serve` is running against the same `--db` file.

```json
{
  "mcpServers": {
    "tdwa": {
      "command": "/absolute/path/to/tdwa/target/release/tdwa",
      "args": ["mcp", "--db", "/absolute/path/to/tdwa/data/todo.db"]
    }
  }
}
```

### Option B — Streamable HTTP MCP

Connect directly to a running `tdwa serve` instance for instant in-process SSE broadcasts:

```json
{
  "mcpServers": {
    "tdwa": {
      "url": "http://127.0.0.1:3100/mcp"
    }
  }
}
```

> [!TIP]
> Once connected, try prompting your agent:
> *"Create a project `CORE` for our Rust rewrite, add 3 tickets to `backlog`, and move `CORE-1` to `in_progress` with an implementation plan in `content`."*

---

## Data Model

Stored locally in SQLite (`WAL` mode, foreign keys enforced):

| Table | Fields | Notes |
| --- | --- | --- |
| **`projects`** | `id`, `key`, `name`, `description`, `next_ticket_seq`, `created_at`, `updated_at` | `key` is uppercase (`1..=16` chars, e.g. `APP`, `CORE`). `next_ticket_seq` is monotonic. |
| **`tickets`** | `id`, `project_id`, `ticket_number`, `status`, `title`, `description`, `content`, `created_at`, `updated_at` | `ticket_number` is `{KEY}-{SEQ}` (e.g. `APP-1`). `description` acts as subtitle; `content` stores Markdown. |

**Workflow States:** `backlog` → `todo` → `in_progress` → `review` → `done`

---

## MCP Tools & A2UI Surfaces

### MCP Tools

Every tool returns a `text` summary plus an embedded `application/a2ui+json` resource carrying A2UI v1.0 updates.

| Tool | Required Args | Optional Args | Target Surface |
| --- | --- | --- | --- |
| `list_projects` | — | — | `a2ui://todo-board` |
| `create_project` | `key`, `name` | `description` | `a2ui://todo-board` |
| `delete_project` | `key` | — | `a2ui://todo-board` |
| `list_tickets` | — | `project_key`, `status` | `a2ui://todo-board` |
| `get_ticket` | `ticket_number` | — | `a2ui://ticket-detail` |
| `create_ticket` | `project_key`, `title` | `description`, `content`, `status` | `a2ui://ticket-detail` |
| `update_ticket` | `ticket_number` | `title`, `description`, `content`, `status` | `a2ui://ticket-detail` |
| `transition_ticket_status` | `ticket_number`, `status` | — | `a2ui://todo-board` |
| `delete_ticket` | `ticket_number` | — | `a2ui://todo-board` |
| `render_a2ui_board` | — | `project_key` | Full self-contained A2UI v1.0 stream |
| `attach_local_image` | `source_path` | `ticket_number`, `alt` | Copies local image to `/api/uploads/` & appends to ticket |

### A2UI v1.0 Surfaces (`resources/read`)

All layouts target the standard v1.0 Basic Catalog (`https://a2ui.org/specification/v1_0/catalogs/basic/catalog.json`).

| Surface ID | Resource URI | Dispatched Actions |
| --- | --- | --- |
| `todo_board` | `a2ui://todo-board` | `refresh_board`, `filter_project`, `open_ticket`, `set_ticket_status` |
| `ticket_detail` | `a2ui://ticket-detail` | `update_ticket`, `delete_ticket`, `close_detail` |
| `todo_composer` | `a2ui://todo-composer` | `create_ticket`, `create_project` |

<details>
<summary><strong>Example: A2UI v1.0 wire payload returned by MCP tools</strong></summary>

```json
[
  {
    "version": "1.0",
    "updateDataModel": {
      "surfaceId": "todo_board",
      "path": "/",
      "value": {
        "headerTitle": "## TDWA — ToDo With Agent",
        "activeProject": "CORE",
        "counts": {
          "all": 1,
          "backlog": 0,
          "todo": 0,
          "in_progress": 1,
          "review": 0,
          "done": 0
        },
        "tickets": {
          "in_progress": [
            {
              "ticketNumber": "CORE-1",
              "projectKey": "CORE",
              "status": "in_progress",
              "title": "Port evaluator kernel to Rust",
              "description": "Zero-allocation hot path for real-time evaluation"
            }
          ]
        }
      }
    }
  }
]
```

</details>

---

## CLI Reference

```bash
tdwa [--db <PATH>] <COMMAND>
```

| Option / Command | Default | Description |
| --- | --- | --- |
| `--db <PATH>` | `./data/todo.db` | SQLite file path (also configurable via `TODO_DB_PATH`) |
| `mcp` | — | Run MCP JSON-RPC 2.0 server over `stdin`/`stdout` |
| `serve` | `127.0.0.1:3100` | Run HTTP MCP (`/mcp`), A2UI SSE/actions, and static viewer (`--host`, `--port`, `--viewer-dir`, `--seed`) |
| `seed` | — | Seed sample projects (`APP`, `OPS`) and tickets if the DB is empty |

---

## Project Layout

```text
.
├── Cargo.toml           # Rust manifest for `tdwa` (axum, rusqlite bundled, tokio, clap)
├── src/
│   ├── main.rs          # CLI entrypoint (mcp | serve | seed)
│   ├── models.rs        # Project, Ticket, TicketStatus domain types
│   ├── db.rs            # Local SQLite store (WAL, migrations, monotonic ticket IDs)
│   ├── a2ui.rs          # A2UI v1.0 Basic Catalog templates, data models & action reducer
│   ├── mcp.rs           # MCP JSON-RPC 2.0 server (A2UI over MCP resources + tools)
│   └── http.rs          # Axum HTTP/SSE server + PRAGMA data_version watcher
└── viewer/              # Ultra-lightweight generic A2UI host (@a2ui/react + @a2ui/web_core)
    └── src/
        ├── main.tsx     # Injects Basic Catalog styles & Markdown renderer
        └── App.tsx      # MessageProcessor + SSE bridge + <A2uiSurface /> + Protocol Log
```

---

## Development & Testing

```bash
# Rust formatting, lint, and unit/HTTP integration tests
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets

# Viewer Vitest suite (GFM, KaTeX, Mermaid, Images) & typecheck/build
cd viewer && bun run test && bun run build && cd ..

# Full cross-stack E2E verification (A2UI v1.0 MessageProcessor, MCP stdio/HTTP, WAL->SSE sync, uploads)
node scripts/e2e-verify.mjs

# Run viewer dev server with hot proxy to :3100
cd viewer && bun run dev
```

Every push and pull request runs all three jobs (`rust`, `viewer`, `e2e`) automatically via [GitHub Actions](./.github/workflows/ci.yml).
