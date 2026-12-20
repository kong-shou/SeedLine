use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::{Result, SeedLineError};
use crate::lock::{FileLock, DEFAULT_LOCK_TIMEOUT};
use crate::models::{now_iso8601, EventType, ProjectMeta, TimelineEvent};

pub const PROJECT_LOG_DIR: &str = ".project-log";
pub const EVENTS_FILE: &str = "events.jsonl";
pub const META_FILE: &str = "meta.json";
pub const LOCK_FILE: &str = ".lock";
pub const DEFAULT_BRANCH: &str = "main";

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone)]
pub struct NewEventInput {
    pub event_type: EventType,
    pub summary: String,
    pub branch: Option<String>,
    pub parent_ids: Option<Vec<String>>,
    pub harness: String,
    pub session: String,
    pub session_id: Option<String>,
    pub commit_hash: Option<String>,
    pub remote_url: Option<String>,
    pub tag: Option<String>,
    pub ref_node_id: Option<String>,
}

pub fn project_log_dir(project_path: &Path) -> PathBuf {
    project_path.join(PROJECT_LOG_DIR)
}

pub fn events_file_path(project_path: &Path) -> PathBuf {
    project_log_dir(project_path).join(EVENTS_FILE)
}

pub fn meta_file_path(project_path: &Path) -> PathBuf {
    project_log_dir(project_path).join(META_FILE)
}

pub fn lock_file_path(project_path: &Path) -> PathBuf {
    project_log_dir(project_path).join(LOCK_FILE)
}

/// Reads all immutable timeline events from `<project>/.project-log/events.jsonl`.
pub fn read_events(project_path: &Path) -> Result<Vec<TimelineEvent>> {
    let path = events_file_path(project_path);
    read_events_from_path(&path)
}

fn read_events_from_path(path: &Path) -> Result<Vec<TimelineEvent>> {
    if !path.exists() {
        return Ok(Vec::new());
    }

    let file = fs::File::open(path).map_err(|e| SeedLineError::io(path, e))?;
    let reader = BufReader::new(file);
    let mut events = Vec::new();
    let mut last_seq = 0u64;

    for (idx, line_res) in reader.lines().enumerate() {
        let line_no = idx + 1;
        let line = line_res.map_err(|e| SeedLineError::io(path, e))?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let event: TimelineEvent =
            serde_json::from_str(trimmed).map_err(|err| SeedLineError::CorruptedEventLog {
                path: path.to_path_buf(),
                line: line_no,
                reason: err.to_string(),
            })?;

        if event.seq == 0 || event.seq <= last_seq {
            return Err(SeedLineError::CorruptedEventLog {
                path: path.to_path_buf(),
                line: line_no,
                reason: format!(
                    "non-monotonic seq {} after previous seq {}",
                    event.seq, last_seq
                ),
            });
        }

        last_seq = event.seq;
        events.push(event);
    }

    Ok(events)
}

