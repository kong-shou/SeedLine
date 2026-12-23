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

### [2026-12-21 01:17] M5 — Clickable GitHub URL, Inline Project Status Switcher & Appearance Settings (Opacity + DWM Blur)
- **Status**: `done`
- **Summary**:
  - **Clickable GitHub URL text**: Made the GitHub URL text row in the project detail metadata card directly clickable (`DrawerHoverTarget::GithubLink`) with pointer cursor, primary-color hover highlight, underline feedback, and browser launch via `ShellExecuteW` (alongside the `GitHub ↗` button); unlinked projects display muted text with standard cursor and toast feedback.
  - **Inline Project Status Switcher**: Added a compact flat segmented control (`维护中` / `已暂停` / `已归档`) with a `180ms ease-out` sliding pill indicator (`MotionEngine::status_pos`) in the project detail view; clicking updates status through `SeedLineService::set_project_status` (syncing both `registry.json` and `.project-log/meta.json`), refreshes list/filter counts live, and shows a confirmation toast.
  - **Appearance Settings (Window Opacity & Backdrop Blur)**: Extended `UiPreferences` in `seedline-core` with backward-compatible `#[serde(default)]` fields `window_opacity` (`0.45..=1.0`, default `0.95`) and `backdrop_blur` (`0.0..=1.0`, default `0.0`) with clamping sanitization; added a header gear icon button and tray menu entry (`外观设置...`) opening a flat Settings panel with draggable **Window Opacity** and **Backdrop Blur** sliders, live layered surface alpha composition (`compute_effective_surface_alpha`), dynamic Windows `SetWindowCompositionAttribute` (`ACCENT_ENABLE_ACRYLICBLURBEHIND` / `ACCENT_ENABLE_BLURBEHIND`) + `DwmSetWindowAttribute(DWMWCP_ROUND)` with graceful fallback to `DwmEnableBlurBehindWindow`, plus `250ms` debounced persistence to `registry.json` (flushed on collapse/exit).
  - Updated `AGENT_MAP.md` Quick Lookup Table and appended immutable node `ev_0003 [feat]` to `seedline`.
- **Verification**:
  - `cargo test` passed 38/38 tests with 0 warnings (`seedline-core`: 11 including backward-compatible `UiPreferences` deserialization & clamping; `seedline-ui`: 20 including status index roundtrip, slider math, effective alpha, `AABBGGRR` accent color encoding, and settings/detail layout bounds; `seedline-cli`: 7).
  - `cargo build --release` succeeded with 0 warnings (`D:\Gemini work\SeedLine\target\release\seedline.exe`, `1,886,720 bytes` / `1.80 MB`; moved aside an active MCP-held `seedline.prev.exe` before linking).
  - Executed `target\release\seedline.exe event add seedline` and `project show seedline` verifying `ev_0003 (#3) [feat]` appended cleanly.
- **Files Created / Changed**:
  - `crates/seedline-core/src/{models.rs,lib.rs,tests.rs}`
  - `crates/seedline-ui/Cargo.toml`, `crates/seedline-ui/src/{layout.rs,model.rs,anim.rs,system.rs,renderer.rs,app.rs}`
  - `AGENT_MAP.md`, `.project-log/{events.jsonl,meta.json}`, `DELIVERY.md`
- **Notes / Open Issues**: Note that a running `seedline.exe mcp` host held the previous binary file, which was safely rotated to `target\release\seedline.prev.exe` so the fresh M5 release binary is active at `target\release\seedline.exe`.

### [2026-12-21 01:33] M5.1 — GitHub Link Text Measurement, Blur+Opacity Compositing Fix & Pure Theme Button Label
- **Status**: `done`
- **Summary**:
  - **Exact GitHub URL underline & hitbox**: Added `Renderer::measure_small_text_width` using DirectWrite `IDWriteTextLayout::GetMetrics()` (`width` / `widthIncludingTrailingWhitespace` clamped to line width) paired with `layout::compute_text_link_rects` and shared `model::format_github_link_text`, trimming both the hover underline and pointer hit region (`+6px` margin) to the actual rendered URL text width.
  - **Blur + Opacity compositing fix**: Switched `apply_window_backdrop_blur` from `ACCENT_ENABLE_ACRYLICBLURBEHIND` (whose built-in luminosity layer overrode low `window_opacity` on `UpdateLayeredWindow`) to `ACCENT_ENABLE_BLURBEHIND` (`3`) + `DWMWCP_ROUND` (with `DwmEnableBlurBehindWindow` fallback), wired `sync_backdrop_blur()` on opacity slider changes, eliminated double-alpha stacking between `body` and `header`/`footer` in `renderer.rs`, and unified all list/detail/timeline/DAG/settings card overlays under `compute_drawer_surface_alphas` so `45%..100%` opacity transitions smoothly both with and without backdrop blur while keeping text crisp.
  - **Pure theme name button**: Changed the top-right theme toggle button label to display only the active theme name with no verb (`白草净善` in Light mode, `幽林夜梦` in Dark mode) and widened `theme_button` to `80.0` DIPs in `layout.rs`.
  - Appended immutable `ev_0004 [fix]` node to `seedline`.
