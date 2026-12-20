---
name: seedline
description: Manage local-first project lifecycle, immutable branching timelines (.project-log/events.jsonl), README.md, AGENT_MAP.md quick lookup maps, and user-confirmed private GitHub repository creation via SeedLine MCP or CLI.
---

# SeedLine Universal Agent Skill

Use this skill whenever working on a local software project tracked by (or ready to be tracked by) **SeedLine**. Prefer the built-in MCP server (`seedline mcp`) when connected; otherwise use the equivalent `seedline` CLI commands.

## Core Invariants

1. **Strict Immutability**: `.project-log/events.jsonl` is **append-only**. NEVER edit, reorder, or delete existing lines. If a previous node contains an error, append a `correction` node referencing `ref_node_id`.
2. **One Concise Sentence Per Turn**: After any turn that modifies project code, structure, or meaningful docs, append **exactly one** concise event node (`feat`, `fix`, `opt`, or `doc`) summarizing what changed in that turn.
3. **Explicit User Confirmation for Remote GitHub Actions**: NEVER create a GitHub repository or push commits without explicit confirmation from the user in the current conversation. GitHub repositories default to **private** (`--private` / `private: true`).
4. **Keep `AGENT_MAP.md` Clean & Actionable**: `AGENT_MAP.md` is an AI-onboarding quick-start map, **NOT** a bug changelog. It must always begin with the **Quick Lookup Table** and stay accurate when features, files, or key entry points change.

---

## Lifecycle Workflows

### 1. New Project Confirmed (Idea -> Seed)

Trigger when the user confirms starting a new project idea.

1. Confirm the target directory, project slug (`id`), display `name`, and one-line `description`.
2. Initialize the project with SeedLine (automatically creates `README.md`, `AGENT_MAP.md`, `.project-log/events.jsonl` with `init` seed node, `.project-log/meta.json`, and registers the project in `%APPDATA%\SeedLine\registry.json`):
   - **MCP**: call `project_create` with `id`, `name`, `description`, `path`, `harness`, `session`.
   - **CLI**:
     ```bash
     seedline project create --id <id> --name "<name>" --desc "<one-line desc>" --path "<abs_dir>" --harness "<harness>" --session "<session>"
     ```
3. **Optional GitHub repo**: Ask the user if they want to create a **private** GitHub repository now. ONLY after explicit confirmation:
   - **MCP**: call `github_create_repo` with `project_id`, `private: true` (default), `confirmed: true` (or pass `create_github: true, private: true, confirmed: true` to `project_create`).
   - **CLI**:
     ```bash
     seedline project create --id <id> --name "<name>" --desc "<desc>" --path "<abs_dir>" --create-github --private
     ```

### 2. Onboarding an Existing Project

Trigger when entering an existing repository that is not yet registered in SeedLine.

- **MCP**: call `project_import` with `path` (and optional `id`, `name`, `description`, `harness`, `session`).
- **CLI**:
  ```bash
  seedline project import --path "<abs_dir>" --harness "<harness>" --session "<session>"
  ```
- Existing `README.md` / `AGENT_MAP.md` files are preserved. If `AGENT_MAP.md` was freshly generated, populate its Quick Lookup Table with the project's actual modules and entry points.

### 3. Per-Turn Iteration Maintenance (After Code Changes)

At the end of every turn that modifies code or project structure:

1. **Append ONE immutable timeline node**:
   - Choose the single best `type`:
     - `feat` — new feature or capability
     - `fix` — bug fix
     - `opt` — UX, readability, or performance optimization
     - `doc` — documentation or structural update
   - Record your current `harness` name (e.g., `Antigravity`, `Claude Code`, `Codex`, `Cursor`, `Gemini CLI`) and a human-readable `session` label.
   - Use `branch` (default `main`) and `parent_ids` when forking an experimental branch or merging multiple branches.
   - **MCP**: call `event_add`.
   - **CLI**:
     ```bash
     seedline event add <id> --type <feat|fix|opt|doc> --summary "<one concise sentence>" --harness "<harness>" --session "<session>" [--branch <branch>] [--parent <ev_id>]
     ```
2. **Evaluate `README.md` (On-Demand Only)**:
   - Update `README.md` **only** if user-facing features, setup/usage instructions, dependencies, or project status meaningfully changed. Do not churn `README.md` for internal refactors or minor bug fixes.
3. **Incrementally Update `AGENT_MAP.md`**:
   - Update `AGENT_MAP.md` whenever files are added/renamed/removed, features move, or key entry functions change.
   - Keep the **Quick Lookup Table** at the very top:
     ```markdown
     | Feature / Module | File Path | Key Function / Entry | One-Line Summary |
     | :--- | :--- | :--- | :--- |
     ```
   - Never append chronological bug-fix logs to `AGENT_MAP.md`; history belongs strictly in `.project-log/events.jsonl`.

### 4. Confirmed GitHub Push / Release

Trigger ONLY after the user explicitly confirms pushing commits (or tagging a release) to GitHub.

1. Run the Git push / tag command.
2. Retrieve the pushed commit hash, branch name, remote URL, and optional tag.
3. Append a `push` (or `release`) node:
   - **MCP**: call `event_add` with `type: "push"` (or `"release"`), `commit_hash`, `branch`, `remote_url`, and optional `tag`.
   - **CLI**:
     ```bash
     seedline event add <id> --type push --summary "Push <branch> to GitHub: <brief scope>" --harness "<harness>" --session "<session>" --branch "<branch>" --commit "<hash>" --remote-url "<url>" [--tag "<tag>"]
     ```

### 5. Fixing Mistakes in History

If a previously logged node had a typo or wrong summary:
- Append a `correction` node pointing to the original node's ID via `ref_node_id` (`--ref-node <ev_id>`). Never modify `.project-log/events.jsonl` in place.

---

## MCP Server Registration Example

Configure any MCP-capable coding harness to launch `seedline mcp` over stdio:

```json
{
  "mcpServers": {
    "seedline": {
      "command": "seedline",
      "args": ["mcp"]
    }
  }
}
```

Available MCP tools:
- `project_create`
- `project_import`
- `project_list`
- `project_get`
- `project_update_path`
- `project_set_status`
- `event_add`
- `github_create_repo` (defaults to private; requires `confirmed: true`)
