use std::fmt;
use std::str::FromStr;

use chrono::{Local, SecondsFormat};
use serde::{Deserialize, Serialize};

use crate::error::{Result, SeedLineError};

pub const REGISTRY_SCHEMA_VERSION: u32 = 1;
pub const MIN_WINDOW_OPACITY: f32 = 0.45;
pub const MAX_WINDOW_OPACITY: f32 = 1.0;
pub const DEFAULT_WINDOW_OPACITY: f32 = 0.95;
pub const MIN_BACKDROP_BLUR: f32 = 0.0;
pub const MAX_BACKDROP_BLUR: f32 = 1.0;
pub const DEFAULT_BACKDROP_BLUR: f32 = 0.0;
pub const DEFAULT_AUTO_COLLAPSE_ON_OUTSIDE_CLICK: bool = true;
pub const MIN_README_PREVIEW_DELAY_MS: u32 = 0;
pub const MAX_README_PREVIEW_DELAY_MS: u32 = 8000;
pub const DEFAULT_README_PREVIEW_DELAY_MS: u32 = 3000;
pub const MIN_README_PREVIEW_LINES: u32 = 10;
pub const MAX_README_PREVIEW_LINES: u32 = 200;
pub const DEFAULT_README_PREVIEW_LINES: u32 = 50;

pub fn now_iso8601() -> String {
    Local::now().to_rfc3339_opts(SecondsFormat::Secs, false)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectStatus {
    Active,
    Paused,
    Archived,
}

impl Default for ProjectStatus {
    fn default() -> Self {
        Self::Active
    }
}

impl fmt::Display for ProjectStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Active => write!(f, "active"),
            Self::Paused => write!(f, "paused"),
            Self::Archived => write!(f, "archived"),
        }
    }
}

impl FromStr for ProjectStatus {
    type Err = SeedLineError;

    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "active" => Ok(Self::Active),
            "paused" => Ok(Self::Paused),
            "archived" => Ok(Self::Archived),
            other => Err(SeedLineError::InvalidInput(format!(
                "invalid project status '{other}' (expected: active, paused, archived)"
            ))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectMeta {
    pub id: String,
    pub name: String,
    pub description: String,
    pub path: String,
    pub github_url: Option<String>,
    pub created_at: String,
    pub status: ProjectStatus,
    pub updated_at: String,
    pub last_harness: String,
    pub last_session: String,
    pub last_session_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EventType {
    Init,
    Feat,
    Fix,
    Opt,
    Doc,
    Push,
    Release,
    Import,
    Correction,
}

impl fmt::Display for EventType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Init => write!(f, "init"),
            Self::Feat => write!(f, "feat"),
            Self::Fix => write!(f, "fix"),
            Self::Opt => write!(f, "opt"),
            Self::Doc => write!(f, "doc"),
            Self::Push => write!(f, "push"),
            Self::Release => write!(f, "release"),
            Self::Import => write!(f, "import"),
            Self::Correction => write!(f, "correction"),
        }
    }
}