- **Verification**:
  - `cargo test` passed 39/39 tests with 0 warnings (`seedline-core`: 11, `seedline-ui`: 21 including new `text_link_rects_match_measured_width_and_clamp_to_line` and 45%/42%-blur composite alpha assertions, `seedline-cli`: 7).
  - `cargo build --release` succeeded with 0 warnings (`D:\Gemini work\SeedLine\target\release\seedline.exe`, `1,889,280 bytes` / `1.80 MB`).
  - Executed `target\release\seedline.exe event add seedline --type fix` and `project show seedline` verifying `ev_0004 (#4) [fix]` recorded cleanly.
- **Files Created / Changed**:
  - `crates/seedline-ui/src/{layout.rs,model.rs,system.rs,renderer.rs,app.rs}`
  - `.project-log/{events.jsonl,meta.json}`, `DELIVERY.md`
- **Notes / Open Issues**: No structural module changes, so `AGENT_MAP.md` was left unchanged as instructed.

### [2026-12-21 01:52] M6 — Global Outside-Click Auto-Collapse & Hover `README.md` Side Preview Popover
- **Status**: `done`
- **Summary**:
  - **Backward-compatible `UiPreferences` extensions (`seedline-core`)**: Added `#[serde(default)]` fields `auto_collapse_on_outside_click` (default `true`), `readme_preview_delay_ms` (default `3000`, clamped `500..=8000`), and `readme_preview_lines` (default `50`, clamped `10..=200`) with full sanitization and legacy JSON compatibility.
  - **Global outside-click auto-collapse (`system.rs`, `app.rs`, `layout.rs`)**: Added `OutsideClickHook` (`WH_MOUSE_LL`), installed strictly while the drawer is expanded and the toggle is enabled (unhooked immediately on collapse for 0% idle overhead). Clicks outside both the main drawer and visible README preview popover auto-collapse the drawer back to the edge pill bar, while suppressing false triggers during tray context menus, pill drags, slider/DAG drags, tray-icon close clicks, and movement/clicks between the drawer and README popover.
  - **Hover `README.md` side preview popover + Bezier connector (`layout.rs`, `model.rs`, `anim.rs`, `renderer.rs`, `app.rs`)**: Hovering a project card for `readme_preview_delay_ms` opens a dedicated layered rounded popover window (`readme_hwnd`) plus a click-through smooth gold/emerald Bezier curve + anchor-dot connector (`connector_hwnd`) on the left of the drawer (auto-flipping to the right when docked on the left monitor edge or lacking room). Follows active theme, `window_opacity`, and DWM `backdrop_blur`; displays project name, `README.md` & line-count badges, first `readme_preview_lines` lines (with truncation hint or friendly missing-file state), fade+slide transition respecting `reduced_motion`, `240ms` pointer-transit grace period, and **Ctrl + Mouse Wheel** scrolling from either the project card or preview window without scrolling the project list.
  - **Scrollable Settings panel**: Added wheel scrolling and an **交互与 README 悬停预览** card with the `点击外部自动收起` toggle plus `README 悬停延迟 (0.5s – 8.0s)` and `README 预览行数 (10 – 200 行)` flat sliders with debounced persistence.
  - Updated `AGENT_MAP.md` Quick Lookup Table and appended immutable node `ev_0005 [feat]` to `seedline`.
- **Verification**:
  - `cargo test` passed 41/41 tests with 0 warnings (`seedline-core`: 11 including M6 preference defaults, clamping & legacy compatibility; `seedline-ui`: 23 including `readme_preview_flips_sides_for_right_vs_left_dock_and_clamps_to_monitor`, `readme_preview_truncates_lines_handles_missing_and_clamps_scroll`, slider math & outside-window hit checks; `seedline-cli`: 7).
  - `cargo build --release` succeeded with 0 warnings (`D:\Gemini work\SeedLine\target\release\seedline.exe`, `1,939,968 bytes` / `1.85 MB`).
  - Executed `target\release\seedline.exe event add seedline --type feat` and `project show seedline` confirming `ev_0005 (#5) [feat]` recorded cleanly.
