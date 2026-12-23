use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use seedline_core::{
    compare_iso_timestamps, EventType, ProjectDetail, ProjectSortMode, ProjectStatus,
    ProjectSummary, TimelineEvent, UiPreferences, AGENT_MAP_FILE, MAX_README_PREVIEW_DELAY_MS,
    MAX_README_PREVIEW_LINES, MAX_WINDOW_OPACITY, MIN_README_PREVIEW_DELAY_MS,
    MIN_README_PREVIEW_LINES, MIN_WINDOW_OPACITY, README_FILE,
};

use crate::layout::RectF;
use crate::markdown::{parse_markdown, MarkdownDocument};

pub const DAG_NODE_WIDTH: f32 = 148.0;
pub const DAG_NODE_HEIGHT: f32 = 58.0;
pub const DAG_COL_GAP: f32 = 38.0;
pub const DAG_ROW_GAP: f32 = 22.0;
pub const DAG_PADDING: f32 = 18.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectFilter {
    All,
    Active,
    Paused,
    Archived,
}

impl ProjectFilter {
    pub const ALL_VARIANTS: [Self; 4] = [Self::All, Self::Active, Self::Paused, Self::Archived];

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Active => "维护中",
            Self::Paused => "已暂停",
            Self::Archived => "已归档",
        }
    }

    pub const fn matches(self, status: ProjectStatus) -> bool {
        match self {
            Self::All => true,
            Self::Active => matches!(status, ProjectStatus::Active),
            Self::Paused => matches!(status, ProjectStatus::Paused),
            Self::Archived => matches!(status, ProjectStatus::Archived),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimelineViewMode {
    VerticalList,
    BranchDag,
}

impl TimelineViewMode {
    pub const ALL_VARIANTS: [Self; 2] = [Self::VerticalList, Self::BranchDag];

    pub const fn label(self) -> &'static str {
        match self {
            Self::VerticalList => "竖排清单",
            Self::BranchDag => "分支节点图",
        }
    }
}

pub const PROJECT_STATUSES: [ProjectStatus; 3] = [
    ProjectStatus::Active,
    ProjectStatus::Paused,
    ProjectStatus::Archived,
];

pub const fn status_index(status: ProjectStatus) -> usize {
    match status {
        ProjectStatus::Active => 0,
        ProjectStatus::Paused => 1,
        ProjectStatus::Archived => 2,
    }
}

pub const fn status_from_index(index: usize) -> Option<ProjectStatus> {
    match index {
        0 => Some(ProjectStatus::Active),
        1 => Some(ProjectStatus::Paused),
        2 => Some(ProjectStatus::Archived),
        _ => None,
    }
}

pub fn status_label(status: ProjectStatus) -> &'static str {
    match status {
        ProjectStatus::Active => "维护中",
        ProjectStatus::Paused => "已暂停",
        ProjectStatus::Archived => "已归档",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsSlider {
    Opacity,
    Blur,
    ReadmeDelay,
    ReadmeLines,
}

/// Maps a pointer X coordinate over a horizontal slider track to normalized `0.0..=1.0`.
pub fn slider_x_to_ratio(x: f32, track: RectF) -> f32 {
    let w = track.width();
    if w <= 1e-4 {
        return 0.0;
    }
    ((x - track.left) / w).clamp(0.0, 1.0)
}

pub fn ratio_to_opacity(ratio: f32) -> f32 {
    let r = ratio.clamp(0.0, 1.0);
    UiPreferences::clamp_window_opacity(
        MIN_WINDOW_OPACITY + (MAX_WINDOW_OPACITY - MIN_WINDOW_OPACITY) * r,
    )
}

pub fn opacity_to_ratio(opacity: f32) -> f32 {
    let clamped = UiPreferences::clamp_window_opacity(opacity);
    ((clamped - MIN_WINDOW_OPACITY) / (MAX_WINDOW_OPACITY - MIN_WINDOW_OPACITY)).clamp(0.0, 1.0)
}

pub fn ratio_to_readme_delay_ms(ratio: f32) -> u32 {
    let r = ratio.clamp(0.0, 1.0);
    let span = (MAX_README_PREVIEW_DELAY_MS - MIN_README_PREVIEW_DELAY_MS) as f32;
    let raw = MIN_README_PREVIEW_DELAY_MS as f32 + span * r;
    // Snap cleanly to 100ms (0.1s) increments
    let snapped = ((raw / 100.0).round() * 100.0) as u32;
    UiPreferences::clamp_readme_preview_delay_ms(snapped)
}

pub fn readme_delay_ms_to_ratio(ms: u32) -> f32 {
    let clamped = UiPreferences::clamp_readme_preview_delay_ms(ms);
    let span = (MAX_README_PREVIEW_DELAY_MS - MIN_README_PREVIEW_DELAY_MS) as f32;
    ((clamped - MIN_README_PREVIEW_DELAY_MS) as f32 / span).clamp(0.0, 1.0)
}

pub fn format_readme_delay_label(delay_ms: u32) -> String {
    let clamped = UiPreferences::clamp_readme_preview_delay_ms(delay_ms);
    if clamped == 0 {
        "0.0s (即时)".to_string()
    } else {
        format!("{:.1}s", clamped as f32 / 1000.0)
    }
}

pub fn ratio_to_readme_lines(ratio: f32) -> u32 {
    let r = ratio.clamp(0.0, 1.0);
    let span = (MAX_README_PREVIEW_LINES - MIN_README_PREVIEW_LINES) as f32;
    let raw = (MIN_README_PREVIEW_LINES as f32 + span * r).round() as u32;
    UiPreferences::clamp_readme_preview_lines(raw)
}

pub fn readme_lines_to_ratio(lines: u32) -> f32 {
    let clamped = UiPreferences::clamp_readme_preview_lines(lines);
    let span = (MAX_README_PREVIEW_LINES - MIN_README_PREVIEW_LINES) as f32;
    ((clamped - MIN_README_PREVIEW_LINES) as f32 / span).clamp(0.0, 1.0)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadmePreviewContent {
    pub project_id: String,
    pub project_name: String,
    pub display_text: String,
    pub document: MarkdownDocument,
    pub shown_lines: usize,
    pub total_lines: usize,
    pub truncated: bool,
    pub exists: bool,
}

/// Reads the first `max_lines` lines of `<project_dir>/README.md` for hover preview
/// and pre-parses it into a lightweight Markdown AST for native Direct2D rendering.
pub fn load_readme_preview(
    project_id: &str,
    project_name: &str,
    project_dir: &Path,
    max_lines: u32,
) -> ReadmePreviewContent {
    let limit = UiPreferences::clamp_readme_preview_lines(max_lines) as usize;
    let readme_path = project_dir.join(README_FILE);

    let Ok(file) = File::open(&readme_path) else {
        return ReadmePreviewContent {
            project_id: project_id.to_string(),
            project_name: project_name.to_string(),
            display_text: String::new(),
            document: MarkdownDocument::default(),
            shown_lines: 0,
            total_lines: 0,
            truncated: false,
            exists: false,
        };
    };

    let mut reader = BufReader::new(file);
    let mut kept = Vec::with_capacity(limit.min(128));
    let mut total_lines = 0usize;
    let mut buf = String::new();

    loop {
        buf.clear();
        match reader.read_line(&mut buf) {
            Ok(0) => break,
            Ok(_) => {
                total_lines += 1;
                if kept.len() < limit {
                    let mut line = buf.trim_end_matches(['\r', '\n']);
                    if total_lines == 1 {
                        line = line.trim_start_matches('\u{feff}');
                    }
                    kept.push(line.to_string());
                }
            }
            Err(_) => break,
        }
    }

    let shown_lines = kept.len();
    let truncated = total_lines > shown_lines;
    let display_text = kept.join("\n");
    let document = parse_markdown(&display_text);
    ReadmePreviewContent {
        project_id: project_id.to_string(),
        project_name: project_name.to_string(),
        display_text,
        document,
        shown_lines,
        total_lines,
        truncated,
        exists: true,
    }
}

/// Clamps any vertical scroll offset within valid `[0, max_scroll]`.
pub fn clamp_vertical_scroll(scroll_y: f32, content_height: f32, viewport_height: f32) -> f32 {
    if scroll_y.is_nan() {
        return 0.0;
    }
    let max_scroll = (content_height - viewport_height).max(0.0);
    scroll_y.clamp(0.0, max_scroll)
}

/// Clamps README preview vertical scroll offset within valid `[0, max_scroll]`.
pub fn clamp_readme_scroll(scroll_y: f32, content_height: f32, viewport_height: f32) -> f32 {
    clamp_vertical_scroll(scroll_y, content_height, viewport_height)
}

/// Toggles whether `event_id` is expanded in the vertical timeline list.
/// Returns `true` if the card is now expanded, `false` if collapsed.
pub fn toggle_expanded_event(expanded: &mut HashSet<String>, event_id: &str) -> bool {
    if expanded.remove(event_id) {
        false
    } else {
        expanded.insert(event_id.to_string());
        true
    }
}

/// Formats full metadata shown when a vertical timeline event card is expanded.
pub fn format_expanded_event_meta(ev: &TimelineEvent) -> String {
    let parents = if ev.parent_ids.is_empty() {
        "root".to_string()
    } else {
        ev.parent_ids.join(", ")
    };
    let mut parts = vec![
        format!("父节点：{parents}"),
        format!("维护：{} / {}", ev.harness, ev.session),
    ];
    if let Some(ref ref_id) = ev.ref_node_id {
        parts.push(format!("修正目标：{ref_id}"));
    }
    if let Some(ref commit) = ev.commit_hash {
        parts.push(format!("commit：{commit}"));
    }
    if let Some(ref tag) = ev.tag {
        parts.push(format!("tag：{tag}"));
    }
    parts.join(" · ")
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawerSurfaceAlphas {
    pub body_alpha: f32,
    pub chrome_alpha: f32,
    pub card_overlay_alpha: f32,
}

/// Computes non-double-stacked surface alphas for the drawer body, header/footer chrome,
/// and card overlays so dragging `window_opacity` (`45%..100%`) smoothly changes translucency
/// both with and without DWM backdrop blur while keeping text and borders at full opacity.
pub fn compute_drawer_surface_alphas(
    window_opacity: f32,
    backdrop_blur: f32,
) -> DrawerSurfaceAlphas {
    let op = UiPreferences::clamp_window_opacity(window_opacity);
    let blur = UiPreferences::clamp_backdrop_blur(backdrop_blur);
    let t = ((op - MIN_WINDOW_OPACITY) / (MAX_WINDOW_OPACITY - MIN_WINDOW_OPACITY)).clamp(0.0, 1.0);

    let body_alpha = (op * (1.0 - blur * 0.24)).clamp(0.30, 1.0);
    let chrome_alpha = (body_alpha + 0.05).min(1.0);
    let card_overlay_alpha = (0.14 + 0.68 * t * (1.0 - blur * 0.35)).clamp(0.12, 0.92);

    DrawerSurfaceAlphas {
        body_alpha,
        chrome_alpha,
        card_overlay_alpha,
    }
}

/// Computes the effective drawer body backdrop alpha given user `window_opacity` and `backdrop_blur`.
pub fn compute_effective_surface_alpha(window_opacity: f32, backdrop_blur: f32) -> f32 {
    compute_drawer_surface_alphas(window_opacity, backdrop_blur).body_alpha
}

/// Formats the rendered GitHub link label in the project detail metadata card so
/// renderer measurement and pointer hit-testing always inspect the exact same string.
pub fn format_github_link_text(url: &str) -> String {
    format!("GitHub：{url} ↗")
}

pub fn event_type_label(ty: EventType) -> &'static str {
    match ty {
        EventType::Init => "init",
        EventType::Feat => "feat",
        EventType::Fix => "fix",
        EventType::Opt => "opt",
        EventType::Doc => "doc",
        EventType::Push => "push",
        EventType::Release => "release",
        EventType::Import => "import",
        EventType::Correction => "fixup",
    }
}

pub const PROJECT_SORT_MODES: [ProjectSortMode; 5] = [
    ProjectSortMode::UpdatedAt,
    ProjectSortMode::CreatedAt,
    ProjectSortMode::Name,
    ProjectSortMode::EventCount,
    ProjectSortMode::Custom,
];

pub fn project_sort_mode_label(mode: ProjectSortMode) -> &'static str {
    match mode {
        ProjectSortMode::UpdatedAt => "最近更新",
        ProjectSortMode::CreatedAt => "最新创建",
        ProjectSortMode::Name => "名称",
        ProjectSortMode::EventCount => "节点数",
        ProjectSortMode::Custom => "自定义",
    }
}

pub fn project_sort_dir_label(mode: ProjectSortMode, desc: bool) -> &'static str {
    if mode == ProjectSortMode::Custom {
        "↕"
    } else if desc {
        "↓"
    } else {
        "↑"
    }
}

/// Cycles to the next sort mode along with its natural default direction (`true` = descending).
pub fn next_project_sort_mode(mode: ProjectSortMode) -> (ProjectSortMode, bool) {
    match mode {
        ProjectSortMode::UpdatedAt => (ProjectSortMode::CreatedAt, true),
        ProjectSortMode::CreatedAt => (ProjectSortMode::Name, false),
        ProjectSortMode::Name => (ProjectSortMode::EventCount, true),
        ProjectSortMode::EventCount => (ProjectSortMode::Custom, true),
        ProjectSortMode::Custom => (ProjectSortMode::UpdatedAt, true),
    }
}

pub fn filter_projects(
    projects: &[ProjectSummary],
    filter: ProjectFilter,
) -> Vec<&ProjectSummary> {
    projects
        .iter()
        .filter(|p| filter.matches(p.project.status))
        .collect()
}

/// Filters and sorts projects deterministically according to `mode`, `desc`, and `custom_order`.
pub fn filter_and_sort_projects<'a>(
    projects: &'a [ProjectSummary],
    filter: ProjectFilter,
    mode: ProjectSortMode,
    desc: bool,
    custom_order: &[String],
) -> Vec<&'a ProjectSummary> {
    let mut items: Vec<&'a ProjectSummary> = projects
        .iter()
        .filter(|p| filter.matches(p.project.status))
        .collect();
    sort_project_refs(&mut items, mode, desc, custom_order);
    items
}

