# SeedLine Agent Instructions Snippet

> Drop the section below into `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`, or `.cursorrules` so any AI coding harness follows the SeedLine workflow consistently.

```markdown
## SeedLine Project Tracking Rules

This workspace uses **SeedLine** (`seedline mcp` tools or `seedline` CLI) to track immutable project history and onboarding maps.

1. **Onboarding**: Read `AGENT_MAP.md` first (starting from its Quick Lookup Table) to locate modules and entry points quickly.
2. **New Project Confirmation**: When the user confirms a new project idea, run `project_create` (generates `README.md`, `AGENT_MAP.md`, and the `init` seed node). Only call `github_create_repo` (`private: true`, `confirmed: true`) after the user explicitly confirms creating a GitHub repository.
3. **Per-Turn Immutable Node**: After every turn that modifies code or project structure, append **one** concise sentence via `event_add` (`feat` | `fix` | `opt` | `doc`) with your current `harness` and `session` label. Use `branch` and `parent_ids` for branches/merges. Never edit or delete `.project-log/events.jsonl`; use `type: "correction"` with `ref_node_id` to correct mistakes.
4. **Documentation Hygiene**:
   - `README.md`: Check each turn; update **only** when features, usage, dependencies, or status meaningfully change.
   - `AGENT_MAP.md`: Keep the **Quick Lookup Table** (`Feature / Module | File Path | Key Function / Entry | One-Line Summary`) at the top and update incrementally when files, features, or key entry points change. Do **not** use `AGENT_MAP.md` as a bug changelog.
5. **Confirmed GitHub Push**: Only push to GitHub after explicit user confirmation, then append a `push` node recording `commit_hash`, `branch`, `remote_url`, and optional `tag`.
```