- **Files Created / Changed**:
  - `crates/seedline-core/src/{models.rs,lib.rs,tests.rs}`
  - `crates/seedline-ui/src/{layout.rs,model.rs,anim.rs,system.rs,renderer.rs,app.rs}`
  - `AGENT_MAP.md`, `.project-log/{events.jsonl,meta.json}`, `DELIVERY.md`
- **Notes / Open Issues**: Ready for use; all milestones M1–M6 complete with 0 warnings.

### [2026-12-21 02:03] M6.1 — Native Markdown Rendering for `README.md` Hover Preview (`pulldown-cmark` + Direct2D/DirectWrite)
- **Status**: `done`
- **Summary**:
  - **Lightweight `pulldown-cmark` parser (`crates/seedline-ui/src/markdown.rs`)**: Added `pulldown-cmark = { version = "0.12", default-features = false }` (zero HTML renderer / CLI bloat, zero WebView2, zero external runtime dependencies) with `ENABLE_TABLES | ENABLE_STRIKETHROUGH | ENABLE_TASKLISTS`, parsing the first `readme_preview_lines` lines into a structured block/inline AST (`Heading`, `Paragraph`, `CodeBlock`, `BlockQuote`, `ListItem` with bullet/ordered/task markers, `ThematicBreak`, `Table`) plus UTF-16 code-unit range flattening (`flatten_spans`) for DirectWrite. Pre-parsed once inside `load_readme_preview` (`model.rs`) so scroll/animation frames perform zero re-parsing.
  - **Native Direct2D + DirectWrite Markdown typography (`crates/seedline-ui/src/renderer.rs`)**: Rendered all Markdown constructs strictly following Nahida Light (`白草净善`) / Dark (`幽林夜梦`) palettes and panel translucency (`card_overlay_alpha`):
    - `# / ## / ###` headings with font size hierarchy, bold weight, and subtle gold/border bottom rules;
    - **Bold**, *italic*, ~~strikethrough~~ (muted tint), and `[link](url)` primary-color highlight + underline via `IDWriteTextLayout` range attributes & `SetDrawingEffect`;
    - `` `inline code` `` in `Consolas` with exact `HitTestTextRange` rounded-pill backing cards;
    - ```` ```code blocks``` ```` in flat rounded `surface_2` cards with `Consolas` monospace text and optional top-right language tag;
    - `-` / `1.` nested lists and `[x]` / `[ ]` flat checkboxes with custom Direct2D checkmarks;
    - `>` blockquotes with left Dendro-green vertical accent bar and soft translucent tint;
    - `---` dividers with centered antique-gold diamond and GFM tables with tinted header row, alternating row shading, and crisp column/row gridlines.
  - **Unified height measurement & scrolling**: Shared `layout_or_draw_md_blocks` / `measure_readme_markdown_height` between `renderer.rs` and `app.rs::scroll_readme` so **Ctrl + Mouse Wheel** scrolling, scrollbar thumb sizing, truncation hints, and empty states remain 100% accurate.
  - Updated `AGENT_MAP.md` Quick Lookup Table with `crates/seedline-ui/src/markdown.rs` and appended immutable `ev_0006 [feat]` node to `seedline`.
- **Verification**:
  - `cargo test` passed 44/44 tests with 0 warnings (`seedline-core`: 11, `seedline-ui`: 26 including 3 new `markdown::tests` covering headings/inline styles/UTF-16 ranges, lists/tasklists/blockquotes/code blocks/GFM tables, and truncated unclosed code fences; `seedline-cli`: 7).
  - `cargo build --release` succeeded with 0 warnings (`D:\Gemini work\SeedLine\target\release\seedline.exe`, `2,294,784 bytes` / `2.19 MB`).
  - Executed `target\release\seedline.exe event add seedline --type feat` and `project show seedline` confirming `ev_0006 (#6) [feat]` recorded cleanly.
- **Files Created / Changed**:
  - `crates/seedline-ui/Cargo.toml`, `crates/seedline-ui/src/{lib.rs,markdown.rs,model.rs,renderer.rs,app.rs}`, `Cargo.lock`
  - `AGENT_MAP.md`, `.project-log/{events.jsonl,meta.json}`, `DELIVERY.md`
- **Notes / Open Issues**: Single release binary (`2.19 MB`) now natively renders Markdown in the `README.md` side preview window with zero WebView2 overhead.

