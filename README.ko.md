<div align="center">

# TDWA

**ToDo With Agent — Rust, SQLite, MCP, A2UI v1.0으로 만든 AI 에이전트 전용 Zero-UI 태스크 트래커**

*AI 워크플로우를 위해 커스텀 Todo UI를 직접 만들지 마세요. 상태는 SQLite가, 도구는 MCP가, 화면은 A2UI v1.0이 맡습니다.*

<p>
  <a href="https://github.com/kye9216789/tdwa/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/kye9216789/tdwa/actions/workflows/ci.yml/badge.svg" /></a>
  <img alt="Rust 2024" src="https://img.shields.io/badge/Rust-2024-000000?style=flat-square&logo=rust" />
  <img alt="A2UI v1.0" src="https://img.shields.io/badge/A2UI-v1.0-2563EB?style=flat-square" />
  <img alt="MCP 2025-03-26" src="https://img.shields.io/badge/MCP-stdio%20%2B%20HTTP-7C3AED?style=flat-square" />
  <img alt="SQLite WAL" src="https://img.shields.io/badge/SQLite-WAL-0F766E?style=flat-square&logo=sqlite&logoColor=white" />
</p>

<p>
  <a href="#왜-tdwa인가요">왜 TDWA인가요?</a> &middot;
  <a href="#아키텍처">아키텍처</a> &middot;
  <a href="#빠른-시작">빠른 시작</a> &middot;
  <a href="#ai-에이전트-mcp-연동">MCP 연동</a> &middot;
  <a href="#mcp-도구--a2ui-surfaces">레퍼런스</a> &middot;
  <a href="./README.md">English</a>
</p>

</div>

---

## 왜 TDWA인가요?

대부분의 Todo 앱은 사람이 클릭하는 웹 UI를 먼저 만들고, 나중에 AI 기능을 덧붙입니다. **TDWA(*ToDo With Agent*)는 방향을 완전히 뒤집었습니다.**

