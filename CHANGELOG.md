# Changelog

All notable changes to **SeedLine** are documented in this file.

## [1.1.1] - 2026-12-28

Patch release fixing the collapsed edge pill visual artifact and adding a ready-to-run Windows Inno Setup installer to the release artifacts.

### UI Fix
- **Edge Pill Top Gap Fix**: Removed the solid `10px` gold `tip_cap` overlay inside `Renderer::render_pill` (and unused `PILL_TIP_CAP_LENGTH` / `compute_pill_tip_cap_rect` helpers) so the collapsed edge pill bar renders with clean, continuous green fill and crisp `1px` antique-gold rim while preserving the unread-node gold pulse indicator dot.

### Packaging & Distribution
- Published release artifacts: Windows wizard installer (`SeedLine-v1.1.1-windows-x64-setup.exe`), portable single binary (`SeedLine-v1.1.1-windows-x64.exe`), script bundle (`SeedLine-v1.1.1-windows-x64.zip`), and `SHA256SUMS.txt`.

## [1.1.0] - 2026-12-23

Feature and polish release covering milestones **M7–M10**: project sorting & drag reordering, long-text timeline ergonomics, mouse-parallax README hover previews, smooth control/card animations, and native 60–240Hz high-refresh frame pacing (0% idle CPU).

### Timeline Long-Text Ergonomics (M7)
- **Scrollable DAG Bottom Inspector**: Added vertical mouse-wheel scrolling and a subtle scrollbar to the horizontal branching DAG bottom inspector card so long event summaries and metadata remain fully readable without clipping.
- **Expandable Vertical Timeline Cards**: Vertical timeline event cards now support click-to-expand / click-to-collapse to reveal full multi-line summaries and complete metadata (branch, harness, session, commit hash, tag, reference node).

### Project Sorting & Drag Reorder (M8)
- **Multi-Mode Project Sorting**: Added persistent project list sorting modes (`最近更新`, `最新创建`, `名称`, `节点数`, and `自定义`) stored in `UiPreferences` (`registry.json`).
- **Long-Press Drag Reorder**: Hold a project card for `260ms` to enter drag-to-reorder mode with a floating dragged card, antique-gold insertion indicator line, automatic edge scrolling, and instant persistence to custom order.

### README Side Preview Parallax & Instant Delay (M9–M9.2)
- **Mouse-Y Parallax Follow & S-Curve Connector**: The hover `README.md` side popover now glides smoothly with pointer Y (`0.40` parallax clamped to the active monitor work area) while keeping the README-side Bezier anchor centered on the child popover and tracking the drawer-side anchor for a natural S-curve.
- **Anti-Chase Position Lock**: Automatically freezes popover position during transit grace and while the cursor is inside the preview window so moving into the popover never feels like chasing it.
- **0ms Instant Preview Floor**: Lowered the README hover delay minimum from `500ms` to `0ms` (`0–8000ms`) for zero-wait side previews.

### Smooth Controls, Animated Card Transitions & High-Refresh Engine (M10)
- **Silky Status Switcher & Settings Controls**: Fixed `FileWatcher`-triggered reload snaps on the 3-way project status pill, added animated sliding pill toggle switches (`点击外部自动收起` / `开机自启` / `减弱动画`), and added damped slider transitions with hover/drag emphasis rings.
- **Smooth Vertical Card Expand/Collapse**: Added `200ms` ease-out height interpolation, Direct2D axis-aligned clipping, and progressive metadata/footer cross-fading when expanding or collapsing vertical timeline cards.
- **Adaptive 60–240Hz Native Refresh Driver**: Replaced the fixed `16ms` `WM_TIMER` with an on-demand `FramePacer` + `QpcClock` (`QueryPerformanceCounter`) synced to the active monitor's native refresh rate (`60–240Hz`, live-updated on DPI/display changes) using `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION` while animating and parking completely at rest for **0% idle CPU**.

### Packaging & Distribution
- Updated release artifacts (`SeedLine-v1.1.0-windows-x64.exe`, `SeedLine-v1.1.0-windows-x64.zip`, and `SHA256SUMS.txt`).

## [1.0.0] - 2026-12-21

First official stable release of **SeedLine** — an ultra-lightweight, local-first project timeline and multi-harness AI agent tracker packaged as a single native Windows executable (`~2.2 MB`, zero WebView2, 0% idle CPU).