fn sort_project_refs(
    items: &mut [&ProjectSummary],
    mode: ProjectSortMode,
    desc: bool,
    custom_order: &[String],
) {
    let custom_rank: HashMap<&str, usize> = if mode == ProjectSortMode::Custom {
        custom_order
            .iter()
            .enumerate()
            .map(|(i, id)| (id.as_str(), i))
            .collect()
    } else {
        HashMap::new()
    };

    items.sort_by(|a, b| {
        let primary = match mode {
            ProjectSortMode::UpdatedAt => {
                let ord = compare_iso_timestamps(&a.project.updated_at, &b.project.updated_at);
                if desc {
                    ord.reverse()
                } else {
                    ord
                }
            }
            ProjectSortMode::CreatedAt => {
                let ord = compare_iso_timestamps(&a.project.created_at, &b.project.created_at);
                if desc {
                    ord.reverse()
                } else {
                    ord
                }
            }
            ProjectSortMode::Name => {
                let ord = a
                    .project
                    .name
                    .to_lowercase()
                    .cmp(&b.project.name.to_lowercase())
                    .then_with(|| a.project.id.cmp(&b.project.id));
                if desc {
                    ord.reverse()
                } else {
                    ord
                }
            }
            ProjectSortMode::EventCount => {
                let ord = a.event_count.cmp(&b.event_count);
                if desc {
                    ord.reverse()
                } else {
                    ord
                }
            }
            ProjectSortMode::Custom => {
                let ra = custom_rank.get(a.project.id.as_str()).copied();
                let rb = custom_rank.get(b.project.id.as_str()).copied();
                match (ra, rb) {
                    (Some(ia), Some(ib)) => ia.cmp(&ib),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => {
                        compare_iso_timestamps(&b.project.updated_at, &a.project.updated_at)
                    }
                }
            }
        };

        primary
            .then_with(|| compare_iso_timestamps(&b.project.updated_at, &a.project.updated_at))
            .then_with(|| a.project.id.cmp(&b.project.id))
    });
}