- **커스텀 Todo UI 제로.** Rust 서버가 선언형 [A2UI v1.0](https://a2ui.org) Basic Catalog 메시지(`createSurface`, `updateComponents`, `updateDataModel`)를 직접 생성합니다. 포함된 웹 뷰어는 Todo 전용 컴포넌트가 하나도 없는 순수 `<A2uiSurface />` 호스트입니다.
- **에이전트 퍼스트 MCP (stdio + Streamable HTTP).** 모든 MCP 도구는 LLM용 텍스트 요약과 함께 `application/a2ui+json` 임베디드 리소스 및 `_meta.ui` / `_meta["org.a2ui/ui"]` 메타데이터를 반환합니다.
- **로컬 SQLite + 프로세스 간 실시간 동기화.** 내장 SQLite(`WAL` 모드)로 동작합니다. 외부 AI 에이전트가 `stdio` MCP로 DB를 수정하면, 실행 중인 HTTP 서버가 `PRAGMA data_version` 변경을 감지해 열려 있는 A2UI 뷰어에 SSE로 즉시 반영합니다.
- **실전 이슈 트래커 필수 구성.** 프로젝트 구분, 프로젝트별 단조 증가 티켓 번호(`APP-1`, `APP-2` — 삭제 시 재사용 안 함), 5단계 워크플로우(`backlog` → `todo` → `in_progress` → `review` → `done`), `title`, `description`(부제목)에 더해, `@a2ui/react` 공식 `MarkdownComponentContext`로 **GFM 표, KaTeX LaTeX 수식, Mermaid 다이어그램, 로컬/원격 이미지**를 렌더링하는 리치 Markdown `content`를 지원합니다.

---

## 아키텍처

```mermaid
flowchart LR
  Agent["AI 에이전트<br/>(Claude · Cursor · Antigravity · Orca)"]
  Viewer["초경량 A2UI 호스트 뷰어<br/>(@a2ui/react + basicCatalog)"]

  subgraph Server["TDWA (단일 Rust 바이너리: tdwa)"]
    MCP["MCP JSON-RPC 2.0<br/>(stdio & POST /mcp)"]
    A2UI["A2UI v1.0 엔진<br/>(Surfaces & 액션 처리기)"]
    SSE["Axum HTTP + SSE<br/>(/api/a2ui/events & /action)"]
  end

  DB[("로컬 SQLite<br/>(WAL + PRAGMA data_version)")]

  Agent <-->|"tools/call · resources/read<br/>text + application/a2ui+json"| MCP
  MCP <--> DB
  MCP --> A2UI
  DB -. "외부 쓰기 감지" .-> SSE
  A2UI --> SSE
  SSE -->|"SSE: createSurface / updateDataModel"| Viewer
  Viewer -->|"POST /api/a2ui/action<br/>(renderer_to_agent)"| SSE
```

---

## 빠른 시작

### 사전 요구사항

- **Rust** (`cargo`, Edition 2024 지원 1.85+)
- **Bun** (또는 Node.js 18+) — 초경량 A2UI 뷰어 빌드용

### 1. 빌드

```bash
# 단일 Rust 바이너리 빌드 (SQLite 번들 포함 — 시스템 libsqlite 불필요)
cargo build --release

# 초경량 A2UI v1.0 Basic Catalog 호스트 뷰어 빌드
cd viewer && bun install && bun run build && cd ..
```

### 2. 서버 및 실시간 A2UI 뷰어 실행

```bash
# 빈 로컬 SQLite DB로 바로 시작
./target/release/tdwa serve --db ./data/todo.db

# 샘플 프로젝트/티켓을 넣고 시작하고 싶을 때
./target/release/tdwa serve --db ./data/todo.db --seed
```

브라우저에서 **[http://127.0.0.1:3100](http://127.0.0.1:3100)** 를 열면 A2UI v1.0 Surface를 바로 확인하고 조작할 수 있습니다. 우측 상단 **A2UI Protocol Log** 토글로 오가는 원본 JSON 메시지도 실시간으로 볼 수 있습니다.

| 엔드포인트 | 역할 |
| --- | --- |
| `GET /` | `@a2ui/react` Basic Catalog 호스트 뷰어 |
| `POST /mcp` | Streamable HTTP MCP 엔드포인트 (`2025-03-26`) |
| `GET /api/a2ui/events` | 실시간 A2UI v1.0 SSE 스트림 (`event: a2ui`) |
| `GET /api/a2ui/surfaces` | 초기 A2UI v1.0 Surface 스냅샷 |
| `POST /api/a2ui/action` | 인바운드 `renderer_to_agent` 액션 처리 |
| `GET /api/uploads/<file>` | `<db_dir>/uploads/`에 첨부된 로컬 이미지 서빙 |
| `GET /api/health` | 헬스체크 및 사용 중인 DB 경로 |

---

## AI 에이전트 MCP 연동

TDWA는 동일한 SQLite DB에 대해 **Stdio**와 **Streamable HTTP** 전송 방식을 모두 지원합니다.

### 방법 A — Stdio MCP (권장)

`serve` 서버가 꺼져 있어도 동작하며, `serve`가 같은 `--db` 파일로 켜져 있으면 에이전트의 변경 사항이 브라우저 뷰어에 실시간 반영됩니다.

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

### 방법 B — Streamable HTTP MCP

실행 중인 `tdwa serve` 인스턴스에 직접 연결해 지연 없는 인프로세스 SSE 브로드캐스트로 연동합니다.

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
> 연동 후 에이전트에게 이렇게 말해 보세요:
> *"Rust 포팅 프로젝트 `CORE`를 만들고, `backlog`에 티켓 3개 등록한 뒤 `CORE-1`은 구현 계획과 함께 `in_progress`로 옮겨줘."*

---

## 데이터 모델

로컬 SQLite (`WAL` 모드, 외래 키 제약 활성화):

| 테이블 | 필드 | 설명 |
| --- | --- | --- |
| **`projects`** | `id`, `key`, `name`, `description`, `next_ticket_seq`, `created_at`, `updated_at` | `key`는 대문자 코드(`1..=16`자, 예: `APP`, `CORE`). `next_ticket_seq`는 단조 증가 |
| **`tickets`** | `id`, `project_id`, `ticket_number`, `status`, `title`, `description`, `content`, `created_at`, `updated_at` | `ticket_number`는 `{KEY}-{SEQ}` 자동 발급. `description`은 부제목, `content`는 Markdown 본문 |

**상태 워크플로우:** `backlog` → `todo` → `in_progress` → `review` → `done`

---

## MCP 도구 & A2UI Surfaces

### MCP 도구

모든 도구는 텍스트 요약과 함께 `application/a2ui+json` A2UI v1.0 업데이트를 반환합니다.

| 도구 | 필수 인자 | 선택 인자 | 대상 Surface |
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
| `render_a2ui_board` | — | `project_key` | 전체 A2UI v1.0 스트림 일괄 반환 |
| `attach_local_image` | `source_path` | `ticket_number`, `alt` | 로컬 이미지를 `/api/uploads/`에 저장 후 티켓에 첨부 |

### A2UI v1.0 Surfaces (`resources/read`)

모든 레이아웃은 표준 v1.0 Basic Catalog(`https://a2ui.org/specification/v1_0/catalogs/basic/catalog.json`)를 사용합니다.

| Surface ID | Resource URI | 지원 액션 이벤트 |
| --- | --- | --- |
| `todo_board` | `a2ui://todo-board` | `refresh_board`, `filter_project`, `open_ticket`, `set_ticket_status` |
| `ticket_detail` | `a2ui://ticket-detail` | `update_ticket`, `delete_ticket`, `close_detail` |
| `todo_composer` | `a2ui://todo-composer` | `create_ticket`, `create_project` |

<details>
<summary><strong>예시: MCP 도구가 반환하는 A2UI v1.0 페이로드</strong></summary>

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

## CLI 레퍼런스

```bash
tdwa [--db <PATH>] <COMMAND>
```

| 옵션 / 명령어 | 기본값 | 설명 |
| --- | --- | --- |
| `--db <PATH>` | `./data/todo.db` | SQLite DB 경로 (`TODO_DB_PATH` 환경 변수 지원) |
| `mcp` | — | `stdin`/`stdout` 기반 MCP JSON-RPC 2.0 서버 실행 |
| `serve` | `127.0.0.1:3100` | HTTP MCP (`/mcp`), A2UI SSE/액션, 정적 뷰어 실행 (`--host`, `--port`, `--viewer-dir`, `--seed`) |
| `seed` | — | DB가 비어 있을 때 샘플 프로젝트(`APP`, `OPS`) 및 티켓 생성 |

---

## 프로젝트 구조

```text
.
├── Cargo.toml           # `tdwa` Rust 매니페스트 (axum, rusqlite bundled, tokio, clap)
├── src/
│   ├── main.rs          # CLI 진입점 (mcp | serve | seed)
│   ├── models.rs        # Project, Ticket, TicketStatus 도메인 모델
│   ├── db.rs            # 로컬 SQLite 저장소 (WAL, 마이그레이션, 단조 티켓 번호)
│   ├── a2ui.rs          # A2UI v1.0 Basic Catalog 템플릿, 데이터 모델 & 액션 리듀서
│   ├── mcp.rs           # MCP JSON-RPC 2.0 서버 (A2UI over MCP 리소스 + 도구)
│   └── http.rs          # Axum HTTP/SSE 서버 + PRAGMA data_version 감시기
└── viewer/              # 초경량 범용 A2UI 호스트 (@a2ui/react + @a2ui/web_core)
    └── src/
        ├── main.tsx     # Basic Catalog 스타일 및 Markdown 렌더러 등록
        └── App.tsx      # MessageProcessor + SSE 브리지 + <A2uiSurface /> + 프로토콜 로그
```

---

## 개발 및 테스트

```bash
# Rust 포맷, 린트, 단위 및 HTTP 통합 테스트
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets

# 뷰어 Vitest 테스트 (GFM, KaTeX, Mermaid, 이미지) 및 타입체크/빌드
cd viewer && bun run test && bun run build && cd ..

# 풀스택 E2E 검증 (A2UI v1.0 스키마, MCP stdio/HTTP, WAL->SSE 동기화, 이미지 업로드)
node scripts/e2e-verify.mjs

# 뷰어 개발 서버 실행 (:3100 프록시 자동 연결)
cd viewer && bun run dev
```

모든 `push`와 `pull_request`에서 [GitHub Actions](./.github/workflows/ci.yml)가 `rust`, `viewer`, `e2e` 3단계 검증 파이프라인을 자동으로 실행합니다.
