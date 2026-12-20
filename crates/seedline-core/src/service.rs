use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Result, SeedLineError};
use crate::event_store::{
    append_event, events_file_path, read_events, read_meta_snapshot, write_meta_snapshot,
    NewEventInput, DEFAULT_BRANCH,
};
use crate::github::{
    create_github_repo, CommandRunner, CreateGitHubRepoInput, CreateGitHubRepoOutput,
};
use crate::models::{now_iso8601, EventType, ProjectMeta, ProjectStatus, TimelineEvent, UiPreferences};
use crate::registry::RegistryStore;
use crate::templates::{ensure_project_docs, GeneratedDocs};

pub const DEFAULT_HARNESS: &str = "CLI";
pub const DEFAULT_INIT_SESSION: &str = "Project Init";
pub const DEFAULT_IMPORT_SESSION: &str = "Project Import";

#[derive(Debug, Clone)]
pub struct CreateProjectInput {
    pub id: String,
    pub name: String,
    pub description: String,
    pub path: PathBuf,
    pub github_url: Option<String>,
    pub harness: Option<String>,
    pub session: Option<String>,
    pub session_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateProjectOutput {
    pub project: ProjectMeta,
    pub init_event: TimelineEvent,
    pub readme_created: bool,
    pub agent_map_created: bool,
}

#[derive(Debug, Clone)]
pub struct ImportProjectInput {
    pub path: PathBuf,
    pub id: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub github_url: Option<String>,
    pub harness: Option<String>,
    pub session: Option<String>,
    pub session_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportProjectOutput {
    pub project: ProjectMeta,
    pub import_event: TimelineEvent,
    pub existing_event_count: usize,
    pub readme_created: bool,
    pub agent_map_created: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectSummary {
    pub project: ProjectMeta,
    pub path_exists: bool,
    pub event_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectDetail {
    pub project: ProjectMeta,
    pub path_exists: bool,
    pub events: Vec<TimelineEvent>,
}

#[derive(Debug, Clone)]
pub struct SeedLineService {
    registry: RegistryStore,
}

impl SeedLineService {
    pub fn new(registry: RegistryStore) -> Self {
        Self { registry }
    }

    pub fn open_default() -> Result<Self> {
        Ok(Self::new(RegistryStore::default_store()?))
    }

    pub fn registry_store(&self) -> &RegistryStore {
        &self.registry
    }

    pub fn create_project(&self, input: CreateProjectInput) -> Result<CreateProjectOutput> {
        let id = input.id.trim().to_string();
        validate_project_id(&id)?;

        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err(SeedLineError::InvalidInput(
                "project name cannot be empty".into(),
            ));
        }

        let description = input.description.trim().to_string();
        if description.is_empty() {
            return Err(SeedLineError::InvalidInput(
                "project description cannot be empty".into(),
            ));
        }

        if input.path.exists() && !input.path.is_dir() {
            return Err(SeedLineError::PathNotDirectory(input.path));
        }

        fs::create_dir_all(&input.path).map_err(|e| SeedLineError::io(&input.path, e))?;
        let normalized_path = normalize_existing_dir(&input.path)?;
        let path_str = normalized_path.to_string_lossy().to_string();

        // Fail fast if registry already has this ID or path, or if an existing event log is present.
        {
            let existing_reg = self.registry.load()?;
            ensure_unique_id_and_path(&existing_reg.projects, &id, &path_str, None)?;
        }

        if events_file_path(&normalized_path).exists() && !read_events(&normalized_path)?.is_empty()
        {
            return Err(SeedLineError::InvalidInput(format!(
                "directory '{}' already contains a non-empty .project-log/events.jsonl; use 'project import' instead",
                normalized_path.display()
            )));
        }

        let harness = normalize_or_default(input.harness, DEFAULT_HARNESS);
        let session = normalize_or_default(input.session, DEFAULT_INIT_SESSION);
        let session_id = normalize_optional(input.session_id);
        let github_url = normalize_optional(input.github_url);

        let init_event = append_event(
            &normalized_path,
            NewEventInput {
                event_type: EventType::Init,
                summary: format!("初始化项目：{description}"),
                branch: Some(DEFAULT_BRANCH.to_string()),
                parent_ids: Some(Vec::new()),
                harness: harness.clone(),
                session: session.clone(),
                session_id: session_id.clone(),
                commit_hash: None,
                remote_url: github_url.clone(),
                tag: None,
                ref_node_id: None,
            },
        )?;

        let meta = ProjectMeta {
            id: id.clone(),
            name,
            description,
            path: path_str.clone(),
            github_url,
            created_at: init_event.ts.clone(),
            status: ProjectStatus::Active,
            updated_at: init_event.ts.clone(),
            last_harness: harness,
            last_session: session,
            last_session_id: session_id,
        };

        let GeneratedDocs {
            readme_created,
            agent_map_created,
        } = ensure_project_docs(&normalized_path, &meta)?;

        write_meta_snapshot(&normalized_path, &meta)?;

        self.registry.update(|reg| {
            ensure_unique_id_and_path(&reg.projects, &id, &path_str, None)?;
            reg.projects.push(meta.clone());
            Ok(())
        })?;

        Ok(CreateProjectOutput {
            project: meta,
            init_event,
            readme_created,
            agent_map_created,
        })
    }

    pub fn import_project(&self, input: ImportProjectInput) -> Result<ImportProjectOutput> {
        let normalized_path = normalize_existing_dir(&input.path)?;
        let path_str = normalized_path.to_string_lossy().to_string();

        let existing_meta = read_meta_snapshot(&normalized_path)?;
        let dir_name = normalized_path
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("project")
            .to_string();

        let id = match normalize_optional(input.id) {
            Some(explicit) => explicit,
            None => match existing_meta.as_ref().map(|m| m.id.clone()) {
                Some(meta_id) if !meta_id.trim().is_empty() => meta_id,
                _ => slugify_id(&dir_name),
            },
        };
        validate_project_id(&id)?;

        let name = normalize_optional(input.name)
            .or_else(|| existing_meta.as_ref().map(|m| m.name.clone()))
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| dir_name.clone());

        let description = normalize_optional(input.description)
            .or_else(|| existing_meta.as_ref().map(|m| m.description.clone()))
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("Imported existing project: {name}"));

        let github_url = normalize_optional(input.github_url)
            .or_else(|| existing_meta.as_ref().and_then(|m| m.github_url.clone()));

        {
            let existing_reg = self.registry.load()?;
            ensure_unique_id_and_path(&existing_reg.projects, &id, &path_str, None)?;
        }

        let existing_events = read_events(&normalized_path)?;
        let existing_event_count = existing_events.len();

        let harness = normalize_or_default(input.harness, DEFAULT_HARNESS);
        let session = normalize_or_default(input.session, DEFAULT_IMPORT_SESSION);
        let session_id = normalize_optional(input.session_id);

        let import_parents = if existing_events.is_empty() {
            Some(Vec::new())
        } else {
            None
        };

        let import_event = append_event(
            &normalized_path,
            NewEventInput {
                event_type: EventType::Import,
                summary: format!("导入现有项目：{name}"),
                branch: Some(DEFAULT_BRANCH.to_string()),
                parent_ids: import_parents,
                harness: harness.clone(),
                session: session.clone(),
                session_id: session_id.clone(),
                commit_hash: None,
                remote_url: github_url.clone(),
                tag: None,
                ref_node_id: None,
            },
        )?;

        let created_at = existing_meta
            .as_ref()
            .map(|m| m.created_at.clone())
            .or_else(|| existing_events.first().map(|e| e.ts.clone()))
            .unwrap_or_else(|| import_event.ts.clone());

        let status = existing_meta
            .as_ref()
            .map(|m| m.status)
            .unwrap_or(ProjectStatus::Active);

        let meta = ProjectMeta {
            id: id.clone(),
            name,
            description,
            path: path_str.clone(),
            github_url,
            created_at,
            status,
            updated_at: import_event.ts.clone(),
            last_harness: harness,
            last_session: session,
            last_session_id: session_id,
        };

        let GeneratedDocs {
            readme_created,
            agent_map_created,
        } = ensure_project_docs(&normalized_path, &meta)?;

        write_meta_snapshot(&normalized_path, &meta)?;

        self.registry.update(|reg| {
            ensure_unique_id_and_path(&reg.projects, &id, &path_str, None)?;
            reg.projects.push(meta.clone());
            Ok(())
        })?;

        Ok(ImportProjectOutput {
            project: meta,
            import_event,
            existing_event_count,
            readme_created,
            agent_map_created,
        })
    }