/// Reorders `visible_ids[from_visible_idx]` into `insert_visible_idx` (`0..=visible_ids.len()`)
/// and merges the resulting visible order back into the matching slots of `all_sorted_ids`,
/// preserving the relative positions of projects hidden by an active status filter.
/// Returns `None` if the drop position is a no-op or out of range.
pub fn apply_filtered_reorder(
    all_sorted_ids: &[String],
    visible_ids: &[String],
    from_visible_idx: usize,
    insert_visible_idx: usize,
) -> Option<Vec<String>> {
    if from_visible_idx >= visible_ids.len() || visible_ids.len() < 2 {
        return None;
    }
    let clamped_insert = insert_visible_idx.min(visible_ids.len());
    if clamped_insert == from_visible_idx || clamped_insert == from_visible_idx + 1 {
        return None;
    }

    let mut reordered_vis: Vec<String> = visible_ids.to_vec();
    let moved = reordered_vis.remove(from_visible_idx);
    let target = if clamped_insert > from_visible_idx {
        clamped_insert - 1
    } else {
        clamped_insert
    };
    reordered_vis.insert(target, moved);

    let vis_set: HashSet<&str> = visible_ids.iter().map(|s| s.as_str()).collect();
    let mut vis_iter = reordered_vis.into_iter();
    let mut merged = Vec::with_capacity(all_sorted_ids.len());

    for id in all_sorted_ids {
        if vis_set.contains(id.as_str()) {
            if let Some(next_vis) = vis_iter.next() {
                merged.push(next_vis);
            }
        } else {
            merged.push(id.clone());
        }
    }

    // Defensive append if caller passed any extra visible ID absent from all_sorted_ids
    for remaining in vis_iter {
        if !merged.contains(&remaining) {
            merged.push(remaining);
        }
    }

    Some(merged)
}