impl FromStr for EventType {
    type Err = SeedLineError;

    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "init" => Ok(Self::Init),
            "feat" => Ok(Self::Feat),
            "fix" => Ok(Self::Fix),
            "opt" => Ok(Self::Opt),
            "doc" => Ok(Self::Doc),
            "push" => Ok(Self::Push),
            "release" => Ok(Self::Release),
            "import" => Ok(Self::Import),
            "correction" => Ok(Self::Correction),
            other => Err(SeedLineError::InvalidInput(format!(
                "invalid event type '{other}' (expected: init, feat, fix, opt, doc, push, release, import, correction)"
            ))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineEvent {
    pub id: String,
    pub seq: u64,
    pub ts: String,
    #[serde(rename = "type")]
    pub event_type: EventType,
    pub summary: String,
    pub branch: String,
    pub parent_ids: Vec<String>,
    pub harness: String,
    pub session: String,
    pub session_id: Option<String>,
    pub commit_hash: Option<String>,
    pub remote_url: Option<String>,
    pub tag: Option<String>,
    pub ref_node_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DockEdge {
    Left,
    Right,
    Top,
    Bottom,
}

impl Default for DockEdge {
    fn default() -> Self {
        Self::Right
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    Light,
    Dark,
}

impl Default for ThemeMode {
    fn default() -> Self {
        Self::Light
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectSortMode {
    UpdatedAt,
    CreatedAt,
    Name,
    EventCount,
    Custom,
}

impl Default for ProjectSortMode {
    fn default() -> Self {
        Self::UpdatedAt
    }
}

pub fn compare_iso_timestamps(a: &str, b: &str) -> std::cmp::Ordering {
    match (
        chrono::DateTime::parse_from_rfc3339(a.trim()),
        chrono::DateTime::parse_from_rfc3339(b.trim()),
    ) {
        (Ok(ta), Ok(tb)) => ta.cmp(&tb),
        _ => a.trim().cmp(b.trim()),
    }
}

fn sanitize_project_order(raw: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::with_capacity(raw.len());
    let mut cleaned = Vec::with_capacity(raw.len());
    for id in raw {
        let trimmed = id.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(trimmed.to_string()) {
            cleaned.push(trimmed.to_string());
        }
    }
    cleaned
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiPreferences {
    pub dock_edge: DockEdge,
    pub vertical_position: f32,
    pub theme_mode: ThemeMode,
    pub reduced_motion: bool,
    pub autostart: bool,
    pub window_opacity: f32,
    pub backdrop_blur: f32,
    pub auto_collapse_on_outside_click: bool,
    pub readme_preview_delay_ms: u32,
    pub readme_preview_lines: u32,
    pub project_sort_mode: ProjectSortMode,
    pub project_sort_desc: bool,
    pub custom_project_order: Vec<String>,
}

impl Default for UiPreferences {
    fn default() -> Self {
        Self {
            dock_edge: DockEdge::Right,
            vertical_position: 0.5,
            theme_mode: ThemeMode::Light,
            reduced_motion: false,
            autostart: false,
            window_opacity: DEFAULT_WINDOW_OPACITY,
            backdrop_blur: DEFAULT_BACKDROP_BLUR,
            auto_collapse_on_outside_click: DEFAULT_AUTO_COLLAPSE_ON_OUTSIDE_CLICK,
            readme_preview_delay_ms: DEFAULT_README_PREVIEW_DELAY_MS,
            readme_preview_lines: DEFAULT_README_PREVIEW_LINES,
            project_sort_mode: ProjectSortMode::UpdatedAt,
            project_sort_desc: true,
            custom_project_order: Vec::new(),
        }
    }
}

impl UiPreferences {
    pub fn clamp_window_opacity(value: f32) -> f32 {
        if value.is_nan() {
            DEFAULT_WINDOW_OPACITY
        } else {
            value.clamp(MIN_WINDOW_OPACITY, MAX_WINDOW_OPACITY)
        }
    }

    pub fn clamp_backdrop_blur(value: f32) -> f32 {
        if value.is_nan() {
            DEFAULT_BACKDROP_BLUR
        } else {
            value.clamp(MIN_BACKDROP_BLUR, MAX_BACKDROP_BLUR)
        }
    }

    pub fn clamp_readme_preview_delay_ms(value: u32) -> u32 {
        value.clamp(MIN_README_PREVIEW_DELAY_MS, MAX_README_PREVIEW_DELAY_MS)
    }

    pub fn clamp_readme_preview_lines(value: u32) -> u32 {
        value.clamp(MIN_README_PREVIEW_LINES, MAX_README_PREVIEW_LINES)
    }

    pub fn sanitized(mut self) -> Self {
        self.vertical_position = if self.vertical_position.is_nan() {
            0.5
        } else {
            self.vertical_position.clamp(0.05, 0.95)
        };
        self.window_opacity = Self::clamp_window_opacity(self.window_opacity);
        self.backdrop_blur = Self::clamp_backdrop_blur(self.backdrop_blur);
        self.readme_preview_delay_ms =
            Self::clamp_readme_preview_delay_ms(self.readme_preview_delay_ms);
        self.readme_preview_lines = Self::clamp_readme_preview_lines(self.readme_preview_lines);
        self.custom_project_order = sanitize_project_order(self.custom_project_order);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Registry {
    pub version: u32,
    pub preferences: UiPreferences,
    pub projects: Vec<ProjectMeta>,
}

impl Default for Registry {
    fn default() -> Self {
        Self {
            version: REGISTRY_SCHEMA_VERSION,
            preferences: UiPreferences::default(),
            projects: Vec::new(),
        }
    }
}
