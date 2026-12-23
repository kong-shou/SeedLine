# SeedLine — Agent Map

> AI onboarding quick-start map (**NOT** a bug changelog). Update incrementally when features, files, or key entry points change.

## Quick Lookup Table

| Feature / Module | File Path | Key Function / Entry | One-Line Summary |
| :--- | :--- | :--- | :--- |
| Project Overview | `README.md` | — | Human-facing overview of SeedLine |
| Timeline Event Log | `.project-log/events.jsonl` | append-only JSONL | Immutable branching development history for `seedline` |
| Metadata Snapshot | `.project-log/meta.json` | JSON snapshot | Synced local mirror of project status and latest maintainer |
| Core Models & Prefs | `crates/seedline-core/src/models.rs` | `ProjectMeta`, `TimelineEvent`, `UiPreferences` | Data schemas including opacity/blur, outside-click auto-collapse & README preview prefs |
| Immutable Event Store | `crates/seedline-core/src/event_store.rs` | `append_event`, `read_events` | Append-only JSONL writer/reader with RAII OS file locking (`lock.rs`) |
| Registry & Service | `crates/seedline-core/src/{registry.rs,service.rs}` | `RegistryStore`, `SeedLineService` | `%APPDATA%\SeedLine\registry.json` CRUD, status sync & doc templates |
| GitHub CLI Wrapper | `crates/seedline-core/src/github.rs` | `create_github_repo`, `ensure_gh_ready` | Private-by-default `gh` repo creation with auth/availability checks |
| CLI & MCP Server | `crates/seedline-cli/src/{main.rs,mcp.rs}` | `run`, `McpServer::serve_stdio` | No-arg default UI launch, CLI subcommands, and 8-tool JSON-RPC 2.0 MCP |
| Native UI Entry & Loop | `crates/seedline-ui/src/app.rs` | `run`, `main_wnd_proc`, `readme_wnd_proc`, `AppState` | Win32 event loop, outside-click collapse, README hover preview + Ctrl+wheel scroll & settings |
| Direct2D Renderer | `crates/seedline-ui/src/renderer.rs` | `Renderer::render_pill`, `render_drawer`, `render_readme_preview`, `render_readme_connector` | Layered D2D/DirectWrite drawing: list, detail, DAG, scrollable settings & Markdown README popover + connector |
| Native Markdown Parser | `crates/seedline-ui/src/markdown.rs` | `parse_markdown`, `flatten_spans`, `MarkdownDocument` | Lightweight `pulldown-cmark` AST & UTF-16 range flattener for native DirectWrite README typography |
| UI Geometry & Layout | `crates/seedline-ui/src/layout.rs` | `compute_drawer_regions`, `compute_settings_view_layout`, `compute_readme_preview_placement` | DPI-aware pill, drawer, 4-edge snap, scrollable settings & auto-flipping README preview geometry |
| View Model & DAG Engine | `crates/seedline-ui/src/model.rs` | `DagLayout::build`, `load_readme_preview`, `compute_drawer_surface_alphas` | Filtering, cycle-guarded DAG layout, README line truncation, scroll/slider math & prompt formatter |
| Motion Engine | `crates/seedline-ui/src/anim.rs` | `MotionEngine`, `DagGrowthAnim` | On-demand 60–240Hz easing, vine parallax, sliding pills/toggles/sliders, card expand/collapse, DAG growth, README follow & reduced motion |
| OS Integration | `crates/seedline-ui/src/{system.rs,watcher.rs}` | `FramePacer`, `QpcClock`, `OutsideClickHook`, `apply_window_backdrop_blur`, `TrayIcon`, `FileWatcher` | Adaptive 60–240Hz waitable-timer pacer (0% idle), `WH_MOUSE_LL` outside-click hook, DWM blur, tray, fullscreen hide & FS watcher |
| Nahida Dual Theme | `crates/seedline-ui/src/theme.rs` | `ThemePalette::for_mode` | Light (`白草净善`) and Dark (`幽林夜梦`) flat token palettes |
| Installer & Packaging | `installer/{install.ps1,uninstall.ps1,SeedLine.iss}` | PS 5.1 & Inno Setup 6 | Per-user installation, Start Menu/Desktop/PATH/Autostart/Skill setup & safe uninstall |
| Release Notes | `CHANGELOG.md` | — | Version history and release highlights (`v1.1.0`) |

## Module Dependencies

- `seedline-core`: Zero UI dependencies; owns `registry.json`, `.project-log/{events.jsonl,meta.json,.lock}`, `README.md`/`AGENT_MAP.md` templates, and `gh` integration.
- `seedline-ui`: Depends on `seedline-core` + `windows` crate (Win32 / Direct2D / DirectWrite / DWM / Shell); renders native layered windows with 0% idle CPU.
- `seedline-cli`: Binary crate (`seedline.exe`) combining `seedline-core` + `seedline-ui`; no-arg launches UI (detaching standalone console), plus `project`, `event`, `mcp`, and `ui` subcommands.

## Engineering Constraints

- Never edit or delete historical lines in `.project-log/events.jsonl`; append a `correction` node referencing `ref_node_id` instead.
- Keep the Quick Lookup Table above accurate whenever files, features, or function locations change.
