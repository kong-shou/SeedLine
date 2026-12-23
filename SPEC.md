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

## 7. M9 Specification — README Hover Preview Mouse-Y Follow, Curved Bezier Connector & 0ms Delay Floor

1. **Mouse-Y Linked README Preview Positioning & True S-Curve Bezier Connector**
   - **Root Cause**: Previously, the card-side anchor and README-side anchor shared the same vertical Y coordinate (`y1 == y2`) across a narrow gap, causing the cubic Bezier connector in `connector_hwnd` to degenerate into a flat horizontal straight line.
   - **Mouse-Y Follow**: While hovering/moving over project cards in the drawer, read the pointer's vertical coordinate (Y) to dynamically compute the README preview popover's vertical target position (using smooth parallax/damping follow, strictly clamped within the active monitor work area).
   - **Natural S-Curve Geometry**: Widen the horizontal gap between the drawer and the README preview popover slightly (around `24–32 DIP`) and ensure a natural vertical height offset between the two anchors (e.g., card-side anchor tracks the hovered card center or pointer Y while the README-side anchor is anchored to the README popover's vertical midpoint or parallax-offset point) so moving vertically across cards produces a clear, graceful S-shaped cubic Bezier curve rather than a straight line.
   - **Anti-Chase Position Lock**: When the pointer leaves the drawer toward the README preview popover (during the transit grace period) or is inside the README preview popover (e.g., `Ctrl + Mouse Wheel` scrolling), lock the README popover's vertical position and connector endpoints so the window never drifts away as the user moves into it.
   - **Bounds, DPI & Motion**: Dynamically size `connector_hwnd` to enclose both anchors, the full Bezier curve arc, and endpoint dots with generous padding (no clipping). Preserve left/right dock-edge auto-flipping, multi-monitor clamping, and DPI scaling. Drive smooth Y transitions through the existing on-demand 60fps animation timer (0% idle CPU once settled) and snap immediately when `reduced_motion` or OS reduced-motion is enabled.

2. **README Hover Delay Floor Lowered to `0ms` (Instant Preview)**
   - **`seedline-core`**: Lower `UiPreferences::readme_preview_delay_ms` valid range from `500..=8000` to `0..=8000` (keep default `3000`, fully backward-compatible with existing `registry.json`).
   - **Settings UI**: Update the "README 悬停延迟" slider range to `0.0s – 8.0s` (display `0.0s` or `0.0s (即时)` at `0`, allowing smooth dragging all the way to `0`).
   - **Instant Trigger (`app.rs`)**: When `readme_preview_delay_ms == 0`, hovering a project card opens the README preview immediately without waiting for a minimum timer interval, while still suppressing triggers during long-press drag-to-reorder, immediately after a drop, or while collapsing the drawer.

3. **Verification & Delivery**
   - Add/update unit tests covering `readme_preview_delay_ms == 0` persistence/clamping, mouse-Y README vertical positioning & monitor clamping, non-degenerate Bezier anchor offset, and left/right dock flipping.
   - `cargo test` passes all tests with 0 warnings.
   - `cargo build --release` succeeds with 0 warnings (rotate any locked existing `target\release\seedline.exe` to `seedline.prev.exe` before linking if needed).
   - Append one concise immutable timeline node via `target\release\seedline.exe event add seedline --type feat --summary "<one concise sentence>" --harness "Gemini Web" --session "SeedLine M9"`.
   - Append a structured `M9` entry to `DELIVERY.md` and keep the chat reply brief.

## 8. M9.1 Specification — Swap Movable Anchor Endpoint (Pin Main-Window Card Anchor, Move README Child-Window Endpoint with Mouse)

1. **Fix Endpoint Assignment**
   - **Main Window (Drawer / Card) Endpoint — FIXED**: Pin the drawer-side Bezier endpoint to the hovered project card's vertical center (`card_center_y`, clamped safely within the drawer viewport), NOT following raw mouse Y. When hovering a card, the green/gold dot on the main drawer edge stays anchored to that card's center.
   - **Child Window (README Preview Popover) Endpoint — MOVES WITH MOUSE**: Move the README child window's vertical position (`readme_card_top`) AND/OR its README-side connector endpoint (`readme_anchor_y`) according to the mouse's vertical position (Y) (e.g., `readme_card_top` follows mouse Y with parallax/offset and `readme_anchor_y` tracks the child window's midpoint or mouse-linked vertical target clamped within the child window's safe vertical range, creating a clear height difference against the fixed `card_center_y` whenever the pointer moves).
   - **Anti-Chase Lock**: Keep `freeze_readme_position()` active during transit grace and while the pointer is inside the README child window so the child window and its endpoint stay locked while the user moves into it or scrolls it.
   - **Tests & Build**: Update `seedline-ui` layout/animation unit tests to verify the drawer-side anchor remains pinned to `card_center_y` while the README child window / README-side endpoint moves with mouse Y; run `cargo test` (0 warnings), `cargo build --release` (0 warnings, rotate locked `seedline.exe` to `seedline.prev.exe` if needed), append an immutable `fix` node via `target\release\seedline.exe event add seedline`, and append a concise `M9.1` entry to `DELIVERY.md`.

## 9. M9.2 Specification — Restore M9 Endpoint & Parallax Behavior

1. **Restore M9 Behavior**
   - Revert the M9.1 endpoint swap in `crates/seedline-ui/src/{layout.rs,anim.rs,app.rs}` so it matches M9's exact visual feel:
     - Drawer-side Bezier anchor (`drawer_anchor_y`) tracks pointer Y smoothly (using `MotionEngine::readme_drawer_anchor_y`).
     - README child window vertical position (`readme_card_top`) uses M9's gentle parallax (`README_PARALLAX_FACTOR = 0.40`) clamped inside the active monitor work area, and the README-side Bezier anchor is pinned at the README child window's vertical midpoint (`card_rect.top + card_height / 2.0`).
     - Keep M9's `0ms` delay floor, `freeze_readme_position()` anti-chase lock, and on-demand 60fps / `reduced_motion` behavior intact.
   - Update unit tests in `crates/seedline-ui/src/{layout.rs,anim.rs}` to match M9's behavior (`cargo test` 0 warnings), run `cargo build --release` (0 warnings, rotate locked `seedline.exe` to `seedline.prev.exe` if needed), append an immutable `opt` node via `target\release\seedline.exe event add seedline`, and append a concise `M9.2` entry to `DELIVERY.md`.

## 10. M10 Specification — Smooth Animations for Status Switcher, Timeline Card Expand/Collapse & Unlocked High-Refresh Frame Driver

1. **Smooth Animation for the 3-Option Status Control (`维护中` / `已暂停` / `已归档`) & Settings Controls**
   - Inspect `MotionEngine::status_pos` and the rendering/click handling for the `维护中` / `已暂停` / `已归档` segmented control in `crates/seedline-ui/src/{anim.rs,renderer.rs,app.rs}`:
     - Ensure clicking any of the 3 options smoothly animates the sliding pill position, border/fill highlight, and active/inactive text color blend (`180ms`–`220ms` ease-out) rather than snapping when reloading project state or re-rendering.
     - Also ensure Settings panel toggle switches (`开机自启`, `减弱动画`, `点击外部自动收起`) and slider thumbs/tracks animate smoothly on state change (sliding thumb + track color interpolation) rather than jumping between `0.0` and `1.0`.
   - Keep `reduced_motion` / OS reduced-motion snapping instant when enabled.

2. **Smooth Expand & Collapse Animation for Vertical Timeline Event Cards (`展开` / `收起`)**
   - Currently, clicking a vertical timeline card in `竖排清单` snaps its height immediately between collapsed (`82.0` DIP) and expanded height.
   - Add per-card animated height / reveal progress in `MotionEngine` + `layout.rs` + `renderer.rs` + `app.rs` (`180ms`–`220ms` ease-out):
     - Smoothly interpolate each card's rendered height between collapsed height and full expanded height on both `展开` and `收起`, pushing subsequent cards smoothly downward/upward in real time.
     - Clip card content cleanly to the animated card bounds and fade/reveal the expanded metadata (`format_expanded_event_meta`) smoothly during expansion/collapse, while keeping scroll clamping (`clamp_vertical_scroll`) synchronized with the animated total timeline height.
     - Respect `reduced_motion` (instant toggle when enabled).

3. **Unlock Frame Rate Cap (Adaptive High-Refresh Driver, Still 0% Idle CPU)**
   - Currently `app.rs` caps animations with a hardcoded `16ms` (`~60fps`) `WM_TIMER`.
   - Unlock the frame-rate cap so animations run smoothly up to the active monitor's native refresh rate (e.g., `120Hz`, `144Hz`, `165Hz`, `240Hz`, queried via `EnumDisplaySettingsW` / `ENUM_CURRENT_SETTINGS` `dmDisplayFrequency`, clamped sensibly e.g. `60..=240` Hz, or `DwmGetCompositionTimingInfo` / high-resolution `QueryPerformanceCounter` delta-time):
     - Use high-precision frame pacing (e.g. `timeBeginPeriod(1)` scoped strictly while an animation is active and `timeEndPeriod(1)` immediately when all animations settle, paired with a high-frequency timer or dedicated vsync/waitable-timer wakeup posting a frame tick) so Windows actually delivers `>60fps` frames instead of stalling at the default `15.6ms` system timer tick.
     - **Zero Idle Overhead**: When `MotionEngine` reaches rest (no active animations), stop the frame driver and release `timeEndPeriod(1)` immediately so idle CPU usage remains **0%**.
     - Ensure all tweens/smooth-follows use real `QueryPerformanceCounter` elapsed `dt` so animation durations and damping feel identical across 60Hz, 120Hz, 144Hz, and 240Hz displays.

4. **Verification & Delivery**
   - Add/update unit tests in `seedline-ui` covering animated card expand/collapse height interpolation, segmented status / toggle animation convergence, and refresh-rate / frame-interval calculation (`60Hz` / `120Hz` / `144Hz` / `240Hz` clamping & fallback).
   - Run `cargo test` (all tests pass, 0 warnings) and `cargo build --release` (0 warnings; rotate locked `seedline.exe` to `seedline.prev.exe` if needed).
   - Append one immutable node via `target\release\seedline.exe event add seedline --type feat --summary "<one concise sentence>" --harness "Gemini Web" --session "SeedLine M10"` and append a structured `M10` entry to `DELIVERY.md`. Keep the chat reply brief.
