# SeedLine

> 超轻量、本地优先的项目生命线与多 AI Harness 协作追踪器 — 纯 Rust + Win32 + Direct2D/DirectWrite 单文件桌面应用（~2.2 MB，零 WebView2，静止 0% CPU）。

---

## 核心亮点 (`v1.1.1`)

- **单文件极简原生架构**：一个 `seedline.exe` 同时内置 **桌面 UI**、**CLI** 与 **JSON-RPC 2.0 MCP Server**，零 Electron / WebView2、零外部运行时依赖。
- **纳西妲扁平双主题与 60–240Hz 原生高刷动效**：内置 **白草净善**（浅色）与 **幽林夜梦**（深色）双主题、四叶印与须弥藤蔓视差层；高精度 `FramePacer` + `QpcClock` 自动适配当前显示器刷新率（60–240Hz），所有切换开关、状态分段与时间线卡片均带丝滑过渡，静止时完全停表（0% CPU），并自动尊重 Windows 减弱动画设置。
- **四边吸附边缘细条 & 智能防打扰**：默认贴附屏幕边缘仅占数像素，拖拽可吸附四边与多显示器；全屏应用/游戏自动隐藏；展开态支持**点击外部任意区域自动收起**（可在设置开关）。
- **多模式项目排序 & 长按拖拽排序**：支持按 **最近更新 / 最新创建 / 名称 / 节点数 / 自定义** 排序；长按项目卡片 `260ms` 即可拖起浮动卡片，搭配金色插入指示线与边缘自动滚动自由调整顺序并自动持久化。
- **不可变分支生命线（双视图 + 长文本友好）**：以项目内只追加的 `.project-log/events.jsonl` 为单一事实源（OS 级文件锁防并发冲突），提供 **竖排清单**（点击节点平滑展开/收起完整摘要与元数据）与 **横向分支 DAG 节点图**（支持分叉、合并、未合并分支虚线标注、悬停祖先/后代高亮，以及支持滚轮垂直滚动的底部详情面板）。
- **悬停 `README.md` 原生 Markdown 侧边预览**：悬停列表项目卡片达到设定延迟（支持 `0s–8s` 调节，最低 `0ms` 即时弹出）后，在抽屉侧边弹出独立圆角分窗与自然 S 型贝塞尔连线（支持 Mouse-Y 视差跟随、防追逐锁定与左右自动翻转），使用 `pulldown-cmark` + Direct2D/DirectWrite 原生渲染标题层级、粗斜删、行内代码、代码块、列表与任务框、引用块、链接、分割线及 GFM 表格，支持 **Ctrl + 滚轮** 独立滚动。
- **实时联动与外观定制**：文件变更监听实时亮起边缘金点；详情页支持直点 GitHub URL 跳转浏览器、一键复制 `AGENT_MAP.md` 开场提示、分段切换项目状态（维护中 / 已暂停 / 已归档）；设置面板提供 **窗口透明度（45%–100%）** 与 **Windows DWM 背景模糊度** 实时滑块调节。
- **跨 Harness 统一协作**：一套 MCP Server + 通用 Agent Skill，兼容 Claude Code、Codex、Cursor、Antigravity、Gemini CLI 等任意 AI 编程工具。

---

## 快速安装与使用

### 方式一：向导安装包（推荐）

1. 从 Release 下载 `SeedLine-v1.1.1-windows-x64-setup.exe` 并双击运行（默认用户级安装，无需管理员权限）。
2. 向导支持自定义安装目录、桌面快捷方式、加入用户 `PATH`、开机自启以及安装通用 Agent Skill。

### 方式二：便携版（双击即用）

1. 从 Release 下载 `SeedLine-v1.1.1-windows-x64.exe`（可重命名为 `seedline.exe`）。
2. **直接双击运行**：自动隐藏黑框控制台，常驻屏幕右侧边缘细条与系统托盘；点击细条展开抽屉，右键细条或托盘打开快捷菜单。

### 方式三：安装版（PowerShell 安装脚本）

下载并解压 `SeedLine-v1.1.1-windows-x64.zip`，在解压目录打开 PowerShell 执行：

```powershell
# 标准安装（安装到 %LOCALAPPDATA%\Programs\SeedLine\ 并创建开始菜单快捷方式）
powershell -ExecutionPolicy Bypass -File .\install.ps1

# 完整安装（额外创建桌面快捷方式、开机自启、加入用户 PATH、安装通用 Agent Skill）
powershell -ExecutionPolicy Bypass -File .\install.ps1 -DesktopShortcut -Autostart -AddToPath -InstallSkill -Launch
```

**安全卸载**：

```powershell
# 移除程序文件、快捷方式、PATH 与自启项；默认保留 %APPDATA%\SeedLine\registry.json 与各项目 .project-log/
powershell -ExecutionPolicy Bypass -File "$env:LOCALAPPDATA\Programs\SeedLine\uninstall.ps1"

# 如需同时清空 %APPDATA%\SeedLine\ 注册表目录（仍绝不删除任何项目内的 .project-log/）
powershell -ExecutionPolicy Bypass -File "$env:LOCALAPPDATA\Programs\SeedLine\uninstall.ps1" -RemoveData
```