### [2026-12-21 02:18] R1.0 — SeedLine `v1.0.0` Release Preparation & Packaging
- **Status**: `done`
- **Summary**:
  - **Version bump**: Updated workspace `Cargo.toml` (`version = "1.0.0"`), updating all workspace crates (`seedline-core`, `seedline-ui`, `seedline-cli`) and `Cargo.lock` so `seedline.exe --version` outputs `seedline 1.0.0`.
  - **Installer / Uninstaller & Reference Inno Setup Script**:
    - Created Windows PowerShell 5.1-compatible `installer/install.ps1` installing `seedline.exe`, companion docs, `uninstall.ps1`, and bundled `skills/seedline/` to `%LOCALAPPDATA%\Programs\SeedLine\`, creating the Start Menu shortcut, registering a per-user Windows Installed Apps entry, and supporting `-DesktopShortcut`, `-Autostart`, `-AddToPath`, `-InstallSkill`, `-NoStartMenu`, and `-Launch`.
    - Created Windows PowerShell 5.1-compatible `installer/uninstall.ps1` cleanly removing program binaries, Start Menu & Desktop shortcuts, User `PATH` entry, Windows Startup key, and Installed Apps entry while **preserving** `%APPDATA%\SeedLine\registry.json` and all user project `.project-log/` timelines by default (with explicit `-RemoveData` / `-RemoveSkills` opt-ins).
    - Created reference Inno Setup 6 script `installer/SeedLine.iss` for building wizard-style `.exe` installers on CI or machines with `ISCC.exe`.
  - **Documentation**: Rewrote `README.md` and created `CHANGELOG.md` documenting `v1.0.0` highlights, portable & PowerShell installer usage, desktop shortcuts, CLI commands, and multi-harness MCP (`seedline mcp`) + Universal Skill (`skills/seedline/`) configuration; added `/dist` to `.gitignore` and updated `AGENT_MAP.md` Quick Lookup Table.
  - **Release Artifacts (`D:\Gemini work\SeedLine\dist\`)**:
    - `SeedLine-v1.0.0-windows-x64.exe` (`2,294,784 bytes` / `2.19 MB`, SHA256: `f6bc8d9b3038554e152f6cc1149894c817e01a00f6d9389bfd111e36dce1102c`)
    - `SeedLine-v1.0.0-windows-x64.zip` (`872,252 bytes` / `0.83 MB`, SHA256: `d1dbf78b3712f4d6e77719b1970a93a0c5af68a03064418c14232760a3c99845`) containing `seedline.exe`, `install.ps1`, `uninstall.ps1`, `README.md`, `CHANGELOG.md`, and `skills/seedline/{SKILL.md,AGENTS_SNIPPET.md}`
    - `SHA256SUMS.txt` (`198 bytes`)
- **Verification**:
  - PowerShell 5.1 AST parser validated `installer/install.ps1` and `installer/uninstall.ps1` with 0 syntax errors.
  - `cargo test` passed 44/44 tests with 0 warnings (`seedline-core`: 11, `seedline-ui`: 26, `seedline-cli`: 7).
  - `cargo build --release` succeeded with 0 warnings; `target\release\seedline.exe --version` verified as `seedline 1.0.0`.
  - Verified all `dist\` artifact sizes, `SHA256SUMS.txt` contents, and every entry inside `SeedLine-v1.0.0-windows-x64.zip`.
- **Files Created / Changed**:
  - `Cargo.toml`, `Cargo.lock`, `.gitignore`, `README.md`, `CHANGELOG.md`, `AGENT_MAP.md`, `DELIVERY.md`
  - `installer/{install.ps1,uninstall.ps1,SeedLine.iss}`
  - `dist/{SeedLine-v1.0.0-windows-x64.exe,SeedLine-v1.0.0-windows-x64.zip,SHA256SUMS.txt}` (git-ignored)
- **Notes / Open Issues**: No `git push` or GitHub Release has been executed yet; standing by for final acceptance before tagging and publishing `v1.0.0`.

### [2026-12-21 14:02] M7 — Scrollable DAG Inspector Summary & Expandable Vertical Timeline Cards
- **Status**: `done`
- **Summary**:
  - **Scrollable DAG Bottom Inspector Summary (`layout.rs`, `model.rs`, `renderer.rs`, `app.rs`)**: Added `compute_dag_inspector_summary_rect` and unified `clamp_vertical_scroll` helper. When the cursor is over the bottom inspector card in Branch DAG view, vertical mouse-wheel events scroll the summary text instead of panning the DAG canvas; added Direct2D axis-aligned clipping, a slim antique-gold scrollbar indicator on overflow, and automatic scroll reset to `0.0` when switching selected nodes, reloading a different selection, or leaving project detail.
  - **Expandable / Collapsible Vertical Timeline Event Cards (`layout.rs`, `model.rs`, `renderer.rs`, `app.rs`)**: Tracked per-node expansion in `expanded_event_ids: HashSet<String>` (`toggle_expanded_event`). Collapsed cards keep the compact `82.0` DIP height and display a subtle `展开` hint when DirectWrite measures summary text overflow (`is_event_summary_truncated`). Clicking a card expands it to full wrapped summary height plus wrapped full metadata (`format_expanded_event_meta`: full `parent_ids`, `harness / session`, `ref_node_id`, full `commit_hash`, `tag`) and a `收起` hint; clicking again collapses it. Hovering switches the cursor to hand and highlights the border; `compute_vertical_timeline_metrics` and `compute_variable_event_card_rects` keep rendering, hit-testing, and scroll clamping synchronized.
  - Appended immutable `ev_0008 [feat]` node to `seedline` (no module structure changes, so `AGENT_MAP.md` was left unchanged).
- **Verification**:
  - `cargo test` passed 46/46 tests with 0 warnings (`seedline-core`: 11, `seedline-ui`: 28 including new `variable_event_cards_and_dag_inspector_viewport_compute_cleanly` and `dag_inspector_scroll_clamping_and_vertical_list_expand_toggle`, `seedline-cli`: 7).
  - `cargo build --release` succeeded with 0 warnings (`D:\Gemini work\SeedLine\target\release\seedline.exe`, `2,313,216 bytes` / `2.21 MB`).
  - Executed `target\release\seedline.exe event add seedline --type feat` and `project show seedline` confirming `ev_0008 (#8) [feat]` recorded cleanly.
- **Files Created / Changed**:
  - `crates/seedline-ui/src/{layout.rs,model.rs,renderer.rs,app.rs}`
  - `.project-log/{events.jsonl,meta.json}`, `DELIVERY.md`
- **Notes / Open Issues**: Note that `dist\` still holds the `v1.0.0` release artifacts; re-package `dist\` if cutting `v1.0.1` / updating release binaries with M7.

### [2026-12-21 14:25] M8 — Project List Multi-Mode Sorting & Long-Press Drag-to-Reorder
- **Status**: `done`
- **Summary**:
  - **Core Sort Mode & Custom Order Persistence (`seedline-core/src/{models.rs,lib.rs,tests.rs}`)**: Added `ProjectSortMode` (`UpdatedAt` / `CreatedAt` / `Name` / `EventCount` / `Custom`), `compare_iso_timestamps` (RFC3339 comparison with lexical fallback), and backward-compatible `#[serde(default)]` fields `project_sort_mode`, `project_sort_desc`, and `custom_project_order` on `UiPreferences` (deduplicating and trimming blank IDs on save).
  - **Sort Bar Layout, Deterministic Sorting & Filtered Reorder (`seedline-ui/src/{layout.rs,model.rs}`)**: Extended `ListViewLayout` with a compact `sort_bar`, `sort_mode_button`, and `sort_dir_button`; added `compute_drag_insert_index`, `compute_drag_insert_y`, `filter_and_sort_projects`, and `apply_filtered_reorder` (merging reordered visible items back into their matching slots while preserving hidden items under active status filters).
  - **Sort Controls & Drag-and-Drop Visuals (`seedline-ui/src/{renderer.rs,app.rs}`)**: Rendered the compact sort bar (`共 N 项 · 长按卡片拖拽排序` + mode cycle chip + direction chip), subtle 2×3 dot grip on each project card, dashed placeholder box at the source slot, glowing antique-gold insertion bar with endpoint diamonds, and elevated floating dragged card. Wired `260ms` long-press hold timer (`LIST_DRAG_HOLD_TIMER_ID`), edge auto-scroll timer (`LIST_DRAG_SCROLL_TIMER_ID`), `IDC_SIZENS` drag cursor, `Esc` cancel, `list_drag_just_finished` guard preventing accidental detail open on drop, and outside-click collapse suppression during active drags.
  - Appended immutable `ev_0009 [feat]` node to `seedline`.
- **Verification**:
  - `cargo test` passed 48/48 tests with 0 warnings (`seedline-core`: 11 including sort mode/custom order roundtrip, sanitization & legacy compatibility; `seedline-ui`: 30 including new `list_sort_bar_and_drag_insert_geometry_stay_consistent` and `project_sorting_modes_and_filtered_custom_reorder_work_cleanly`; `seedline-cli`: 7).
  - `cargo build --release` succeeded with 0 warnings (`D:\Gemini work\SeedLine\target\release\seedline.exe`, `2,379,776 bytes` / `2.27 MB`).
  - Executed `target\release\seedline.exe event add seedline --type feat` and `project show seedline` confirming `ev_0009 (#9) [feat]` recorded cleanly.
- **Files Created / Changed**:
  - `crates/seedline-core/src/{models.rs,lib.rs,tests.rs}`
  - `crates/seedline-ui/src/{layout.rs,model.rs,renderer.rs,app.rs}`
  - `.project-log/{events.jsonl,meta.json}`, `DELIVERY.md`
- **Notes / Open Issues**: No new modules/files were added, so `AGENT_MAP.md` was left unchanged. `dist\` still holds the `v1.0.0` release artifacts; re-package when cutting a new release.

### [2026-12-22 01:51] M9 — README Hover Preview Mouse-Y Follow, S-Curve Bezier Connector & 0ms Delay Floor
- **Status**: `done`
- **Summary**:
  - **Mouse-Y Parallax Follow & True S-Curve Bezier Connector (`layout.rs`, `anim.rs`, `renderer.rs`, `app.rs`)**: Replaced identical-Y anchor clamping with parallax vertical tracking (`README_PARALLAX_FACTOR = 0.40`, `build_readme_preview_placement`) strictly clamped inside the active monitor work area, anchoring the README side at the popover midpoint and the drawer side at pointer Y across a `30 DIP` gap (`README_CONNECTOR_OVERLAP = 8.0`, `README_CONNECTOR_PAD_V = 18.0`). Dynamically sized `connector_hwnd` encloses the full `0.55`-control-point S-curve, midpoint antique-gold bead, and endpoint dots without clipping while preserving left/right dock auto-flipping and DPI scaling.
  - **Smooth On-Demand Motion & Anti-Chase Lock (`anim.rs`, `app.rs`)**: Added exponentially damped `SmoothFollow` (`readme_card_top`, `readme_drawer_anchor_y`) driven by the existing on-demand 60fps timer (snaps to rest for 0% idle CPU, snaps immediately under `reduced_motion` / OS reduced motion). Locked popover and connector coordinates via `freeze_readme_position()` during transit close-grace and while the pointer is inside `readme_hwnd` so the window never drifts away during pointer transit or `Ctrl + Mouse Wheel` scrolling.
  - **0ms Instant README Preview Delay Floor (`seedline-core/src/models.rs`, `model.rs`, `renderer.rs`, `app.rs`)**: Lowered `MIN_README_PREVIEW_DELAY_MS` from `500` to `0` (`0..=8000`, default `3000`, backward-compatible), updated the Settings slider and label (`0.0s – 8.0s`, displaying `0.0s (即时)` at `0`), and wired `0ms` instant open + seamless card-to-card content glide while suppressing triggers during list drag-to-reorder, `400ms` post-drop cooldown, and drawer collapse.
  - Appended immutable `ev_0010 [feat]` node to `seedline`.
- **Verification**:
  - `cargo test` passed 50/50 tests with 0 warnings (`seedline-core`: 11 including `0ms` persistence & upper-bound clamping; `seedline-ui`: 32 including new `readme_preview_follows_mouse_y_with_parallax_and_non_degenerate_s_curve`, `readme_smooth_follow_settles_to_idle_and_respects_reduced_motion_and_freeze`, and `0ms` delay slider/label assertions; `seedline-cli`: 7).
  - `cargo build --release` succeeded with 0 warnings (`D:\Gemini work\SeedLine\target\release\seedline.exe`, `2,384,384 bytes` / `2.27 MB`; rotated locked previous binary to `target\release\seedline.prev.exe` before linking).
  - Executed `target\release\seedline.exe event add seedline --type feat` and `project show seedline` confirming `ev_0010 (#10) [feat]` recorded cleanly.
- **Files Created / Changed**:
  - `crates/seedline-core/src/{models.rs,tests.rs}`
  - `crates/seedline-ui/src/{layout.rs,anim.rs,model.rs,renderer.rs,app.rs}`
  - `.project-log/{events.jsonl,meta.json}`, `DELIVERY.md`
- **Notes / Open Issues**: No new modules/files were added, so `AGENT_MAP.md` was left unchanged. Previous running binary was safely rotated to `target\release\seedline.prev.exe`; `dist\` still holds `v1.0.0` release artifacts until a new release is cut.

### [2026-12-22 01:59] M9.1 — Swap Movable Bezier Endpoint (Pin Drawer Card Center, Move README Child Endpoint with Mouse Y)
- **Status**: `done`
- **Summary**:
  - **Fixed Main-Window Card-Center Anchor (`layout.rs`, `app.rs`)**: Added `AppState::hovered_card_center_y_screen` and `readme_pinned_drawer_anchor_y` to pin the drawer-side Bezier anchor strictly to the hovered project card's vertical center (clamped inside the drawer viewport) instead of tracking raw mouse Y; switching cards updates the pinned center immediately.
  - **Mouse-Y Driven README Child Window & Child-Side Endpoint (`layout.rs`, `anim.rs`, `app.rs`)**: Updated `compute_readme_preview_placement` / `build_readme_preview_placement` (`README_PARALLAX_FACTOR = 0.45`, `README_ANCHOR_FOLLOW_FACTOR = 0.75`) and replaced `MotionEngine::readme_drawer_anchor_y` with `readme_card_anchor_y` so both the README child popover vertical position (`readme_card_top`) and its child-side connector endpoint (`card_anchor_y_screen`, clamped within the child window's safe vertical range) glide smoothly with mouse Y against the fixed drawer dot, producing a clear S-curve even when moving within a single card.
  - **Anti-Chase Lock Preserved (`anim.rs`, `app.rs`)**: Kept `freeze_readme_position()` active during close-grace transit and while the pointer is inside `readme_hwnd`, ensuring 0% idle CPU at rest and instant snapping under `reduced_motion`.
  - Appended immutable `ev_0011 [fix]` node to `seedline`.
- **Verification**:
  - `cargo test` passed 50/50 tests with 0 warnings (`seedline-core`: 11; `seedline-ui`: 32 including updated `readme_preview_pins_drawer_anchor_to_card_center_while_child_follows_mouse_y` and `readme_smooth_follow_settles_to_idle_and_respects_reduced_motion_and_freeze`; `seedline-cli`: 7).
  - `cargo build --release` succeeded with 0 warnings (`D:\Gemini work\SeedLine\target\release\seedline.exe`, `2,385,920 bytes` / `2.28 MB`; rotated locked previous binary to `target\release\seedline.prev.exe` before linking).
  - Executed `target\release\seedline.exe event add seedline --type fix` and `project show seedline` confirming `ev_0011 (#11) [fix]` recorded cleanly.
- **Files Created / Changed**:
  - `crates/seedline-ui/src/{layout.rs,anim.rs,app.rs}`
  - `.project-log/{events.jsonl,meta.json}`, `DELIVERY.md`
- **Notes / Open Issues**: No new modules/files were added, so `AGENT_MAP.md` was left unchanged. Previous running binary was rotated to `target\release\seedline.prev.exe`.

### [2026-12-22 02:03] M9.2 — Restore M9 Bezier Endpoint & 0.40 Parallax Behavior
- **Status**: `done`
- **Summary**:
  - **Restored M9 Endpoint & Parallax Feel (`layout.rs`, `anim.rs`, `app.rs`)**: Reverted the M9.1 endpoint swap back to M9's preferred visual feel—drawer-side Bezier anchor (`drawer_anchor_y`) smoothly tracks pointer Y via `MotionEngine::readme_drawer_anchor_y`, README child window (`readme_card_top`) follows pointer Y with `README_PARALLAX_FACTOR = 0.40` clamped inside the active monitor work area, and the README-side Bezier anchor stays pinned at the child window's vertical midpoint (`card_rect.top + card_h / 2`).
  - **Preserved M9 Features**: Retained the `0ms` instant preview delay floor (`0..=8000` in `seedline-core` and Settings UI), `freeze_readme_position()` anti-chase position lock during transit grace and inside `readme_hwnd`, and on-demand 60fps / `reduced_motion` handling (0% idle CPU at rest).
  - Appended immutable `ev_0012 [opt]` node to `seedline`.
- **Verification**:
  - `cargo test` passed 50/50 tests with 0 warnings (`seedline-core`: 11; `seedline-ui`: 32 including `readme_preview_follows_mouse_y_with_parallax_and_non_degenerate_s_curve` asserting child-midpoint anchoring and `readme_smooth_follow_settles_to_idle_and_respects_reduced_motion_and_freeze`; `seedline-cli`: 7).
  - `cargo build --release` succeeded with 0 warnings (`D:\Gemini work\SeedLine\target\release\seedline.exe`, `2,384,384 bytes` / `2.27 MB`).
  - Executed `target\release\seedline.exe event add seedline --type opt` and `project show seedline` confirming `ev_0012 (#12) [opt]` recorded cleanly.
- **Files Created / Changed**:
  - `crates/seedline-ui/src/{layout.rs,anim.rs,app.rs}`
  - `.project-log/{events.jsonl,meta.json}`, `DELIVERY.md`
- **Notes / Open Issues**: No new modules/files were added, so `AGENT_MAP.md` was left unchanged. `dist\` still holds `v1.0.0` release artifacts until a new release is cut.

### [2026-12-22 11:08] M10 — Smooth Status/Settings Controls, Animated Timeline Card Expand/Collapse & Adaptive High-Refresh Frame Driver
- **Status**: `done`
- **Summary**:
  - **Smooth 3-Option Status Control & Settings Toggles/Sliders (`anim.rs`, `layout.rs`, `renderer.rs`, `app.rs`)**: Fixed the `FileWatcher`-triggered reload snap on `MotionEngine::status_pos` (guarding active transitions targeting the same status while animating external updates over `200ms` ease-out) and smoothly interpolated segmented pill fill, border, and active/inactive tab text colors. Added animated pill toggle switches (`draw_toggle_row`, `200ms` ease-out sliding thumb + track color blend) for `点击外部自动收起`, `开机自启`, and `减弱动画`, plus damped slider thumb/track transitions (`SmoothFollow`) and hover/drag thumb emphasis rings across all 4 sliders—snapping immediately under `reduced_motion`.
  - **Animated Vertical Timeline Card Expand/Collapse (`anim.rs`, `layout.rs`, `renderer.rs`, `app.rs`)**: Added per-event `event_expand_tweens` (`200ms` ease-out) and `compute_event_card_height_animated`, smoothly interpolating card height and pushing subsequent cards in real time while keeping `clamp_detail_scrolls` synchronized on each frame. Added per-card Direct2D clipping (`PushAxisAlignedClip`), progressive divider/metadata alpha reveal (`format_expanded_event_meta`), and smooth collapsed/expanded footer cross-fading.
  - **Adaptive High-Refresh Frame Driver (`Cargo.toml`, `system.rs`, `app.rs`)**: Replaced the hardcoded `16ms` `WM_TIMER` with an on-demand `FramePacer` + `QpcClock` (`QueryPerformanceCounter` delta-time) driven by native monitor refresh rate (`monitor_refresh_rate_hz_for_window` via `EnumDisplaySettingsW` / `DwmGetCompositionTimingInfo` fallback, clamped `60..=240` Hz, live-updated on `WM_DPICHANGED` / `WM_DISPLAYCHANGE`). Acquires `timeBeginPeriod(1)` and paces frames via `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION` strictly while animations are active, then parks on a kernel `Condvar` and calls `timeEndPeriod(1)` immediately at rest (**0% idle CPU**).
  - Appended immutable `ev_0013 [feat]` node to `seedline`.
- **Verification**:
  - `cargo test` passed 53/53 tests with 0 warnings (`seedline-core`: 11; `seedline-ui`: 35 including new `status_toggle_and_slider_animations_converge_and_respect_reduced_motion`, `timeline_card_expand_and_collapse_animation_interpolates_and_settles_to_idle`, `refresh_rate_clamping_and_frame_intervals_cover_60_to_240hz`, and animated height assertions in `variable_event_cards_and_dag_inspector_viewport_compute_cleanly`; `seedline-cli`: 7).
  - `cargo build --release` succeeded with 0 warnings (`D:\Gemini work\SeedLine\target\release\seedline.exe`, `2,416,640 bytes` / `2.30 MB`; rotated locked previous binary to `target\release\seedline.prev.exe` before linking).
  - Executed `target\release\seedline.exe event add seedline --type feat` and `project show seedline` confirming `ev_0013 (#13) [feat]` recorded cleanly.
- **Files Created / Changed**:
  - `crates/seedline-ui/Cargo.toml`
  - `crates/seedline-ui/src/{system.rs,layout.rs,anim.rs,renderer.rs,app.rs}`
  - `.project-log/{events.jsonl,meta.json}`, `DELIVERY.md`
- **Notes / Open Issues**: No new modules/files were added, so `AGENT_MAP.md` was left unchanged. Previous running binary was rotated to `target\release\seedline.prev.exe`; `dist\` still holds `v1.0.0` artifacts until a new release is cut.
