use seedline_core::DockEdge;

// Geometry tokens calibrated from DESIGN.md (in DIPs at 96 DPI)
pub const PILL_THICKNESS_IDLE: f32 = 5.0;
pub const PILL_THICKNESS_HOVER: f32 = 8.0;
pub const PILL_LENGTH: f32 = 108.0;
pub const PILL_WINDOW_THICKNESS: f32 = 14.0;
pub const PILL_WINDOW_PADDING_ENDS: f32 = 6.0;
pub const PILL_TIP_CAP_LENGTH: f32 = 10.0;

pub const DRAWER_WIDTH: f32 = 424.0;
pub const DRAWER_HEIGHT: f32 = 668.0;
pub const DRAWER_RADIUS: f32 = 16.0;
pub const DRAWER_BORDER_WIDTH: f32 = 1.5;
pub const DRAWER_EDGE_MARGIN: f32 = 10.0;
pub const HEADER_HEIGHT: f32 = 60.0;
pub const FOOTER_HEIGHT: f32 = 34.0;

pub const PROJECT_CARD_HEIGHT: f32 = 88.0;
pub const PROJECT_CARD_GAP: f32 = 10.0;
pub const EVENT_CARD_HEIGHT: f32 = 82.0;
pub const EVENT_CARD_GAP: f32 = 8.0;
pub const EVENT_CARD_SUMMARY_COLLAPSED_HEIGHT: f32 = 31.0;

pub const README_CARD_WIDTH: f32 = 348.0;
pub const README_CARD_HEIGHT: f32 = 432.0;
pub const README_CONNECTOR_GAP: f32 = 30.0;
pub const README_CONNECTOR_OVERLAP: f32 = 8.0;
pub const README_CONNECTOR_PAD_V: f32 = 18.0;
pub const README_PARALLAX_FACTOR: f32 = 0.40;
pub const README_HEADER_HEIGHT: f32 = 44.0;
pub const README_FOOTER_HEIGHT: f32 = 28.0;
pub const README_RADIUS: f32 = 14.0;