    pub fn list_projects(&self, status: Option<ProjectStatus>) -> Result<Vec<ProjectSummary>> {
        let reg = self.registry.load()?;
        let mut results = Vec::new();

        for project in reg.projects {
            if let Some(filter) = status {
                if project.status != filter {
                    continue;
                }
            }

            let path = PathBuf::from(&project.path);
            let path_exists = path.is_dir();
            let event_count = if path_exists {
                read_events(&path).map(|events| events.len()).unwrap_or(0)
            } else {
                0
            };

            results.push(ProjectSummary {
                project,
                path_exists,
                event_count,
            });
        }

        Ok(results)
    }

    pub fn show_project(&self, id: &str) -> Result<ProjectDetail> {
        let reg = self.registry.load()?;
        let project = reg
            .projects
            .into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| SeedLineError::ProjectNotFound(id.to_string()))?;

        let path = PathBuf::from(&project.path);
        let path_exists = path.is_dir();
        let events = if path_exists {
            read_events(&path)?
        } else {
            Vec::new()
        };

        Ok(ProjectDetail {
            project,
            path_exists,
            events,
        })
    }

    pub fn update_project_path(&self, id: &str, new_path: &Path) -> Result<ProjectMeta> {
        let normalized_path = normalize_existing_dir(new_path)?;
        let path_str = normalized_path.to_string_lossy().to_string();

        let updated = self.registry.update(|reg| {
            ensure_unique_id_and_path(&reg.projects, id, &path_str, Some(id))?;
            let project = reg
                .projects
                .iter_mut()
                .find(|p| p.id == id)
                .ok_or_else(|| SeedLineError::ProjectNotFound(id.to_string()))?;
            project.path = path_str.clone();
            Ok(project.clone())
        })?;

        if normalized_path.join(crate::event_store::PROJECT_LOG_DIR).is_dir() {
            write_meta_snapshot(&normalized_path, &updated)?;
        }

        Ok(updated)
    }