/// Formats a compact readable timestamp like `2026-12-21 00:08` from an ISO-8601 string.
pub fn format_short_timestamp(ts: &str) -> String {
    let trimmed = ts.trim();
    if trimmed.len() >= 16 && trimmed.as_bytes().get(10) == Some(&b'T') {
        format!("{} {}", &trimmed[0..10], &trimmed[11..16])
    } else if trimmed.len() > 19 {
        trimmed[..19].to_string()
    } else {
        trimmed.to_string()
    }
}

/// Builds a concise, ready-to-paste `AGENT_MAP.md` quick-start onboarding prompt for any AI coding harness.
pub fn format_agent_map_prompt(detail: &ProjectDetail) -> String {
    let p = &detail.project;
    let agent_map_path = Path::new(&p.path).join(AGENT_MAP_FILE);
    let latest_line = match detail.events.last() {
        Some(ev) => format!(
            "- Latest Node: `{} [{}]` ({}) — {} (by {} / {}, {})\n",
            ev.id,
            ev.event_type,
            ev.branch,
            ev.summary,
            ev.harness,
            ev.session,
            format_short_timestamp(&ev.ts)
        ),
        None => "- Latest Node: _(no events recorded yet)_\n".to_string(),
    };
    let github_line = match &p.github_url {
        Some(url) => format!("- GitHub: {url}\n"),
        None => String::new(),
    };

    format!(
        "请先阅读本地项目 `{name}` (`{id}`) 的 `{agent_map}`（从开头的 Quick Lookup Table 速查表入手）以快速掌握模块边界与关键入口，再继续开发。\n\n项目上下文：\n- Local Path: `{path}`\n{github_line}- Status: `{status}` | Total Nodes: {count}\n{latest_line}\nSeedLine 协作约定：\n1. 完成本回合代码改动后，调用 `event_add`（或 `seedline event add {id}`）追加一条一句话不可变节点，带上当前 harness 与会话名。\n2. 不要修改或删除 `.project-log/events.jsonl` 历史行；如需纠偏请追加 `correction` 节点引用 `ref_node_id`。\n3. 仅在功能/用法/依赖显著变化时更新 `README.md`；当文件或入口函数变化时增量维护 `AGENT_MAP.md` 速查表。",
        name = p.name,
        id = p.id,
        agent_map = agent_map_path.display(),
        path = p.path,
        github_line = github_line,
        status = p.status,
        count = detail.events.len(),
        latest_line = latest_line,
    )
}

/// Detects whether any registered project's event count increased compared to the prior snapshot.
pub fn detect_new_events(
    previous_counts: &HashMap<String, usize>,
    current: &[ProjectSummary],
) -> bool {
    current.iter().any(|item| {
        match previous_counts.get(&item.project.id) {
            Some(&prev) => item.event_count > prev,
            None => !previous_counts.is_empty() && item.event_count > 0,
        }
    })
}

