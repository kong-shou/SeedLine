# Changelog

All notable changes to **SeedLine** are documented in this file.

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