    pub fn set_project_status(&self, id: &str, status: ProjectStatus) -> Result<ProjectMeta> {
        let updated = self.registry.update(|reg| {
            let project = reg
                .projects
                .iter_mut()
                .find(|p| p.id == id)
                .ok_or_else(|| SeedLineError::ProjectNotFound(id.to_string()))?;
            project.status = status;
            Ok(project.clone())
        })?;

        let project_path = PathBuf::from(&updated.path);
        if project_path.is_dir() {
            write_meta_snapshot(&project_path, &updated)?;
        }

        Ok(updated)
    }

    pub fn set_project_github_url(&self, id: &str, github_url: String) -> Result<ProjectMeta> {
        let normalized = github_url.trim().to_string();
        if normalized.is_empty() {
            return Err(SeedLineError::InvalidInput(
                "github_url cannot be empty".into(),
            ));
        }

        let updated = self.registry.update(|reg| {
            let project = reg
                .projects
                .iter_mut()
                .find(|p| p.id == id)
                .ok_or_else(|| SeedLineError::ProjectNotFound(id.to_string()))?;
            project.github_url = Some(normalized.clone());
            Ok(project.clone())
        })?;

        let project_path = PathBuf::from(&updated.path);
        if project_path.is_dir() {
            write_meta_snapshot(&project_path, &updated)?;
        }

        Ok(updated)
    }

    pub fn create_github_repo_for_project(
        &self,
        runner: &dyn CommandRunner,
        id: &str,
        repo_name: Option<String>,
        description: Option<String>,
        private: bool,
        push: bool,
    ) -> Result<(ProjectMeta, CreateGitHubRepoOutput)> {
        let detail = self.show_project(id)?;
        let project_path = PathBuf::from(&detail.project.path);
        if !project_path.exists() {
            return Err(SeedLineError::PathNotFound(project_path));
        }
        if !project_path.is_dir() {
            return Err(SeedLineError::PathNotDirectory(project_path));
        }

        let effective_repo_name =
            normalize_optional(repo_name).unwrap_or_else(|| detail.project.id.clone());
        let effective_description = normalize_optional(description)
            .or_else(|| normalize_optional(Some(detail.project.description.clone())));

        let gh_output = create_github_repo(
            runner,
            CreateGitHubRepoInput {
                repo_name: effective_repo_name,
                project_path,
                description: effective_description,
                private,
                push,
                remote_name: None,
            },
        )?;

        let updated_meta = self.set_project_github_url(id, gh_output.github_url.clone())?;
        Ok((updated_meta, gh_output))
    }

    pub fn add_event(
        &self,
        id: &str,
        input: NewEventInput,
    ) -> Result<(ProjectMeta, TimelineEvent)> {
        let reg = self.registry.load()?;
        let project = reg
            .projects
            .into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| SeedLineError::ProjectNotFound(id.to_string()))?;