/// Strictly append-only write of a new immutable timeline event protected by `.project-log/.lock`.
pub fn append_event(project_path: &Path, input: NewEventInput) -> Result<TimelineEvent> {
    let summary = input.summary.trim().to_string();
    if summary.is_empty() {
        return Err(SeedLineError::InvalidInput(
            "event summary cannot be empty".into(),
        ));
    }

    let harness = input.harness.trim().to_string();
    if harness.is_empty() {
        return Err(SeedLineError::InvalidInput(
            "event harness cannot be empty".into(),
        ));
    }

    let session = input.session.trim().to_string();
    if session.is_empty() {
        return Err(SeedLineError::InvalidInput(
            "event session cannot be empty".into(),
        ));
    }

    let branch = match input.branch {
        Some(b) => {
            let trimmed = b.trim().to_string();
            if trimmed.is_empty() {
                return Err(SeedLineError::InvalidInput(
                    "event branch cannot be empty".into(),
                ));
            }
            trimmed
        }
        None => DEFAULT_BRANCH.to_string(),
    };

    let ref_node_id = normalize_optional(input.ref_node_id);
    if input.event_type == EventType::Correction && ref_node_id.is_none() {
        return Err(SeedLineError::MissingRefNodeId);
    }

    let log_dir = project_log_dir(project_path);
    fs::create_dir_all(&log_dir).map_err(|e| SeedLineError::io(&log_dir, e))?;

    let _guard = FileLock::acquire(&lock_file_path(project_path), DEFAULT_LOCK_TIMEOUT)?;

    let events_path = events_file_path(project_path);
    let existing = read_events_from_path(&events_path)?;

    let existing_ids: HashSet<&str> = existing.iter().map(|e| e.id.as_str()).collect();

    if let Some(ref target_id) = ref_node_id {
        if !existing_ids.contains(target_id.as_str()) {
            return Err(SeedLineError::InvalidRefNodeId(target_id.clone()));
        }
    }

    let parent_ids = match input.parent_ids {
        Some(explicit) => {
            let mut deduped = Vec::with_capacity(explicit.len());
            let mut seen = HashSet::new();
            for raw_id in explicit {
                let id = raw_id.trim().to_string();
                if id.is_empty() {
                    return Err(SeedLineError::InvalidInput(
                        "parent event id cannot be empty".into(),
                    ));
                }
                if !existing_ids.contains(id.as_str()) {
                    return Err(SeedLineError::InvalidParentId(id));
                }
                if seen.insert(id.clone()) {
                    deduped.push(id);
                }
            }
            deduped
        }
        None => {
            if existing.is_empty() || matches!(input.event_type, EventType::Init) {
                Vec::new()
            } else if let Some(branch_head) = existing.iter().rev().find(|e| e.branch == branch) {
                vec![branch_head.id.clone()]
            } else if let Some(latest) = existing.last() {
                vec![latest.id.clone()]
            } else {
                Vec::new()
            }
        }
    };

    let next_seq = existing.last().map(|e| e.seq + 1).unwrap_or(1);
    let event = TimelineEvent {
        id: format!("ev_{next_seq:04}"),
        seq: next_seq,
        ts: now_iso8601(),
        event_type: input.event_type,
        summary,
        branch,
        parent_ids,
        harness,
        session,
        session_id: normalize_optional(input.session_id),
        commit_hash: normalize_optional(input.commit_hash),
        remote_url: normalize_optional(input.remote_url),
        tag: normalize_optional(input.tag),
        ref_node_id,
    };

    let serialized = serde_json::to_string(&event)
        .map_err(|e| SeedLineError::json(&events_path, e))?;

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&events_path)
        .map_err(|e| SeedLineError::io(&events_path, e))?;

    file.write_all(serialized.as_bytes())
        .and_then(|_| file.write_all(b"\n"))
        .and_then(|_| file.flush())
        .and_then(|_| file.sync_data())
        .map_err(|e| SeedLineError::io(&events_path, e))?;

    Ok(event)
}

pub fn write_meta_snapshot(project_path: &Path, meta: &ProjectMeta) -> Result<()> {
    let log_dir = project_log_dir(project_path);
    fs::create_dir_all(&log_dir).map_err(|e| SeedLineError::io(&log_dir, e))?;

    let _guard = FileLock::acquire(&lock_file_path(project_path), DEFAULT_LOCK_TIMEOUT)?;
    let target = meta_file_path(project_path);
    let bytes = serde_json::to_vec_pretty(meta).map_err(|e| SeedLineError::json(&target, e))?;

    atomic_write(&target, &bytes)
}

pub fn read_meta_snapshot(project_path: &Path) -> Result<Option<ProjectMeta>> {
    let path = meta_file_path(project_path);
    if !path.exists() {
        return Ok(None);
    }

    let content = fs::read_to_string(&path).map_err(|e| SeedLineError::io(&path, e))?;
    let meta = serde_json::from_str(&content).map_err(|e| SeedLineError::json(&path, e))?;
    Ok(Some(meta))
}

pub(crate) fn atomic_write(target: &Path, bytes: &[u8]) -> Result<()> {
    let parent = target
        .parent()
        .ok_or_else(|| SeedLineError::InvalidInput("target path has no parent".into()))?;
    fs::create_dir_all(parent).map_err(|e| SeedLineError::io(parent, e))?;

    let nonce = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let file_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    let tmp_path = parent.join(format!(".{file_name}.{}.{nonce}.tmp", std::process::id()));

    {
        let mut tmp_file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&tmp_path)
            .map_err(|e| SeedLineError::io(&tmp_path, e))?;
        tmp_file
            .write_all(bytes)
            .and_then(|_| tmp_file.flush())
            .and_then(|_| tmp_file.sync_all())
            .map_err(|e| SeedLineError::io(&tmp_path, e))?;
    }

    if let Err(err) = fs::rename(&tmp_path, target) {
        let _ = fs::remove_file(&tmp_path);
        return Err(SeedLineError::io(target, err));
    }

    Ok(())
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