> 也可以在 Windows「已安装的应用」中直接卸载 SeedLine。若希望打包向导式 `.exe` 安装器，可使用仓库内自带的 `installer/SeedLine.iss`（Inno Setup 6）。

### 方式四：从源码构建

需要 Rust 工具链（`cargo` / `rustc`，Windows x64）：

```bash
cargo test
cargo build --release
# 产物位于 target/release/seedline.exe
```

---

## 桌面端快捷操作

| 操作 | 效果 |
| :--- | :--- |
| 点击边缘细条 / 左键托盘图标 | 展开 / 收起项目抽屉 |
| 拖拽边缘细条 | 自由停靠屏幕左 / 右 / 上 / 下四边（支持多显示器） |
| 悬停项目卡片（默认 3 秒，可设 0–8 秒） | 弹出侧边 `README.md` 原生 Markdown 预览分窗与 S 型贝塞尔连线（支持 Mouse-Y 视差跟随） |
| 长按项目卡片 `260ms` 拖拽 | 进入自定义拖拽排序模式（浮动卡片 + 金色插入线 + 边缘自动滚动） |
| 点击竖排清单时间线卡片 | 平滑展开 / 收起完整摘要与节点元数据 |
| 预览打开时按住 `Ctrl` + 滚轮 | 上下滚动 `README.md` 预览内容（不按 `Ctrl` 仍滚动项目列表） |
| 右上角齿轮按钮 / 托盘「外观设置...」 | 调节窗口透明度、DWM 背景模糊度、外部点击自动收起、README 悬停延迟与行数 |
| `Esc` | 依次关闭 README 预览 → 返回项目列表 → 收起抽屉 |

---

## CLI 常用命令

无参数运行 `seedline` 默认启动桌面 UI；所有管理能力也均可经 CLI / `--json` 调用：

```bash
# 查看版本与帮助
seedline --version
seedline --help

# 新建项目（自动生成 README.md、AGENT_MAP.md、.project-log/events.jsonl 并注册）
seedline project create --id my-app --name "My App" --desc "One-line summary" --path "D:\Work\my-app" --harness "CLI" --session "Init"

# 纳管现有本地仓库（保留已有 README.md / AGENT_MAP.md）
seedline project import --path "D:\Work\existing-app" --harness "CLI" --session "Import"

# 追加不可变时间线节点（feat | fix | opt | doc | push | release | correction）
seedline event add my-app --type feat --summary "Implement auth middleware" --harness "Claude Code" --session "Auth Sprint"

# 列出与查看项目详情
seedline project list
seedline project show my-app

# 显式启动 UI（可选直接展开）
seedline ui --expanded
```

---

## 多 Harness MCP + Skill 配置

### 1. 配置内置 MCP Server (`seedline mcp`)

SeedLine 内置 stdio JSON-RPC 2.0 MCP Server，提供 `project_create`、`project_import`、`project_list`、`project_show`、`project_update_path`、`project_set_status`、`event_add`、`github_create_repo` 共 8 个工具（远程建仓强制需要用户明确确认且默认私有）。

在支持 MCP 的客户端（Claude Code / Cursor / Codex / Antigravity / Gemini CLI 等）的 MCP 配置中添加：

```json
{
  "mcpServers": {
    "seedline": {
      "command": "C:\\Users\\<YourUser>\\AppData\\Local\\Programs\\SeedLine\\seedline.exe",
      "args": ["mcp"]
    }
  }
}
```

> 若安装时勾选了 `-AddToPath`，`command` 可直接填写 `"seedline"`。

### 2. 安装通用 Agent Skill (`skills/seedline/`)

- 运行 `install.ps1 -InstallSkill` 会自动将 `skills/seedline/`（含 `SKILL.md` 与 `AGENTS_SNIPPET.md`）复制到本机已检测到的 Agent 技能目录（`~/.claude/skills/seedline`、`~/.codex/skills/seedline`、`~/.cursor/skills/seedline`、`~/.gemini/skills/seedline`、`~/.agents/skills/seedline` 等）。
- 对于不支持 Skill 目录的 Harness，可直接把 `skills/seedline/AGENTS_SNIPPET.md` 的内容追加到项目或全局的 `AGENTS.md` / `CLAUDE.md`。

---

## 数据存储与安全边界

- **全局注册表与 UI 偏好**：`%APPDATA%\SeedLine\registry.json`（可通过 `--registry <FILE>` 或 `SEEDLINE_REGISTRY_PATH` 覆盖）。
- **单项目不可变日志**：`<project>\.project-log\events.jsonl`（严格追加只写）与 `.project-log\meta.json`（状态镜像）。
- **项目文档**：`<project>\README.md` 与 `<project>\AGENT_MAP.md`（AI 快速上手速查表）。

---

## License

MIT
