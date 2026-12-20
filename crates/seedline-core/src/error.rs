use std::path::PathBuf;
use thiserror::Error;

pub type Result<T> = std::result::Result<T, SeedLineError>;

#[derive(Debug, Error)]
pub enum SeedLineError {
    #[error("I/O error{}: {source}", format_path(.path))]
    Io {
        path: Option<PathBuf>,
        #[source]
        source: std::io::Error,
    },

    #[error("JSON serialization/deserialization error{}: {source}", format_path(.path))]
    Json {
        path: Option<PathBuf>,
        #[source]
        source: serde_json::Error,
    },

    #[error("invalid input: {0}")]
    InvalidInput(String),

    #[error("project '{0}' already exists in registry")]
    ProjectAlreadyExists(String),

    #[error("project path '{0}' is already registered")]
    ProjectPathAlreadyRegistered(String),

    #[error("project '{0}' not found in registry")]
    ProjectNotFound(String),

    #[error("path does not exist: {}", .0.display())]
    PathNotFound(PathBuf),

    #[error("path is not a directory: {}", .0.display())]
    PathNotDirectory(PathBuf),

    #[error("timed out waiting {timeout_ms}ms for lock file {}", .path.display())]
    LockTimeout { path: PathBuf, timeout_ms: u64 },

    #[error("referenced parent event '{0}' does not exist")]
    InvalidParentId(String),

    #[error("referenced correction target event '{0}' does not exist")]
    InvalidRefNodeId(String),

    #[error("correction event requires --ref-node / ref_node_id")]
    MissingRefNodeId,

    #[error("corrupted event log {} at line {line}: {reason}", .path.display())]
    CorruptedEventLog {
        path: PathBuf,
        line: usize,
        reason: String,
    },

    #[error("unable to determine default SeedLine registry path (%APPDATA% not set)")]
    ConfigDirUnavailable,

    #[error("GitHub CLI (`gh`) is not installed or not in PATH. Install it from https://cli.github.com/ (e.g. `winget install GitHub.cli`) and run `gh auth login`.")]
    GhNotInstalled,

    #[error("GitHub CLI (`gh`) is installed but not authenticated. Run `gh auth login` first. Details: {0}")]
    GhNotAuthenticated(String),

    #[error("GitHub CLI command `{command}` failed: {details}")]
    GhCommandFailed { command: String, details: String },

    #[error("explicit user confirmation required: {0}")]
    ConfirmationRequired(String),
}

impl SeedLineError {
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: Some(path.into()),
            source,
        }
    }

    pub fn json(path: impl Into<PathBuf>, source: serde_json::Error) -> Self {
        Self::Json {
            path: Some(path.into()),
            source,
        }
    }
}

fn format_path(path: &Option<PathBuf>) -> String {
    match path {
        Some(p) => format!(" ({})", p.display()),
        None => String::new(),
    }
}
