# SeedLine Delivery Log (`DELIVERY.md`)

> **Instructions for the Executing Agent (Web Gemini):**
> - Do NOT dump long progress logs in the browser chat window.
> - After completing each milestone (or encountering a blocker), **append a concise new entry** to this file under `## Delivery Entries`.
> - Read `SPEC.md` and `DESIGN.md` in this folder before starting work.
> - Write all project source code inside `d:\Gemini work\SeedLine\`.

## Entry Format

```markdown
### [YYYY-MM-DD HH:MM] M<N> — <Short Title>
- **Status**: `done` | `partial` | `blocked`
- **Summary**: 2-4 concise bullet points of what was built and verified.
- **Verification**: Exact build/test command run and result (e.g. `cargo test` passed X tests).
- **Files Created / Changed**: Short list of key paths.
- **Notes / Open Issues**: Any blockers, decisions needed, or follow-ups.
```

## Milestone Checklist

- [x] **M1** — Rust workspace, core data layer (`.project-log/events.jsonl` immutable + locking, `registry.json`, `README.md` / `AGENT_MAP.md` templates), CLI, unit tests
- [x] **M2** — Built-in `seedline mcp` stdio server, `gh` private repo helper, universal `skills/seedline/SKILL.md` + `AGENTS_SNIPPET.md`
- [x] **M3** — Native Win32 + Direct2D edge pill bar, drawer UI, Nahida Light/Dark themes, Four-Leaf Sigil, background vine layer, dual timeline views (vertical list + horizontal branching DAG), tray icon, fullscreen auto-hide, file watcher
- [x] **M4** — On-demand 60fps animations from `DESIGN.md` (0% idle CPU), reduced-motion toggle, DPI polish, release build & smoke test

## Delivery Entries

### [2026-12-20 23:49] M1 — Rust Workspace, Core Data Layer & CLI
- **Status**: `done`
- **Summary**:
  - Built Cargo workspace (`crates/seedline-core`, `crates/seedline-cli`) targeting native Rust 2021 with zero warnings.
  - Implemented append-only immutable `.project-log/events.jsonl` store with monotonic `seq`, `parent_ids` branching/merging validation, `branch` tracking, `correction` (`ref_node_id`) validation, `.project-log/meta.json` atomic snapshot, and OS-backed RAII `.project-log/.lock` file locking.
  - Implemented `%APPDATA%\SeedLine\registry.json` (with `SEEDLINE_REGISTRY_PATH` / `--registry` override) storing project address book and `UiPreferences`, plus non-destructive `README.md` and `AGENT_MAP.md` (Quick Lookup Table at top) template generation.
  - Implemented `seedline` CLI (`project create/import/list/show/update-path/set-status`, `event add`, global `--json`/`--registry`, and reserved `mcp` / `ui` subcommand entry points).
- **Verification**: `cargo test` passed 9/9 tests (`seedline-core`: 8 unit tests covering docs templates, import preservation, branching/merge/correction immutability, invalid refs, path/status updates, preferences roundtrip, lock contention & 6-thread concurrent appends; `seedline-cli`: 1 end-to-end CLI integration test). `cargo run --quiet -- --help` verified CLI surface.
- **Files Created / Changed**:
  - `Cargo.toml`, `.gitignore`, `DELIVERY.md`
  - `crates/seedline-core/Cargo.toml`, `crates/seedline-core/src/{lib.rs,error.rs,models.rs,lock.rs,event_store.rs,registry.rs,templates.rs,service.rs,tests.rs}`
  - `crates/seedline-cli/Cargo.toml`, `crates/seedline-cli/src/main.rs`, `crates/seedline-cli/tests/cli_tests.rs`
- **Notes / Open Issues**: `--create-github` / `--private` flags are parsed on `project create` and emit a reminder note until the `gh` wrapper is wired in M2; `seedline mcp` and `seedline ui` return exit code `2` as reserved M2/M3 stubs.

### [2026-12-20 23:59] M2 — Built-in stdio MCP Server, `gh` Private Repo Helper & Universal Skill
- **Status**: `done`
- **Summary**:
  - Implemented `seedline-core::github` (`CommandRunner` abstraction, `check_gh_status`, `ensure_gh_ready`, `create_github_repo` defaulting to `--private` and auto-attaching `--source`/`--remote` when `.git` exists) with actionable errors when `gh` is missing or unauthenticated, plus `SeedLineService::set_project_github_url` and `create_github_repo_for_project` syncing both `registry.json` and `.project-log/meta.json`.
  - Implemented full JSON-RPC 2.0 stdio MCP server in `seedline mcp` (`initialize`, `notifications/initialized`, `ping`, `tools/list`, `tools/call`) exposing all 8 tools (`project_create`, `project_import`, `project_list`, `project_get`, `project_update_path`, `project_set_status`, `event_add`, `github_create_repo`) with explicit `confirmed: true` guard on GitHub creation, and wired `seedline project create --create-github [--private|--public]`.
  - Authored universal agent integration guides `skills/seedline/SKILL.md` and `skills/seedline/AGENTS_SNIPPET.md` codifying project creation, single-sentence immutable per-turn events, on-demand `README.md` updates, incremental `AGENT_MAP.md` Quick Lookup Table maintenance, and user-confirmed `push` logging.
- **Verification**: `cargo test` passed 15/15 tests with 0 warnings (`seedline-core`: 10 unit tests including `gh` missing/unauthenticated and mock private repo creation; `seedline-cli`: 3 MCP protocol/8-tool/confirmation-guard unit tests + 2 CLI integration tests including real `seedline mcp` piped stdio roundtrip). No real GitHub repositories were created.
- **Files Created / Changed**:
  - `crates/seedline-core/src/{github.rs,error.rs,service.rs,lib.rs,tests.rs}`
  - `crates/seedline-cli/Cargo.toml`, `crates/seedline-cli/src/{mcp.rs,main.rs}`, `crates/seedline-cli/tests/cli_tests.rs`
  - `skills/seedline/SKILL.md`, `skills/seedline/AGENTS_SNIPPET.md`, `DELIVERY.md`
- **Notes / Open Issues**: `seedline ui` remains a reserved exit-code-2 stub for M3.

### [2026-12-21 00:05] M3a — Native Win32 + Direct2D/DirectWrite Shell, Edge Pill Bar, Dual Themes & Tray
- **Status**: `done`
- **Summary**:
  - Created `crates/seedline-ui` built purely on native Win32 + Direct2D (`ID2D1DCRenderTarget` + 32-bit premultiplied BGRA DIB + `UpdateLayeredWindow`) + DirectWrite (zero WebView2 / Electron), and wired `seedline ui [--expanded]` in `seedline-cli`.
  - Calibrated Nahida dual theme palettes (`白草净善` Light & `幽林夜梦` Dark) strictly from `DESIGN.md` in `theme.rs`, and implemented DPI-aware, multi-monitor-safe edge pill / drawer / 4-edge snap geometry in `layout.rs`.
  - Rendered collapsed screen-edge rounded pill bar (`5px x 108px` idle, `8px` hover preview, antique gold tip cap) with 4-edge drag & semi-transparent snap preview persisting `dock_edge` and `vertical_position` to `registry.json`, plus expanded drawer shell (`16px` rounded rectangle with crisp `1.5px` antique gold border and no outer-border vines, clipped interior faint Sumeru mandala circular halo + low-opacity flat vine & leaf tendrils, top-left geometric Four-Leaf Sigil emblem, header, and footer).
  - Implemented programmatic Four-Leaf Sigil system tray icon + context menu (toggle drawer, Light/Dark theme switch, 4-edge dock submenu, reduced-motion toggle, HKCU Run autostart toggle, exit) and fullscreen app/game auto-hide via `SHQueryUserNotificationState` + foreground monitor bounds check.
- **Verification**: `cargo test` passed 22/22 tests with 0 warnings (`seedline-core`: 10 tests, `seedline-ui`: 7 theme & geometry/DPI/multi-monitor/snap unit tests, `seedline-cli`: 3 MCP unit tests + 2 CLI integration tests verifying `seedline ui --help`).
- **Files Created / Changed**:
  - `Cargo.toml`, `DELIVERY.md`
  - `crates/seedline-ui/Cargo.toml`, `crates/seedline-ui/src/{lib.rs,theme.rs,layout.rs,system.rs,renderer.rs,app.rs}`
  - `crates/seedline-cli/Cargo.toml`, `crates/seedline-cli/src/main.rs`, `crates/seedline-cli/tests/cli_tests.rs`
- **Notes / Open Issues**: M3 checklist item remains unchecked until M3b completes project list, detail metadata/quick actions, vertical timeline + horizontal branching DAG views, and live file watching.

### [2026-12-21 00:16] M3b — Project List/Detail Views, Dual Timelines (Vertical + Branching DAG) & Live File Watcher
- **Status**: `done`
- **Summary**:
  - Implemented `seedline-ui::model` with status filter (`全部`/`维护中`/`已暂停`/`已归档`), `AGENT_MAP.md` quick-start prompt formatter, new-event detection, and deterministic cycle-guarded horizontal DAG layout engine (`DagLayout`) handling column/row assignment, forks, multi-parent merges, collision avoidance, ancestor/descendant focus paths, and unmerged/abandoned branch detection.
  - Built complete drawer interactive views in `renderer.rs` and `app.rs`: scrollable project list with status badges, node count pills, latest harness/session, timestamps, and empty state; project detail view with back button, metadata card, and three quick actions (Win32 clipboard copy of `AGENT_MAP.md` prompt + 1.5s toast, Shell open project folder, Shell open GitHub URL).
  - Implemented dual timeline switcher sharing `.project-log/events.jsonl`: reverse-chronological **Vertical List (`竖排清单`)** with immutable diamond badges, type colors, `correction` `ref_node_id` callouts, and wheel scrolling; and **Horizontal Branching DAG (`分支节点图`)** with left-to-right rounded rectangle nodes, type-colored borders, antique gold connection ears, moss curves with midpoint gold bead dots, dashed dimmed lines for unmerged branches, wheel/drag panning, hover ancestor/descendant highlighting, and bottom full-detail node inspector.
  - Added kernel event-driven `FileWatcher` (`FindFirstChangeNotificationW` + `WaitForMultipleObjects`, 0% idle CPU) watching `registry.json` and registered `.project-log/` directories; posts `WM_DATA_CHANGED` for live refresh and lights the antique gold indicator dot at the collapsed pill bar tip until expanded.
- **Verification**: `cargo test` passed 27/27 tests with 0 warnings (`seedline-core`: 10 tests, `seedline-ui`: 12 tests including DAG fork/merge/unmerged/cycle/collision, status filter, `AGENT_MAP.md` prompt formatting, new-event detection, theme & layout geometry; `seedline-cli`: 5 tests).
- **Files Created / Changed**:
  - `crates/seedline-ui/Cargo.toml`, `crates/seedline-ui/src/{lib.rs,model.rs,watcher.rs,system.rs,layout.rs,renderer.rs,app.rs}`
  - `DELIVERY.md`
- **Notes / Open Issues**: Ready for M4 on-demand 60fps animations from `DESIGN.md`, reduced-motion enforcement, DPI polish, and release smoke test.

### [2026-12-21 00:26] M4 — On-Demand 60fps Animations, Reduced Motion, DPI Polish & Release Build
- **Status**: `done`
- **Summary**:
  - Built `seedline-ui::anim` (`MotionEngine`, `ScalarTween`, `DagGrowthAnim`, cubic Bezier de Casteljau subdivision) coupled to an on-demand 60fps Win32 `WM_TIMER` (`16ms`) in `app.rs` that starts strictly when an animation is active and kills itself immediately at rest (**0% idle CPU**).
  - Implemented all `DESIGN.md` section 4 motion choreography in `renderer.rs` & `app.rs`: edge pill hover widen (`5px -> 8px`, `140ms ease-out`), 3-cycle new-node gold dot pulse settling to steady glow, `180ms ease-out` dock snap settle; drawer expand (`220ms ease-out` slide + fade + `0.97 -> 1.0` scale) & collapse (`160ms ease-in` reverse slide + fade) with `40ms`-delayed `6px` background vine parallax; Four-Leaf Sigil `45°` hover tilt and `320ms` `360°` refresh spin + gold halo; `180ms ease-out` sliding segmented indicators for both filter bar and timeline view switcher; card hover gold border + `+3px` chevron shift + `90ms` `0.985` press scale; `200ms` List <-> Detail horizontal slide/fade; copy button `✓ 已复制` morph + `1.5s` toast slide-in/fade-out; and signature SeedLine DAG growth (left-to-right `init` cascade within `350ms`, new-node `240ms` edge draw-in + `0.86 -> 1.0` node scale/fade + midpoint gold bead pop, plus hover ancestor/descendant highlight).
  - Wired dual reduced-motion enforcement combining user `prefs.reduced_motion` and Windows `SPI_GETCLIENTAREAANIMATION` (live-refreshed on `WM_SETTINGCHANGE`), snapping all states immediately with zero active timers, plus clean DPI matrix reset/composition across `WM_DPICHANGED`.
- **Verification**:
  - `cargo test` passed 32/32 tests with 0 warnings (`seedline-core`: 10, `seedline-ui`: 17 including 5 new animation/easing/reduced-motion/DAG-cascade/Bezier-snap unit tests, `seedline-cli`: 5).
  - `cargo build --release` succeeded with 0 warnings (`D:\Gemini work\SeedLine\target\release\seedline.exe`, `1,857,536 bytes` / `1.77 MB`).
  - Release smoke test passed against an isolated temp registry: `seedline.exe --help`, `seedline.exe ui --help`, `project create`, `event add`, `project list`, and `project show` all succeeded with exit code `0`.
- **Files Created / Changed**:
  - `crates/seedline-ui/src/{anim.rs,lib.rs,layout.rs,system.rs,renderer.rs,app.rs}`
  - `DELIVERY.md`
- **Notes / Open Issues**: All milestones M1–M4 are complete. Single release binary (`D:\Gemini work\SeedLine\target\release\seedline.exe`, 1.77 MB) bundles CLI, MCP stdio server, and native Win32 + Direct2D/DirectWrite desktop UI with zero external runtime dependencies.

### [2026-12-21 00:35] M4.1 — Double-Click Launch Fix (Default UI Mode & Standalone Console Detach)
- **Status**: `done`
- **Summary**:
  - Updated `seedline` CLI (`crates/seedline-cli/src/main.rs`) so `command` is optional (`Option<Commands>`): launching `seedline.exe` with no arguments now defaults directly into `seedline_ui::run_ui(service, false)` instead of printing usage and exiting with code `2`, while `--help`/`-h` and all subcommands (`project`, `event`, `mcp`, `ui`) remain unchanged.
  - Added `detach_standalone_console()` (`GetConsoleProcessList` + `FreeConsole`) in `crates/seedline-ui/src/system.rs` and invoked it at UI startup (`app::run`): double-clicking `seedline.exe` (sole owner of console, `count == 1`) immediately detaches/hides the black console window, whereas launching from an existing terminal/script (`count >= 2`) keeps normal stdout/stderr attached.
  - Hardened the Win32 message loop (`GetMessageW(...).0 > 0`) to avoid looping on `-1` errors and added unit tests covering no-arg CLI parsing, explicit subcommands/`--help`, and standalone console detach logic.
- **Verification**:
  - `cargo test` passed 35/35 tests with 0 warnings (`seedline-core`: 10, `seedline-ui`: 18, `seedline-cli`: 7).
  - `cargo build --release` succeeded with 0 warnings (`D:\Gemini work\SeedLine\target\release\seedline.exe`, `1,858,048 bytes` / `1.77 MB`).
  - Release no-arg resident smoke test verified `seedline.exe --help` (`exit 0`) and confirmed launching `seedline.exe` with no arguments stays resident without crashing (`HasExited=False` after 1.5s) under both an empty/non-existent temp registry and the default `%APPDATA%\SeedLine\registry.json`.
- **Files Created / Changed**:
  - `crates/seedline-cli/src/main.rs`
  - `crates/seedline-ui/Cargo.toml`, `crates/seedline-ui/src/{system.rs,app.rs}`
  - `DELIVERY.md`
- **Notes / Open Issues**: Ready for direct double-click launch from Explorer as well as terminal/MCP usage.