pub fn snapshot_event_counts(projects: &[ProjectSummary]) -> HashMap<String, usize> {
    projects
        .iter()
        .map(|p| (p.project.id.clone(), p.event_count))
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct DagNodeLayout {
    pub event_index: usize,
    pub id: String,
    pub branch: String,
    pub col: usize,
    pub row: usize,
    pub rect: RectF,
    pub has_parents: bool,
    pub has_children: bool,
    pub is_unmerged: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DagEdgeLayout {
    pub from_index: usize,
    pub to_index: usize,
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    pub is_unmerged: bool,
    pub is_merge: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DagLayout {
    pub nodes: Vec<DagNodeLayout>,
    pub edges: Vec<DagEdgeLayout>,
    pub content_width: f32,
    pub content_height: f32,
}

impl DagLayout {
    /// Computes a deterministic left-to-right branching DAG layout from immutable timeline events.
    ///
    /// Guarantees:
    /// - Strictly acyclic column resolution via cycle-guarded DFS (safe even on malformed logs).
    /// - Primary branch (`main`, or seed node's branch) stays on row `0`; side branches get
    ///   stable lower lanes with automatic collision avoidance at shared columns.
    /// - Non-primary branches whose tips have not merged into the primary trunk are flagged
    ///   `is_unmerged = true` so the renderer draws dimmed dashed lines.
    pub fn build(events: &[TimelineEvent]) -> Self {
        if events.is_empty() {
            return Self::default();
        }

        let n = events.len();
        let id_to_idx: HashMap<&str, usize> = events
            .iter()
            .enumerate()
            .map(|(i, ev)| (ev.id.as_str(), i))
            .collect();

        // Build adjacency: valid parent indices & child counts.
        let mut parent_indices: Vec<Vec<usize>> = Vec::with_capacity(n);
        let mut has_children = vec![false; n];
        for (i, ev) in events.iter().enumerate() {
            let mut parents = Vec::new();
            for pid in &ev.parent_ids {
                if let Some(&pidx) = id_to_idx.get(pid.as_str()) {
                    if pidx != i && !parents.contains(&pidx) {
                        parents.push(pidx);
                        has_children[pidx] = true;
                    }
                }
            }
            parent_indices.push(parents);
        }

        // Cycle-guarded column depth calculation: col(u) = max_{p in parents(u)} (col(p) + 1)
        let mut cols: Vec<Option<usize>> = vec![None; n];
        let mut visiting = vec![false; n];

        fn resolve_col(
            idx: usize,
            parents: &[Vec<usize>],
            cols: &mut [Option<usize>],
            visiting: &mut [bool],
        ) -> usize {
            if let Some(c) = cols[idx] {
                return c;
            }
            if visiting[idx] {
                // Break cycles safely without recursing infinitely.
                return 0;
            }
            visiting[idx] = true;
            let mut max_col = 0usize;
            for &p in &parents[idx] {
                if !visiting[p] {
                    let pc = resolve_col(p, parents, cols, visiting);
                    max_col = max_col.max(pc + 1);
                }
            }
            visiting[idx] = false;
            cols[idx] = Some(max_col);
            max_col
        }

        for i in 0..n {
            resolve_col(i, &parent_indices, &mut cols, &mut visiting);
        }
        let cols: Vec<usize> = cols.into_iter().map(|c| c.unwrap_or(0)).collect();

        // Determine primary trunk branch ("main" if present, else the first event's branch).
        let primary_branch = if events.iter().any(|e| e.branch == "main") {
            "main".to_string()
        } else {
            events[0].branch.clone()
        };

        // Mark nodes reachable backwards from any primary-trunk node (merged into trunk).
        let mut reachable_from_primary = vec![false; n];
        let mut stack: Vec<usize> = events
            .iter()
            .enumerate()
            .filter(|(_, e)| e.branch == primary_branch)
            .map(|(i, _)| i)
            .collect();
        while let Some(curr) = stack.pop() {
            if reachable_from_primary[curr] {
                continue;
            }
            reachable_from_primary[curr] = true;
            for &p in &parent_indices[curr] {
                if !reachable_from_primary[p] {
                    stack.push(p);
                }
            }
        }

        // Assign stable row lanes per branch, avoiding (col, row) collisions.
        let mut branch_lane: HashMap<String, usize> = HashMap::new();
        branch_lane.insert(primary_branch.clone(), 0);
        let mut next_lane = 1usize;
        for ev in events {
            if !branch_lane.contains_key(&ev.branch) {
                branch_lane.insert(ev.branch.clone(), next_lane);
                next_lane += 1;
            }
        }

        let mut occupied: HashSet<(usize, usize)> = HashSet::new();
        let mut rows = vec![0usize; n];
        for (i, ev) in events.iter().enumerate() {
            let preferred = *branch_lane.get(&ev.branch).unwrap_or(&0);
            let col = cols[i];
            let mut row = preferred;
            while occupied.contains(&(col, row)) {
                row += 1;
            }
            occupied.insert((col, row));
            rows[i] = row;
        }

        let mut nodes = Vec::with_capacity(n);
        let mut max_right = 0.0f32;
        let mut max_bottom = 0.0f32;

        for (i, ev) in events.iter().enumerate() {
            let x = DAG_PADDING + (cols[i] as f32) * (DAG_NODE_WIDTH + DAG_COL_GAP);
            let y = DAG_PADDING + (rows[i] as f32) * (DAG_NODE_HEIGHT + DAG_ROW_GAP);
            let rect = RectF::from_xywh(x, y, DAG_NODE_WIDTH, DAG_NODE_HEIGHT);
            max_right = max_right.max(rect.right);
            max_bottom = max_bottom.max(rect.bottom);

            let is_unmerged = ev.branch != primary_branch && !reachable_from_primary[i];
            nodes.push(DagNodeLayout {
                event_index: i,
                id: ev.id.clone(),
                branch: ev.branch.clone(),
                col: cols[i],
                row: rows[i],
                rect,
                has_parents: !parent_indices[i].is_empty(),
                has_children: has_children[i],
                is_unmerged,
            });
        }

        let mut edges = Vec::new();
        for (to_idx, parents) in parent_indices.iter().enumerate() {
            let is_merge = parents.len() > 1;
            let to_node = &nodes[to_idx];
            for &from_idx in parents {
                let from_node = &nodes[from_idx];
                edges.push(DagEdgeLayout {
                    from_index: from_idx,
                    to_index: to_idx,
                    x1: from_node.rect.right,
                    y1: (from_node.rect.top + from_node.rect.bottom) * 0.5,
                    x2: to_node.rect.left,
                    y2: (to_node.rect.top + to_node.rect.bottom) * 0.5,
                    is_unmerged: to_node.is_unmerged || from_node.is_unmerged,
                    is_merge,
                });
            }
        }

        Self {
            nodes,
            edges,
            content_width: max_right + DAG_PADDING,
            content_height: max_bottom + DAG_PADDING,
        }
    }

    /// Computes ancestor and descendant node indices of `selected_idx` for focus highlighting.
    pub fn related_indices(&self, selected_idx: usize) -> HashSet<usize> {
        let mut related = HashSet::new();
        if selected_idx >= self.nodes.len() {
            return related;
        }
        related.insert(selected_idx);

        // Walk ancestors
        let mut stack = vec![selected_idx];
        let mut seen_up = HashSet::new();
        seen_up.insert(selected_idx);
        while let Some(curr) = stack.pop() {
            for edge in &self.edges {
                if edge.to_index == curr && seen_up.insert(edge.from_index) {
                    related.insert(edge.from_index);
                    stack.push(edge.from_index);
                }
            }
        }

        // Walk descendants
        let mut stack_down = vec![selected_idx];
        let mut seen_down = HashSet::new();
        seen_down.insert(selected_idx);
        while let Some(curr) = stack_down.pop() {
            for edge in &self.edges {
                if edge.from_index == curr && seen_down.insert(edge.to_index) {
                    related.insert(edge.to_index);
                    stack_down.push(edge.to_index);
                }
            }
        }

        related
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seedline_core::ProjectMeta;

    fn make_event(
        seq: u64,
        ty: EventType,
        branch: &str,
        parents: &[&str],
        summary: &str,
    ) -> TimelineEvent {
        TimelineEvent {
            id: format!("ev_{seq:04}"),
            seq,
            ts: "2026-12-21T00:10:00+08:00".into(),
            event_type: ty,
            summary: summary.into(),
            branch: branch.into(),
            parent_ids: parents.iter().map(|s| s.to_string()).collect(),
            harness: "Antigravity".into(),
            session: "Test Session".into(),
            session_id: None,
            commit_hash: None,
            remote_url: None,
            tag: None,
            ref_node_id: None,
        }
    }

    fn make_project(id: &str, status: ProjectStatus, event_count: usize) -> ProjectSummary {
        ProjectSummary {
            project: ProjectMeta {
                id: id.into(),
                name: format!("Project {id}"),
                description: "Desc".into(),
                path: format!("D:\\Work\\{id}"),
                github_url: Some(format!("https://github.com/demo/{id}")),
                created_at: "2026-12-20T23:00:00+08:00".into(),
                status,
                updated_at: "2026-12-21T00:05:00+08:00".into(),
                last_harness: "Claude Code".into(),
                last_session: "Feature Sprint".into(),
                last_session_id: None,
            },
            path_exists: true,
            event_count,
        }
    }

    #[test]
    fn project_status_filter_matches_all_tabs() {
        let items = vec![
            make_project("p1", ProjectStatus::Active, 3),
            make_project("p2", ProjectStatus::Paused, 2),
            make_project("p3", ProjectStatus::Archived, 5),
            make_project("p4", ProjectStatus::Active, 1),
        ];

        assert_eq!(filter_projects(&items, ProjectFilter::All).len(), 4);
        assert_eq!(filter_projects(&items, ProjectFilter::Active).len(), 2);
        assert_eq!(filter_projects(&items, ProjectFilter::Paused).len(), 1);
        assert_eq!(filter_projects(&items, ProjectFilter::Archived).len(), 1);
    }

    #[test]
    fn agent_map_prompt_contains_path_latest_node_and_rules() {
        let summary = make_project("seedline", ProjectStatus::Active, 1);
        let ev = make_event(1, EventType::Init, "main", &[], "Initialize SeedLine");
        let detail = ProjectDetail {
            project: summary.project,
            path_exists: true,
            events: vec![ev],
        };

        let prompt = format_agent_map_prompt(&detail);
        assert!(prompt.contains("AGENT_MAP.md"));
        assert!(prompt.contains("Quick Lookup Table"));
        assert!(prompt.contains("seedline"));
        assert!(prompt.contains("ev_0001 [init]"));
        assert!(prompt.contains("https://github.com/demo/seedline"));
        assert!(prompt.contains("2026-12-21 00:10"));
    }

    #[test]
    fn dag_layout_handles_fork_unmerged_branch_and_merge() {
        let events = vec![
            make_event(1, EventType::Init, "main", &[], "Seed"),
            make_event(2, EventType::Feat, "main", &["ev_0001"], "Core"),
            make_event(3, EventType::Opt, "exp-ui", &["ev_0001"], "Try D2D"),
            make_event(4, EventType::Feat, "abandoned-try", &["ev_0001"], "Old idea"),
            make_event(5, EventType::Push, "main", &["ev_0002", "ev_0003"], "Merge D2D"),
        ];

        let dag = DagLayout::build(&events);
        assert_eq!(dag.nodes.len(), 5);
        assert_eq!(dag.edges.len(), 5);

        // Column progression: ev_0001 at 0; ev_0002/3/4 at 1; merge ev_0005 at 2
        assert_eq!(dag.nodes[0].col, 0);
        assert_eq!(dag.nodes[1].col, 1);
        assert_eq!(dag.nodes[2].col, 1);
        assert_eq!(dag.nodes[3].col, 1);
        assert_eq!(dag.nodes[4].col, 2);

        // Row lanes: main=0, exp-ui=1, abandoned-try=2
        assert_eq!(dag.nodes[0].row, 0);
        assert_eq!(dag.nodes[1].row, 0);
        assert_eq!(dag.nodes[2].row, 1);
        assert_eq!(dag.nodes[3].row, 2);
        assert_eq!(dag.nodes[4].row, 0);

        // exp-ui merged into main -> solid; abandoned-try never merged -> dashed dimmed
        assert!(!dag.nodes[2].is_unmerged);
        assert!(dag.nodes[3].is_unmerged);

        let abandoned_edge = dag
            .edges
            .iter()
            .find(|e| e.to_index == 3)
            .expect("abandoned edge");
        assert!(abandoned_edge.is_unmerged);

        let merge_edges: Vec<_> = dag.edges.iter().filter(|e| e.to_index == 4).collect();
        assert_eq!(merge_edges.len(), 2);
        assert!(merge_edges.iter().all(|e| e.is_merge && !e.is_unmerged));
    }

    #[test]
    fn dag_layout_guards_against_cycles_and_same_column_collisions() {
        // Malformed cyclic parents + parallel nodes on same branch
        let events = vec![
            make_event(1, EventType::Init, "main", &["ev_0002"], "Cyclic A"),
            make_event(2, EventType::Feat, "main", &["ev_0001"], "Cyclic B"),
            make_event(3, EventType::Fix, "main", &["ev_0001"], "Parallel on main"),
        ];

        let dag = DagLayout::build(&events);
        assert_eq!(dag.nodes.len(), 3);

        // Ensure no two nodes occupy the exact same (col, row)
        let unique_cells: HashSet<(usize, usize)> =
            dag.nodes.iter().map(|n| (n.col, n.row)).collect();
        assert_eq!(unique_cells.len(), 3);
        assert!(dag.content_width > DAG_NODE_WIDTH);
        assert!(dag.content_height > DAG_NODE_HEIGHT);
    }

    #[test]
    fn detect_new_events_flags_count_increases() {
        let old = snapshot_event_counts(&[make_project("a", ProjectStatus::Active, 2)]);
        let same = vec![make_project("a", ProjectStatus::Active, 2)];
        let grown = vec![make_project("a", ProjectStatus::Active, 3)];

        assert!(!detect_new_events(&old, &same));
        assert!(detect_new_events(&old, &grown));
    }

    #[test]
    fn status_index_roundtrips_and_slider_math_clamps_properly() {
        for (i, st) in PROJECT_STATUSES.iter().enumerate() {
            assert_eq!(status_index(*st), i);
            assert_eq!(status_from_index(i), Some(*st));
        }
        assert_eq!(status_from_index(3), None);

        let track = RectF::from_xywh(20.0, 100.0, 200.0, 8.0);
        assert_eq!(slider_x_to_ratio(0.0, track), 0.0);
        assert_eq!(slider_x_to_ratio(120.0, track), 0.5);
        assert_eq!(slider_x_to_ratio(300.0, track), 1.0);

        assert!((ratio_to_opacity(0.0) - MIN_WINDOW_OPACITY).abs() < 1e-6);
        assert!((ratio_to_opacity(1.0) - MAX_WINDOW_OPACITY).abs() < 1e-6);
        assert!((opacity_to_ratio(ratio_to_opacity(0.6)) - 0.6).abs() < 1e-5);

        let clear = compute_effective_surface_alpha(1.0, 0.0);
        let frosted = compute_effective_surface_alpha(1.0, 1.0);
        assert!((clear - 1.0).abs() < 1e-6);
        assert!(frosted < clear && frosted >= 0.70);

        // Verify 45% opacity with 42% blur produces clearly translucent body + card composite
        let low_blur = compute_drawer_surface_alphas(0.45, 0.42);
        let high_blur = compute_drawer_surface_alphas(1.0, 0.42);
        let low_combined_card =
            low_blur.body_alpha + low_blur.card_overlay_alpha * (1.0 - low_blur.body_alpha);
        let high_combined_card =
            high_blur.body_alpha + high_blur.card_overlay_alpha * (1.0 - high_blur.body_alpha);
        assert!(low_blur.body_alpha < 0.45);
        assert!(low_combined_card < 0.55);
        assert!(high_combined_card > 0.90);
        assert!(high_blur.body_alpha - low_blur.body_alpha > 0.40);
        assert_eq!(
            format_github_link_text("https://github.com/a/b"),
            "GitHub：https://github.com/a/b ↗"
        );

        // README preview slider conversions (0ms – 8000ms)
        assert_eq!(MIN_README_PREVIEW_DELAY_MS, 0);
        assert_eq!(ratio_to_readme_delay_ms(0.0), 0);
        assert_eq!(readme_delay_ms_to_ratio(0), 0.0);
        assert_eq!(format_readme_delay_label(0), "0.0s (即时)");
        assert_eq!(format_readme_delay_label(3000), "3.0s");
        assert_eq!(ratio_to_readme_delay_ms(1.0), MAX_README_PREVIEW_DELAY_MS);
        assert!(
            (readme_delay_ms_to_ratio(ratio_to_readme_delay_ms(0.5)) - 0.5).abs() < 0.02
        );
        assert_eq!(ratio_to_readme_lines(0.0), MIN_README_PREVIEW_LINES);
        assert_eq!(ratio_to_readme_lines(1.0), MAX_README_PREVIEW_LINES);
        assert_eq!(ratio_to_readme_lines(readme_lines_to_ratio(50)), 50);
    }

    #[test]
    fn readme_preview_truncates_lines_handles_missing_and_clamps_scroll() {
        let dir = std::env::temp_dir().join(format!(
            "seedline_readme_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // Missing README.md
        let missing = load_readme_preview("demo", "Demo", &dir, 50);
        assert!(!missing.exists);
        assert_eq!(missing.shown_lines, 0);
        assert!(!missing.truncated);

        // 25-line README truncated to 12 lines
        let content = (1..=25)
            .map(|i| format!("Line {i}"))
            .collect::<Vec<_>>()
            .join("\r\n");
        std::fs::write(dir.join(README_FILE), format!("\u{feff}{content}")).unwrap();

        let preview = load_readme_preview("demo", "Demo", &dir, 12);
        assert!(preview.exists);
        assert_eq!(preview.shown_lines, 12);
        assert_eq!(preview.total_lines, 25);
        assert!(preview.truncated);
        assert!(preview.display_text.starts_with("Line 1\nLine 2"));
        assert!(preview.display_text.ends_with("Line 12"));

        // Non-truncated read
        let full = load_readme_preview("demo", "Demo", &dir, 50);
        assert_eq!(full.shown_lines, 25);
        assert!(!full.truncated);

        // Scroll clamping
        assert_eq!(clamp_readme_scroll(-10.0, 600.0, 300.0), 0.0);
        assert_eq!(clamp_readme_scroll(120.0, 600.0, 300.0), 120.0);
        assert_eq!(clamp_readme_scroll(500.0, 600.0, 300.0), 300.0);
        assert_eq!(clamp_readme_scroll(50.0, 200.0, 300.0), 0.0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dag_inspector_scroll_clamping_and_vertical_list_expand_toggle() {
        // Inspector scroll clamps NaN, negative, in-range, overflow, and non-overflowing text
        assert_eq!(clamp_vertical_scroll(f32::NAN, 120.0, 48.0), 0.0);
        assert_eq!(clamp_vertical_scroll(-20.0, 120.0, 48.0), 0.0);
        assert_eq!(clamp_vertical_scroll(32.0, 120.0, 48.0), 32.0);
        assert_eq!(clamp_vertical_scroll(200.0, 120.0, 48.0), 72.0);
        assert_eq!(clamp_vertical_scroll(15.0, 36.0, 48.0), 0.0);

        // Expand / collapse toggle behavior
        let mut expanded = HashSet::new();
        assert!(toggle_expanded_event(&mut expanded, "ev_0003"));
        assert!(expanded.contains("ev_0003"));
        assert!(!toggle_expanded_event(&mut expanded, "ev_0003"));
        assert!(!expanded.contains("ev_0003"));

        // Expanded metadata includes full parent_ids, commit, tag, and ref_node_id
        let mut ev = make_event(4, EventType::Correction, "main", &["ev_0002", "ev_0003"], "Long doc");
        ev.commit_hash = Some("1234567890abcdef".into());
        ev.tag = Some("v1.0.0".into());
        ev.ref_node_id = Some("ev_0001".into());
        let meta = format_expanded_event_meta(&ev);
        assert!(meta.contains("ev_0002, ev_0003"));
        assert!(meta.contains("1234567890abcdef"));
        assert!(meta.contains("v1.0.0"));
        assert!(meta.contains("ev_0001"));
    }

    #[test]
    fn project_sorting_modes_and_filtered_custom_reorder_work_cleanly() {
        let mk = |id: &str, name: &str, status: ProjectStatus, created: &str, updated: &str, count: usize| {
            ProjectSummary {
                project: seedline_core::ProjectMeta {
                    id: id.into(),
                    name: name.into(),
                    description: String::new(),
                    path: format!("D:\\work\\{id}"),
                    github_url: None,
                    created_at: created.into(),
                    status,
                    updated_at: updated.into(),
                    last_harness: "CLI".into(),
                    last_session: "S".into(),
                    last_session_id: None,
                },
                path_exists: true,
                event_count: count,
            }
        };

        let projects = vec![
            mk("a", "Zebra", ProjectStatus::Active, "2026-01-01T00:00:00+08:00", "2026-03-01T00:00:00+08:00", 2),
            mk("b", "alpha", ProjectStatus::Paused, "2026-02-01T00:00:00+08:00", "2026-04-01T00:00:00+08:00", 5),
            mk("c", "Middle", ProjectStatus::Active, "2026-03-01T00:00:00+08:00", "2026-02-01T00:00:00+08:00", 9),
            mk("d", "Beta", ProjectStatus::Active, "2026-01-15T00:00:00+08:00", "2026-01-15T00:00:00+08:00", 1),
        ];

        fn ids<'a>(list: Vec<&'a ProjectSummary>) -> Vec<&'a str> {
            list.into_iter().map(|p| p.project.id.as_str()).collect()
        }

        assert_eq!(
            ids(filter_and_sort_projects(&projects, ProjectFilter::All, ProjectSortMode::UpdatedAt, true, &[])),
            vec!["b", "a", "c", "d"]
        );
        assert_eq!(
            ids(filter_and_sort_projects(&projects, ProjectFilter::All, ProjectSortMode::CreatedAt, true, &[])),
            vec!["c", "b", "d", "a"]
        );
        assert_eq!(
            ids(filter_and_sort_projects(&projects, ProjectFilter::All, ProjectSortMode::Name, false, &[])),
            vec!["b", "d", "c", "a"]
        );
        assert_eq!(
            ids(filter_and_sort_projects(&projects, ProjectFilter::All, ProjectSortMode::EventCount, true, &[])),
            vec!["c", "b", "a", "d"]
        );

        // Custom order puts listed items first and unknown items after them by updated_at desc
        let custom = vec!["d".to_string(), "c".to_string()];
        assert_eq!(
            ids(filter_and_sort_projects(&projects, ProjectFilter::All, ProjectSortMode::Custom, true, &custom)),
            vec!["d", "c", "b", "a"]
        );

        // Filtered reorder preserves hidden Paused item "b" at its original slot (index 0)
        let all_ids: Vec<String> = vec!["b", "a", "c", "d"].into_iter().map(String::from).collect();
        let vis_ids: Vec<String> = vec!["a", "c", "d"].into_iter().map(String::from).collect();
        // No-op drops return None
        assert_eq!(apply_filtered_reorder(&all_ids, &vis_ids, 1, 1), None);
        assert_eq!(apply_filtered_reorder(&all_ids, &vis_ids, 1, 2), None);
        // Drag "d" (2) before "a" (0)
        assert_eq!(
            apply_filtered_reorder(&all_ids, &vis_ids, 2, 0),
            Some(vec!["b", "d", "a", "c"].into_iter().map(String::from).collect())
        );
        // Drag "a" (0) past last visible item "d" (3)
        assert_eq!(
            apply_filtered_reorder(&all_ids, &vis_ids, 0, 3),
            Some(vec!["b", "c", "d", "a"].into_iter().map(String::from).collect())
        );
    }
}
