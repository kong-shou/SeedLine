use std::fs;
use std::path::Path;

use crate::error::{Result, SeedLineError};
use crate::models::ProjectMeta;

pub const README_FILE: &str = "README.md";
pub const AGENT_MAP_FILE: &str = "AGENT_MAP.md";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GeneratedDocs {
    pub readme_created: bool,
    pub agent_map_created: bool,
}

pub fn render_readme(meta: &ProjectMeta) -> String {
    let description = if meta.description.trim().is_empty() {
        "Project tracked with SeedLine."
    } else {
        meta.description.trim()
    };

    let github_line = match &meta.github_url {
        Some(url) => format!("- **Repository**: {url}\n"),
        None => String::new(),
    };

    format!(
        "# {name}\n\n> {description}\n\n## Overview\n\n- **Project ID**: `{id}`\n- **Status**: `{status}`\n- **Created**: `{created_at}`\n{github_line}\n## Getting Started\n\n_Add build, run, and usage instructions as the project takes shape._\n\n## Project Structure\n\n- `README.md` — Human-facing overview and usage guide\n- `AGENT_MAP.md` — AI-onboarding quick lookup map and module constraints\n- `.project-log/events.jsonl` — Append-only immutable SeedLine timeline\n",
        name = meta.name,
        description = description,
        id = meta.id,
        status = meta.status,
        created_at = meta.created_at,
        github_line = github_line,
    )
}

pub fn render_agent_map(meta: &ProjectMeta) -> String {
    let description = if meta.description.trim().is_empty() {
        "Project tracked with SeedLine."
    } else {
        meta.description.trim()
    };

    format!(
        "# {name} — Agent Map\n\n> AI onboarding quick-start map (**NOT** a bug changelog). Update incrementally when features, files, or key entry points change.\n\n## Quick Lookup Table\n\n| Feature / Module | File Path | Key Function / Entry | One-Line Summary |\n| :--- | :--- | :--- | :--- |\n| Project Overview | `README.md` | — | Human-facing overview: {description} |\n| Timeline Event Log | `.project-log/events.jsonl` | append-only JSONL | Immutable branching development history for `{id}` |\n| Metadata Snapshot | `.project-log/meta.json` | JSON snapshot | Synced local mirror of project status and latest maintainer |\n\n## Module Dependencies\n\n- _Document core module boundaries and data flow here as modules are added._\n\n## Engineering Constraints\n\n- Never edit or delete historical lines in `.project-log/events.jsonl`; append a `correction` node referencing `ref_node_id` instead.\n- Keep the Quick Lookup Table above accurate whenever files, features, or function locations change.\n",
        name = meta.name,
        description = description.replace('|', "\\|"),
        id = meta.id,
    )
}

/// Creates `README.md` and `AGENT_MAP.md` if they do not already exist.
/// Existing documentation files are never overwritten.
pub fn ensure_project_docs(project_path: &Path, meta: &ProjectMeta) -> Result<GeneratedDocs> {
    let readme_path = project_path.join(README_FILE);
    let readme_created = if !readme_path.exists() {
        fs::write(&readme_path, render_readme(meta))
            .map_err(|e| SeedLineError::io(&readme_path, e))?;
        true
    } else {
        false
    };

    let agent_map_path = project_path.join(AGENT_MAP_FILE);
    let agent_map_created = if !agent_map_path.exists() {
        fs::write(&agent_map_path, render_agent_map(meta))
            .map_err(|e| SeedLineError::io(&agent_map_path, e))?;
        true
    } else {
        false
    };

    Ok(GeneratedDocs {
        readme_created,
        agent_map_created,
    })
}