pub const SNAP_THRESHOLD_DIPS: f32 = 16.0;
pub const SNAP_PREVIEW_THICKNESS_DIPS: f32 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointF {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectF {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl RectF {
    pub const fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub const fn from_xywh(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            left: x,
            top: y,
            right: x + width,
            bottom: y + height,
        }
    }

    pub fn width(self) -> f32 {
        (self.right - self.left).max(0.0)
    }

    pub fn height(self) -> f32 {
        (self.bottom - self.top).max(0.0)
    }

    pub fn contains(self, pt: PointF) -> bool {
        pt.x >= self.left && pt.x <= self.right && pt.y >= self.top && pt.y <= self.bottom
    }

    #[cfg(windows)]
    pub const fn to_d2d(self) -> windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F {
        windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F {
            left: self.left,
            top: self.top,
            right: self.right,
            bottom: self.bottom,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl PixelRect {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub const fn width(self) -> i32 {
        self.right - self.left
    }

    pub const fn height(self) -> i32 {
        self.bottom - self.top
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawerRegions {
    pub frame: RectF,
    pub header: RectF,
    pub body: RectF,
    pub footer: RectF,
    pub sigil_frame: RectF,
    pub theme_button: RectF,
    pub settings_button: RectF,
    pub collapse_button: RectF,
}

pub fn clamp_position_ratio(ratio: f32) -> f32 {
    if ratio.is_nan() {
        0.5
    } else {
        ratio.clamp(0.05, 0.95)
    }
}

/// Computes the physical pixel bounds of the collapsed edge pill window.
/// The window includes a thin transparent inner hover cushion so expanding from 5px -> 8px
/// requires no HWND resize.
pub fn compute_pill_window_rect(
    work_area: PixelRect,
    edge: DockEdge,
    pos_ratio: f32,
    dpi_scale: f32,
) -> PixelRect {
    let scale = dpi_scale.max(0.5);
    let ratio = clamp_position_ratio(pos_ratio);
    let win_thick = (PILL_WINDOW_THICKNESS * scale).round() as i32;
    let win_len = ((PILL_LENGTH + PILL_WINDOW_PADDING_ENDS * 2.0) * scale).round() as i32;

    match edge {
        DockEdge::Left | DockEdge::Right => {
            let max_y = (work_area.bottom - win_len).max(work_area.top);
            let top = work_area.top + ((max_y - work_area.top) as f32 * ratio).round() as i32;
            let top = top.clamp(work_area.top, max_y);
            let left = match edge {
                DockEdge::Left => work_area.left,
                DockEdge::Right => (work_area.right - win_thick).max(work_area.left),
                _ => unreachable!(),
            };
            PixelRect::new(left, top, left + win_thick, top + win_len)
        }
        DockEdge::Top | DockEdge::Bottom => {
            let max_x = (work_area.right - win_len).max(work_area.left);
            let left = work_area.left + ((max_x - work_area.left) as f32 * ratio).round() as i32;
            let left = left.clamp(work_area.left, max_x);
            let top = match edge {
                DockEdge::Top => work_area.top,
                DockEdge::Bottom => (work_area.bottom - win_thick).max(work_area.top),
                _ => unreachable!(),
            };
            PixelRect::new(left, top, left + win_len, top + win_thick)
        }
    }
}

/// Computes the visual pill bar rectangle in local DIP coordinates, flush against the docked edge.
pub fn compute_pill_visual_rect(
    window_width_dips: f32,
    window_height_dips: f32,
    edge: DockEdge,
    hovered: bool,
) -> RectF {
    compute_pill_visual_rect_animated(
        window_width_dips,
        window_height_dips,
        edge,
        if hovered { 1.0 } else { 0.0 },
    )
}

/// Computes the visual pill bar rectangle with continuous hover expansion (`hover_t` in `0.0..=1.0`,
/// interpolating thickness smoothly between `5px` and `8px`).
pub fn compute_pill_visual_rect_animated(
    window_width_dips: f32,
    window_height_dips: f32,
    edge: DockEdge,
    hover_t: f32,
) -> RectF {
    let t = hover_t.clamp(0.0, 1.0);
    let thick = PILL_THICKNESS_IDLE + (PILL_THICKNESS_HOVER - PILL_THICKNESS_IDLE) * t;
    let inset = 1.0;

    match edge {
        DockEdge::Left => RectF::from_xywh(
            inset,
            ((window_height_dips - PILL_LENGTH) * 0.5).max(0.0),
            thick,
            PILL_LENGTH.min(window_height_dips),
        ),
        DockEdge::Right => RectF::from_xywh(
            (window_width_dips - thick - inset).max(0.0),
            ((window_height_dips - PILL_LENGTH) * 0.5).max(0.0),
            thick,
            PILL_LENGTH.min(window_height_dips),
        ),
        DockEdge::Top => RectF::from_xywh(
            ((window_width_dips - PILL_LENGTH) * 0.5).max(0.0),
            inset,
            PILL_LENGTH.min(window_width_dips),
            thick,
        ),
        DockEdge::Bottom => RectF::from_xywh(
            ((window_width_dips - PILL_LENGTH) * 0.5).max(0.0),
            (window_height_dips - thick - inset).max(0.0),
            PILL_LENGTH.min(window_width_dips),
            thick,
        ),
    }
}

/// Computes the tiny antique gold tip cap rect on the pill bar (top tip for Left/Right, leading tip for Top/Bottom).
pub fn compute_pill_tip_cap_rect(pill: RectF, edge: DockEdge) -> RectF {
    match edge {
        DockEdge::Left | DockEdge::Right => RectF::new(
            pill.left,
            pill.top,
            pill.right,
            (pill.top + PILL_TIP_CAP_LENGTH).min(pill.bottom),
        ),
        DockEdge::Top | DockEdge::Bottom => RectF::new(
            pill.left,
            pill.top,
            (pill.left + PILL_TIP_CAP_LENGTH).min(pill.right),
            pill.bottom,
        ),
    }
}

/// Computes the physical pixel bounds of the expanded drawer clamped strictly inside `work_area`.
pub fn compute_drawer_window_rect(
    work_area: PixelRect,
    edge: DockEdge,
    pos_ratio: f32,
    dpi_scale: f32,
) -> PixelRect {
    let scale = dpi_scale.max(0.5);
    let ratio = clamp_position_ratio(pos_ratio);
    let margin = (DRAWER_EDGE_MARGIN * scale).round() as i32;

    let avail_w = (work_area.width() - margin * 2).max(260);
    let avail_h = (work_area.height() - margin * 2).max(320);

    let width = ((DRAWER_WIDTH * scale).round() as i32).min(avail_w);
    let height = ((DRAWER_HEIGHT * scale).round() as i32).min(avail_h);

    let min_x = work_area.left + margin;
    let max_x = (work_area.right - margin - width).max(min_x);
    let min_y = work_area.top + margin;
    let max_y = (work_area.bottom - margin - height).max(min_y);

    let (left, top) = match edge {
        DockEdge::Left => {
            let y = min_y + ((max_y - min_y) as f32 * ratio).round() as i32;
            (min_x, y.clamp(min_y, max_y))
        }
        DockEdge::Right => {
            let y = min_y + ((max_y - min_y) as f32 * ratio).round() as i32;
            (max_x, y.clamp(min_y, max_y))
        }
        DockEdge::Top => {
            let x = min_x + ((max_x - min_x) as f32 * ratio).round() as i32;
            (x.clamp(min_x, max_x), min_y)
        }
        DockEdge::Bottom => {
            let x = min_x + ((max_x - min_x) as f32 * ratio).round() as i32;
            (x.clamp(min_x, max_x), max_y)
        }
    };

    PixelRect::new(left, top, left + width, top + height)
}

/// Computes the semi-transparent dock snap preview bar rect along the target monitor edge.
pub fn compute_snap_preview_rect(
    work_area: PixelRect,
    edge: DockEdge,
    dpi_scale: f32,
) -> PixelRect {
    let scale = dpi_scale.max(0.5);
    let thick = (SNAP_PREVIEW_THICKNESS_DIPS * scale).round() as i32;
    let inset = (24.0 * scale).round() as i32;

    match edge {
        DockEdge::Left => PixelRect::new(
            work_area.left,
            (work_area.top + inset).min(work_area.bottom),
            work_area.left + thick,
            (work_area.bottom - inset).max(work_area.top + inset),
        ),
        DockEdge::Right => PixelRect::new(
            work_area.right - thick,
            (work_area.top + inset).min(work_area.bottom),
            work_area.right,
            (work_area.bottom - inset).max(work_area.top + inset),
        ),
        DockEdge::Top => PixelRect::new(
            (work_area.left + inset).min(work_area.right),
            work_area.top,
            (work_area.right - inset).max(work_area.left + inset),
            work_area.top + thick,
        ),
        DockEdge::Bottom => PixelRect::new(
            (work_area.left + inset).min(work_area.right),
            work_area.bottom - thick,
            (work_area.right - inset).max(work_area.left + inset),
            work_area.bottom,
        ),
    }
}

/// Detects whether the cursor is within `threshold_px` of any monitor edge for live snap preview.
pub fn detect_snap_edge(
    cursor_x: i32,
    cursor_y: i32,
    work_area: PixelRect,
    threshold_px: i32,
) -> Option<(DockEdge, f32)> {
    let dist_left = (cursor_x - work_area.left).abs();
    let dist_right = (work_area.right - cursor_x).abs();
    let dist_top = (cursor_y - work_area.top).abs();
    let dist_bottom = (work_area.bottom - cursor_y).abs();

    let candidates = [
        (DockEdge::Left, dist_left),
        (DockEdge::Right, dist_right),
        (DockEdge::Top, dist_top),
        (DockEdge::Bottom, dist_bottom),
    ];

    let (best_edge, best_dist) = candidates.into_iter().min_by_key(|(_, d)| *d)?;
    if best_dist <= threshold_px {
        Some((best_edge, position_ratio_for_cursor(best_edge, cursor_x, cursor_y, work_area)))
    } else {
        None
    }
}

/// Always snaps to the nearest monitor edge on drag release, returning the target edge and ratio.
pub fn snap_to_nearest_edge(
    cursor_x: i32,
    cursor_y: i32,
    work_area: PixelRect,
) -> (DockEdge, f32) {
    let candidates = [
        (DockEdge::Left, (cursor_x - work_area.left).abs()),
        (DockEdge::Right, (work_area.right - cursor_x).abs()),
        (DockEdge::Top, (cursor_y - work_area.top).abs()),
        (DockEdge::Bottom, (work_area.bottom - cursor_y).abs()),
    ];

    let (edge, _) = candidates
        .into_iter()
        .min_by_key(|(_, d)| *d)
        .unwrap_or((DockEdge::Right, 0));

    (edge, position_ratio_for_cursor(edge, cursor_x, cursor_y, work_area))
}

fn position_ratio_for_cursor(
    edge: DockEdge,
    cursor_x: i32,
    cursor_y: i32,
    work_area: PixelRect,
) -> f32 {
    let raw = match edge {
        DockEdge::Left | DockEdge::Right => {
            let h = work_area.height().max(1) as f32;
            (cursor_y - work_area.top) as f32 / h
        }
        DockEdge::Top | DockEdge::Bottom => {
            let w = work_area.width().max(1) as f32;
            (cursor_x - work_area.left) as f32 / w
        }
    };
    clamp_position_ratio(raw)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ListViewLayout {
    pub filter_bar: RectF,
    pub filter_tabs: [RectF; 4],
    pub sort_bar: RectF,
    pub sort_mode_button: RectF,
    pub sort_dir_button: RectF,
    pub list_viewport: RectF,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DetailViewLayout {
    pub sub_header: RectF,
    pub back_button: RectF,
    pub title_area: RectF,
    pub status_bar: RectF,
    pub status_tabs: [RectF; 3],
    pub meta_card: RectF,
    pub github_link: RectF,
    pub btn_copy_prompt: RectF,
    pub btn_open_folder: RectF,
    pub btn_open_github: RectF,
    pub view_switcher: RectF,
    pub view_tabs: [RectF; 2],
    pub timeline_viewport: RectF,
    pub dag_canvas: RectF,
    pub dag_inspector: RectF,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadmePreviewSide {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReadmePreviewPlacement {
    pub side: ReadmePreviewSide,
    pub card_rect: PixelRect,
    pub connector_rect: PixelRect,
    pub card_anchor_y_dips: f32,
    pub drawer_anchor_y_dips: f32,
    pub drawer_anchor_y_screen: i32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SettingsViewLayout {
    pub sub_header: RectF,
    pub back_button: RectF,
    pub title_area: RectF,
    pub viewport: RectF,
    pub content_height: f32,
    pub opacity_card: RectF,
    pub opacity_slider_track: RectF,
    pub opacity_slider_hit: RectF,
    pub blur_card: RectF,
    pub blur_slider_track: RectF,
    pub blur_slider_hit: RectF,
    pub interaction_card: RectF,
    pub btn_auto_collapse: RectF,
    pub readme_delay_slider_track: RectF,
    pub readme_delay_slider_hit: RectF,
    pub readme_lines_slider_track: RectF,
    pub readme_lines_slider_hit: RectF,
    pub quick_card: RectF,
    pub btn_theme_light: RectF,
    pub btn_theme_dark: RectF,
    pub btn_autostart: RectF,
    pub btn_reduced_motion: RectF,
    pub btn_reset_defaults: RectF,
}

pub fn compute_list_view_layout(body: RectF) -> ListViewLayout {
    let pad_x = 14.0;
    let filter_bar = RectF::new(
        body.left + pad_x,
        body.top + 12.0,
        body.right - pad_x,
        (body.top + 44.0).min(body.bottom),
    );

    let inner_pad = 3.0;
    let tab_w = ((filter_bar.width() - inner_pad * 2.0) / 4.0).max(1.0);
    let tab_top = filter_bar.top + inner_pad;
    let tab_bottom = (filter_bar.bottom - inner_pad).max(tab_top + 1.0);

    let filter_tabs = [
        RectF::new(
            filter_bar.left + inner_pad,
            tab_top,
            filter_bar.left + inner_pad + tab_w,
            tab_bottom,
        ),
        RectF::new(
            filter_bar.left + inner_pad + tab_w,
            tab_top,
            filter_bar.left + inner_pad + tab_w * 2.0,
            tab_bottom,
        ),
        RectF::new(
            filter_bar.left + inner_pad + tab_w * 2.0,
            tab_top,
            filter_bar.left + inner_pad + tab_w * 3.0,
            tab_bottom,
        ),
        RectF::new(
            filter_bar.left + inner_pad + tab_w * 3.0,
            tab_top,
            filter_bar.right - inner_pad,
            tab_bottom,
        ),
    ];

    let sort_bar = RectF::new(
        body.left + pad_x,
        (filter_bar.bottom + 7.0).min(body.bottom),
        body.right - pad_x,
        (filter_bar.bottom + 31.0).min(body.bottom),
    );
    let sort_dir_w = 28.0;
    let sort_mode_w = 118.0;
    let sort_dir_button = RectF::from_xywh(
        sort_bar.right - sort_dir_w,
        sort_bar.top,
        sort_dir_w,
        sort_bar.height(),
    );
    let sort_mode_button = RectF::from_xywh(
        (sort_dir_button.left - 5.0 - sort_mode_w).max(sort_bar.left),
        sort_bar.top,
        sort_mode_w.min((sort_dir_button.left - 5.0 - sort_bar.left).max(1.0)),
        sort_bar.height(),
    );

    let list_viewport = RectF::new(
        body.left + pad_x,
        (sort_bar.bottom + 7.0).min(body.bottom),
        body.right - pad_x,
        (body.bottom - 10.0).max(sort_bar.bottom + 7.0),
    );

    ListViewLayout {
        filter_bar,
        filter_tabs,
        sort_bar,
        sort_mode_button,
        sort_dir_button,
        list_viewport,
    }
}

pub fn compute_project_card_rect(viewport: RectF, index: usize, scroll_y: f32) -> RectF {
    let y = viewport.top + (index as f32) * (PROJECT_CARD_HEIGHT + PROJECT_CARD_GAP) - scroll_y;
    RectF::new(viewport.left, y, viewport.right, y + PROJECT_CARD_HEIGHT)
}

/// Computes the insertion slot (`0..=count`) during long-press drag-and-drop by comparing
/// pointer Y to each project card's vertical midpoint.
pub fn compute_drag_insert_index(
    viewport: RectF,
    count: usize,
    scroll_y: f32,
    pointer_y: f32,
) -> usize {
    if count == 0 {
        return 0;
    }
    let pitch = PROJECT_CARD_HEIGHT + PROJECT_CARD_GAP;
    let rel_y = pointer_y - viewport.top + scroll_y;
    let raw = ((rel_y - PROJECT_CARD_HEIGHT * 0.5) / pitch).floor() + 1.0;
    if raw.is_nan() || raw <= 0.0 {
        0
    } else {
        (raw as usize).min(count)
    }
}

/// Returns the Y coordinate for the horizontal insertion indicator bar in `list_viewport`.
pub fn compute_drag_insert_y(
    viewport: RectF,
    insert_index: usize,
    count: usize,
    scroll_y: f32,
) -> f32 {
    if count == 0 || insert_index == 0 {
        return viewport.top - scroll_y - 2.0;
    }
    let clamped = insert_index.min(count);
    let prev_bottom =
        viewport.top + (clamped as f32) * (PROJECT_CARD_HEIGHT + PROJECT_CARD_GAP) - PROJECT_CARD_GAP - scroll_y;
    prev_bottom + PROJECT_CARD_GAP * 0.5
}

pub fn compute_detail_view_layout(body: RectF) -> DetailViewLayout {
    let pad_x = 14.0;
    let sub_header = RectF::new(
        body.left + pad_x,
        body.top + 10.0,
        body.right - pad_x,
        (body.top + 36.0).min(body.bottom),
    );
    let back_button = RectF::from_xywh(sub_header.left, sub_header.top, 64.0, sub_header.height());
    let title_area = RectF::new(
        (back_button.right + 10.0).min(sub_header.right),
        sub_header.top,
        sub_header.right,
        sub_header.bottom,
    );

    // Compact status segmented control (维护中 / 已暂停 / 已归档)
    let status_bar = RectF::new(
        body.left + pad_x,
        (sub_header.bottom + 8.0).min(body.bottom),
        body.right - pad_x,
        (sub_header.bottom + 36.0).min(body.bottom),
    );
    let st_pad = 3.0;
    let st_w = ((status_bar.width() - st_pad * 2.0) / 3.0).max(1.0);
    let st_top = status_bar.top + st_pad;
    let st_bot = (status_bar.bottom - st_pad).max(st_top + 1.0);
    let status_tabs = [
        RectF::new(status_bar.left + st_pad, st_top, status_bar.left + st_pad + st_w, st_bot),
        RectF::new(
            status_bar.left + st_pad + st_w,
            st_top,
            status_bar.left + st_pad + st_w * 2.0,
            st_bot,
        ),
        RectF::new(
            status_bar.left + st_pad + st_w * 2.0,
            st_top,
            status_bar.right - st_pad,
            st_bot,
        ),
    ];

    let meta_card = RectF::new(
        body.left + pad_x,
        (status_bar.bottom + 8.0).min(body.bottom),
        body.right - pad_x,
        (status_bar.bottom + 126.0).min(body.bottom),
    );

    let github_link = RectF::new(
        meta_card.left + 10.0,
        meta_card.top + 25.0,
        meta_card.right - 10.0,
        (meta_card.top + 43.0).min(meta_card.bottom),
    );

    let btn_gap = 6.0;
    let btn_h = 26.0;
    let btn_y = (meta_card.bottom - 9.0 - btn_h).max(meta_card.top + 10.0);
    let inner_left = meta_card.left + 10.0;
    let inner_w = (meta_card.width() - 20.0).max(30.0);
    let copy_w = ((inner_w - btn_gap * 2.0) * 0.44).round();
    let folder_w = ((inner_w - btn_gap * 2.0) * 0.28).round();
    let github_w = (inner_w - btn_gap * 2.0 - copy_w - folder_w).max(20.0);

    let btn_copy_prompt = RectF::from_xywh(inner_left, btn_y, copy_w, btn_h);
    let btn_open_folder = RectF::from_xywh(btn_copy_prompt.right + btn_gap, btn_y, folder_w, btn_h);
    let btn_open_github = RectF::from_xywh(btn_open_folder.right + btn_gap, btn_y, github_w, btn_h);

    let view_switcher = RectF::new(
        body.left + pad_x,
        (meta_card.bottom + 8.0).min(body.bottom),
        body.right - pad_x,
        (meta_card.bottom + 38.0).min(body.bottom),
    );

    let sw_pad = 3.0;
    let sw_half = ((view_switcher.width() - sw_pad * 2.0) * 0.5).max(1.0);
    let view_tabs = [
        RectF::new(
            view_switcher.left + sw_pad,
            view_switcher.top + sw_pad,
            view_switcher.left + sw_pad + sw_half,
            view_switcher.bottom - sw_pad,
        ),
        RectF::new(
            view_switcher.left + sw_pad + sw_half,
            view_switcher.top + sw_pad,
            view_switcher.right - sw_pad,
            view_switcher.bottom - sw_pad,
        ),
    ];

    let timeline_viewport = RectF::new(
        body.left + pad_x,
        (view_switcher.bottom + 8.0).min(body.bottom),
        body.right - pad_x,
        (body.bottom - 10.0).max(view_switcher.bottom + 8.0),
    );

    let inspector_h = 108.0_f32.min((timeline_viewport.height() * 0.40).max(64.0));
    let dag_gap = 8.0;
    let dag_canvas = RectF::new(
        timeline_viewport.left,
        timeline_viewport.top,
        timeline_viewport.right,
        (timeline_viewport.bottom - inspector_h - dag_gap).max(timeline_viewport.top + 40.0),
    );
    let dag_inspector = RectF::new(
        timeline_viewport.left,
        (dag_canvas.bottom + dag_gap).min(timeline_viewport.bottom),
        timeline_viewport.right,
        timeline_viewport.bottom,
    );

    DetailViewLayout {
        sub_header,
        back_button,
        title_area,
        status_bar,
        status_tabs,
        meta_card,
        github_link,
        btn_copy_prompt,
        btn_open_folder,
        btn_open_github,
        view_switcher,
        view_tabs,
        timeline_viewport,
        dag_canvas,
        dag_inspector,
    }
}

pub fn compute_settings_view_layout(body: RectF, scroll_y: f32) -> SettingsViewLayout {
    let pad_x = 14.0;
    let sub_header = RectF::new(
        body.left + pad_x,
        body.top + 10.0,
        body.right - pad_x,
        (body.top + 38.0).min(body.bottom),
    );
    let back_button = RectF::from_xywh(sub_header.left, sub_header.top, 64.0, sub_header.height());
    let title_area = RectF::new(
        (back_button.right + 10.0).min(sub_header.right),
        sub_header.top,
        sub_header.right,
        sub_header.bottom,
    );

    let viewport = RectF::new(
        body.left + pad_x,
        (sub_header.bottom + 10.0).min(body.bottom),
        body.right - pad_x,
        (body.bottom - 10.0).max(sub_header.bottom + 10.0),
    );

    let y0 = viewport.top - scroll_y;
    let gap = 10.0;

    let card_h = 98.0;
    let opacity_card = RectF::new(viewport.left, y0, viewport.right, y0 + card_h);
    let opacity_slider_track = RectF::new(
        opacity_card.left + 16.0,
        opacity_card.top + 48.0,
        opacity_card.right - 16.0,
        opacity_card.top + 54.0,
    );
    let opacity_slider_hit = RectF::new(
        opacity_slider_track.left - 8.0,
        opacity_slider_track.top - 12.0,
        opacity_slider_track.right + 8.0,
        opacity_slider_track.bottom + 12.0,
    );

    let blur_top = opacity_card.bottom + gap;
    let blur_card = RectF::new(viewport.left, blur_top, viewport.right, blur_top + card_h);
    let blur_slider_track = RectF::new(
        blur_card.left + 16.0,
        blur_card.top + 48.0,
        blur_card.right - 16.0,
        blur_card.top + 54.0,
    );
    let blur_slider_hit = RectF::new(
        blur_slider_track.left - 8.0,
        blur_slider_track.top - 12.0,
        blur_slider_track.right + 8.0,
        blur_slider_track.bottom + 12.0,
    );

    // Interaction & README Preview card (outside-click toggle + delay slider + lines slider)
    let inter_top = blur_card.bottom + gap;
    let inter_h = 210.0;
    let interaction_card = RectF::new(viewport.left, inter_top, viewport.right, inter_top + inter_h);
    let btn_auto_collapse = RectF::new(
        interaction_card.left + 14.0,
        interaction_card.top + 34.0,
        interaction_card.right - 14.0,
        interaction_card.top + 64.0,
    );
    let readme_delay_slider_track = RectF::new(
        interaction_card.left + 16.0,
        interaction_card.top + 104.0,
        interaction_card.right - 16.0,
        interaction_card.top + 110.0,
    );
    let readme_delay_slider_hit = RectF::new(
        readme_delay_slider_track.left - 8.0,
        readme_delay_slider_track.top - 12.0,
        readme_delay_slider_track.right + 8.0,
        readme_delay_slider_track.bottom + 12.0,
    );
    let readme_lines_slider_track = RectF::new(
        interaction_card.left + 16.0,
        interaction_card.top + 166.0,
        interaction_card.right - 16.0,
        interaction_card.top + 172.0,
    );
    let readme_lines_slider_hit = RectF::new(
        readme_lines_slider_track.left - 8.0,
        readme_lines_slider_track.top - 12.0,
        readme_lines_slider_track.right + 8.0,
        readme_lines_slider_track.bottom + 12.0,
    );

    let quick_top = interaction_card.bottom + gap;
    let quick_h = 186.0;
    let quick_card = RectF::new(viewport.left, quick_top, viewport.right, quick_top + quick_h);
    let q_left = quick_card.left + 14.0;
    let q_w = (quick_card.width() - 28.0).max(40.0);
    let q_gap = 8.0;
    let half_w = ((q_w - q_gap) * 0.5).max(20.0);

    let btn_theme_light = RectF::from_xywh(q_left, quick_card.top + 36.0, half_w, 28.0);
    let btn_theme_dark = RectF::from_xywh(btn_theme_light.right + q_gap, quick_card.top + 36.0, half_w, 28.0);
    let btn_autostart = RectF::from_xywh(q_left, quick_card.top + 72.0, q_w, 30.0);
    let btn_reduced_motion = RectF::from_xywh(q_left, quick_card.top + 108.0, q_w, 30.0);
    let btn_reset_defaults = RectF::from_xywh(q_left, quick_card.top + 146.0, q_w, 28.0);

    let content_height = (quick_card.bottom - y0).max(0.0);

    SettingsViewLayout {
        sub_header,
        back_button,
        title_area,
        viewport,
        content_height,
        opacity_card,
        opacity_slider_track,
        opacity_slider_hit,
        blur_card,
        blur_slider_track,
        blur_slider_hit,
        interaction_card,
        btn_auto_collapse,
        readme_delay_slider_track,
        readme_delay_slider_hit,
        readme_lines_slider_track,
        readme_lines_slider_hit,
        quick_card,
        btn_theme_light,
        btn_theme_dark,
        btn_autostart,
        btn_reduced_motion,
        btn_reset_defaults,
    }
}

/// Computes target placement for the hover `README.md` side preview popover and its S-curve
/// Bezier connector from the pointer's vertical screen coordinate (`pointer_y_screen`).
/// Uses parallax vertical following around the drawer midpoint (strictly clamped to `work_area`)
/// and anchors the README side at the popover's vertical midpoint so the connector forms a
/// natural S-curve rather than a degenerate horizontal line.
pub fn compute_readme_preview_placement(
    work_area: PixelRect,
    drawer_rect: PixelRect,
    dock_edge: DockEdge,
    pointer_y_screen: i32,
    dpi_scale: f32,
) -> ReadmePreviewPlacement {
    let scale = dpi_scale.max(0.5);
    let margin = (8.0 * scale).round() as i32;
    let max_card_h = (work_area.height() - margin * 2).max(200);
    let card_h = ((README_CARD_HEIGHT * scale).round() as i32).min(max_card_h);

    let drawer_mid_y = (drawer_rect.top + drawer_rect.bottom) as f32 * 0.5;
    let target_center_y =
        drawer_mid_y + (pointer_y_screen as f32 - drawer_mid_y) * README_PARALLAX_FACTOR;
    let target_card_top = (target_center_y - card_h as f32 * 0.5).round() as i32;

    build_readme_preview_placement(
        work_area,
        drawer_rect,
        dock_edge,
        target_card_top,
        pointer_y_screen,
        dpi_scale,
    )
}

/// Builds a `ReadmePreviewPlacement` for an explicit (or smoothly interpolated) README card top
/// and drawer-side anchor Y in physical screen pixels, clamping strictly inside `work_area` and
/// dynamically sizing `connector_rect` with generous padding to avoid clipping any S-curve arc.
pub fn build_readme_preview_placement(
    work_area: PixelRect,
    drawer_rect: PixelRect,
    dock_edge: DockEdge,
    card_top_screen: i32,
    drawer_anchor_y_screen: i32,
    dpi_scale: f32,
) -> ReadmePreviewPlacement {
    let scale = dpi_scale.max(0.5);
    let margin = (8.0 * scale).round() as i32;
    let gap = (README_CONNECTOR_GAP * scale).round() as i32;
    let overlap = (README_CONNECTOR_OVERLAP * scale).round() as i32;

    let max_card_w = (work_area.width() - margin * 2).max(200);
    let max_card_h = (work_area.height() - margin * 2).max(200);
    let card_w = ((README_CARD_WIDTH * scale).round() as i32).min(max_card_w);
    let card_h = ((README_CARD_HEIGHT * scale).round() as i32).min(max_card_h);

    let left_space = drawer_rect.left - work_area.left - margin;
    let right_space = work_area.right - drawer_rect.right - margin;

    let side = if dock_edge == DockEdge::Left {
        if right_space >= card_w + gap || right_space >= left_space {
            ReadmePreviewSide::Right
        } else {
            ReadmePreviewSide::Left
        }
    } else if left_space >= card_w + gap || left_space >= right_space {
        ReadmePreviewSide::Left
    } else {
        ReadmePreviewSide::Right
    };

    let card_left = match side {
        ReadmePreviewSide::Left => {
            let max_left = (work_area.right - margin - card_w).max(work_area.left + margin);
            (drawer_rect.left - gap - card_w).clamp(work_area.left + margin, max_left)
        }
        ReadmePreviewSide::Right => {
            let max_left = (work_area.right - margin - card_w).max(work_area.left + margin);
            (drawer_rect.right + gap).clamp(work_area.left + margin, max_left)
        }
    };

    let max_top = (work_area.bottom - margin - card_h).max(work_area.top + margin);
    let card_top = card_top_screen.clamp(work_area.top + margin, max_top);
    let card_rect = PixelRect::new(card_left, card_top, card_left + card_w, card_top + card_h);

    let pad_anchor = (32.0 * scale).round() as i32;
    let card_mid_y = card_rect.top + card_h / 2;
    let card_anchor_y = card_mid_y.clamp(
        card_rect.top + pad_anchor,
        (card_rect.bottom - pad_anchor).max(card_rect.top + pad_anchor),
    );
    let drawer_pad = (16.0 * scale).round() as i32;
    let drawer_anchor_y = drawer_anchor_y_screen.clamp(
        drawer_rect.top + drawer_pad,
        (drawer_rect.bottom - drawer_pad).max(drawer_rect.top + drawer_pad),
    );

    let pad_v = (README_CONNECTOR_PAD_V * scale).round() as i32;
    let conn_top = card_anchor_y.min(drawer_anchor_y) - pad_v;
    let conn_bottom = (card_anchor_y.max(drawer_anchor_y) + pad_v).max(conn_top + pad_v * 2);

    let (conn_left, conn_right) = match side {
        ReadmePreviewSide::Left => {
            let l = card_rect.right - overlap;
            let r = (drawer_rect.left + overlap).max(l + 16);
            (l, r)
        }
        ReadmePreviewSide::Right => {
            let l = drawer_rect.right - overlap;
            let r = (card_rect.left + overlap).max(l + 16);
            (l, r)
        }
    };

    let connector_rect = PixelRect::new(conn_left, conn_top, conn_right, conn_bottom);
    let card_anchor_y_dips = (card_anchor_y - conn_top) as f32 / scale;
    let drawer_anchor_y_dips = (drawer_anchor_y - conn_top) as f32 / scale;

    ReadmePreviewPlacement {
        side,
        card_rect,
        connector_rect,
        card_anchor_y_dips,
        drawer_anchor_y_dips,
        drawer_anchor_y_screen: drawer_anchor_y,
    }
}

/// Returns `true` when screen coordinates `(x, y)` fall outside `main_rect` and optional `popup_rect`.
pub fn is_point_outside_windows(
    x: i32,
    y: i32,
    main_rect: PixelRect,
    popup_rect: Option<PixelRect>,
) -> bool {
    let in_rect = |r: PixelRect| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
    if in_rect(main_rect) {
        return false;
    }
    if let Some(p) = popup_rect {
        if in_rect(p) {
            return false;
        }
    }
    true
}

pub fn compute_event_card_rect(viewport: RectF, index: usize, scroll_y: f32) -> RectF {
    let y = viewport.top + (index as f32) * (EVENT_CARD_HEIGHT + EVENT_CARD_GAP) - scroll_y;
    RectF::new(viewport.left, y, viewport.right, y + EVENT_CARD_HEIGHT)
}

/// Returns `true` when a wrapped event summary height overflows the compact collapsed card budget.
pub fn is_event_summary_truncated(measured_summary_height: f32) -> bool {
    measured_summary_height > EVENT_CARD_SUMMARY_COLLAPSED_HEIGHT + 2.0
}

/// Computes the vertical timeline card height for collapsed vs expanded states.
pub fn compute_event_card_height(
    expanded: bool,
    measured_summary_height: f32,
    measured_meta_height: f32,
) -> f32 {
    if !expanded {
        return EVENT_CARD_HEIGHT;
    }
    let summary_h = measured_summary_height.max(EVENT_CARD_SUMMARY_COLLAPSED_HEIGHT);
    let meta_h = measured_meta_height.max(16.0);
    // Header (29) + full summary + gap (6) + divider/pad (5) + wrapped meta + footer row (22)
    (29.0 + summary_h + 6.0 + 5.0 + meta_h + 22.0).max(EVENT_CARD_HEIGHT + 18.0)
}

/// Computes the smoothly interpolated vertical timeline card height for an animated
/// `expand_progress` in `0.0..=1.0`, pushing subsequent cards smoothly in real time.
pub fn compute_event_card_height_animated(
    expand_progress: f32,
    measured_summary_height: f32,
    measured_meta_height: f32,
) -> f32 {
    let t = expand_progress.clamp(0.0, 1.0);
    if t <= 1e-4 {
        return EVENT_CARD_HEIGHT;
    }
    let expanded_h = compute_event_card_height(true, measured_summary_height, measured_meta_height);
    EVENT_CARD_HEIGHT + (expanded_h - EVENT_CARD_HEIGHT) * t
}

/// Computes stacked variable-height event card rects (in display order) and total list height.
pub fn compute_variable_event_card_rects(
    viewport: RectF,
    heights: &[f32],
    scroll_y: f32,
) -> (Vec<RectF>, f32) {
    let mut rects = Vec::with_capacity(heights.len());
    let mut y = viewport.top - scroll_y;
    let mut total_h = 0.0;
    for (i, &h) in heights.iter().enumerate() {
        let card_h = h.max(EVENT_CARD_HEIGHT);
        rects.push(RectF::new(viewport.left, y, viewport.right, y + card_h));
        y += card_h + EVENT_CARD_GAP;
        total_h += card_h;
        if i + 1 < heights.len() {
            total_h += EVENT_CARD_GAP;
        }
    }
    (rects, total_h)
}

/// Computes the scrollable summary text viewport inside the DAG bottom inspector card.
pub fn compute_dag_inspector_summary_rect(inspector: RectF) -> RectF {
    RectF::new(
        inspector.left + 10.0,
        inspector.top + 29.0,
        (inspector.right - 16.0).max(inspector.left + 20.0),
        (inspector.bottom - 31.0).max(inspector.top + 31.0),
    )
}

/// Computes the exact underline rect and padded pointer hit rect for an inline text link
/// clamped within `line_rect`.
pub fn compute_text_link_rects(
    line_rect: RectF,
    measured_text_width: f32,
    hit_pad_x: f32,
) -> (RectF, RectF) {
    let w = measured_text_width.max(0.0);
    let text_right = (line_rect.left + w).min(line_rect.right);
    let hit_right = (text_right + hit_pad_x.max(0.0)).min(line_rect.right);
    let underline_rect = RectF::new(line_rect.left, line_rect.top, text_right, line_rect.bottom);
    let hit_rect = RectF::new(line_rect.left, line_rect.top, hit_right, line_rect.bottom);
    (underline_rect, hit_rect)
}

/// Computes the internal regions of the expanded drawer in DIPs.
pub fn compute_drawer_regions(width_dips: f32, height_dips: f32) -> DrawerRegions {
    let inset = DRAWER_BORDER_WIDTH * 0.5 + 0.5;
    let frame = RectF::new(
        inset,
        inset,
        (width_dips - inset).max(inset + 1.0),
        (height_dips - inset).max(inset + 1.0),
    );
    let header = RectF::new(
        frame.left,
        frame.top,
        frame.right,
        (frame.top + HEADER_HEIGHT).min(frame.bottom),
    );
    let footer = RectF::new(
        frame.left,
        (frame.bottom - FOOTER_HEIGHT).max(header.bottom),
        frame.right,
        frame.bottom,
    );
    let body = RectF::new(frame.left, header.bottom, frame.right, footer.top);

    let sigil_size = 34.0;
    let sigil_frame = RectF::from_xywh(
        header.left + 16.0,
        header.top + (header.height() - sigil_size) * 0.5,
        sigil_size,
        sigil_size,
    );

    let close_size = 28.0;
    let collapse_button = RectF::from_xywh(
        header.right - 14.0 - close_size,
        header.top + (header.height() - close_size) * 0.5,
        close_size,
        close_size,
    );

    let settings_size = 28.0;
    let settings_button = RectF::from_xywh(
        collapse_button.left - 6.0 - settings_size,
        header.top + (header.height() - settings_size) * 0.5,
        settings_size,
        settings_size,
    );

    let theme_w = 80.0;
    let theme_h = 28.0;
    let theme_button = RectF::from_xywh(
        settings_button.left - 6.0 - theme_w,
        header.top + (header.height() - theme_h) * 0.5,
        theme_w,
        theme_h,
    );

    DrawerRegions {
        frame,
        header,
        body,
        footer,
        sigil_frame,
        theme_button,
        settings_button,
        collapse_button,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pill_window_and_visual_rect_match_design_dimensions() {
        let monitor = PixelRect::new(0, 0, 1920, 1040);
        let right_win = compute_pill_window_rect(monitor, DockEdge::Right, 0.5, 1.0);
        assert_eq!(right_win.right, 1920);
        assert_eq!(right_win.width(), PILL_WINDOW_THICKNESS as i32);
        assert_eq!(
            right_win.height(),
            (PILL_LENGTH + PILL_WINDOW_PADDING_ENDS * 2.0) as i32
        );

        let idle = compute_pill_visual_rect(
            right_win.width() as f32,
            right_win.height() as f32,
            DockEdge::Right,
            false,
        );
        assert!((idle.width() - PILL_THICKNESS_IDLE).abs() < 1e-4);
        assert!((idle.height() - PILL_LENGTH).abs() < 1e-4);

        let hovered = compute_pill_visual_rect(
            right_win.width() as f32,
            right_win.height() as f32,
            DockEdge::Right,
            true,
        );
        assert!((hovered.width() - PILL_THICKNESS_HOVER).abs() < 1e-4);

        let tip = compute_pill_tip_cap_rect(idle, DockEdge::Right);
        assert_eq!(tip.top, idle.top);
        assert!((tip.height() - PILL_TIP_CAP_LENGTH).abs() < 1e-4);
    }

    #[test]
    fn drawer_clamps_inside_negative_secondary_monitor_and_scales_with_dpi() {
        let secondary = PixelRect::new(-1920, 0, 0, 1040);
        let rect = compute_drawer_window_rect(secondary, DockEdge::Left, 0.25, 1.5);
        assert!(rect.left >= secondary.left);
        assert!(rect.right <= secondary.right);
        assert!(rect.top >= secondary.top);
        assert!(rect.bottom <= secondary.bottom);
        assert_eq!(rect.width(), (DRAWER_WIDTH * 1.5).round() as i32);
    }

    #[test]
    fn snap_edge_detection_respects_16px_threshold_on_all_four_edges() {
        let monitor = PixelRect::new(0, 0, 1920, 1040);
        assert_eq!(
            detect_snap_edge(10, 520, monitor, 16).map(|(e, _)| e),
            Some(DockEdge::Left)
        );
        assert_eq!(
            detect_snap_edge(1910, 520, monitor, 16).map(|(e, _)| e),
            Some(DockEdge::Right)
        );
        assert_eq!(
            detect_snap_edge(960, 12, monitor, 16).map(|(e, _)| e),
            Some(DockEdge::Top)
        );
        assert_eq!(
            detect_snap_edge(960, 1030, monitor, 16).map(|(e, _)| e),
            Some(DockEdge::Bottom)
        );
        assert_eq!(detect_snap_edge(500, 500, monitor, 16), None);
    }

    #[test]
    fn drawer_regions_fit_cleanly_inside_frame() {
        let regions = compute_drawer_regions(DRAWER_WIDTH, DRAWER_HEIGHT);
        assert!(regions.header.top >= regions.frame.top);
        assert_eq!(regions.body.top, regions.header.bottom);
        assert_eq!(regions.body.bottom, regions.footer.top);
        assert!(regions.sigil_frame.left > regions.header.left);
        assert!(regions.theme_button.right < regions.settings_button.left);
        assert!(regions.settings_button.right < regions.collapse_button.left);
        assert!(regions.collapse_button.right < regions.header.right);

        let detail = compute_detail_view_layout(regions.body);
        assert!(detail.status_tabs[0].right <= detail.status_tabs[1].left + 0.1);
        assert!(detail.status_tabs[1].right <= detail.status_tabs[2].left + 0.1);
        assert!(detail.github_link.top >= detail.meta_card.top);
        assert!(detail.github_link.bottom <= detail.btn_copy_prompt.top);

        let settings = compute_settings_view_layout(regions.body, 0.0);
        assert!(settings.opacity_slider_track.width() > 100.0);
        assert!(settings.blur_slider_track.width() > 100.0);
        assert!(settings.readme_delay_slider_track.width() > 100.0);
        assert!(settings.readme_lines_slider_track.width() > 100.0);
        assert!(settings.btn_autostart.top >= settings.btn_theme_light.bottom);
        assert!(settings.btn_reduced_motion.top >= settings.btn_autostart.bottom);
        assert!(settings.btn_reset_defaults.bottom <= settings.quick_card.bottom);
        assert!(settings.content_height > settings.viewport.height());
        assert!(regions.theme_button.width() >= 78.0);
    }

    #[test]
    fn readme_preview_flips_sides_for_right_vs_left_dock_and_clamps_to_monitor() {
        let monitor = PixelRect::new(0, 0, 1920, 1040);

        // Docked right -> preview sits on the left of the drawer
        let right_drawer = compute_drawer_window_rect(monitor, DockEdge::Right, 0.5, 1.0);
        let left_place =
            compute_readme_preview_placement(monitor, right_drawer, DockEdge::Right, 520, 1.0);
        assert_eq!(left_place.side, ReadmePreviewSide::Left);
        assert!(left_place.card_rect.right < right_drawer.left);
        assert!(left_place.card_rect.left >= monitor.left);
        assert!(left_place.card_rect.top >= monitor.top);
        assert!(left_place.card_rect.bottom <= monitor.bottom);

        // Docked left -> preview flips cleanly to the right of the drawer
        let left_drawer = compute_drawer_window_rect(monitor, DockEdge::Left, 0.5, 1.0);
        let right_place =
            compute_readme_preview_placement(monitor, left_drawer, DockEdge::Left, 520, 1.0);
        assert_eq!(right_place.side, ReadmePreviewSide::Right);
        assert!(right_place.card_rect.left > left_drawer.right);
        assert!(right_place.card_rect.right <= monitor.right);

        // Outside-click hit check respects both drawer and README popup rects
        assert!(!is_point_outside_windows(
            right_drawer.left + 10,
            right_drawer.top + 10,
            right_drawer,
            Some(left_place.card_rect),
        ));
        assert!(!is_point_outside_windows(
            left_place.card_rect.left + 10,
            left_place.card_rect.top + 10,
            right_drawer,
            Some(left_place.card_rect),
        ));
        assert!(is_point_outside_windows(
            50,
            50,
            right_drawer,
            Some(left_place.card_rect),
        ));
    }

    #[test]
    fn readme_preview_follows_mouse_y_with_parallax_and_non_degenerate_s_curve() {
        let monitor = PixelRect::new(0, 0, 1920, 1040);
        let right_drawer = compute_drawer_window_rect(monitor, DockEdge::Right, 0.5, 1.0);

        // Upper card vs lower card: card_rect follows pointer Y with 0.40 parallax & stays clamped,
        // while drawer anchor tracks pointer Y and README-side anchor pins to the child midpoint.
        let top_place =
            compute_readme_preview_placement(monitor, right_drawer, DockEdge::Right, 340, 1.0);
        let bot_place =
            compute_readme_preview_placement(monitor, right_drawer, DockEdge::Right, 740, 1.0);

        assert_eq!(top_place.drawer_anchor_y_screen, 340);
        assert_eq!(bot_place.drawer_anchor_y_screen, 740);
        assert!(bot_place.card_rect.top > top_place.card_rect.top);
        assert!(top_place.card_rect.top >= monitor.top + 8);
        assert!(bot_place.card_rect.bottom <= monitor.bottom - 8);

        // Verify README-side anchor is pinned at the child window vertical midpoint
        let top_expected_mid = top_place.card_rect.top + top_place.card_rect.height() / 2;
        assert_eq!(
            (top_place.connector_rect.top as f32 + top_place.card_anchor_y_dips).round() as i32,
            top_expected_mid
        );

        // Non-degenerate S-curve: README-side anchor and drawer-side anchor have opposite vertical
        // offsets for top vs bottom cards and connector bounds enclose both with generous padding.
        assert!(top_place.card_anchor_y_dips > top_place.drawer_anchor_y_dips + 20.0);
        assert!(bot_place.card_anchor_y_dips + 20.0 < bot_place.drawer_anchor_y_dips);
        assert!(
            top_place.connector_rect.height() as f32
                >= (top_place.card_anchor_y_dips - top_place.drawer_anchor_y_dips).abs()
                    + README_CONNECTOR_PAD_V * 2.0
                    - 1.0
        );
        assert!(
            bot_place.connector_rect.height() as f32
                >= (bot_place.card_anchor_y_dips - bot_place.drawer_anchor_y_dips).abs()
                    + README_CONNECTOR_PAD_V * 2.0
                    - 1.0
        );

        // Extreme pointer Y clamps safely inside a high-DPI secondary monitor
        let secondary = PixelRect::new(-1920, 0, 0, 900);
        let left_drawer = compute_drawer_window_rect(secondary, DockEdge::Left, 0.5, 1.5);
        let extreme_top =
            compute_readme_preview_placement(secondary, left_drawer, DockEdge::Left, -500, 1.5);
        let extreme_bot =
            compute_readme_preview_placement(secondary, left_drawer, DockEdge::Left, 1800, 1.5);
        assert_eq!(extreme_top.side, ReadmePreviewSide::Right);
        assert_eq!(extreme_bot.side, ReadmePreviewSide::Right);
        assert!(extreme_top.card_rect.top >= secondary.top);
        assert!(extreme_bot.card_rect.bottom <= secondary.bottom);
        assert!(extreme_top.card_rect.right <= secondary.right);
        assert!(extreme_bot.card_rect.right <= secondary.right);
    }

    #[test]
    fn text_link_rects_match_measured_width_and_clamp_to_line() {
        let line = RectF::from_xywh(24.0, 120.0, 360.0, 18.0);
        let (ul, hit) = compute_text_link_rects(line, 140.0, 6.0);
        assert_eq!(ul.left, 24.0);
        assert_eq!(ul.right, 164.0);
        assert_eq!(hit.left, 24.0);
        assert_eq!(hit.right, 170.0);

        let (ul_clamped, hit_clamped) = compute_text_link_rects(line, 500.0, 6.0);
        assert_eq!(ul_clamped.right, line.right);
        assert_eq!(hit_clamped.right, line.right);
    }

    #[test]
    fn variable_event_cards_and_dag_inspector_viewport_compute_cleanly() {
        assert!(!is_event_summary_truncated(28.0));
        assert!(is_event_summary_truncated(48.0));

        let collapsed_h = compute_event_card_height(false, 96.0, 32.0);
        assert_eq!(collapsed_h, EVENT_CARD_HEIGHT);

        let expanded_h = compute_event_card_height(true, 96.0, 32.0);
        assert!(expanded_h > collapsed_h + 70.0);

        let anim_0 = compute_event_card_height_animated(0.0, 96.0, 32.0);
        let anim_half = compute_event_card_height_animated(0.5, 96.0, 32.0);
        let anim_1 = compute_event_card_height_animated(1.0, 96.0, 32.0);
        assert_eq!(anim_0, collapsed_h);
        assert_eq!(anim_1, expanded_h);
        assert!((anim_half - (collapsed_h + expanded_h) * 0.5).abs() < 1e-4);
        assert_eq!(compute_event_card_height_animated(-0.2, 96.0, 32.0), collapsed_h);
        assert_eq!(compute_event_card_height_animated(1.5, 96.0, 32.0), expanded_h);

        let viewport = RectF::from_xywh(14.0, 200.0, 390.0, 300.0);
        let heights = [collapsed_h, expanded_h, collapsed_h];
        let (rects, total_h) = compute_variable_event_card_rects(viewport, &heights, 12.0);
        assert_eq!(rects.len(), 3);
        assert!((rects[0].top - (200.0 - 12.0)).abs() < 1e-4);
        assert!((rects[1].top - (rects[0].bottom + EVENT_CARD_GAP)).abs() < 1e-4);
        assert!((rects[2].top - (rects[1].bottom + EVENT_CARD_GAP)).abs() < 1e-4);
        assert!((total_h - (collapsed_h * 2.0 + expanded_h + EVENT_CARD_GAP * 2.0)).abs() < 1e-4);

        let inspector = RectF::from_xywh(14.0, 480.0, 390.0, 108.0);
        let summary = compute_dag_inspector_summary_rect(inspector);
        assert!(summary.left > inspector.left);
        assert!(summary.right < inspector.right);
        assert!(summary.height() >= 40.0);
    }

    #[test]
    fn list_sort_bar_and_drag_insert_geometry_stay_consistent() {
        let regions = compute_drawer_regions(DRAWER_WIDTH, DRAWER_HEIGHT);
        let list = compute_list_view_layout(regions.body);
        assert!(list.sort_bar.top >= list.filter_bar.bottom);
        assert!(list.list_viewport.top >= list.sort_bar.bottom);
        assert!(list.sort_mode_button.right < list.sort_dir_button.left);
        assert!(list.sort_dir_button.right <= list.sort_bar.right);

        let vp = list.list_viewport;
        let pitch = PROJECT_CARD_HEIGHT + PROJECT_CARD_GAP;
        assert_eq!(compute_drag_insert_index(vp, 0, 0.0, vp.top), 0);
        assert_eq!(compute_drag_insert_index(vp, 4, 0.0, vp.top + 10.0), 0);
        assert_eq!(
            compute_drag_insert_index(vp, 4, 0.0, vp.top + PROJECT_CARD_HEIGHT * 0.5 + 1.0),
            1
        );
        assert_eq!(
            compute_drag_insert_index(vp, 4, 0.0, vp.top + pitch * 2.0 + PROJECT_CARD_HEIGHT * 0.6),
            3
        );
        assert_eq!(compute_drag_insert_index(vp, 4, 0.0, vp.top + pitch * 10.0), 4);

        let y0 = compute_drag_insert_y(vp, 0, 4, 0.0);
        let y1 = compute_drag_insert_y(vp, 1, 4, 0.0);
        assert!(y1 > y0 + PROJECT_CARD_HEIGHT);
        assert!((y1 - (vp.top + PROJECT_CARD_HEIGHT + PROJECT_CARD_GAP * 0.5)).abs() < 1e-4);
    }
}