### Core Engine & CLI
- Implemented `seedline-core` data layer with strict append-only `.project-log/events.jsonl` immutable timeline storage, `.project-log/meta.json` mirror snapshots, and RAII OS-level file locking (`.project-log/.lock`) to prevent concurrent multi-agent corruption.
- Implemented `%APPDATA%\SeedLine\registry.json` project registry and backward-compatible `UiPreferences` schema with clamping/sanitization.
- Added automatic `README.md` and `AGENT_MAP.md` template generation on `project create` and non-destructive onboarding on `project import`.
- Added CLI subcommands (`project`, `event`, `mcp`, `ui`) with `--json` output and `--registry` override; no-argument launch opens the desktop UI directly and detaches standalone Explorer consoles via `FreeConsole()`.

### Multi-Harness MCP & Universal Agent Skill
- Built-in stdio JSON-RPC 2.0 MCP Server (`seedline mcp`) exposing 8 tools: `project_create`, `project_import`, `project_list`, `project_show`, `project_update_path`, `project_set_status`, `event_add`, and `github_create_repo`.
- Added private-by-default GitHub repository creation via `gh` CLI with explicit user-confirmation guard (`confirmed: true`).
- Bundled universal `skills/seedline/SKILL.md` and `skills/seedline/AGENTS_SNIPPET.md` for Claude Code, Codex, Cursor, Antigravity, Gemini CLI, and other coding harnesses.

### Native Win32 + Direct2D/DirectWrite Desktop UI
- **Nahida Flat Dual Themes**: Light (`白草净善`) and Dark (`幽林夜梦`) palettes, Four-Leaf Sigil header refresh badge, and Sumeru botanical background motif layer.
- **Edge Pill Bar & Window Management**: 4-edge docking with drag-snap preview, multi-monitor & per-monitor DPI v2 support, system tray icon & context menu, fullscreen app/game auto-hide, and kernel event-driven live file watcher (`FindFirstChangeNotificationW`).
- **On-Demand 60fps Animations**: Smooth expand/collapse, vine parallax, sliding segmented tabs, card press physics, DAG growth cascade, and dual reduced-motion support (`prefs.reduced_motion` + Windows `SPI_GETCLIENTAREAANIMATION`), stopping all frame timers at rest for 0% idle CPU.
- **Project List & Detail Views**: Status filter tabs (`全部` / `维护中` / `已暂停` / `已归档`), inline detail status switcher synced to `registry.json` & `meta.json`, one-click `AGENT_MAP.md` onboarding prompt copy with toast feedback, local folder open, and DirectWrite-measured clickable GitHub URL text + `GitHub ↗` button.
- **Dual Timeline Views**: Reverse-chronological Vertical List (`竖排清单`) and interactive Horizontal Branching DAG (`分支节点图`) with fork/merge curves, dashed unmerged branches, wheel/drag panning, ancestor/descendant hover focus, and full-detail bottom inspector.
- **Appearance & Interaction Settings**: Scrollable settings panel with live **Window Opacity (45%–100%)** and **Windows DWM Backdrop Blur (`ACCENT_ENABLE_BLURBEHIND`)** sliders, debounced persistence, and global **Outside-Click Auto-Collapse** toggle (`WH_MOUSE_LL`, active only while expanded).
- **Hover `README.md` Native Markdown Side Preview**: Auto-flipping left/right layered popover with smooth Bezier connector, powered by lightweight `pulldown-cmark` + Direct2D/DirectWrite rendering (headings, bold/italic/strikethrough, inline code pills, fenced code blocks, nested lists & task checkboxes, blockquotes, links, dividers, and GFM tables), configurable hover delay (`0.5s–8.0s`) & line limit (`10–200`), and **Ctrl + Mouse Wheel** independent scrolling.

### Packaging & Distribution
- Added Windows PowerShell 5.1-compatible `installer/install.ps1` and `installer/uninstall.ps1` supporting per-user installation, Start Menu & Desktop shortcuts, User PATH registration, Windows Startup, universal Agent Skill installation, and safe uninstallation that preserves user registry and project logs.
- Added reference Inno Setup 6 script (`installer/SeedLine.iss`) for wizard-style `.exe` installer builds.
- Added release artifacts (`SeedLine-v1.0.0-windows-x64.exe`, `SeedLine-v1.0.0-windows-x64.zip`, and `SHA256SUMS.txt`).