        let project_path = PathBuf::from(&project.path);
        if !project_path.exists() {
            return Err(SeedLineError::PathNotFound(project_path));
        }
        if !project_path.is_dir() {
            return Err(SeedLineError::PathNotDirectory(project_path));
        }

        let event = append_event(&project_path, input)?;

        let updated_meta = self.registry.update(|reg| {
            let item = reg
                .projects
                .iter_mut()
                .find(|p| p.id == id)
                .ok_or_else(|| SeedLineError::ProjectNotFound(id.to_string()))?;

            item.updated_at = event.ts.clone();
            item.last_harness = event.harness.clone();
            item.last_session = event.session.clone();
            item.last_session_id = event.session_id.clone();
            if item.github_url.is_none() {
                if let Some(ref remote) = event.remote_url {
                    item.github_url = Some(remote.clone());
                }
            }
            if item.created_at.trim().is_empty() {
                item.created_at = now_iso8601();
            }

            Ok(item.clone())
        })?;

        write_meta_snapshot(&project_path, &updated_meta)?;

        Ok((updated_meta, event))
    }

    pub fn get_preferences(&self) -> Result<UiPreferences> {
        Ok(self.registry.load()?.preferences.sanitized())
    }

    pub fn set_preferences(&self, prefs: UiPreferences) -> Result<UiPreferences> {
        let clean = prefs.sanitized();
        self.registry.update(|reg| {
            reg.preferences = clean.clone();
            Ok(clean)
        })
    }
}

pub fn validate_project_id(id: &str) -> Result<()> {
    if id.is_empty() || id.len() > 64 {
        return Err(SeedLineError::InvalidInput(
            "project id must be 1..=64 characters".into(),
        ));
    }

    let mut chars = id.chars();
    let Some(first) = chars.next() else {
        return Err(SeedLineError::InvalidInput("project id cannot be empty".into()));
    };

    if !first.is_ascii_alphanumeric() {
        return Err(SeedLineError::InvalidInput(format!(
            "project id '{id}' must start with an ASCII letter or digit"
        )));
    }

    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(SeedLineError::InvalidInput(format!(
            "project id '{id}' may only contain ASCII letters, digits, '-' or '_'"
        )));
    }

    Ok(())
}

pub fn slugify_id(raw: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;

    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if (ch == '-' || ch == '_' || ch.is_whitespace()) && !out.is_empty() && !last_dash {
            out.push('-');
            last_dash = true;
        }
    }

    while out.ends_with('-') {
        out.pop();
    }

    if out.is_empty() {
        "project".to_string()
    } else if out.len() > 64 {
        out[..64].trim_end_matches('-').to_string()
    } else {
        out
    }
}

pub fn normalize_existing_dir(path: &Path) -> Result<PathBuf> {
    if !path.exists() {
        return Err(SeedLineError::PathNotFound(path.to_path_buf()));
    }
    if !path.is_dir() {
        return Err(SeedLineError::PathNotDirectory(path.to_path_buf()));
    }
    let canonical = fs::canonicalize(path).map_err(|e| SeedLineError::io(path, e))?;
    Ok(strip_windows_verbatim(canonical))
}

fn strip_windows_verbatim(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let raw = path.to_string_lossy();
        if let Some(stripped) = raw.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{stripped}"));
        }
        if let Some(stripped) = raw.strip_prefix(r"\\?\") {
            return PathBuf::from(stripped);
        }
    }
    path
}

fn ensure_unique_id_and_path(
    projects: &[ProjectMeta],
    id: &str,
    path: &str,
    ignore_id: Option<&str>,
) -> Result<()> {
    for p in projects {
        if ignore_id.is_some_and(|ignored| p.id == ignored) {
            continue;
        }
        if p.id.eq_ignore_ascii_case(id) {
            return Err(SeedLineError::ProjectAlreadyExists(id.to_string()));
        }
        if paths_equal(&p.path, path) {
            return Err(SeedLineError::ProjectPathAlreadyRegistered(path.to_string()));
        }
    }
    Ok(())
}

fn paths_equal(a: &str, b: &str) -> bool {
    #[cfg(windows)]
    {
        a.replace('/', "\\").eq_ignore_ascii_case(&b.replace('/', "\\"))
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

fn normalize_optional(value: Option<String>) -> Option<String> {
    value.and_then(|s| {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

fn normalize_or_default(value: Option<String>, default: &str) -> String {
    normalize_optional(value).unwrap_or_else(|| default.to_string())
}
