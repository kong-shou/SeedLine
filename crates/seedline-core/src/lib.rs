pub mod error;
pub mod event_store;
pub mod github;
pub mod lock;
pub mod models;
pub mod registry;
pub mod service;
pub mod templates;

#[cfg(test)]
mod tests;

pub use error::{Result, SeedLineError};
pub use event_store::{
    append_event, events_file_path, lock_file_path, meta_file_path, project_log_dir, read_events,
    read_meta_snapshot, write_meta_snapshot, NewEventInput, DEFAULT_BRANCH, EVENTS_FILE, LOCK_FILE,
    META_FILE, PROJECT_LOG_DIR,
};
pub use github::{
    check_gh_status, create_github_repo, ensure_gh_ready, CommandOutput, CommandRunner,
    CreateGitHubRepoInput, CreateGitHubRepoOutput, GhStatus, SystemCommandRunner,
    DEFAULT_REMOTE_NAME,
};
pub use lock::{FileLock, DEFAULT_LOCK_TIMEOUT};
pub use models::{
    compare_iso_timestamps, now_iso8601, DockEdge, EventType, ProjectMeta, ProjectSortMode,
    ProjectStatus, Registry, ThemeMode, TimelineEvent, UiPreferences,
    DEFAULT_AUTO_COLLAPSE_ON_OUTSIDE_CLICK, DEFAULT_BACKDROP_BLUR,
    DEFAULT_README_PREVIEW_DELAY_MS, DEFAULT_README_PREVIEW_LINES, DEFAULT_WINDOW_OPACITY,
    MAX_BACKDROP_BLUR, MAX_README_PREVIEW_DELAY_MS, MAX_README_PREVIEW_LINES, MAX_WINDOW_OPACITY,
    MIN_BACKDROP_BLUR, MIN_README_PREVIEW_DELAY_MS, MIN_README_PREVIEW_LINES, MIN_WINDOW_OPACITY,
    REGISTRY_SCHEMA_VERSION,
};
pub use registry::{default_registry_path, RegistryStore, REGISTRY_ENV_VAR};
pub use service::{
    normalize_existing_dir, slugify_id, validate_project_id, CreateProjectInput,
    CreateProjectOutput, ImportProjectInput, ImportProjectOutput, ProjectDetail, ProjectSummary,
    SeedLineService, DEFAULT_HARNESS, DEFAULT_IMPORT_SESSION, DEFAULT_INIT_SESSION,
};
pub use templates::{
    ensure_project_docs, render_agent_map, render_readme, GeneratedDocs, AGENT_MAP_FILE,
    README_FILE,
};
