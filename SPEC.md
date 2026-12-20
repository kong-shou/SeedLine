# SeedLine Specification

## 1. Overview

**SeedLine** is an ultra-lightweight Windows desktop project timeline & multi-harness agent tracking tool.

- **Core metaphor**: Each project grows from an initial seed (`init`) into branching, immutable nodes (`SeedLine`).
- **Dual goals**:
  1. Give the user an instant, glanceable view of all scattered local projects, their status, current maintainer session, and branching development history via a thin screen-edge pill bar that expands on click.
  2. Give any AI coding harness (Antigravity, Claude Code, Codex, Cursor, Gemini CLI, etc.) a unified **Skill + CLI + MCP Server** to create projects, optionally create GitHub repositories, append immutable iteration nodes, and keep project documentation accurate.

## 2. Technology Stack & Constraints

- **Desktop App / Core**: Rust, native **Win32 + Direct2D + DirectWrite** (zero WebView2, zero Electron, minimal RAM footprint, crisp rounded corners with clean antialiasing).
- **Idle Efficiency**: Event-driven / on-demand 60fps animation timer. **0% CPU** when no animation is playing.
- **Data Storage**: Local-first plain files (no heavy database daemon).
  - **Per-project data** (lives inside each project's own root directory so it travels with Git and agents work directly in their workspace):
    - `README.md`: Human-facing project overview. Created at project init; evaluated each turn and updated only when features, usage, dependencies, or status meaningfully change.
    - `AGENT_MAP.md`: AI-onboarding quick-start map. **NOT** a bug changelog! Starts with a **Quick Lookup Table** (`Feature / Module | File Path | Key Function / Entry | One-Line Summary`), followed by module dependencies and constraints. Updated incrementally when files, features, or function locations change.
    - `.project-log/events.jsonl`: Append-only immutable event stream (one JSON object per line).
    - `.project-log/meta.json`: Project metadata snapshot (optional sync mirror).
  - **Global lightweight address book** (`%APPDATA%\SeedLine\registry.json`):
    - Stores only the list of registered project paths/metadata and UI preferences (dock edge, vertical position, theme mode, reduced-motion toggle, autostart).
    - Does NOT scan the entire hard drive.

## 3. Data Model

### 3.1 Project Metadata

| Field | Type | Description |
| :--- | :--- | :--- |
| `id` | `string` | Immutable unique slug (e.g. `lumen-skip`) |
| `name` | `string` | Display name |
| `description` | `string` | Short one-line summary |
| `path` | `string` | Absolute local project folder path |
| `github_url` | `string \| null` | GitHub repository URL if linked |
| `created_at` | `string` | ISO-8601 creation timestamp |
| `status` | `enum` | `active` \| `paused` \| `archived` |
| `updated_at` | `string` | ISO-8601 timestamp of latest event |
| `last_harness` | `string` | Latest maintaining harness name (e.g. `Antigravity`, `Claude Code`, `Codex`) |
| `last_session` | `string` | Human-readable label of latest maintaining session |
| `last_session_id` | `string \| null` | Optional raw session ID |

### 3.2 Immutable Timeline Node (`.project-log/events.jsonl`)

Every node is **strictly append-only and immutable** once written. Mistakes are fixed by appending a `correction` node referencing `ref_node_id`.

```json
{
  "id": "ev_0001",
  "seq": 1,
  "ts": "2026-12-20T23:45:00+08:00",
  "type": "init",
  "summary": "立项并确认 Rust + Win32/Direct2D 架构",
  "branch": "main",
  "parent_ids": [],
  "harness": "Antigravity",
  "session": "SeedLine 架构设计",
  "session_id": null,
  "commit_hash": null,
  "remote_url": null,
  "tag": null,
  "ref_node_id": null
}
```

- **Node `type` enum**:
  - `init`: Project creation / seed node
  - `feat`: New feature (one concise sentence)
  - `fix`: Bug fix (one concise sentence)
  - `opt`: UX / performance optimization (one concise sentence)
  - `doc`: Documentation or structural update
  - `push`: Confirmed upload/push to GitHub (records `commit_hash`, `branch`, `remote_url`, optional `tag`)
  - `release`: Tagged release
  - `import`: Existing project imported into SeedLine
  - `correction`: Appended correction pointing to `ref_node_id` (original node remains untouched)
- **Branching Support**:
  - `parent_ids`: `[]` for seed/import, `[prev_id]` for linear step, multiple IDs for merges.
  - `branch`: Branch label (e.g. `main`, `d2d-refactor`, `exp-ui`).
- **Concurrency Safety**:
  - Use append writes with a lightweight lock file (`.project-log/.lock`) so multiple harnesses can safely log events without corrupting JSONL.

## 4. Agent Integration (CLI + MCP + Skill)

Single core library powering three thin interfaces:

1. **CLI (`seedline` binary)**:
   - `seedline project create --id <id> --name <name> --desc <desc> --path <dir> [--create-github] [--private]`
   - `seedline project import --path <dir> [--id <id>] [--name <name>]`
   - `seedline project list [--status active|paused|archived]`
   - `seedline project show <id>`
   - `seedline project update-path <id> --path <new_dir>`
   - `seedline project set-status <id> <status>`
   - `seedline event add <id> --type <type> --summary <one_sentence> --harness <name> --session <label> [--branch main] [--parent <id>] [--commit <hash>] [--tag <tag>]`
   - `seedline ui` (launches the edge pill bar desktop app)
   - `seedline mcp` (runs stdio MCP server)
2. **MCP Server (stdio, built into `seedline mcp`)**:
   - Exposes structured tools: `project_create`, `project_import`, `project_list`, `project_get`, `project_update_path`, `project_set_status`, `event_add`, `github_create_repo` (uses local `gh repo create`, defaults to `--private`, requires user confirmation before creation/push).
3. **Universal Harness Skill (`skills/seedline/SKILL.md` + `AGENTS_SNIPPET.md`)**:
   - Instructs agents on the full lifecycle:
     - When user confirms a new project idea -> create project, generate initial `README.md` + `AGENT_MAP.md`, log `init` node (and optionally create private GitHub repo after confirmation).
     - After each code-modifying turn -> append ONE concise immutable node (`feat`/`fix`/`opt`/`doc`) with current harness + session label; evaluate `README.md`; incrementally update `AGENT_MAP.md` if features/files/functions changed.
     - When user confirms pushing to GitHub -> run push and append a `push` node.

## 5. Desktop Edge App Features

- **Collapsed state**: Thin rounded pill bar flush on screen edge (`5px x 108px`, mobile gesture bar style), expandable on hover to `8px`, gold tip glow when a new node is written.
- **Expanded drawer**:
  - Project list with filters (`全部` / `维护中` / `已暂停` / `已归档`), showing status badge, node count, latest harness + session, latest maintenance time.
  - Project detail view with metadata (path, GitHub URL, created/updated time, latest maintainer) + quick actions: **Copy `AGENT_MAP.md` quick-start prompt**, **Open folder**, **Open GitHub URL**.
  - **Dual Timeline Views** (powered by the exact same `events.jsonl`):
    1. **Vertical List View** (`竖排清单`): Compact chronological cards with immutable lock/diamond badge and harness/session tags.
    2. **Horizontal Branching DAG View** (`分支节点图`): Rounded rectangle nodes connected left-to-right supporting forks, merges, and dimmed abandoned branches. Click any node to inspect full details.
- **System Integration**:
  - Draggable to left / right / top / bottom screen edges with snap preview; remembers edge/position/theme.
  - DPI-aware rendering & multi-monitor safe.
  - Auto-hide during fullscreen apps/games.
  - System tray icon with context menu: toggle drawer, switch theme (`白草净善` / `幽林夜梦`), switch dock edge, reduced-motion toggle, autostart toggle, exit.
  - File watcher on registered `.project-log/events.jsonl` files for live refresh + subtle pill-bar indicator dot.

## 6. Milestones

- **M1 — Workspace & Core Data Layer + CLI**: Rust workspace (`crates/seedline-core`, `crates/seedline-cli` or unified crate), JSONL immutable event store with locking, `registry.json`, `README.md`/`AGENT_MAP.md` templates, `project create/import/list/show/update-path/set-status`, `event add`, unit tests.
- **M2 — MCP Server & Universal Skill**: `seedline mcp` stdio server + `gh` wrapper (`--private` default) + `skills/seedline/SKILL.md` + `AGENTS_SNIPPET.md`.
- **M3 — Native Win32 + Direct2D Edge Bar & Drawer UI**: Collapsed thin pill bar, dock/snap, tray icon, fullscreen auto-hide, Nahida dual themes, Four-Leaf Sigil, background vine layer, project list + detail views, vertical timeline + horizontal branching DAG graph, live file watching, quick actions.
- **M4 — Motion & Polish**: Implement all animations from `DESIGN.md` with on-demand 60fps driver (0% idle CPU), reduced-motion toggle, DPI verification, release build & final smoke test.
