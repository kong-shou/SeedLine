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
    pub list_viewport: RectF,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DetailViewLayout {
    pub sub_header: RectF,
    pub back_button: RectF,
    pub title_area: RectF,
    pub meta_card: RectF,
    pub btn_copy_prompt: RectF,
    pub btn_open_folder: RectF,
    pub btn_open_github: RectF,
    pub view_switcher: RectF,
    pub view_tabs: [RectF; 2],
    pub timeline_viewport: RectF,
    pub dag_canvas: RectF,
    pub dag_inspector: RectF,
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

    let list_viewport = RectF::new(
        body.left + pad_x,
        (filter_bar.bottom + 10.0).min(body.bottom),
        body.right - pad_x,
        (body.bottom - 10.0).max(filter_bar.bottom + 10.0),
    );

    ListViewLayout {
        filter_bar,
        filter_tabs,
        list_viewport,
    }
}

pub fn compute_project_card_rect(viewport: RectF, index: usize, scroll_y: f32) -> RectF {
    let y = viewport.top + (index as f32) * (PROJECT_CARD_HEIGHT + PROJECT_CARD_GAP) - scroll_y;
    RectF::new(viewport.left, y, viewport.right, y + PROJECT_CARD_HEIGHT)
}

pub fn compute_detail_view_layout(body: RectF) -> DetailViewLayout {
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

    let meta_card = RectF::new(
        body.left + pad_x,
        (sub_header.bottom + 8.0).min(body.bottom),
        body.right - pad_x,
        (sub_header.bottom + 128.0).min(body.bottom),
    );

    let btn_gap = 6.0;
    let btn_h = 26.0;
    let btn_y = (meta_card.bottom - 10.0 - btn_h).max(meta_card.top + 10.0);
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
        (meta_card.bottom + 10.0).min(body.bottom),
        body.right - pad_x,
        (meta_card.bottom + 40.0).min(body.bottom),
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
        (view_switcher.bottom + 10.0).min(body.bottom),
        body.right - pad_x,
        (body.bottom - 10.0).max(view_switcher.bottom + 10.0),
    );

    let inspector_h = 114.0_f32.min((timeline_viewport.height() * 0.40).max(64.0));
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
        meta_card,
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

pub fn compute_event_card_rect(viewport: RectF, index: usize, scroll_y: f32) -> RectF {
    let y = viewport.top + (index as f32) * (EVENT_CARD_HEIGHT + EVENT_CARD_GAP) - scroll_y;
    RectF::new(viewport.left, y, viewport.right, y + EVENT_CARD_HEIGHT)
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

    let theme_w = 78.0;
    let theme_h = 28.0;
    let theme_button = RectF::from_xywh(
        collapse_button.left - 8.0 - theme_w,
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
        assert!(regions.theme_button.right < regions.collapse_button.left);
        assert!(regions.collapse_button.right < regions.header.right);
    }
}
