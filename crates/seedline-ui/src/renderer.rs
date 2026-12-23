use std::collections::HashSet;
use std::mem::{size_of, ManuallyDrop};
use std::ptr::null_mut;

use seedline_core::{
    DockEdge, EventType, ProjectDetail, ProjectStatus, ProjectSummary, ThemeMode, TimelineEvent,
    UiPreferences,
};
use windows::core::{w, IUnknown, Interface, PCWSTR};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_PIXEL_FORMAT,
    D2D_POINT_2F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1Geometry, ID2D1PathGeometry,
    ID2D1StrokeStyle, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_CAP_STYLE_ROUND,
    D2D1_DASH_STYLE_DASH, D2D1_DASH_STYLE_SOLID, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_LAYER_OPTIONS_NONE, D2D1_LAYER_PARAMETERS,
    D2D1_LINE_JOIN_ROUND, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT,
    D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_ITALIC,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_HIT_TEST_METRICS, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, DIB_RGB_COLORS, GetDC, HBITMAP,
    HDC, ReleaseDC, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};

use crate::anim::{lerp, lerp_rgba, subdivide_cubic_bezier, MotionEngine};
use crate::layout::{
    compute_dag_inspector_summary_rect, compute_detail_view_layout, compute_drag_insert_y,
    compute_drawer_regions, compute_event_card_height_animated, compute_list_view_layout,
    compute_pill_tip_cap_rect, compute_pill_visual_rect_animated, compute_project_card_rect,
    compute_settings_view_layout, compute_text_link_rects, compute_variable_event_card_rects,
    is_event_summary_truncated, PixelRect, PointF, ReadmePreviewSide, RectF, DRAWER_BORDER_WIDTH,
    DRAWER_RADIUS, EVENT_CARD_GAP, EVENT_CARD_SUMMARY_COLLAPSED_HEIGHT, PROJECT_CARD_HEIGHT,
    README_CONNECTOR_OVERLAP, README_FOOTER_HEIGHT, README_HEADER_HEIGHT, README_RADIUS,
};
use crate::markdown::{flatten_spans, ListMarker, MarkdownDocument, MdBlock, MdSpan};
use crate::model::{
    clamp_vertical_scroll, compute_drawer_surface_alphas, event_type_label,
    format_expanded_event_meta, format_github_link_text, format_readme_delay_label,
    format_short_timestamp, project_sort_dir_label, project_sort_mode_label, status_label,
    DagLayout, ProjectFilter, ReadmePreviewContent, SettingsSlider, TimelineViewMode,
    PROJECT_STATUSES,
};
use crate::theme::{Rgba, ThemePalette};
use seedline_core::ProjectSortMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawerHoverTarget {
    None,
    Sigil,
    ThemeButton,
    SettingsButton,
    CollapseButton,
    FilterTab(usize),
    SortModeButton,
    SortDirButton,
    ProjectCard(usize),
    BackButton,
    StatusTab(usize),
    GithubLink,
    CopyPromptButton,
    OpenFolderButton,
    OpenGithubButton,
    ViewTab(usize),
    TimelineEventCard(usize),
    DagNode(usize),
    SettingsBackButton,
    OpacitySlider,
    BlurSlider,
    SettingsAutoCollapse,
    ReadmeDelaySlider,
    ReadmeLinesSlider,
    SettingsThemeLight,
    SettingsThemeDark,
    SettingsAutostart,
    SettingsReducedMotion,
    SettingsResetDefaults,
}

#[derive(Debug, Clone, Copy)]
pub struct ListDragRenderState {
    pub from_idx: usize,
    pub insert_idx: usize,
    pub current_y_dips: f32,
    pub grab_offset_y_dips: f32,
}

pub enum DrawerViewState<'a> {
    List {
        filter: ProjectFilter,
        sort_mode: ProjectSortMode,
        sort_desc: bool,
        projects: &'a [&'a ProjectSummary],
        scroll_y: f32,
        drag: Option<ListDragRenderState>,
    },
    Detail {
        detail: &'a ProjectDetail,
        mode: TimelineViewMode,
        timeline_scroll_y: f32,
        expanded_event_ids: &'a HashSet<String>,
        dag: &'a DagLayout,
        dag_scroll_x: f32,
        dag_scroll_y: f32,
        dag_inspector_scroll_y: f32,
        selected_event_index: Option<usize>,
    },
    Settings {
        active_slider: Option<SettingsSlider>,
        scroll_y: f32,
    },
}

pub struct DrawerRenderState<'a> {
    pub prefs: &'a UiPreferences,
    pub total_project_count: usize,
    pub hover: DrawerHoverTarget,
    pub view: DrawerViewState<'a>,
    pub toast: Option<&'a str>,
    pub motion: &'a MotionEngine,
}

#[derive(Debug, Clone, Copy)]
pub struct VerticalEventMetric {
    pub event_index: usize,
    pub card_height: f32,
    pub summary_height: f32,
    pub truncated: bool,
    pub expand_progress: f32,
}

pub struct Renderer {
    d2d_factory: ID2D1Factory,
    dwrite_factory: IDWriteFactory,
    dc_target: ID2D1DCRenderTarget,
    round_stroke: ID2D1StrokeStyle,
    dashed_stroke: ID2D1StrokeStyle,
    fmt_title: IDWriteTextFormat,
    fmt_card_title: IDWriteTextFormat,
    fmt_subtitle: IDWriteTextFormat,
    fmt_body: IDWriteTextFormat,
    fmt_body_top: IDWriteTextFormat,
    fmt_node_summary: IDWriteTextFormat,
    fmt_badge: IDWriteTextFormat,
    fmt_small: IDWriteTextFormat,
    fmt_small_right: IDWriteTextFormat,
    fmt_footer: IDWriteTextFormat,
    fmt_footer_right: IDWriteTextFormat,
    fmt_center_muted: IDWriteTextFormat,
    fmt_md_h1: IDWriteTextFormat,
    fmt_md_h2: IDWriteTextFormat,
    fmt_md_h3: IDWriteTextFormat,
    fmt_md_code: IDWriteTextFormat,
    fmt_md_table: IDWriteTextFormat,
}

impl Renderer {
    pub fn new() -> Result<Self, String> {
        unsafe {
            let d2d_factory: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                    .map_err(|e| format!("D2D1CreateFactory failed: {e}"))?;

            let dwrite_factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|e| format!("DWriteCreateFactory failed: {e}"))?;

            let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };

            let dc_target = d2d_factory
                .CreateDCRenderTarget(&rt_props)
                .map_err(|e| format!("CreateDCRenderTarget failed: {e}"))?;
            dc_target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);

            let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 10.0,
                dashStyle: D2D1_DASH_STYLE_SOLID,
                dashOffset: 0.0,
            };
            let round_stroke = d2d_factory
                .CreateStrokeStyle(&stroke_props, None)
                .map_err(|e| format!("CreateStrokeStyle(solid) failed: {e}"))?;

            let dash_props = D2D1_STROKE_STYLE_PROPERTIES {
                dashStyle: D2D1_DASH_STYLE_DASH,
                ..stroke_props
            };
            let dashed_stroke = d2d_factory
                .CreateStrokeStyle(&dash_props, None)
                .map_err(|e| format!("CreateStrokeStyle(dashed) failed: {e}"))?;

            let fmt_title = create_text_format(
                &dwrite_factory,
                15.5,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                DWRITE_WORD_WRAPPING_NO_WRAP,
            )?;
            let fmt_card_title = create_text_format(
                &dwrite_factory,
                13.5,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                DWRITE_WORD_WRAPPING_NO_WRAP,
            )?;
            let fmt_subtitle = create_text_format(
                &dwrite_factory,
                10.5,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                DWRITE_WORD_WRAPPING_NO_WRAP,
            )?;
            let fmt_body = create_text_format(
                &dwrite_factory,
                12.0,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                DWRITE_WORD_WRAPPING_WRAP,
            )?;
            let fmt_body_top = create_text_format(
                &dwrite_factory,
                11.5,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                DWRITE_WORD_WRAPPING_WRAP,
            )?;
            let fmt_node_summary = create_text_format(
                &dwrite_factory,
                10.5,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                DWRITE_WORD_WRAPPING_WRAP,
            )?;
            let fmt_badge = create_text_format(
                &dwrite_factory,
                11.0,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                DWRITE_WORD_WRAPPING_NO_WRAP,
            )?;
            let fmt_small = create_text_format(
                &dwrite_factory,
                10.5,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                DWRITE_WORD_WRAPPING_NO_WRAP,
            )?;
            let fmt_small_right = create_text_format(
                &dwrite_factory,
                10.0,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_TRAILING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                DWRITE_WORD_WRAPPING_NO_WRAP,
            )?;
            let fmt_footer = create_text_format(
                &dwrite_factory,
                10.5,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                DWRITE_WORD_WRAPPING_NO_WRAP,
            )?;
            let fmt_footer_right = create_text_format(
                &dwrite_factory,
                10.5,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_TRAILING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                DWRITE_WORD_WRAPPING_NO_WRAP,
            )?;
            let fmt_center_muted = create_text_format(
                &dwrite_factory,
                12.0,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                DWRITE_WORD_WRAPPING_WRAP,
            )?;
            let fmt_md_h1 = create_text_format(
                &dwrite_factory,
                16.0,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                DWRITE_WORD_WRAPPING_WRAP,
            )?;
            let fmt_md_h2 = create_text_format(
                &dwrite_factory,
                13.8,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                DWRITE_WORD_WRAPPING_WRAP,
            )?;
            let fmt_md_h3 = create_text_format(
                &dwrite_factory,
                12.4,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                DWRITE_WORD_WRAPPING_WRAP,
            )?;
            let fmt_md_code = create_text_format_with_family(
                &dwrite_factory,
                w!("Consolas"),
                10.5,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                DWRITE_WORD_WRAPPING_WRAP,
            )?;
            let fmt_md_table = create_text_format(
                &dwrite_factory,
                10.5,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                DWRITE_WORD_WRAPPING_WRAP,
            )?;

            Ok(Self {
                d2d_factory,
                dwrite_factory,
                dc_target,
                round_stroke,
                dashed_stroke,
                fmt_title,
                fmt_card_title,
                fmt_subtitle,
                fmt_body,
                fmt_body_top,
                fmt_node_summary,
                fmt_badge,
                fmt_small,
                fmt_small_right,
                fmt_footer,
                fmt_footer_right,
                fmt_center_muted,
                fmt_md_h1,
                fmt_md_h2,
                fmt_md_h3,
                fmt_md_code,
                fmt_md_table,
            })
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_pill(
        &self,
        hwnd: HWND,
        rect: PixelRect,
        dpi_scale: f32,
        edge: DockEdge,
        palette: ThemePalette,
        hover_t: f32,
        has_unread_node: bool,
        pulse_intensity: f32,
    ) -> Result<(), String> {
        let w_dips = rect.width() as f32 / dpi_scale;
        let h_dips = rect.height() as f32 / dpi_scale;

        self.present_layered(hwnd, rect, dpi_scale, || {
            let pill = compute_pill_visual_rect_animated(w_dips, h_dips, edge, hover_t);
            let radius = pill.width().min(pill.height()) * 0.5;
            let pill_rr = D2D1_ROUNDED_RECT {
                rect: pill.to_d2d(),
                radiusX: radius,
                radiusY: radius,
            };

            let fill_color = lerp_rgba(palette.moss.with_alpha(0.92), palette.primary, hover_t);
            let fill_brush = self.brush(fill_color)?;
            let gold_brush = self.brush(palette.gold)?;

            unsafe {
                self.dc_target.FillRoundedRectangle(&pill_rr, &fill_brush);

                // Tiny antique gold tip cap at the top / leading end of the pill bar
                let tip_rect = compute_pill_tip_cap_rect(pill, edge);
                let tip_r = tip_rect.width().min(tip_rect.height()) * 0.5;
                let tip_rr = D2D1_ROUNDED_RECT {
                    rect: tip_rect.to_d2d(),
                    radiusX: tip_r,
                    radiusY: tip_r,
                };
                self.dc_target.FillRoundedRectangle(&tip_rr, &gold_brush);

                // Crisp 1px antique gold rim
                self.dc_target
                    .DrawRoundedRectangle(&pill_rr, &gold_brush, 1.0, None);

                // New-node gold indicator dot: pulses 2-3 times on arrival, then stays steady
                if has_unread_node {
                    let dot_center = match edge {
                        DockEdge::Left | DockEdge::Right => D2D_POINT_2F {
                            x: (pill.left + pill.right) * 0.5,
                            y: pill.top + 4.5,
                        },
                        DockEdge::Top | DockEdge::Bottom => D2D_POINT_2F {
                            x: pill.left + 4.5,
                            y: (pill.top + pill.bottom) * 0.5,
                        },
                    };
                    let halo_r = lerp(3.0, 4.9, pulse_intensity);
                    let halo_a = lerp(0.38, 0.85, pulse_intensity);
                    let halo = D2D1_ELLIPSE {
                        point: dot_center,
                        radiusX: halo_r,
                        radiusY: halo_r,
                    };
                    let dot = D2D1_ELLIPSE {
                        point: dot_center,
                        radiusX: lerp(1.9, 2.35, pulse_intensity),
                        radiusY: lerp(1.9, 2.35, pulse_intensity),
                    };
                    let halo_brush = self.brush(palette.gold.with_alpha(halo_a))?;
                    let core_brush = self.brush(palette.gold_soft)?;
                    self.dc_target.FillEllipse(&halo, &halo_brush);
                    self.dc_target.FillEllipse(&dot, &core_brush);
                }
            }

            Ok(())
        })
    }

    pub fn render_drawer(
        &self,
        hwnd: HWND,
        rect: PixelRect,
        dpi_scale: f32,
        palette: ThemePalette,
        state: &DrawerRenderState<'_>,
    ) -> Result<(), String> {
        let w_dips = rect.width() as f32 / dpi_scale;
        let h_dips = rect.height() as f32 / dpi_scale;

        self.present_layered(hwnd, rect, dpi_scale, || {
            let regions = compute_drawer_regions(w_dips, h_dips);
            let outer_rr = D2D1_ROUNDED_RECT {
                rect: regions.frame.to_d2d(),
                radiusX: DRAWER_RADIUS,
                radiusY: DRAWER_RADIUS,
            };

            let alpha = state.motion.drawer_alpha();
            if alpha <= 0.005 {
                return Ok(());
            }

            // Compute Drawer Expand / Collapse transform (slide from dock edge + subtle 0.97 -> 1.0 scale)
            let slide = state.motion.drawer_slide_dips();
            let (sx, sy) = match state.prefs.dock_edge {
                DockEdge::Right => (slide, 0.0),
                DockEdge::Left => (-slide, 0.0),
                DockEdge::Top => (0.0, -slide),
                DockEdge::Bottom => (0.0, slide),
            };
            let cx = w_dips * 0.5;
            let cy = h_dips * 0.5;
            let scale = state.motion.drawer_scale();
            let root_xform = mat_mul(mat_scale_about(scale, cx, cy), mat_translate(sx, sy));

            let alphas = compute_drawer_surface_alphas(
                state.prefs.window_opacity,
                state.prefs.backdrop_blur,
            );
            let card_alpha = alphas.card_overlay_alpha;

            let surface_brush = self.brush(palette.surface.with_alpha(alphas.body_alpha))?;
            let surface2_brush = self.brush(palette.surface_2.with_alpha(alphas.chrome_alpha))?;
            let border_brush = self.brush(palette.border)?;
            let gold_brush = self.brush(palette.gold.with_alpha(alpha))?;

            let clip_geo = unsafe {
                self.d2d_factory
                    .CreateRoundedRectangleGeometry(&outer_rr)
                    .map_err(|e| format!("CreateRoundedRectangleGeometry failed: {e}"))?
            };
            let clip_mask: ID2D1Geometry = clip_geo
                .cast()
                .map_err(|e| format!("cast clip geometry failed: {e}"))?;

            let mut layer_params = D2D1_LAYER_PARAMETERS {
                contentBounds: regions.frame.to_d2d(),
                geometricMask: ManuallyDrop::new(Some(clip_mask)),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: alpha,
                opacityBrush: ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS_NONE,
            };

            unsafe {
                self.dc_target.SetTransform(&root_xform);
                self.dc_target.PushLayer(&layer_params, None);

                // 1. Body backdrop only (disjoint from header & footer so alpha never double-stacks)
                self.dc_target
                    .FillRectangle(&regions.body.to_d2d(), &surface_brush);

                // 2. Background decorative layer with delayed 4-6px vine parallax
                let vine_px = state.motion.vine_parallax;
                let (vx, vy) = match state.prefs.dock_edge {
                    DockEdge::Right => (vine_px, 0.0),
                    DockEdge::Left => (-vine_px, 0.0),
                    DockEdge::Top => (0.0, -vine_px),
                    DockEdge::Bottom => (0.0, vine_px),
                };
                self.draw_background_motifs(regions.body, palette, vx, vy)?;

                // 3. Header surface & divider
                self.dc_target
                    .FillRectangle(&regions.header.to_d2d(), &surface2_brush);
                self.dc_target.DrawLine(
                    D2D_POINT_2F {
                        x: regions.header.left,
                        y: regions.header.bottom,
                    },
                    D2D_POINT_2F {
                        x: regions.header.right,
                        y: regions.header.bottom,
                    },
                    &border_brush,
                    1.0,
                    None,
                );
                self.draw_header_contents(regions, palette, state, root_xform)?;

                // 4. Body content with List <-> Detail horizontal slide + fade transition
                let page_dx = state.motion.page_slide_x_dips();
                let page_alpha = state.motion.page_alpha();
                let body_xform = mat_mul(mat_translate(page_dx, 0.0), root_xform);
                let mut page_layer = D2D1_LAYER_PARAMETERS {
                    contentBounds: regions.body.to_d2d(),
                    geometricMask: ManuallyDrop::new(None),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: Matrix3x2::identity(),
                    opacity: page_alpha,
                    opacityBrush: ManuallyDrop::new(None),
                    layerOptions: D2D1_LAYER_OPTIONS_NONE,
                };

                self.dc_target.PushLayer(&page_layer, None);
                self.dc_target.SetTransform(&body_xform);

                match &state.view {
                    DrawerViewState::List {
                        filter,
                        sort_mode,
                        sort_desc,
                        projects,
                        scroll_y,
                        drag,
                    } => {
                        self.draw_project_list_view(
                            regions.body,
                            palette,
                            card_alpha,
                            *filter,
                            *sort_mode,
                            *sort_desc,
                            projects,
                            *scroll_y,
                            *drag,
                            state.hover,
                            state.motion,
                            body_xform,
                        )?;
                    }
                    DrawerViewState::Detail {
                        detail,
                        mode,
                        timeline_scroll_y,
                        expanded_event_ids,
                        dag,
                        dag_scroll_x,
                        dag_scroll_y,
                        dag_inspector_scroll_y,
                        selected_event_index,
                    } => {
                        self.draw_project_detail_view(
                            regions.body,
                            palette,
                            card_alpha,
                            detail,
                            *mode,
                            *timeline_scroll_y,
                            expanded_event_ids,
                            dag,
                            *dag_scroll_x,
                            *dag_scroll_y,
                            *dag_inspector_scroll_y,
                            *selected_event_index,
                            state.hover,
                            state.motion,
                            body_xform,
                        )?;
                    }
                    DrawerViewState::Settings {
                        active_slider,
                        scroll_y,
                    } => {
                        self.draw_settings_view(
                            regions.body,
                            palette,
                            card_alpha,
                            state.prefs,
                            *active_slider,
                            *scroll_y,
                            state.hover,
                            state.motion,
                        )?;
                    }
                }

                self.dc_target.SetTransform(&root_xform);
                self.dc_target.PopLayer();
                ManuallyDrop::drop(&mut page_layer.geometricMask);

                // 5. Floating toast feedback (animated slide-in & fade-out over 1.5s)
                if let Some(msg) = state.toast {
                    let (t_alpha, t_dy) = state.motion.toast_visual();
                    if t_alpha > 0.01 {
                        self.draw_toast(regions.body, palette, msg, t_alpha, t_dy)?;
                    }
                }

                // 6. Footer status bar
                self.dc_target
                    .FillRectangle(&regions.footer.to_d2d(), &surface2_brush);
                self.dc_target.DrawLine(
                    D2D_POINT_2F {
                        x: regions.footer.left,
                        y: regions.footer.top,
                    },
                    D2D_POINT_2F {
                        x: regions.footer.right,
                        y: regions.footer.top,
                    },
                    &border_brush,
                    1.0,
                    None,
                );
                self.draw_footer_contents(regions.footer, palette, state)?;

                self.dc_target.PopLayer();
                ManuallyDrop::drop(&mut layer_params.geometricMask);

                // 7. Crisp 1.5px Sumeru antique gold outer border (clean, zero vines hugging the border)
                self.dc_target.DrawRoundedRectangle(
                    &outer_rr,
                    &gold_brush,
                    DRAWER_BORDER_WIDTH,
                    None,
                );

                self.dc_target.SetTransform(&Matrix3x2::identity());
            }

            Ok(())
        })
    }

    pub fn render_snap_preview(
        &self,
        hwnd: HWND,
        rect: PixelRect,
        dpi_scale: f32,
        palette: ThemePalette,
    ) -> Result<(), String> {
        let w_dips = rect.width() as f32 / dpi_scale;
        let h_dips = rect.height() as f32 / dpi_scale;

        self.present_layered(hwnd, rect, dpi_scale, || {
            let box_rect = RectF::new(1.0, 1.0, (w_dips - 1.0).max(2.0), (h_dips - 1.0).max(2.0));
            let radius = box_rect.width().min(box_rect.height()) * 0.5;
            let rr = D2D1_ROUNDED_RECT {
                rect: box_rect.to_d2d(),
                radiusX: radius,
                radiusY: radius,
            };
            let fill = self.brush(palette.primary.with_alpha(0.32))?;
            let border = self.brush(palette.gold.with_alpha(0.85))?;
            unsafe {
                self.dc_target.FillRoundedRectangle(&rr, &fill);
                self.dc_target.DrawRoundedRectangle(&rr, &border, 1.2, None);
            }
            Ok(())
        })
    }

    /// Measures the exact rendered DIP height of a parsed Markdown document for scrolling & scrollbar.
    pub fn measure_readme_markdown_height(&self, doc: &MarkdownDocument, max_width: f32) -> f32 {
        if doc.blocks.is_empty() {
            return 0.0;
        }
        let w = max_width.max(24.0);
        let total = self
            .layout_or_draw_md_blocks(&doc.blocks, 0.0, 0.0, w, 0.0, 0.0, None)
            .unwrap_or(0.0);
        (total + 8.0).max(0.0)
    }

    fn create_rich_md_layout(
        &self,
        spans: &[MdSpan],
        base_format: &IDWriteTextFormat,
        base_size: f32,
        max_width: f32,
        default_bold: bool,
        draw_palette: Option<ThemePalette>,
    ) -> Result<(IDWriteTextLayout, f32, Vec<(u32, u32)>), String> {
        let flat = flatten_spans(spans);
        let max_w = max_width.max(12.0);
        let wide: Vec<u16> = flat.text.encode_utf16().collect();

        unsafe {
            let layout = self
                .dwrite_factory
                .CreateTextLayout(&wide, base_format, max_w, 16000.0)
                .map_err(|e| format!("CreateTextLayout(md) failed: {e}"))?;

            if default_bold && !wide.is_empty() {
                let full = DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: wide.len() as u32,
                };
                let _ = layout.SetFontWeight(DWRITE_FONT_WEIGHT_BOLD, full);
            }

            let mut code_ranges = Vec::new();

            for &(start, len, st) in &flat.ranges {
                let range = DWRITE_TEXT_RANGE {
                    startPosition: start,
                    length: len,
                };
                if st.bold {
                    let _ = layout.SetFontWeight(DWRITE_FONT_WEIGHT_BOLD, range);
                }
                if st.italic {
                    let _ = layout.SetFontStyle(DWRITE_FONT_STYLE_ITALIC, range);
                }
                if st.strikethrough {
                    let _ = layout.SetStrikethrough(true, range);
                }
                if st.code {
                    let _ = layout.SetFontFamilyName(w!("Consolas"), range);
                    let _ = layout.SetFontSize((base_size * 0.90).max(9.5), range);
                    code_ranges.push((start, len));
                }
                if st.link {
                    let _ = layout.SetUnderline(true, range);
                }

                if let Some(palette) = draw_palette {
                    let override_color = if st.link {
                        Some(palette.primary)
                    } else if st.code {
                        Some(palette.gold_deep)
                    } else if st.strikethrough {
                        Some(palette.text_subtle)
                    } else {
                        None
                    };
                    if let Some(color) = override_color {
                        if let Ok(b) = self.brush(color) {
                            if let Ok(unk) = b.cast::<IUnknown>() {
                                let _ = layout.SetDrawingEffect(&unk, range);
                            }
                        }
                    }
                }
            }

            let mut metrics = DWRITE_TEXT_METRICS::default();
            let height = if layout.GetMetrics(&mut metrics).is_ok() {
                metrics.height.max(base_size + 2.0)
            } else {
                base_size + 4.0
            };

            Ok((layout, height, code_ranges))
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_rich_md_layout(
        &self,
        origin_x: f32,
        origin_y: f32,
        layout: &IDWriteTextLayout,
        code_ranges: &[(u32, u32)],
        default_color: Rgba,
        palette: ThemePalette,
        card_alpha: f32,
    ) -> Result<(), String> {
        unsafe {
            if !code_ranges.is_empty() {
                let pill_fill =
                    self.brush(palette.surface_2.with_alpha((card_alpha + 0.14).min(0.95)))?;
                let pill_border = self.brush(palette.border)?;

                for &(start, len) in code_ranges {
                    let mut actual_count: u32 = 0;
                    let _ = layout.HitTestTextRange(start, len, 0.0, 0.0, None, &mut actual_count);
                    if actual_count == 0 {
                        continue;
                    }
                    let mut hits = vec![DWRITE_HIT_TEST_METRICS::default(); actual_count as usize];
                    if layout
                        .HitTestTextRange(start, len, 0.0, 0.0, Some(&mut hits), &mut actual_count)
                        .is_ok()
                    {
                        for m in hits.iter().take(actual_count as usize) {
                            if m.width <= 0.5 || m.height <= 0.5 {
                                continue;
                            }
                            let rr = D2D1_ROUNDED_RECT {
                                rect: RectF::new(
                                    origin_x + m.left - 2.0,
                                    origin_y + m.top - 0.5,
                                    origin_x + m.left + m.width + 2.0,
                                    origin_y + m.top + m.height + 0.5,
                                )
                                .to_d2d(),
                                radiusX: 3.5,
                                radiusY: 3.5,
                            };
                            self.dc_target.FillRoundedRectangle(&rr, &pill_fill);
                            self.dc_target
                                .DrawRoundedRectangle(&rr, &pill_border, 0.8, None);
                        }
                    }
                }
            }

            let default_brush = self.brush(default_color)?;
            self.dc_target.DrawTextLayout(
                D2D_POINT_2F {
                    x: origin_x,
                    y: origin_y,
                },
                layout,
                &default_brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
        Ok(())
    }

    fn measure_plain_code_height(&self, code: &str, max_width: f32) -> (Option<IDWriteTextLayout>, f32) {
        let max_w = max_width.max(16.0);
        let wide: Vec<u16> = code.encode_utf16().collect();
        if wide.is_empty() {
            return (None, 15.0);
        }
        unsafe {
            if let Ok(layout) =
                self.dwrite_factory
                    .CreateTextLayout(&wide, &self.fmt_md_code, max_w, 16000.0)
            {
                let mut metrics = DWRITE_TEXT_METRICS::default();
                let h = if layout.GetMetrics(&mut metrics).is_ok() {
                    metrics.height.max(15.0)
                } else {
                    15.0
                };
                return (Some(layout), h);
            }
        }
        (None, 15.0)
    }

    #[allow(clippy::too_many_arguments)]
    fn layout_or_draw_md_blocks(
        &self,
        blocks: &[MdBlock],
        x: f32,
        start_y: f32,
        max_width: f32,
        clip_top: f32,
        clip_bottom: f32,
        draw_ctx: Option<(ThemePalette, f32)>,
    ) -> Result<f32, String> {
        let mut y = start_y;
        let palette_opt = draw_ctx.map(|(p, _)| p);

        for (idx, block) in blocks.iter().enumerate() {
            match block {
                MdBlock::Heading { level, spans } => {
                    if idx > 0 {
                        y += if *level <= 2 { 5.0 } else { 3.0 };
                    }
                    let (fmt, base_size, default_bold) = match *level {
                        1 => (&self.fmt_md_h1, 16.0, true),
                        2 => (&self.fmt_md_h2, 13.8, true),
                        3 => (&self.fmt_md_h3, 12.4, false),
                        _ => (&self.fmt_body_top, 11.5, true),
                    };
                    let (layout, h, code_ranges) = self.create_rich_md_layout(
                        spans,
                        fmt,
                        base_size,
                        max_width,
                        default_bold,
                        palette_opt,
                    )?;
                    let rule_extra = if *level <= 2 { 5.0 } else { 0.0 };
                    let block_bottom = y + h + rule_extra;

                    if let Some((palette, card_alpha)) = draw_ctx {
                        if block_bottom >= clip_top - 24.0 && y <= clip_bottom + 24.0 {
                            let color = match *level {
                                1 | 2 => palette.text,
                                3 => palette.primary,
                                _ => palette.text_muted,
                            };
                            self.draw_rich_md_layout(
                                x,
                                y,
                                &layout,
                                &code_ranges,
                                color,
                                palette,
                                card_alpha,
                            )?;
                            if *level <= 2 {
                                let line_y = y + h + 3.5;
                                let line_color = if *level == 1 {
                                    palette.gold.with_alpha(0.65)
                                } else {
                                    palette.border
                                };
                                let lb = self.brush(line_color)?;
                                unsafe {
                                    self.dc_target.DrawLine(
                                        D2D_POINT_2F { x, y: line_y },
                                        D2D_POINT_2F {
                                            x: x + max_width,
                                            y: line_y,
                                        },
                                        &lb,
                                        if *level == 1 { 1.2 } else { 1.0 },
                                        None,
                                    );
                                }
                            }
                        }
                    }
                    y = block_bottom + if *level <= 2 { 7.0 } else { 5.0 };
                }

                MdBlock::Paragraph { spans } => {
                    let (layout, h, code_ranges) = self.create_rich_md_layout(
                        spans,
                        &self.fmt_body_top,
                        11.5,
                        max_width,
                        false,
                        palette_opt,
                    )?;
                    if let Some((palette, card_alpha)) = draw_ctx {
                        if y + h >= clip_top - 24.0 && y <= clip_bottom + 24.0 {
                            self.draw_rich_md_layout(
                                x,
                                y,
                                &layout,
                                &code_ranges,
                                palette.text,
                                palette,
                                card_alpha,
                            )?;
                        }
                    }
                    y += h + 7.0;
                }

                MdBlock::CodeBlock { language, code } => {
                    let pad_x = 10.0;
                    let pad_y = 8.0;
                    let lang_h = if language.is_some() { 14.0 } else { 0.0 };
                    let inner_w = (max_width - pad_x * 2.0).max(20.0);
                    let (layout_opt, code_h) = self.measure_plain_code_height(code, inner_w);
                    let box_h = pad_y * 2.0 + lang_h + code_h;

                    if let Some((palette, card_alpha)) = draw_ctx {
                        if y + box_h >= clip_top - 24.0 && y <= clip_bottom + 24.0 {
                            let box_rect = RectF::from_xywh(x, y, max_width, box_h);
                            let rr = D2D1_ROUNDED_RECT {
                                rect: box_rect.to_d2d(),
                                radiusX: 9.0,
                                radiusY: 9.0,
                            };
                            let bg = self.brush(
                                palette.surface_2.with_alpha((card_alpha + 0.12).min(0.95)),
                            )?;
                            let border = self.brush(palette.border)?;
                            unsafe {
                                self.dc_target.FillRoundedRectangle(&rr, &bg);
                                self.dc_target
                                    .DrawRoundedRectangle(&rr, &border, 1.0, None);
                            }

                            if let Some(lang) = language {
                                let lang_rect = RectF::new(
                                    box_rect.left + pad_x,
                                    box_rect.top + 4.0,
                                    box_rect.right - pad_x,
                                    box_rect.top + 4.0 + lang_h,
                                );
                                self.draw_text(
                                    lang,
                                    &self.fmt_small_right,
                                    lang_rect,
                                    palette.gold_deep,
                                )?;
                            }

                            if let Some(layout) = layout_opt {
                                let text_b = self.brush(palette.text)?;
                                unsafe {
                                    self.dc_target.DrawTextLayout(
                                        D2D_POINT_2F {
                                            x: box_rect.left + pad_x,
                                            y: box_rect.top + pad_y + lang_h,
                                        },
                                        &layout,
                                        &text_b,
                                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                    );
                                }
                            }
                        }
                    }
                    y += box_h + 8.0;
                }

                MdBlock::ListItem {
                    depth,
                    marker,
                    spans,
                } => {
                    let indent = ((*depth).min(4) as f32) * 14.0;
                    let marker_w = 18.0;
                    let text_x = x + indent + marker_w;
                    let text_w = (max_width - indent - marker_w).max(32.0);

                    let (layout, h, code_ranges) = self.create_rich_md_layout(
                        spans,
                        &self.fmt_body_top,
                        11.5,
                        text_w,
                        false,
                        palette_opt,
                    )?;
                    let row_h = h.max(16.0);

                    if let Some((palette, card_alpha)) = draw_ctx {
                        if y + row_h >= clip_top - 24.0 && y <= clip_bottom + 24.0 {
                            let mx = x + indent;
                            match marker {
                                ListMarker::Bullet => {
                                    let dot_color = if *depth == 0 {
                                        palette.primary
                                    } else {
                                        palette.gold
                                    };
                                    let b = self.brush(dot_color)?;
                                    let dot = D2D1_ELLIPSE {
                                        point: D2D_POINT_2F {
                                            x: mx + 7.5,
                                            y: y + 8.0,
                                        },
                                        radiusX: if *depth == 0 { 2.5 } else { 2.1 },
                                        radiusY: if *depth == 0 { 2.5 } else { 2.1 },
                                    };
                                    unsafe {
                                        self.dc_target.FillEllipse(&dot, &b);
                                    }
                                }
                                ListMarker::Number(n) => {
                                    let label = format!("{n}.");
                                    self.draw_text(
                                        &label,
                                        &self.fmt_small_right,
                                        RectF::from_xywh(mx, y, marker_w - 4.0, 16.0),
                                        palette.gold_deep,
                                    )?;
                                }
                                ListMarker::TaskUnchecked => {
                                    let cb = RectF::from_xywh(mx + 2.0, y + 2.5, 11.0, 11.0);
                                    let rr = D2D1_ROUNDED_RECT {
                                        rect: cb.to_d2d(),
                                        radiusX: 3.0,
                                        radiusY: 3.0,
                                    };
                                    let bg = self.brush(palette.surface.with_alpha(card_alpha))?;
                                    let bd = self.brush(palette.border_strong)?;
                                    unsafe {
                                        self.dc_target.FillRoundedRectangle(&rr, &bg);
                                        self.dc_target
                                            .DrawRoundedRectangle(&rr, &bd, 1.2, None);
                                    }
                                }
                                ListMarker::TaskChecked => {
                                    let cb = RectF::from_xywh(mx + 2.0, y + 2.5, 11.0, 11.0);
                                    let rr = D2D1_ROUNDED_RECT {
                                        rect: cb.to_d2d(),
                                        radiusX: 3.0,
                                        radiusY: 3.0,
                                    };
                                    let bg = self.brush(palette.primary_soft)?;
                                    let fg = self.brush(palette.primary)?;
                                    unsafe {
                                        self.dc_target.FillRoundedRectangle(&rr, &bg);
                                        self.dc_target
                                            .DrawRoundedRectangle(&rr, &fg, 1.2, None);
                                        self.dc_target.DrawLine(
                                            D2D_POINT_2F {
                                                x: cb.left + 2.6,
                                                y: cb.top + 5.7,
                                            },
                                            D2D_POINT_2F {
                                                x: cb.left + 4.9,
                                                y: cb.top + 8.1,
                                            },
                                            &fg,
                                            1.5,
                                            &self.round_stroke,
                                        );
                                        self.dc_target.DrawLine(
                                            D2D_POINT_2F {
                                                x: cb.left + 4.9,
                                                y: cb.top + 8.1,
                                            },
                                            D2D_POINT_2F {
                                                x: cb.left + 8.6,
                                                y: cb.top + 3.4,
                                            },
                                            &fg,
                                            1.5,
                                            &self.round_stroke,
                                        );
                                    }
                                }
                            }

                            let text_color = if matches!(marker, ListMarker::TaskChecked) {
                                palette.text_muted
                            } else {
                                palette.text
                            };
                            self.draw_rich_md_layout(
                                text_x,
                                y,
                                &layout,
                                &code_ranges,
                                text_color,
                                palette,
                                card_alpha,
                            )?;
                        }
                    }
                    y += row_h + 4.5;
                }

                MdBlock::BlockQuote { blocks: inner } => {
                    let pad_left = 12.0;
                    let pad_right = 8.0;
                    let pad_top = 5.0;
                    let inner_w = (max_width - pad_left - pad_right).max(32.0);
                    let inner_h = self.layout_or_draw_md_blocks(
                        inner,
                        x + pad_left,
                        y + pad_top,
                        inner_w,
                        clip_top,
                        clip_bottom,
                        None,
                    )?;
                    let box_h = (inner_h + pad_top).max(18.0);

                    if let Some((palette, card_alpha)) = draw_ctx {
                        if y + box_h >= clip_top - 24.0 && y <= clip_bottom + 24.0 {
                            let bg_rr = D2D1_ROUNDED_RECT {
                                rect: RectF::from_xywh(x, y, max_width, box_h).to_d2d(),
                                radiusX: 6.0,
                                radiusY: 6.0,
                            };
                            let bg_b = self.brush(
                                palette
                                    .primary_soft
                                    .with_alpha((card_alpha * 0.52).clamp(0.16, 0.50)),
                            )?;
                            let bar_rr = D2D1_ROUNDED_RECT {
                                rect: RectF::from_xywh(x, y + 1.5, 3.0, (box_h - 3.0).max(4.0))
                                    .to_d2d(),
                                radiusX: 1.5,
                                radiusY: 1.5,
                            };
                            let bar_b = self.brush(palette.primary)?;
                            unsafe {
                                self.dc_target.FillRoundedRectangle(&bg_rr, &bg_b);
                                self.dc_target.FillRoundedRectangle(&bar_rr, &bar_b);
                            }

                            let _ = self.layout_or_draw_md_blocks(
                                inner,
                                x + pad_left,
                                y + pad_top,
                                inner_w,
                                clip_top,
                                clip_bottom,
                                draw_ctx,
                            )?;
                        }
                    }
                    y += box_h + 7.0;
                }

                MdBlock::ThematicBreak => {
                    let h = 12.0;
                    if let Some((palette, _)) = draw_ctx {
                        if y + h >= clip_top - 16.0 && y <= clip_bottom + 16.0 {
                            let ly = y + 6.0;
                            let lb = self.brush(palette.border)?;
                            unsafe {
                                self.dc_target.DrawLine(
                                    D2D_POINT_2F { x, y: ly },
                                    D2D_POINT_2F {
                                        x: x + max_width,
                                        y: ly,
                                    },
                                    &lb,
                                    1.0,
                                    None,
                                );
                            }
                            let cx = x + max_width * 0.5;
                            if let Ok(diamond) = self.build_diamond_path(cx, ly, 2.6) {
                                let gb = self.brush(palette.gold)?;
                                unsafe {
                                    self.dc_target.FillGeometry(&diamond, &gb, None);
                                }
                            }
                        }
                    }
                    y += h + 4.0;
                }

                MdBlock::Table { headers, rows } => {
                    let col_count = headers
                        .len()
                        .max(rows.iter().map(|r| r.len()).max().unwrap_or(0))
                        .max(1);
                    let col_w = max_width / col_count as f32;
                    let pad_x = 6.0;
                    let pad_y = 5.0;
                    let cell_w = (col_w - pad_x * 2.0).max(16.0);

                    // Pre-build header & body layouts to guarantee exact row heights
                    let mut header_cells = Vec::with_capacity(col_count);
                    let mut header_h: f32 = 0.0;
                    if !headers.is_empty() {
                        let mut max_h: f32 = 14.0;
                        for c in 0..col_count {
                            let spans = headers.get(c).map(|v| v.as_slice()).unwrap_or(&[]);
                            let (layout, h, code_ranges) = self.create_rich_md_layout(
                                spans,
                                &self.fmt_md_table,
                                10.5,
                                cell_w,
                                true,
                                palette_opt,
                            )?;
                            max_h = max_h.max(h);
                            header_cells.push((layout, code_ranges));
                        }
                        header_h = max_h + pad_y * 2.0;
                    }

                    let mut body_rows = Vec::with_capacity(rows.len());
                    let mut total_body_h: f32 = 0.0;
                    for row in rows {
                        let mut cells = Vec::with_capacity(col_count);
                        let mut max_h: f32 = 14.0;
                        for c in 0..col_count {
                            let spans = row.get(c).map(|v| v.as_slice()).unwrap_or(&[]);
                            let (layout, h, code_ranges) = self.create_rich_md_layout(
                                spans,
                                &self.fmt_md_table,
                                10.5,
                                cell_w,
                                false,
                                palette_opt,
                            )?;
                            max_h = max_h.max(h);
                            cells.push((layout, code_ranges));
                        }
                        let row_h = max_h + pad_y * 2.0;
                        total_body_h += row_h;
                        body_rows.push((row_h, cells));
                    }

                    let table_h = header_h + total_body_h;

                    if let Some((palette, card_alpha)) = draw_ctx {
                        if y + table_h >= clip_top - 24.0 && y <= clip_bottom + 24.0 {
                            let table_rect = RectF::from_xywh(x, y, max_width, table_h);
                            let outer_rr = D2D1_ROUNDED_RECT {
                                rect: table_rect.to_d2d(),
                                radiusX: 8.0,
                                radiusY: 8.0,
                            };
                            let border_b = self.brush(palette.border)?;
                            let head_bg = self.brush(
                                palette.surface_2.with_alpha((card_alpha + 0.14).min(0.95)),
                            )?;
                            let alt_bg = self.brush(
                                palette
                                    .surface_2
                                    .with_alpha((card_alpha * 0.45).clamp(0.08, 0.45)),
                            )?;

                            let clip_geo = unsafe {
                                self.d2d_factory
                                    .CreateRoundedRectangleGeometry(&outer_rr)
                                    .map_err(|e| format!("CreateRoundedRectangleGeometry(table) failed: {e}"))?
                            };
                            let clip_mask: ID2D1Geometry = clip_geo
                                .cast()
                                .map_err(|e| format!("cast table clip failed: {e}"))?;
                            let mut t_layer = D2D1_LAYER_PARAMETERS {
                                contentBounds: table_rect.to_d2d(),
                                geometricMask: ManuallyDrop::new(Some(clip_mask)),
                                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                                maskTransform: Matrix3x2::identity(),
                                opacity: 1.0,
                                opacityBrush: ManuallyDrop::new(None),
                                layerOptions: D2D1_LAYER_OPTIONS_NONE,
                            };

                            unsafe {
                                self.dc_target.PushLayer(&t_layer, None);
                            }

                            let mut row_y = y;
                            if header_h > 0.0 {
                                unsafe {
                                    self.dc_target.FillRectangle(
                                        &RectF::from_xywh(x, row_y, max_width, header_h).to_d2d(),
                                        &head_bg,
                                    );
                                }
                                for (c, (layout, code_ranges)) in header_cells.iter().enumerate() {
                                    self.draw_rich_md_layout(
                                        x + (c as f32) * col_w + pad_x,
                                        row_y + pad_y,
                                        layout,
                                        code_ranges,
                                        palette.text,
                                        palette,
                                        card_alpha,
                                    )?;
                                }
                                row_y += header_h;
                            }

                            for (r_idx, (row_h, cells)) in body_rows.iter().enumerate() {
                                unsafe {
                                    if r_idx % 2 == 1 {
                                        self.dc_target.FillRectangle(
                                            &RectF::from_xywh(x, row_y, max_width, *row_h).to_d2d(),
                                            &alt_bg,
                                        );
                                    }
                                    self.dc_target.DrawLine(
                                        D2D_POINT_2F { x, y: row_y },
                                        D2D_POINT_2F {
                                            x: x + max_width,
                                            y: row_y,
                                        },
                                        &border_b,
                                        0.9,
                                        None,
                                    );
                                }
                                for (c, (layout, code_ranges)) in cells.iter().enumerate() {
                                    self.draw_rich_md_layout(
                                        x + (c as f32) * col_w + pad_x,
                                        row_y + pad_y,
                                        layout,
                                        code_ranges,
                                        palette.text,
                                        palette,
                                        card_alpha,
                                    )?;
                                }
                                row_y += *row_h;
                            }

                            // Vertical column dividers
                            unsafe {
                                for c in 1..col_count {
                                    let vx = x + (c as f32) * col_w;
                                    self.dc_target.DrawLine(
                                        D2D_POINT_2F { x: vx, y },
                                        D2D_POINT_2F {
                                            x: vx,
                                            y: y + table_h,
                                        },
                                        &border_b,
                                        0.85,
                                        None,
                                    );
                                }
                                self.dc_target.PopLayer();
                                ManuallyDrop::drop(&mut t_layer.geometricMask);
                                self.dc_target
                                    .DrawRoundedRectangle(&outer_rr, &border_b, 1.0, None);
                            }
                        }
                    }

                    y += table_h + 8.0;
                }
            }
        }

        Ok((y - start_y).max(0.0))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_readme_preview(
        &self,
        hwnd: HWND,
        rect: PixelRect,
        dpi_scale: f32,
        palette: ThemePalette,
        prefs: &UiPreferences,
        content: &ReadmePreviewContent,
        scroll_y: f32,
        side: ReadmePreviewSide,
        alpha: f32,
        slide_dips: f32,
    ) -> Result<(), String> {
        let w_dips = rect.width() as f32 / dpi_scale;
        let h_dips = rect.height() as f32 / dpi_scale;

        self.present_layered(hwnd, rect, dpi_scale, || {
            if alpha <= 0.005 {
                return Ok(());
            }

            let inset = DRAWER_BORDER_WIDTH * 0.5 + 0.5;
            let frame = RectF::new(
                inset,
                inset,
                (w_dips - inset).max(inset + 1.0),
                (h_dips - inset).max(inset + 1.0),
            );
            let outer_rr = D2D1_ROUNDED_RECT {
                rect: frame.to_d2d(),
                radiusX: README_RADIUS,
                radiusY: README_RADIUS,
            };

            let header = RectF::new(
                frame.left,
                frame.top,
                frame.right,
                (frame.top + README_HEADER_HEIGHT).min(frame.bottom),
            );
            let footer = RectF::new(
                frame.left,
                (frame.bottom - README_FOOTER_HEIGHT).max(header.bottom),
                frame.right,
                frame.bottom,
            );
            let body = RectF::new(frame.left, header.bottom, frame.right, footer.top);

            let dx = match side {
                ReadmePreviewSide::Left => slide_dips,
                ReadmePreviewSide::Right => -slide_dips,
            };
            let root_xform = mat_translate(dx, 0.0);

            let alphas = compute_drawer_surface_alphas(prefs.window_opacity, prefs.backdrop_blur);
            let body_brush = self.brush(palette.surface.with_alpha(alphas.body_alpha))?;
            let chrome_brush = self.brush(palette.surface_2.with_alpha(alphas.chrome_alpha))?;
            let border_brush = self.brush(palette.border)?;
            let gold_brush = self.brush(palette.gold.with_alpha(alpha))?;

            let clip_geo = unsafe {
                self.d2d_factory
                    .CreateRoundedRectangleGeometry(&outer_rr)
                    .map_err(|e| format!("CreateRoundedRectangleGeometry(readme) failed: {e}"))?
            };
            let clip_mask: ID2D1Geometry = clip_geo
                .cast()
                .map_err(|e| format!("cast readme clip geometry failed: {e}"))?;

            let mut layer_params = D2D1_LAYER_PARAMETERS {
                contentBounds: frame.to_d2d(),
                geometricMask: ManuallyDrop::new(Some(clip_mask)),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: alpha,
                opacityBrush: ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS_NONE,
            };

            unsafe {
                self.dc_target.SetTransform(&root_xform);
                self.dc_target.PushLayer(&layer_params, None);

                // Disjoint body / header / footer surfaces (never double-stacked)
                self.dc_target.FillRectangle(&body.to_d2d(), &body_brush);
                self.dc_target.FillRectangle(&header.to_d2d(), &chrome_brush);
                self.dc_target.FillRectangle(&footer.to_d2d(), &chrome_brush);

                // Faint botanical corner motif inside body
                let halo_b = self.brush(palette.moss.with_alpha(0.07))?;
                let halo = D2D1_ELLIPSE {
                    point: D2D_POINT_2F {
                        x: body.right - 26.0,
                        y: body.bottom - 24.0,
                    },
                    radiusX: 54.0,
                    radiusY: 54.0,
                };
                self.dc_target.DrawEllipse(&halo, &halo_b, 1.0, None);

                // Header & footer dividers
                self.dc_target.DrawLine(
                    D2D_POINT_2F { x: header.left, y: header.bottom },
                    D2D_POINT_2F { x: header.right, y: header.bottom },
                    &border_brush,
                    1.0,
                    None,
                );
                self.dc_target.DrawLine(
                    D2D_POINT_2F { x: footer.left, y: footer.top },
                    D2D_POINT_2F { x: footer.right, y: footer.top },
                    &border_brush,
                    1.0,
                    None,
                );

                // Header: Project Name + README.md badge + Line count badge
                let lines_badge_text = if !content.exists {
                    "未找到".to_string()
                } else if content.truncated {
                    format!("{}/{} 行", content.shown_lines, content.total_lines)
                } else {
                    format!("{} 行", content.shown_lines)
                };
                let lines_badge_w = 64.0;
                let file_badge_w = 72.0;
                let lines_rect = RectF::from_xywh(
                    header.right - 12.0 - lines_badge_w,
                    header.top + (header.height() - 20.0) * 0.5,
                    lines_badge_w,
                    20.0,
                );
                let file_rect = RectF::from_xywh(
                    lines_rect.left - 6.0 - file_badge_w,
                    header.top + (header.height() - 20.0) * 0.5,
                    file_badge_w,
                    20.0,
                );
                let title_rect = RectF::new(
                    header.left + 12.0,
                    header.top + 4.0,
                    (file_rect.left - 8.0).max(header.left + 32.0),
                    header.bottom - 4.0,
                );

                self.draw_text(
                    &content.project_name,
                    &self.fmt_card_title,
                    title_rect,
                    palette.text,
                )?;
                self.draw_pill_badge(
                    file_rect,
                    "README.md",
                    palette.primary,
                    palette.primary_soft,
                )?;
                self.draw_pill_badge(
                    lines_rect,
                    &lines_badge_text,
                    palette.gold_deep,
                    palette.gold_soft,
                )?;

                // Body content (clipped scrollable text)
                let pad_x = 14.0;
                let pad_y = 10.0;
                let text_viewport = RectF::new(
                    body.left + pad_x,
                    body.top + pad_y,
                    body.right - pad_x - 6.0,
                    (body.bottom - pad_y).max(body.top + pad_y + 1.0),
                );

                self.dc_target.PushAxisAlignedClip(
                    &text_viewport.to_d2d(),
                    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                );
                let body_res = (|| -> Result<(), String> {
                    if !content.exists {
                        self.draw_text(
                            "项目根目录尚未找到 README.md\n\n使用 SeedLine 创建项目或补充 README.md 后，悬停项目卡片即可在此预览。",
                            &self.fmt_center_muted,
                            text_viewport,
                            palette.text_muted,
                        )?;
                        return Ok(());
                    }
                    if content.display_text.trim().is_empty() || content.document.blocks.is_empty() {
                        self.draw_text(
                            "README.md 当前为空",
                            &self.fmt_center_muted,
                            text_viewport,
                            palette.text_subtle,
                        )?;
                        return Ok(());
                    }

                    let _ = self.layout_or_draw_md_blocks(
                        &content.document.blocks,
                        text_viewport.left,
                        text_viewport.top - scroll_y,
                        text_viewport.width(),
                        text_viewport.top,
                        text_viewport.bottom,
                        Some((palette, alphas.card_overlay_alpha)),
                    )?;
                    Ok(())
                })();
                self.dc_target.PopAxisAlignedClip();
                body_res?;

                // Slim scrollbar indicator when README overflows
                if content.exists && !content.document.blocks.is_empty() {
                    let content_h = self.measure_readme_markdown_height(
                        &content.document,
                        text_viewport.width(),
                    );
                    if content_h > text_viewport.height() + 1.0 {
                        let max_scroll = (content_h - text_viewport.height()).max(1.0);
                        let frac = (scroll_y / max_scroll).clamp(0.0, 1.0);
                        let thumb_h =
                            (text_viewport.height() * (text_viewport.height() / content_h))
                                .clamp(24.0, text_viewport.height());
                        let thumb_y =
                            text_viewport.top + (text_viewport.height() - thumb_h) * frac;
                        let sb_x = body.right - 7.0;
                        let sb_rr = D2D1_ROUNDED_RECT {
                            rect: RectF::from_xywh(sb_x, thumb_y, 3.0, thumb_h).to_d2d(),
                            radiusX: 1.5,
                            radiusY: 1.5,
                        };
                        let sb_brush = self.brush(palette.gold.with_alpha(0.65))?;
                        self.dc_target.FillRoundedRectangle(&sb_rr, &sb_brush);
                    }
                }

                // Footer status / truncation hint
                let footer_left = if !content.exists {
                    "暂无 README.md 可预览".to_string()
                } else if content.truncated {
                    format!("仅显示前 {} 行（共 {} 行）", content.shown_lines, content.total_lines)
                } else {
                    format!("已展示全部 {} 行", content.shown_lines)
                };
                let mid = (footer.left + footer.right) * 0.56;
                self.draw_text(
                    &footer_left,
                    &self.fmt_footer,
                    RectF::new(footer.left + 12.0, footer.top, mid, footer.bottom),
                    if content.truncated {
                        palette.gold_deep
                    } else {
                        palette.text_subtle
                    },
                )?;
                self.draw_text(
                    "Ctrl+滚轮滚动",
                    &self.fmt_footer_right,
                    RectF::new(mid, footer.top, footer.right - 12.0, footer.bottom),
                    palette.text_subtle,
                )?;

                self.dc_target.PopLayer();
                ManuallyDrop::drop(&mut layer_params.geometricMask);

                self.dc_target.DrawRoundedRectangle(
                    &outer_rr,
                    &gold_brush,
                    DRAWER_BORDER_WIDTH,
                    None,
                );
                self.dc_target.SetTransform(&Matrix3x2::identity());
            }

            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_readme_connector(
        &self,
        hwnd: HWND,
        rect: PixelRect,
        dpi_scale: f32,
        palette: ThemePalette,
        side: ReadmePreviewSide,
        card_anchor_y_dips: f32,
        drawer_anchor_y_dips: f32,
        alpha: f32,
    ) -> Result<(), String> {
        let w_dips = rect.width() as f32 / dpi_scale;
        let _h_dips = rect.height() as f32 / dpi_scale;

        self.present_layered(hwnd, rect, dpi_scale, || {
            if alpha <= 0.005 {
                return Ok(());
            }

            let pad = README_CONNECTOR_OVERLAP;
            let (p_card, p_drawer) = match side {
                ReadmePreviewSide::Left => (
                    PointF { x: pad, y: card_anchor_y_dips },
                    PointF { x: (w_dips - pad).max(pad + 4.0), y: drawer_anchor_y_dips },
                ),
                ReadmePreviewSide::Right => (
                    PointF { x: (w_dips - pad).max(pad + 4.0), y: card_anchor_y_dips },
                    PointF { x: pad, y: drawer_anchor_y_dips },
                ),
            };
            let dx = p_drawer.x - p_card.x;
            let cp1 = PointF {
                x: p_card.x + dx * 0.55,
                y: p_card.y,
            };
            let cp2 = PointF {
                x: p_drawer.x - dx * 0.55,
                y: p_drawer.y,
            };
            let curve = self.build_vine_path(p_card, &[(cp1, cp2, p_drawer)])?;
            let mid_pt = PointF {
                x: (p_card.x + p_drawer.x) * 0.5,
                y: (p_card.y + p_drawer.y) * 0.5,
            };

            let glow_b = self.brush(palette.primary.with_alpha(0.28 * alpha))?;
            let line_b = self.brush(palette.gold.with_alpha(0.95 * alpha))?;
            let dot_fill = self.brush(palette.primary.with_alpha(alpha))?;
            let dot_ring = self.brush(palette.gold.with_alpha(alpha))?;
            let ear_fill = self.brush(palette.gold.with_alpha(alpha))?;
            let mid_bead = self.brush(palette.gold.with_alpha(0.92 * alpha))?;

            unsafe {
                self.dc_target
                    .DrawGeometry(&curve, &glow_b, 3.6, &self.round_stroke);
                self.dc_target
                    .DrawGeometry(&curve, &line_b, 1.7, &self.round_stroke);

                // Subtle antique-gold midpoint bead on the S-curve inflection point
                let mid_dot = D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: mid_pt.x, y: mid_pt.y },
                    radiusX: 1.9,
                    radiusY: 1.9,
                };
                self.dc_target.FillEllipse(&mid_dot, &mid_bead);

                // Card-edge gold connection ear
                let card_dot = D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: p_card.x, y: p_card.y },
                    radiusX: 2.8,
                    radiusY: 2.8,
                };
                self.dc_target.FillEllipse(&card_dot, &ear_fill);

                // Drawer-side emerald + gold anchor dot pointing at the hovered project card
                let drawer_dot = D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: p_drawer.x, y: p_drawer.y },
                    radiusX: 3.4,
                    radiusY: 3.4,
                };
                self.dc_target.FillEllipse(&drawer_dot, &dot_fill);
                self.dc_target.DrawEllipse(&drawer_dot, &dot_ring, 1.2, None);
            }

            Ok(())
        })
    }

    /// Measures the exact wrapped DIP height of body text (`fmt_body_top`) for event summaries.
    pub fn measure_body_text_height(&self, text: &str, max_width: f32) -> f32 {
        self.measure_wrapped_text_height(text, &self.fmt_body_top, max_width)
    }

    /// Measures the exact wrapped DIP height of secondary metadata text (`fmt_node_summary`).
    pub fn measure_node_summary_height(&self, text: &str, max_width: f32) -> f32 {
        self.measure_wrapped_text_height(text, &self.fmt_node_summary, max_width)
    }

    fn measure_wrapped_text_height(
        &self,
        text: &str,
        format: &IDWriteTextFormat,
        max_width: f32,
    ) -> f32 {
        let max_w = max_width.max(16.0);
        let wide: Vec<u16> = text.encode_utf16().collect();
        if wide.is_empty() {
            return 0.0;
        }
        unsafe {
            if let Ok(layout) =
                self.dwrite_factory
                    .CreateTextLayout(&wide, format, max_w, 16000.0)
            {
                let mut metrics = DWRITE_TEXT_METRICS::default();
                if layout.GetMetrics(&mut metrics).is_ok() {
                    return metrics.height.max(0.0) + 2.0;
                }
            }
        }
        0.0
    }

    /// Computes per-event vertical timeline heights and truncation states in display order
    /// (reverse chronological) so hit-testing, scroll clamping, and rendering stay 100% in sync.
    pub fn compute_vertical_timeline_metrics(
        &self,
        viewport: RectF,
        events: &[TimelineEvent],
        expanded_ids: &HashSet<String>,
        motion: &MotionEngine,
    ) -> Vec<VerticalEventMetric> {
        let text_w = (viewport.width() - 22.0 - 20.0).max(20.0);
        let mut metrics = Vec::with_capacity(events.len());
        for (event_index, ev) in events.iter().enumerate().rev() {
            let summary_height = self.measure_body_text_height(&ev.summary, text_w);
            let truncated = is_event_summary_truncated(summary_height);
            let expanded = expanded_ids.contains(&ev.id);
            let expand_progress = motion.event_expand_progress(&ev.id, expanded);
            let meta_height = if expand_progress > 1e-4 {
                let meta_text = format_expanded_event_meta(ev);
                self.measure_node_summary_height(&meta_text, text_w)
            } else {
                0.0
            };
            let card_height =
                compute_event_card_height_animated(expand_progress, summary_height, meta_height);
            metrics.push(VerticalEventMetric {
                event_index,
                card_height,
                summary_height,
                truncated,
                expand_progress,
            });
        }
        metrics
    }

    /// Measures the exact rendered DIP width of a single-line `fmt_small` string via DirectWrite
    /// `IDWriteTextLayout::GetMetrics()`, clamped to `max_width`.
    pub fn measure_small_text_width(&self, text: &str, max_width: f32, max_height: f32) -> f32 {
        let max_w = max_width.max(1.0);
        let max_h = max_height.max(1.0);
        let wide: Vec<u16> = text.encode_utf16().collect();
        if wide.is_empty() {
            return 0.0;
        }
        unsafe {
            if let Ok(layout) =
                self.dwrite_factory
                    .CreateTextLayout(&wide, &self.fmt_small, max_w, max_h)
            {
                let mut metrics = DWRITE_TEXT_METRICS::default();
                if layout.GetMetrics(&mut metrics).is_ok() {
                    let measured = metrics.width.max(metrics.widthIncludingTrailingWhitespace);
                    return measured.clamp(0.0, max_w);
                }
            }
        }
        max_w
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_project_list_view(
        &self,
        body: RectF,
        palette: ThemePalette,
        card_alpha: f32,
        active_filter: ProjectFilter,
        sort_mode: ProjectSortMode,
        sort_desc: bool,
        projects: &[&ProjectSummary],
        scroll_y: f32,
        drag: Option<ListDragRenderState>,
        hover: DrawerHoverTarget,
        motion: &MotionEngine,
        base_xform: Matrix3x2,
    ) -> Result<(), String> {
        let layout = compute_list_view_layout(body);

        // Segmented filter bar (全部 / 维护中 / 已暂停 / 已归档) with sliding pill indicator
        let bar_rr = D2D1_ROUNDED_RECT {
            rect: layout.filter_bar.to_d2d(),
            radiusX: 9.0,
            radiusY: 9.0,
        };
        let bar_bg = self.brush(palette.surface_2.with_alpha(card_alpha))?;
        let border_brush = self.brush(palette.border)?;
        unsafe {
            self.dc_target.FillRoundedRectangle(&bar_rr, &bar_bg);
            self.dc_target
                .DrawRoundedRectangle(&bar_rr, &border_brush, 1.0, None);
        }

        // Hover tint underneath sliding indicator
        if let DrawerHoverTarget::FilterTab(hi) = hover {
            if let Some(&tab_rect) = layout.filter_tabs.get(hi) {
                let rr = D2D1_ROUNDED_RECT {
                    rect: tab_rect.to_d2d(),
                    radiusX: 7.0,
                    radiusY: 7.0,
                };
                let hover_b = self.brush(palette.surface_hover)?;
                unsafe {
                    self.dc_target.FillRoundedRectangle(&rr, &hover_b);
                }
            }
        }

        // Morphing sliding pill indicator (`180ms ease-out`)
        let pill_rect = interpolate_tab_rect(&layout.filter_tabs, motion.filter_pos.value);
        let pill_rr = D2D1_ROUNDED_RECT {
            rect: pill_rect.to_d2d(),
            radiusX: 7.0,
            radiusY: 7.0,
        };
        let primary_soft_b = self.brush(palette.primary_soft)?;
        let primary_b = self.brush(palette.primary)?;
        unsafe {
            self.dc_target.FillRoundedRectangle(&pill_rr, &primary_soft_b);
            self.dc_target
                .DrawRoundedRectangle(&pill_rr, &primary_b, 1.0, None);
        }

        for (i, filter) in ProjectFilter::ALL_VARIANTS.iter().enumerate() {
            let tab_rect = layout.filter_tabs[i];
            let selected = *filter == active_filter;
            let text_color = if selected {
                palette.primary
            } else {
                palette.text_muted
            };
            self.draw_text(filter.label(), &self.fmt_badge, tab_rect, text_color)?;
        }

        // Compact sort bar: count + long-press hint on left, sort mode + direction buttons on right
        let hint_text = if drag.is_some() {
            "松开保存自定义顺序 · Esc 取消".to_string()
        } else if projects.len() >= 2 {
            format!("共 {} 项 · 长按卡片拖拽排序", projects.len())
        } else {
            format!("共 {} 项", projects.len())
        };
        let hint_rect = RectF::new(
            layout.sort_bar.left + 2.0,
            layout.sort_bar.top,
            (layout.sort_mode_button.left - 8.0).max(layout.sort_bar.left + 40.0),
            layout.sort_bar.bottom,
        );
        self.draw_text(
            &hint_text,
            &self.fmt_small,
            hint_rect,
            if drag.is_some() {
                palette.gold_deep
            } else {
                palette.text_subtle
            },
        )?;

        let is_custom = sort_mode == ProjectSortMode::Custom;
        let mode_hov = hover == DrawerHoverTarget::SortModeButton;
        let mode_label = format!("排序：{}", project_sort_mode_label(sort_mode));
        let (mode_bg, mode_border, mode_fg) = if mode_hov {
            (palette.surface_hover, palette.gold, palette.gold_deep)
        } else if is_custom {
            (palette.primary_soft, palette.primary, palette.primary)
        } else {
            (
                palette.surface_2.with_alpha(card_alpha),
                palette.border,
                palette.text_muted,
            )
        };
        self.draw_sort_chip(layout.sort_mode_button, &mode_label, mode_bg, mode_border, mode_fg)?;

        let dir_hov = hover == DrawerHoverTarget::SortDirButton;
        let dir_label = project_sort_dir_label(sort_mode, sort_desc);
        let (dir_bg, dir_border, dir_fg) = if is_custom {
            (
                palette.surface.with_alpha((card_alpha * 0.85).clamp(0.15, 0.85)),
                palette.border.with_alpha(0.75),
                palette.text_subtle,
            )
        } else if dir_hov {
            (palette.surface_hover, palette.gold, palette.gold_deep)
        } else {
            (
                palette.surface_2.with_alpha(card_alpha),
                palette.border,
                palette.text_muted,
            )
        };
        self.draw_sort_chip(layout.sort_dir_button, dir_label, dir_bg, dir_border, dir_fg)?;

        // Scrollable project cards viewport
        unsafe {
            self.dc_target.PushAxisAlignedClip(
                &layout.list_viewport.to_d2d(),
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
        }

        let draw_res = (|| -> Result<(), String> {
            if projects.is_empty() {
                let empty_rect = RectF::new(
                    layout.list_viewport.left + 8.0,
                    layout.list_viewport.top + 36.0,
                    layout.list_viewport.right - 8.0,
                    layout.list_viewport.top + 148.0,
                );
                let rr = D2D1_ROUNDED_RECT {
                    rect: empty_rect.to_d2d(),
                    radiusX: 12.0,
                    radiusY: 12.0,
                };
                let bg = self.brush(palette.surface.with_alpha(card_alpha))?;
                unsafe {
                    self.dc_target.FillRoundedRectangle(&rr, &bg);
                    self.dc_target
                        .DrawRoundedRectangle(&rr, &border_brush, 1.0, None);
                }
                let msg = format!(
                    "当前「{}」下暂无项目\n使用 seedline project create / import 或 MCP 工具注册项目后将自动显示。",
                    active_filter.label()
                );
                self.draw_text(&msg, &self.fmt_center_muted, empty_rect, palette.text_muted)?;
                return Ok(());
            }

            // Pass 1: Non-dragged cards & placeholder for source slot
            for (idx, item) in projects.iter().enumerate() {
                let card = compute_project_card_rect(layout.list_viewport, idx, scroll_y);
                if card.bottom < layout.list_viewport.top || card.top > layout.list_viewport.bottom
                {
                    continue;
                }

                if drag.is_some_and(|d| d.from_idx == idx) {
                    let ph_rr = D2D1_ROUNDED_RECT {
                        rect: card.to_d2d(),
                        radiusX: 12.0,
                        radiusY: 12.0,
                    };
                    let ph_bg = self.brush(
                        palette.surface_2.with_alpha((card_alpha * 0.42).clamp(0.10, 0.42)),
                    )?;
                    let ph_border = self.brush(palette.gold.with_alpha(0.55))?;
                    unsafe {
                        self.dc_target.FillRoundedRectangle(&ph_rr, &ph_bg);
                        self.dc_target.DrawRoundedRectangle(
                            &ph_rr,
                            &ph_border,
                            1.1,
                            Some(&self.dashed_stroke),
                        );
                    }
                    continue;
                }

                let hover_t = if drag.is_some() {
                    0.0
                } else {
                    motion.card_hover_progress(idx)
                };
                let press_scale = if drag.is_some() {
                    1.0
                } else {
                    motion.card_scale(idx)
                };
                self.draw_project_card(
                    card,
                    item,
                    palette,
                    card_alpha,
                    hover_t,
                    press_scale,
                    false,
                    base_xform,
                )?;
            }

            // Pass 2: Insertion bar + elevated floating dragged card
            if let Some(d) = drag {
                if let Some(drag_item) = projects.get(d.from_idx) {
                    let raw_y = compute_drag_insert_y(
                        layout.list_viewport,
                        d.insert_idx,
                        projects.len(),
                        scroll_y,
                    );
                    let line_y = raw_y.clamp(
                        layout.list_viewport.top + 2.0,
                        layout.list_viewport.bottom - 2.0,
                    );
                    let show_bar = d.insert_idx != d.from_idx && d.insert_idx != d.from_idx + 1;
                    if show_bar {
                        let glow_b = self.brush(palette.primary.with_alpha(0.28))?;
                        let line_b = self.brush(palette.gold)?;
                        unsafe {
                            self.dc_target.DrawLine(
                                D2D_POINT_2F {
                                    x: layout.list_viewport.left + 8.0,
                                    y: line_y,
                                },
                                D2D_POINT_2F {
                                    x: layout.list_viewport.right - 8.0,
                                    y: line_y,
                                },
                                &glow_b,
                                4.5,
                                &self.round_stroke,
                            );
                            self.dc_target.DrawLine(
                                D2D_POINT_2F {
                                    x: layout.list_viewport.left + 8.0,
                                    y: line_y,
                                },
                                D2D_POINT_2F {
                                    x: layout.list_viewport.right - 8.0,
                                    y: line_y,
                                },
                                &line_b,
                                2.0,
                                &self.round_stroke,
                            );
                        }
                        for dx in [
                            layout.list_viewport.left + 6.0,
                            layout.list_viewport.right - 6.0,
                        ] {
                            if let Ok(diamond) = self.build_diamond_path(dx, line_y, 3.6) {
                                unsafe {
                                    self.dc_target.FillGeometry(&diamond, &line_b, None);
                                }
                            }
                        }
                    }

                    let max_top = (layout.list_viewport.bottom - PROJECT_CARD_HEIGHT + 2.0)
                        .max(layout.list_viewport.top - 2.0);
                    let float_top = (d.current_y_dips - d.grab_offset_y_dips)
                        .clamp(layout.list_viewport.top - 2.0, max_top);
                    let float_card = RectF::new(
                        layout.list_viewport.left,
                        float_top,
                        layout.list_viewport.right,
                        float_top + PROJECT_CARD_HEIGHT,
                    );
                    self.draw_project_card(
                        float_card,
                        drag_item,
                        palette,
                        (card_alpha + 0.16).min(0.98),
                        1.0,
                        1.018,
                        true,
                        base_xform,
                    )?;
                }
            }

            Ok(())
        })();

        unsafe {
            self.dc_target.PopAxisAlignedClip();
        }

        draw_res
    }

    fn draw_sort_chip(
        &self,
        rect: RectF,
        label: &str,
        bg: Rgba,
        border: Rgba,
        fg: Rgba,
    ) -> Result<(), String> {
        let rr = D2D1_ROUNDED_RECT {
            rect: rect.to_d2d(),
            radiusX: 7.0,
            radiusY: 7.0,
        };
        let bg_b = self.brush(bg)?;
        let bd_b = self.brush(border)?;
        unsafe {
            self.dc_target.FillRoundedRectangle(&rr, &bg_b);
            self.dc_target.DrawRoundedRectangle(&rr, &bd_b, 1.0, None);
        }
        self.draw_text(label, &self.fmt_badge, rect, fg)
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_project_card(
        &self,
        card: RectF,
        item: &ProjectSummary,
        palette: ThemePalette,
        card_alpha: f32,
        hover_t: f32,
        press_scale: f32,
        is_dragging: bool,
        base_xform: Matrix3x2,
    ) -> Result<(), String> {
        let card_cx = (card.left + card.right) * 0.5;
        let card_cy = (card.top + card.bottom) * 0.5;

        if (press_scale - 1.0).abs() > 1e-4 {
            let xf = mat_mul(mat_scale_about(press_scale, card_cx, card_cy), base_xform);
            unsafe {
                self.dc_target.SetTransform(&xf);
            }
        }

        let card_rr = D2D1_ROUNDED_RECT {
            rect: card.to_d2d(),
            radiusX: 12.0,
            radiusY: 12.0,
        };
        let bg = self.brush(lerp_rgba(
            palette.surface.with_alpha(card_alpha),
            palette.surface_hover.with_alpha((card_alpha + 0.10).min(0.98)),
            hover_t,
        ))?;
        let card_border = self.brush(if is_dragging {
            palette.gold
        } else {
            lerp_rgba(palette.border, palette.gold, hover_t)
        })?;

        unsafe {
            self.dc_target.FillRoundedRectangle(&card_rr, &bg);
            self.dc_target.DrawRoundedRectangle(
                &card_rr,
                &card_border,
                if is_dragging {
                    1.65
                } else {
                    lerp(1.0, 1.45, hover_t)
                },
                None,
            );
        }

        // Subtle 2x3 dot grip on left edge communicating long-press drag reorder
        let grip_color = if is_dragging {
            palette.gold
        } else {
            lerp_rgba(palette.border_strong.with_alpha(0.65), palette.gold, hover_t)
        };
        let grip_b = self.brush(grip_color)?;
        let grip_cx = card.left + 8.0;
        let grip_cy = (card.top + card.bottom) * 0.5;
        unsafe {
            for dx in [-1.8_f32, 1.8_f32] {
                for dy in [-5.0_f32, 0.0_f32, 5.0_f32] {
                    let dot = D2D1_ELLIPSE {
                        point: D2D_POINT_2F {
                            x: grip_cx + dx,
                            y: grip_cy + dy,
                        },
                        radiusX: 1.05,
                        radiusY: 1.05,
                    };
                    self.dc_target.FillEllipse(&dot, &grip_b);
                }
            }
        }

        // Row 1: Project Name + Status Badge + Node Count Pill + Right Arrow (+3px on hover)
        let text_left = card.left + 18.0;
        let (st_fg, st_bg) = status_colors(item.project.status, palette);
        let badge_w = 50.0;
        let count_w = 54.0;
        let arrow_x = card.right - 17.0 + 3.0 * hover_t;

        let count_rect =
            RectF::from_xywh(card.right - 27.0 - count_w, card.top + 10.0, count_w, 20.0);
        let status_rect =
            RectF::from_xywh(count_rect.left - 6.0 - badge_w, card.top + 10.0, badge_w, 20.0);
        let name_rect = RectF::new(
            text_left,
            card.top + 8.0,
            (status_rect.left - 6.0).max(text_left + 40.0),
            card.top + 32.0,
        );

        self.draw_text(
            &item.project.name,
            &self.fmt_card_title,
            name_rect,
            palette.text,
        )?;
        self.draw_pill_badge(status_rect, status_label(item.project.status), st_fg, st_bg)?;
        self.draw_pill_badge(
            count_rect,
            &format!("{} 节点", item.event_count),
            palette.gold_deep,
            palette.gold_soft,
        )?;
        self.draw_text(
            "›",
            &self.fmt_card_title,
            RectF::from_xywh(arrow_x - 4.0, card.top + 8.0, 14.0, 24.0),
            lerp_rgba(palette.text_subtle, palette.gold_deep, hover_t),
        )?;

        // Row 2: Latest harness + session label
        let maintainer = format!(
            "{} · {}",
            item.project.last_harness, item.project.last_session
        );
        let maint_rect = RectF::new(text_left, card.top + 36.0, card.right - 12.0, card.top + 56.0);
        self.draw_text(&maintainer, &self.fmt_small, maint_rect, palette.text_muted)?;

        // Row 3: Slug / Missing Path warning + Updated timestamp
        let left_meta = if item.path_exists {
            format!("id: {}", item.project.id)
        } else {
            format!("id: {} · 路径缺失", item.project.id)
        };
        let left_color = if item.path_exists {
            palette.text_subtle
        } else {
            palette.fix
        };
        let time_text = format_short_timestamp(&item.project.updated_at);
        let mid = (text_left + card.right) * 0.56;
        self.draw_text(
            &left_meta,
            &self.fmt_small,
            RectF::new(text_left, card.top + 60.0, mid, card.bottom - 8.0),
            left_color,
        )?;
        self.draw_text(
            &time_text,
            &self.fmt_small_right,
            RectF::new(mid, card.top + 60.0, card.right - 12.0, card.bottom - 8.0),
            palette.text_subtle,
        )?;

        if (press_scale - 1.0).abs() > 1e-4 {
            unsafe {
                self.dc_target.SetTransform(&base_xform);
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_project_detail_view(
        &self,
        body: RectF,
        palette: ThemePalette,
        card_alpha: f32,
        detail: &ProjectDetail,
        mode: TimelineViewMode,
        timeline_scroll_y: f32,
        expanded_event_ids: &HashSet<String>,
        dag: &DagLayout,
        dag_scroll_x: f32,
        dag_scroll_y: f32,
        dag_inspector_scroll_y: f32,
        selected_event_index: Option<usize>,
        hover: DrawerHoverTarget,
        motion: &MotionEngine,
        base_xform: Matrix3x2,
    ) -> Result<(), String> {
        let layout = compute_detail_view_layout(body);
        let p = &detail.project;
        let border_brush = self.brush(palette.border)?;

        // 1. Sub-header: Back button + Project Name + Status badge
        let back_hovered = hover == DrawerHoverTarget::BackButton;
        self.draw_button(
            layout.back_button,
            "← 列表",
            if back_hovered { palette.surface_hover } else { palette.surface.with_alpha(card_alpha) },
            if back_hovered { palette.gold } else { palette.border },
            palette.text,
        )?;

        let (st_fg, st_bg) = status_colors(p.status, palette);
        let st_rect = RectF::from_xywh(layout.title_area.right - 52.0, layout.title_area.top + 3.0, 52.0, 20.0);
        let name_rect = RectF::new(
            layout.title_area.left,
            layout.title_area.top,
            (st_rect.left - 6.0).max(layout.title_area.left + 20.0),
            layout.title_area.bottom,
        );
        self.draw_text(&p.name, &self.fmt_card_title, name_rect, palette.text)?;
        self.draw_pill_badge(st_rect, status_label(p.status), st_fg, st_bg)?;

        // 2. Compact Project Status Segmented Control (维护中 / 已暂停 / 已归档) with sliding pill
        let st_bar_rr = D2D1_ROUNDED_RECT {
            rect: layout.status_bar.to_d2d(),
            radiusX: 8.0,
            radiusY: 8.0,
        };
        let surface2_b = self.brush(palette.surface_2.with_alpha(card_alpha))?;
        unsafe {
            self.dc_target.FillRoundedRectangle(&st_bar_rr, &surface2_b);
            self.dc_target
                .DrawRoundedRectangle(&st_bar_rr, &border_brush, 1.0, None);
        }

        if let DrawerHoverTarget::StatusTab(hi) = hover {
            if let Some(&tab_rect) = layout.status_tabs.get(hi) {
                let rr = D2D1_ROUNDED_RECT {
                    rect: tab_rect.to_d2d(),
                    radiusX: 6.0,
                    radiusY: 6.0,
                };
                let hb = self.brush(palette.surface_hover)?;
                unsafe {
                    self.dc_target.FillRoundedRectangle(&rr, &hb);
                }
            }
        }

        let pos = motion
            .status_pos
            .value
            .clamp(0.0, (PROJECT_STATUSES.len() - 1) as f32);
        let st_pill = interpolate_tab_rect(&layout.status_tabs, pos);
        let st_pill_rr = D2D1_ROUNDED_RECT {
            rect: st_pill.to_d2d(),
            radiusX: 6.0,
            radiusY: 6.0,
        };
        let lo = (pos.floor() as usize).min(PROJECT_STATUSES.len() - 1);
        let hi = (pos.ceil() as usize).min(PROJECT_STATUSES.len() - 1);
        let frac = (pos - lo as f32).clamp(0.0, 1.0);
        let (fg_a, bg_a) = status_colors(PROJECT_STATUSES[lo], palette);
        let (fg_b, bg_b) = status_colors(PROJECT_STATUSES[hi], palette);
        let active_st_fg = lerp_rgba(fg_a, fg_b, frac);
        let active_st_bg = lerp_rgba(bg_a, bg_b, frac);
        let st_fill_b = self.brush(active_st_bg)?;
        let st_border_b = self.brush(active_st_fg)?;
        unsafe {
            self.dc_target.FillRoundedRectangle(&st_pill_rr, &st_fill_b);
            self.dc_target
                .DrawRoundedRectangle(&st_pill_rr, &st_border_b, 1.0, None);
        }

        for (i, status) in PROJECT_STATUSES.iter().enumerate() {
            let tab_rect = layout.status_tabs[i];
            let weight = (1.0 - (pos - i as f32).abs()).clamp(0.0, 1.0);
            let (tab_fg, _) = status_colors(*status, palette);
            let fg = lerp_rgba(palette.text_muted, tab_fg, weight);
            self.draw_text(status_label(*status), &self.fmt_badge, tab_rect, fg)?;
        }

        // 3. Metadata card + clickable GitHub URL text + 3 quick action buttons
        let meta_rr = D2D1_ROUNDED_RECT {
            rect: layout.meta_card.to_d2d(),
            radiusX: 12.0,
            radiusY: 12.0,
        };
        let card_bg = self.brush(palette.surface.with_alpha(card_alpha))?;
        unsafe {
            self.dc_target.FillRoundedRectangle(&meta_rr, &card_bg);
            self.dc_target
                .DrawRoundedRectangle(&meta_rr, &border_brush, 1.0, None);
        }

        let m_left = layout.meta_card.left + 10.0;
        let m_right = layout.meta_card.right - 10.0;
        let path_label = if detail.path_exists {
            format!("路径：{}", p.path)
        } else {
            format!("路径（不存在）：{}", p.path)
        };
        self.draw_text(
            &path_label,
            &self.fmt_small,
            RectF::new(m_left, layout.meta_card.top + 7.0, m_right, layout.meta_card.top + 24.0),
            if detail.path_exists { palette.text_muted } else { palette.fix },
        )?;

        let has_gh = p.github_url.is_some();
        let gh_link_hovered = has_gh && hover == DrawerHoverTarget::GithubLink;
        let (gh_label, gh_color) = match &p.github_url {
            Some(url) => (
                format_github_link_text(url),
                if gh_link_hovered { palette.primary } else { palette.push },
            ),
            None => ("GitHub：尚未关联仓库".to_string(), palette.text_subtle),
        };
        self.draw_text(&gh_label, &self.fmt_small, layout.github_link, gh_color)?;
        if gh_link_hovered {
            let measured_w = self.measure_small_text_width(
                &gh_label,
                layout.github_link.width(),
                layout.github_link.height(),
            );
            let (underline_rect, _) = compute_text_link_rects(layout.github_link, measured_w, 6.0);
            if underline_rect.width() > 0.5 {
                let ul_brush = self.brush(palette.primary)?;
                let ul_y = underline_rect.bottom - 1.5;
                unsafe {
                    self.dc_target.DrawLine(
                        D2D_POINT_2F { x: underline_rect.left, y: ul_y },
                        D2D_POINT_2F { x: underline_rect.right, y: ul_y },
                        &ul_brush,
                        1.0,
                        None,
                    );
                }
            }
        }

        let time_line = format!(
            "创建 {} · 更新 {}",
            format_short_timestamp(&p.created_at),
            format_short_timestamp(&p.updated_at)
        );
        self.draw_text(
            &time_line,
            &self.fmt_small,
            RectF::new(m_left, layout.meta_card.top + 43.0, m_right, layout.meta_card.top + 60.0),
            palette.text_subtle,
        )?;

        let maint_line = format!("最近维护：{} / {}", p.last_harness, p.last_session);
        self.draw_text(
            &maint_line,
            &self.fmt_small,
            RectF::new(m_left, layout.meta_card.top + 61.0, m_right, layout.meta_card.top + 78.0),
            palette.text_muted,
        )?;

        // Quick action 1: Copy AGENT_MAP.md prompt (morphs to ✓ check mark briefly for 1.5s)
        let copy_checked = motion.is_copy_checked();
        let copy_hovered = hover == DrawerHoverTarget::CopyPromptButton;
        self.draw_button(
            layout.btn_copy_prompt,
            if copy_checked { "✓ 已复制" } else { "复制 AGENT_MAP 提示" },
            if copy_checked || copy_hovered { palette.primary } else { palette.primary_soft },
            palette.primary,
            if copy_checked || copy_hovered { palette.surface } else { palette.primary },
        )?;

        // Quick action 2: Open project directory
        let folder_hovered = hover == DrawerHoverTarget::OpenFolderButton;
        self.draw_button(
            layout.btn_open_folder,
            "打开目录",
            if folder_hovered { palette.surface_hover } else { palette.surface_2.with_alpha(card_alpha) },
            if folder_hovered { palette.gold } else { palette.border },
            palette.text,
        )?;

        // Quick action 3: Open GitHub URL
        let gh_hovered = has_gh && hover == DrawerHoverTarget::OpenGithubButton;
        self.draw_button(
            layout.btn_open_github,
            "GitHub ↗",
            if gh_hovered {
                palette.push_soft
            } else if has_gh {
                palette.surface_2.with_alpha(card_alpha)
            } else {
                palette.surface.with_alpha(card_alpha * 0.85)
            },
            if gh_hovered { palette.push } else { palette.border },
            if has_gh { palette.push } else { palette.text_subtle },
        )?;

        // 4. Dual timeline segmented switcher with sliding indicator (`180ms ease-out`)
        let sw_rr = D2D1_ROUNDED_RECT {
            rect: layout.view_switcher.to_d2d(),
            radiusX: 9.0,
            radiusY: 9.0,
        };
        unsafe {
            self.dc_target.FillRoundedRectangle(&sw_rr, &surface2_b);
            self.dc_target
                .DrawRoundedRectangle(&sw_rr, &border_brush, 1.0, None);
        }

        if let DrawerHoverTarget::ViewTab(hi) = hover {
            if let Some(&tab_rect) = layout.view_tabs.get(hi) {
                let rr = D2D1_ROUNDED_RECT {
                    rect: tab_rect.to_d2d(),
                    radiusX: 7.0,
                    radiusY: 7.0,
                };
                let hb = self.brush(palette.surface_hover)?;
                unsafe {
                    self.dc_target.FillRoundedRectangle(&rr, &hb);
                }
            }
        }

        let sw_pill = interpolate_tab_rect(&layout.view_tabs, motion.view_pos.value);
        let sw_pill_rr = D2D1_ROUNDED_RECT {
            rect: sw_pill.to_d2d(),
            radiusX: 7.0,
            radiusY: 7.0,
        };
        let ps_b = self.brush(palette.primary_soft)?;
        let p_b = self.brush(palette.primary)?;
        unsafe {
            self.dc_target.FillRoundedRectangle(&sw_pill_rr, &ps_b);
            self.dc_target
                .DrawRoundedRectangle(&sw_pill_rr, &p_b, 1.0, None);
        }

        for (i, tab_mode) in TimelineViewMode::ALL_VARIANTS.iter().enumerate() {
            let tab_rect = layout.view_tabs[i];
            let selected = *tab_mode == mode;
            self.draw_text(
                tab_mode.label(),
                &self.fmt_badge,
                tab_rect,
                if selected { palette.primary } else { palette.text_muted },
            )?;
        }

        // 4. Active Timeline View
        match mode {
            TimelineViewMode::VerticalList => {
                self.draw_vertical_timeline(
                    layout.timeline_viewport,
                    palette,
                    card_alpha,
                    &detail.events,
                    timeline_scroll_y,
                    expanded_event_ids,
                    hover,
                    motion,
                )?;
            }
            TimelineViewMode::BranchDag => {
                self.draw_branch_dag_view(
                    layout.dag_canvas,
                    layout.dag_inspector,
                    palette,
                    card_alpha,
                    &detail.events,
                    dag,
                    dag_scroll_x,
                    dag_scroll_y,
                    dag_inspector_scroll_y,
                    selected_event_index,
                    hover,
                    motion,
                    base_xform,
                )?;
            }
        }

        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_vertical_timeline(
        &self,
        viewport: RectF,
        palette: ThemePalette,
        card_alpha: f32,
        events: &[TimelineEvent],
        scroll_y: f32,
        expanded_event_ids: &HashSet<String>,
        hover: DrawerHoverTarget,
        motion: &MotionEngine,
    ) -> Result<(), String> {
        let trunk_brush = self.brush(palette.border_strong)?;
        let gold_brush = self.brush(palette.gold)?;

        unsafe {
            self.dc_target
                .PushAxisAlignedClip(&viewport.to_d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }

        let res = (|| -> Result<(), String> {
            if events.is_empty() {
                self.draw_text(
                    "暂无不可变时间线节点",
                    &self.fmt_center_muted,
                    viewport,
                    palette.text_subtle,
                )?;
                return Ok(());
            }

            let metrics =
                self.compute_vertical_timeline_metrics(viewport, events, expanded_event_ids, motion);
            let heights: Vec<f32> = metrics.iter().map(|m| m.card_height).collect();
            let (slots, _) = compute_variable_event_card_rects(viewport, &heights, scroll_y);

            let trunk_x = viewport.left + 10.0;
            let total = metrics.len();
            for (display_idx, (metric, &slot)) in metrics.iter().zip(slots.iter()).enumerate() {
                if slot.bottom < viewport.top || slot.top > viewport.bottom {
                    continue;
                }

                let ev = &events[metric.event_index];
                let is_hovered = hover == DrawerHoverTarget::TimelineEventCard(metric.event_index);
                let expand_t = metric.expand_progress.clamp(0.0, 1.0);

                let node_y = slot.top + 18.0;
                unsafe {
                    if display_idx > 0 {
                        self.dc_target.DrawLine(
                            D2D_POINT_2F { x: trunk_x, y: slot.top - EVENT_CARD_GAP },
                            D2D_POINT_2F { x: trunk_x, y: node_y - 6.0 },
                            &trunk_brush,
                            1.6,
                            None,
                        );
                    }
                    if display_idx + 1 < total {
                        self.dc_target.DrawLine(
                            D2D_POINT_2F { x: trunk_x, y: node_y + 6.0 },
                            D2D_POINT_2F { x: trunk_x, y: slot.bottom + EVENT_CARD_GAP },
                            &trunk_brush,
                            1.6,
                            None,
                        );
                    }
                }

                let (ty_color, ty_soft, ty_text) = event_type_colors(ev.event_type, palette);
                let diamond = self.build_diamond_path(trunk_x, node_y, 5.2)?;
                let ty_brush = self.brush(ty_color)?;
                unsafe {
                    self.dc_target.FillGeometry(&diamond, &ty_brush, None);
                    self.dc_target
                        .DrawGeometry(&diamond, &gold_brush, 1.0, None);
                }

                let card = RectF::new(slot.left + 22.0, slot.top, slot.right, slot.bottom);
                let card_rr = D2D1_ROUNDED_RECT {
                    rect: card.to_d2d(),
                    radiusX: 11.0,
                    radiusY: 11.0,
                };
                let bg_color = if is_hovered {
                    palette.surface_hover.with_alpha((card_alpha + 0.08).min(0.96))
                } else {
                    palette.surface.with_alpha(card_alpha)
                };
                let bg = self.brush(bg_color)?;
                let (card_border_color, card_border_w) = if is_hovered {
                    (palette.gold, 1.3)
                } else {
                    (
                        lerp_rgba(palette.border, palette.gold.with_alpha(0.72), expand_t),
                        lerp(1.0, 1.15, expand_t),
                    )
                };
                let card_border = self.brush(card_border_color)?;
                unsafe {
                    self.dc_target.FillRoundedRectangle(&card_rr, &bg);
                    self.dc_target.DrawRoundedRectangle(
                        &card_rr,
                        &card_border,
                        card_border_w,
                        None,
                    );
                }

                // Clip card interior strictly to animated card bounds so expanding/collapsing never bleeds
                let card_clip = RectF::new(
                    card.left + 1.0,
                    card.top + 1.0,
                    (card.right - 1.0).max(card.left + 1.0),
                    (card.bottom - 1.0).max(card.top + 1.0),
                );
                unsafe {
                    self.dc_target.PushAxisAlignedClip(
                        &card_clip.to_d2d(),
                        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    );
                }

                let card_draw_res = (|| -> Result<(), String> {
                    let badge_rect = RectF::from_xywh(card.left + 10.0, card.top + 8.0, 44.0, 18.0);
                    self.draw_pill_badge(badge_rect, event_type_label(ev.event_type), ty_text, ty_soft)?;

                    let id_branch = format!("{} · {}", ev.id, ev.branch);
                    self.draw_text(
                        &id_branch,
                        &self.fmt_small,
                        RectF::new(badge_rect.right + 6.0, card.top + 8.0, card.right - 98.0, card.top + 26.0),
                        palette.text_muted,
                    )?;
                    self.draw_text(
                        &format_short_timestamp(&ev.ts),
                        &self.fmt_small_right,
                        RectF::new(card.right - 102.0, card.top + 8.0, card.right - 10.0, card.top + 26.0),
                        palette.text_subtle,
                    )?;

                    let full_summary_h = metric.summary_height.max(EVENT_CARD_SUMMARY_COLLAPSED_HEIGHT);
                    let footer_top = (card.bottom - 22.0).max(card.top + 29.0);
                    let summary_clip_bottom = (card.top + 29.0 + full_summary_h + 2.0).min(footer_top);
                    self.draw_text(
                        &ev.summary,
                        &self.fmt_body_top,
                        RectF::new(card.left + 10.0, card.top + 29.0, card.right - 10.0, summary_clip_bottom),
                        palette.text,
                    )?;

                    // Smoothly reveal divider & expanded metadata as card height opens
                    if expand_t > 0.02 {
                        let reveal_alpha = ((expand_t - 0.12) / 0.88).clamp(0.0, 1.0);
                        let div_y = card.top + 29.0 + full_summary_h + 4.5;
                        if reveal_alpha > 0.01 && div_y < footer_top - 2.0 {
                            let div_brush =
                                self.brush(palette.border.with_alpha(0.65 * reveal_alpha))?;
                            unsafe {
                                self.dc_target.DrawLine(
                                    D2D_POINT_2F { x: card.left + 10.0, y: div_y },
                                    D2D_POINT_2F { x: card.right - 10.0, y: div_y },
                                    &div_brush,
                                    0.9,
                                    None,
                                );
                            }

                            let meta_top = div_y + 5.5;
                            if footer_top > meta_top + 2.0 {
                                let full_meta = format_expanded_event_meta(ev);
                                let meta_base = if ev.ref_node_id.is_some() {
                                    palette.fix
                                } else {
                                    palette.text_muted
                                };
                                self.draw_text(
                                    &full_meta,
                                    &self.fmt_node_summary,
                                    RectF::new(
                                        card.left + 10.0,
                                        meta_top,
                                        card.right - 10.0,
                                        footer_top,
                                    ),
                                    meta_base.with_alpha(meta_base.a * reveal_alpha),
                                )?;
                            }
                        }
                    }

                    // Cross-fade footer row cleanly between collapsed summary meta and expanded hint
                    let collapsed_alpha = (1.0 - expand_t * 1.4).clamp(0.0, 1.0);
                    let expanded_alpha = ((expand_t - 0.30) / 0.70).clamp(0.0, 1.0);
                    let action_color = if is_hovered {
                        palette.gold_deep
                    } else {
                        palette.primary
                    };

                    if collapsed_alpha > 0.01 {
                        let mut meta_parts = vec![format!("{} · {}", ev.harness, ev.session)];
                        if let Some(ref ref_id) = ev.ref_node_id {
                            meta_parts.push(format!("修正↳{ref_id}"));
                        }
                        if let Some(ref tag) = ev.tag {
                            meta_parts.push(format!("tag:{tag}"));
                        } else if let Some(ref hash) = ev.commit_hash {
                            let short = if hash.len() > 7 { &hash[..7] } else { hash };
                            meta_parts.push(format!("#{short}"));
                        }
                        let footer_line = meta_parts.join("  |  ");
                        let footer_base = if ev.ref_node_id.is_some() {
                            palette.fix
                        } else {
                            palette.text_subtle
                        };
                        let footer_right = if metric.truncated {
                            card.right - 46.0
                        } else {
                            card.right - 10.0
                        };
                        self.draw_text(
                            &footer_line,
                            &self.fmt_small,
                            RectF::new(card.left + 10.0, card.bottom - 20.0, footer_right, card.bottom - 5.0),
                            footer_base.with_alpha(footer_base.a * collapsed_alpha),
                        )?;

                        if metric.truncated {
                            self.draw_text(
                                "展开",
                                &self.fmt_small_right,
                                RectF::new(card.right - 46.0, card.bottom - 20.0, card.right - 10.0, card.bottom - 5.0),
                                action_color.with_alpha(action_color.a * collapsed_alpha),
                            )?;
                        }
                    }

                    if expanded_alpha > 0.01 {
                        let seq_hint = format!("#{} · 点击卡片收起", ev.seq);
                        self.draw_text(
                            &seq_hint,
                            &self.fmt_small,
                            RectF::new(card.left + 10.0, card.bottom - 20.0, card.right - 48.0, card.bottom - 5.0),
                            palette.text_subtle.with_alpha(palette.text_subtle.a * expanded_alpha),
                        )?;
                        self.draw_text(
                            "收起",
                            &self.fmt_small_right,
                            RectF::new(card.right - 48.0, card.bottom - 20.0, card.right - 10.0, card.bottom - 5.0),
                            action_color.with_alpha(action_color.a * expanded_alpha),
                        )?;
                    }

                    Ok(())
                })();

                unsafe {
                    self.dc_target.PopAxisAlignedClip();
                }
                card_draw_res?;
            }

            Ok(())
        })();

        unsafe {
            self.dc_target.PopAxisAlignedClip();
        }
        res
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_branch_dag_view(
        &self,
        canvas: RectF,
        inspector: RectF,
        palette: ThemePalette,
        card_alpha: f32,
        events: &[TimelineEvent],
        dag: &DagLayout,
        scroll_x: f32,
        scroll_y: f32,
        inspector_scroll_y: f32,
        selected_event_index: Option<usize>,
        hover: DrawerHoverTarget,
        motion: &MotionEngine,
        base_xform: Matrix3x2,
    ) -> Result<(), String> {
        let canvas_rr = D2D1_ROUNDED_RECT {
            rect: canvas.to_d2d(),
            radiusX: 12.0,
            radiusY: 12.0,
        };
        let canvas_bg = self.brush(palette.surface_2.with_alpha((card_alpha * 0.85).clamp(0.10, 0.85)))?;
        let border_brush = self.brush(palette.border)?;
        unsafe {
            self.dc_target.FillRoundedRectangle(&canvas_rr, &canvas_bg);
            self.dc_target
                .DrawRoundedRectangle(&canvas_rr, &border_brush, 1.0, None);
        }

        let hovered_node_idx = match hover {
            DrawerHoverTarget::DagNode(i) => Some(i),
            _ => None,
        };
        let focus_set: Option<HashSet<usize>> =
            hovered_node_idx.map(|idx| dag.related_indices(idx));
        let max_col = dag.nodes.iter().map(|n| n.col).max().unwrap_or(0);

        unsafe {
            self.dc_target
                .PushAxisAlignedClip(&canvas.to_d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }

        let dag_res = (|| -> Result<(), String> {
            if dag.nodes.is_empty() {
                self.draw_text(
                    "暂无分支节点数据",
                    &self.fmt_center_muted,
                    canvas,
                    palette.text_subtle,
                )?;
                return Ok(());
            }

            let ox = canvas.left - scroll_x;
            let oy = canvas.top - scroll_y;

            let gold_brush = self.brush(palette.gold)?;
            let gold_dim = self.brush(palette.gold.with_alpha(0.45))?;

            // 1. Progressive Bezier draw-in edges + midpoint antique gold bead pop
            for edge in &dag.edges {
                let to_col = dag.nodes[edge.to_index].col;
                let ep = motion.dag_growth.edge_progress(edge.to_index, to_col, max_col);
                if ep <= 0.005 {
                    continue;
                }

                let x1 = ox + edge.x1;
                let y1 = oy + edge.y1;
                let x2 = ox + edge.x2;
                let y2 = oy + edge.y2;
                let mid_x = (x1 + x2) * 0.5;
                let mid_y = (y1 + y2) * 0.5;

                let (s0, c1, c2, e_end) = if ep < 0.999 {
                    subdivide_cubic_bezier(
                        (x1, y1),
                        (mid_x, y1),
                        (mid_x, y2),
                        (x2, y2),
                        ep,
                    )
                } else {
                    ((x1, y1), (mid_x, y1), (mid_x, y2), (x2, y2))
                };

                let in_focus = focus_set
                    .as_ref()
                    .map(|set| set.contains(&edge.from_index) && set.contains(&edge.to_index));

                let (edge_color, stroke_w) = match in_focus {
                    Some(true) => (palette.primary, 2.2),
                    Some(false) => (palette.moss.with_alpha(0.28), 1.4),
                    None => {
                        if edge.is_unmerged {
                            (palette.moss.with_alpha(0.50), 1.5)
                        } else {
                            (palette.moss, 1.9)
                        }
                    }
                };

                let curve = self.build_vine_path(
                    PointF { x: s0.0, y: s0.1 },
                    &[(
                        PointF { x: c1.0, y: c1.1 },
                        PointF { x: c2.0, y: c2.1 },
                        PointF { x: e_end.0, y: e_end.1 },
                    )],
                )?;
                let brush = self.brush(edge_color)?;
                let style = if edge.is_unmerged {
                    &self.dashed_stroke
                } else {
                    &self.round_stroke
                };

                unsafe {
                    self.dc_target.DrawGeometry(&curve, &brush, stroke_w, style);

                    let bead_s = motion.dag_growth.bead_scale(edge.to_index, to_col, max_col);
                    if bead_s > 0.05 {
                        let r = 2.2 * bead_s;
                        let bead = D2D1_ELLIPSE {
                            point: D2D_POINT_2F { x: mid_x, y: mid_y },
                            radiusX: r,
                            radiusY: r,
                        };
                        let bead_brush = if edge.is_unmerged || in_focus == Some(false) {
                            &gold_dim
                        } else {
                            &gold_brush
                        };
                        self.dc_target.FillEllipse(&bead, bead_brush);
                    }
                }
            }

            // 2. Nodes with 0.86 -> 1.0 scale + fade-in growth animation
            for node in &dag.nodes {
                let (growth_scale, growth_alpha) =
                    motion.dag_growth.node_transform(node.event_index, node.col, max_col);
                if growth_alpha <= 0.01 {
                    continue;
                }

                let ev = &events[node.event_index];
                let rect = RectF::new(
                    ox + node.rect.left,
                    oy + node.rect.top,
                    ox + node.rect.right,
                    oy + node.rect.bottom,
                );
                if rect.right < canvas.left - 8.0
                    || rect.left > canvas.right + 8.0
                    || rect.bottom < canvas.top - 8.0
                    || rect.top > canvas.bottom + 8.0
                {
                    continue;
                }

                let is_selected = selected_event_index == Some(node.event_index);
                let is_hovered = hovered_node_idx == Some(node.event_index);
                let dimmed = focus_set
                    .as_ref()
                    .is_some_and(|set| !set.contains(&node.event_index));
                let base_alpha = if dimmed {
                    0.42
                } else if node.is_unmerged && !is_selected && !is_hovered {
                    0.76
                } else {
                    1.0
                };
                let alpha = base_alpha * growth_alpha;

                if (growth_scale - 1.0).abs() > 1e-3 {
                    let ncx = (rect.left + rect.right) * 0.5;
                    let ncy = (rect.top + rect.bottom) * 0.5;
                    let nxf = mat_mul(mat_scale_about(growth_scale, ncx, ncy), base_xform);
                    unsafe {
                        self.dc_target.SetTransform(&nxf);
                    }
                }

                let (ty_color, ty_soft, ty_text) = event_type_colors(ev.event_type, palette);
                let rr = D2D1_ROUNDED_RECT {
                    rect: rect.to_d2d(),
                    radiusX: 11.0,
                    radiusY: 11.0,
                };

                let fill_color = if is_selected {
                    palette.gold_soft.with_alpha(alpha)
                } else if is_hovered {
                    palette.surface_hover.with_alpha(alpha)
                } else {
                    palette.surface.with_alpha(alpha)
                };
                let stroke_color = if is_selected {
                    palette.gold.with_alpha(alpha)
                } else {
                    ty_color.with_alpha(alpha)
                };

                let fill_b = self.brush(fill_color)?;
                let stroke_b = self.brush(stroke_color)?;
                let ear_b = self.brush(palette.gold.with_alpha(alpha))?;

                unsafe {
                    self.dc_target.FillRoundedRectangle(&rr, &fill_b);
                    self.dc_target.DrawRoundedRectangle(
                        &rr,
                        &stroke_b,
                        if is_selected { 2.2 } else { 1.6 },
                        if node.is_unmerged && !is_selected {
                            Some(&self.dashed_stroke)
                        } else {
                            None
                        },
                    );

                    let mid_y = (rect.top + rect.bottom) * 0.5;
                    if node.has_parents {
                        let left_ear = D2D1_ELLIPSE {
                            point: D2D_POINT_2F { x: rect.left, y: mid_y },
                            radiusX: 2.8,
                            radiusY: 2.8,
                        };
                        self.dc_target.FillEllipse(&left_ear, &ear_b);
                    }
                    if node.has_children {
                        let right_ear = D2D1_ELLIPSE {
                            point: D2D_POINT_2F { x: rect.right, y: mid_y },
                            radiusX: 2.8,
                            radiusY: 2.8,
                        };
                        self.dc_target.FillEllipse(&right_ear, &ear_b);
                    }
                }

                let badge = RectF::from_xywh(rect.left + 7.0, rect.top + 6.0, 38.0, 16.0);
                self.draw_pill_badge(
                    badge,
                    event_type_label(ev.event_type),
                    ty_text.with_alpha(alpha),
                    ty_soft.with_alpha(alpha),
                )?;
                let label = format!("{}·{}", ev.id, ev.branch);
                self.draw_text(
                    &label,
                    &self.fmt_small_right,
                    RectF::new(badge.right + 2.0, rect.top + 5.0, rect.right - 7.0, rect.top + 23.0),
                    palette.text_subtle.with_alpha(alpha),
                )?;

                self.draw_text(
                    &ev.summary,
                    &self.fmt_node_summary,
                    RectF::new(rect.left + 8.0, rect.top + 24.0, rect.right - 8.0, rect.bottom - 5.0),
                    palette.text.with_alpha(alpha),
                )?;

                if (growth_scale - 1.0).abs() > 1e-3 {
                    unsafe {
                        self.dc_target.SetTransform(&base_xform);
                    }
                }
            }

            if dag.content_width > canvas.width() {
                self.draw_text(
                    "滚轮 / 拖拽横向浏览 →",
                    &self.fmt_small_right,
                    RectF::new(canvas.left + 8.0, canvas.bottom - 18.0, canvas.right - 8.0, canvas.bottom - 2.0),
                    palette.text_subtle,
                )?;
            }

            Ok(())
        })();

        unsafe {
            self.dc_target.PopAxisAlignedClip();
        }
        dag_res?;

        // 3. Selected node full-detail inspector card
        let insp_rr = D2D1_ROUNDED_RECT {
            rect: inspector.to_d2d(),
            radiusX: 12.0,
            radiusY: 12.0,
        };
        let insp_bg = self.brush(palette.surface.with_alpha(card_alpha))?;
        let gold_b = self.brush(palette.gold.with_alpha(0.75))?;
        unsafe {
            self.dc_target.FillRoundedRectangle(&insp_rr, &insp_bg);
            self.dc_target
                .DrawRoundedRectangle(&insp_rr, &gold_b, 1.1, None);
        }

        let inspected = selected_event_index
            .and_then(|idx| events.get(idx))
            .or_else(|| events.last());

        if let Some(ev) = inspected {
            let (_, ty_soft, ty_text) = event_type_colors(ev.event_type, palette);
            let badge = RectF::from_xywh(inspector.left + 10.0, inspector.top + 8.0, 46.0, 18.0);
            self.draw_pill_badge(badge, event_type_label(ev.event_type), ty_text, ty_soft)?;

            let title = format!("#{} {} · 分支 {}", ev.seq, ev.id, ev.branch);
            self.draw_text(
                &title,
                &self.fmt_small,
                RectF::new(badge.right + 6.0, inspector.top + 8.0, inspector.right - 102.0, inspector.top + 26.0),
                palette.text,
            )?;
            self.draw_text(
                &format_short_timestamp(&ev.ts),
                &self.fmt_small_right,
                RectF::new(inspector.right - 106.0, inspector.top + 8.0, inspector.right - 10.0, inspector.top + 26.0),
                palette.text_subtle,
            )?;

            let summary_vp = compute_dag_inspector_summary_rect(inspector);
            let summary_h = self.measure_body_text_height(&ev.summary, summary_vp.width());
            let eff_scroll = clamp_vertical_scroll(inspector_scroll_y, summary_h, summary_vp.height());

            unsafe {
                self.dc_target.PushAxisAlignedClip(
                    &summary_vp.to_d2d(),
                    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                );
            }
            let sum_res = self.draw_text(
                &ev.summary,
                &self.fmt_body_top,
                RectF::new(
                    summary_vp.left,
                    summary_vp.top - eff_scroll,
                    summary_vp.right,
                    summary_vp.top - eff_scroll + summary_h.max(summary_vp.height()) + 8.0,
                ),
                palette.text,
            );
            unsafe {
                self.dc_target.PopAxisAlignedClip();
            }
            sum_res?;

            // Subtle slim scrollbar indicator when summary text overflows the inspector viewport
            if summary_h > summary_vp.height() + 1.0 {
                let max_scroll = (summary_h - summary_vp.height()).max(1.0);
                let frac = (eff_scroll / max_scroll).clamp(0.0, 1.0);
                let thumb_h = (summary_vp.height() * (summary_vp.height() / summary_h))
                    .clamp(14.0, summary_vp.height());
                let thumb_y = summary_vp.top + (summary_vp.height() - thumb_h) * frac;
                let sb_x = inspector.right - 7.5;
                let track_rr = D2D1_ROUNDED_RECT {
                    rect: RectF::from_xywh(sb_x, summary_vp.top, 3.0, summary_vp.height()).to_d2d(),
                    radiusX: 1.5,
                    radiusY: 1.5,
                };
                let thumb_rr = D2D1_ROUNDED_RECT {
                    rect: RectF::from_xywh(sb_x, thumb_y, 3.0, thumb_h).to_d2d(),
                    radiusX: 1.5,
                    radiusY: 1.5,
                };
                let track_b = self.brush(palette.border.with_alpha(0.35))?;
                let thumb_b = self.brush(palette.gold.with_alpha(0.68))?;
                unsafe {
                    self.dc_target.FillRoundedRectangle(&track_rr, &track_b);
                    self.dc_target.FillRoundedRectangle(&thumb_rr, &thumb_b);
                }
            }

            let parents_str = if ev.parent_ids.is_empty() {
                "root".to_string()
            } else {
                ev.parent_ids.join(", ")
            };
            let mut detail_bits = vec![
                format!("父节点：{parents_str}"),
                format!("{} / {}", ev.harness, ev.session),
            ];
            if let Some(ref ref_id) = ev.ref_node_id {
                detail_bits.push(format!("修正目标：{ref_id}"));
            }
            if let Some(ref commit) = ev.commit_hash {
                let short = if commit.len() > 8 { &commit[..8] } else { commit };
                detail_bits.push(format!("commit:{short}"));
            }
            if let Some(ref tag) = ev.tag {
                detail_bits.push(format!("tag:{tag}"));
            }
            self.draw_text(
                &detail_bits.join(" · "),
                &self.fmt_small,
                RectF::new(inspector.left + 10.0, inspector.bottom - 27.0, inspector.right - 10.0, inspector.bottom - 6.0),
                palette.text_muted,
            )?;
        } else {
            self.draw_text(
                "点击分支图中的任意节点查看完整记录",
                &self.fmt_center_muted,
                inspector,
                palette.text_subtle,
            )?;
        }

        Ok(())
    }

    fn draw_toast(
        &self,
        body: RectF,
        palette: ThemePalette,
        message: &str,
        alpha: f32,
        y_offset: f32,
    ) -> Result<(), String> {
        let toast_w = 248.0_f32.min(body.width() - 28.0);
        let toast_h = 30.0;
        let left = body.left + (body.width() - toast_w) * 0.5;
        let top = body.bottom - toast_h - 14.0 + y_offset;
        let rect = RectF::from_xywh(left, top, toast_w, toast_h);
        let rr = D2D1_ROUNDED_RECT {
            rect: rect.to_d2d(),
            radiusX: 10.0,
            radiusY: 10.0,
        };
        let bg = self.brush(palette.primary_soft.with_alpha(alpha))?;
        let border = self.brush(palette.primary.with_alpha(alpha))?;
        unsafe {
            self.dc_target.FillRoundedRectangle(&rr, &bg);
            self.dc_target.DrawRoundedRectangle(&rr, &border, 1.2, None);
        }
        self.draw_text(message, &self.fmt_badge, rect, palette.text.with_alpha(alpha))?;
        Ok(())
    }

    fn draw_pill_badge(
        &self,
        rect: RectF,
        label: &str,
        fg: Rgba,
        bg: Rgba,
    ) -> Result<(), String> {
        let rr = D2D1_ROUNDED_RECT {
            rect: rect.to_d2d(),
            radiusX: 7.0,
            radiusY: 7.0,
        };
        let bg_b = self.brush(bg)?;
        let fg_b = self.brush(fg.with_alpha(fg.a * 0.45))?;
        unsafe {
            self.dc_target.FillRoundedRectangle(&rr, &bg_b);
            self.dc_target.DrawRoundedRectangle(&rr, &fg_b, 0.9, None);
        }
        self.draw_text(label, &self.fmt_badge, rect, fg)
    }

    fn draw_button(
        &self,
        rect: RectF,
        label: &str,
        bg: Rgba,
        border: Rgba,
        fg: Rgba,
    ) -> Result<(), String> {
        let rr = D2D1_ROUNDED_RECT {
            rect: rect.to_d2d(),
            radiusX: 8.0,
            radiusY: 8.0,
        };
        let bg_b = self.brush(bg)?;
        let border_b = self.brush(border)?;
        unsafe {
            self.dc_target.FillRoundedRectangle(&rr, &bg_b);
            self.dc_target.DrawRoundedRectangle(&rr, &border_b, 1.0, None);
        }
        self.draw_text(label, &self.fmt_badge, rect, fg)
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_settings_view(
        &self,
        body: RectF,
        palette: ThemePalette,
        card_alpha: f32,
        prefs: &UiPreferences,
        _active_slider: Option<SettingsSlider>,
        scroll_y: f32,
        hover: DrawerHoverTarget,
        motion: &MotionEngine,
    ) -> Result<(), String> {
        let layout = compute_settings_view_layout(body, scroll_y);
        let card_bg = self.brush(palette.surface.with_alpha(card_alpha))?;
        let border_brush = self.brush(palette.border)?;

        let back_hovered = hover == DrawerHoverTarget::SettingsBackButton;
        self.draw_button(
            layout.back_button,
            "← 返回",
            if back_hovered { palette.surface_hover } else { palette.surface.with_alpha(card_alpha) },
            if back_hovered { palette.gold } else { palette.border },
            palette.text,
        )?;
        self.draw_text("外观与交互设置", &self.fmt_card_title, layout.title_area, palette.text)?;

        unsafe {
            self.dc_target.PushAxisAlignedClip(
                &layout.viewport.to_d2d(),
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
        }

        let draw_res = (|| -> Result<(), String> {
            // 1. Window Opacity Slider Card
            let op_rr = D2D1_ROUNDED_RECT {
                rect: layout.opacity_card.to_d2d(),
                radiusX: 12.0,
                radiusY: 12.0,
            };
            unsafe {
                self.dc_target.FillRoundedRectangle(&op_rr, &card_bg);
                self.dc_target
                    .DrawRoundedRectangle(&op_rr, &border_brush, 1.0, None);
            }
            let op_pct = format!("{}%", (prefs.window_opacity * 100.0).round() as i32);
            self.draw_text(
                "窗口透明度",
                &self.fmt_card_title,
                RectF::new(
                    layout.opacity_card.left + 16.0,
                    layout.opacity_card.top + 10.0,
                    layout.opacity_card.right - 72.0,
                    layout.opacity_card.top + 32.0,
                ),
                palette.text,
            )?;
            self.draw_text(
                &op_pct,
                &self.fmt_small_right,
                RectF::new(
                    layout.opacity_card.right - 72.0,
                    layout.opacity_card.top + 12.0,
                    layout.opacity_card.right - 16.0,
                    layout.opacity_card.top + 32.0,
                ),
                palette.primary,
            )?;

            self.draw_flat_slider(
                layout.opacity_slider_track,
                motion.slider_opacity.value,
                palette.primary,
                palette,
                motion.slider_active_t[0].value,
            )?;
            self.draw_text(
                "45% – 100% · 调整抽屉与预览分窗通透度，文字保持高对比清晰",
                &self.fmt_small,
                RectF::new(
                    layout.opacity_card.left + 16.0,
                    layout.opacity_card.bottom - 26.0,
                    layout.opacity_card.right - 16.0,
                    layout.opacity_card.bottom - 8.0,
                ),
                palette.text_subtle,
            )?;

            // 2. Backdrop Blur Slider Card
            let blur_rr = D2D1_ROUNDED_RECT {
                rect: layout.blur_card.to_d2d(),
                radiusX: 12.0,
                radiusY: 12.0,
            };
            unsafe {
                self.dc_target.FillRoundedRectangle(&blur_rr, &card_bg);
                self.dc_target
                    .DrawRoundedRectangle(&blur_rr, &border_brush, 1.0, None);
            }
            let blur_pct = if prefs.backdrop_blur <= 0.01 {
                "关闭".to_string()
            } else {
                format!("{}%", (prefs.backdrop_blur * 100.0).round() as i32)
            };
            self.draw_text(
                "背景模糊度",
                &self.fmt_card_title,
                RectF::new(
                    layout.blur_card.left + 16.0,
                    layout.blur_card.top + 10.0,
                    layout.blur_card.right - 72.0,
                    layout.blur_card.top + 32.0,
                ),
                palette.text,
            )?;
            self.draw_text(
                &blur_pct,
                &self.fmt_small_right,
                RectF::new(
                    layout.blur_card.right - 72.0,
                    layout.blur_card.top + 12.0,
                    layout.blur_card.right - 16.0,
                    layout.blur_card.top + 32.0,
                ),
                palette.jade,
            )?;

            self.draw_flat_slider(
                layout.blur_slider_track,
                motion.slider_blur.value,
                palette.jade,
                palette,
                motion.slider_active_t[1].value,
            )?;
            self.draw_text(
                "0% 关闭 · 实时启用 Windows DWM 背景模糊，不支持时优雅降级",
                &self.fmt_small,
                RectF::new(
                    layout.blur_card.left + 16.0,
                    layout.blur_card.bottom - 26.0,
                    layout.blur_card.right - 16.0,
                    layout.blur_card.bottom - 8.0,
                ),
                palette.text_subtle,
            )?;

            // 3. Interaction & README Preview Card
            let inter_rr = D2D1_ROUNDED_RECT {
                rect: layout.interaction_card.to_d2d(),
                radiusX: 12.0,
                radiusY: 12.0,
            };
            unsafe {
                self.dc_target.FillRoundedRectangle(&inter_rr, &card_bg);
                self.dc_target
                    .DrawRoundedRectangle(&inter_rr, &border_brush, 1.0, None);
            }
            self.draw_text(
                "交互与 README 悬停预览",
                &self.fmt_small,
                RectF::new(
                    layout.interaction_card.left + 14.0,
                    layout.interaction_card.top + 10.0,
                    layout.interaction_card.right - 14.0,
                    layout.interaction_card.top + 28.0,
                ),
                palette.text_muted,
            )?;

            let ac_hov = hover == DrawerHoverTarget::SettingsAutoCollapse;
            self.draw_toggle_row(
                layout.btn_auto_collapse,
                "点击外部自动收起",
                motion.toggle_auto_collapse.value,
                ac_hov,
                palette,
                card_alpha,
            )?;

            // README hover delay slider (0.0s – 8.0s)
            self.draw_text(
                "README 悬停延迟",
                &self.fmt_small,
                RectF::new(
                    layout.interaction_card.left + 16.0,
                    layout.interaction_card.top + 74.0,
                    layout.interaction_card.right - 110.0,
                    layout.interaction_card.top + 92.0,
                ),
                palette.text,
            )?;
            self.draw_text(
                &format_readme_delay_label(prefs.readme_preview_delay_ms),
                &self.fmt_small_right,
                RectF::new(
                    layout.interaction_card.right - 110.0,
                    layout.interaction_card.top + 74.0,
                    layout.interaction_card.right - 16.0,
                    layout.interaction_card.top + 92.0,
                ),
                palette.gold_deep,
            )?;
            self.draw_flat_slider(
                layout.readme_delay_slider_track,
                motion.slider_readme_delay.value,
                palette.gold,
                palette,
                motion.slider_active_t[2].value,
            )?;
            self.draw_text(
                "0.0s – 8.0s · 0.0s 为即时触发，Ctrl+滚轮可滚动预览",
                &self.fmt_small,
                RectF::new(
                    layout.interaction_card.left + 16.0,
                    layout.interaction_card.top + 116.0,
                    layout.interaction_card.right - 16.0,
                    layout.interaction_card.top + 132.0,
                ),
                palette.text_subtle,
            )?;

            // README preview lines slider (10 – 200 行)
            self.draw_text(
                "README 预览行数",
                &self.fmt_small,
                RectF::new(
                    layout.interaction_card.left + 16.0,
                    layout.interaction_card.top + 138.0,
                    layout.interaction_card.right - 76.0,
                    layout.interaction_card.top + 156.0,
                ),
                palette.text,
            )?;
            self.draw_text(
                &format!("{} 行", prefs.readme_preview_lines),
                &self.fmt_small_right,
                RectF::new(
                    layout.interaction_card.right - 76.0,
                    layout.interaction_card.top + 138.0,
                    layout.interaction_card.right - 16.0,
                    layout.interaction_card.top + 156.0,
                ),
                palette.primary,
            )?;
            self.draw_flat_slider(
                layout.readme_lines_slider_track,
                motion.slider_readme_lines.value,
                palette.primary,
                palette,
                motion.slider_active_t[3].value,
            )?;
            self.draw_text(
                "10 – 200 行 · 超出时在分窗底部提示已截断",
                &self.fmt_small,
                RectF::new(
                    layout.interaction_card.left + 16.0,
                    layout.interaction_card.bottom - 24.0,
                    layout.interaction_card.right - 16.0,
                    layout.interaction_card.bottom - 8.0,
                ),
                palette.text_subtle,
            )?;

            // 4. Quick Theme & Motion Controls Card
            let q_rr = D2D1_ROUNDED_RECT {
                rect: layout.quick_card.to_d2d(),
                radiusX: 12.0,
                radiusY: 12.0,
            };
            unsafe {
                self.dc_target.FillRoundedRectangle(&q_rr, &card_bg);
                self.dc_target
                    .DrawRoundedRectangle(&q_rr, &border_brush, 1.0, None);
            }
            self.draw_text(
                "主题与动效偏好",
                &self.fmt_small,
                RectF::new(
                    layout.quick_card.left + 14.0,
                    layout.quick_card.top + 10.0,
                    layout.quick_card.right - 14.0,
                    layout.quick_card.top + 28.0,
                ),
                palette.text_muted,
            )?;

            let is_light = prefs.theme_mode == ThemeMode::Light;
            let light_hov = hover == DrawerHoverTarget::SettingsThemeLight;
            self.draw_button(
                layout.btn_theme_light,
                if is_light { "✓ 白草净善" } else { "白草净善" },
                if is_light {
                    palette.primary_soft
                } else if light_hov {
                    palette.surface_hover
                } else {
                    palette.surface_2.with_alpha(card_alpha)
                },
                if is_light {
                    palette.primary
                } else if light_hov {
                    palette.gold
                } else {
                    palette.border
                },
                if is_light { palette.primary } else { palette.text },
            )?;

            let dark_hov = hover == DrawerHoverTarget::SettingsThemeDark;
            self.draw_button(
                layout.btn_theme_dark,
                if !is_light { "✓ 幽林夜梦" } else { "幽林夜梦" },
                if !is_light {
                    palette.gold_soft
                } else if dark_hov {
                    palette.surface_hover
                } else {
                    palette.surface_2.with_alpha(card_alpha)
                },
                if !is_light {
                    palette.gold
                } else if dark_hov {
                    palette.gold
                } else {
                    palette.border
                },
                if !is_light { palette.gold_deep } else { palette.text },
            )?;

            let auto_hov = hover == DrawerHoverTarget::SettingsAutostart;
            self.draw_toggle_row(
                layout.btn_autostart,
                "开机自启",
                motion.toggle_autostart.value,
                auto_hov,
                palette,
                card_alpha,
            )?;

            let rm_hov = hover == DrawerHoverTarget::SettingsReducedMotion;
            self.draw_toggle_row(
                layout.btn_reduced_motion,
                "减弱动画",
                motion.toggle_reduced_motion.value,
                rm_hov,
                palette,
                card_alpha,
            )?;

            let reset_hov = hover == DrawerHoverTarget::SettingsResetDefaults;
            self.draw_button(
                layout.btn_reset_defaults,
                "恢复默认设置",
                if reset_hov {
                    palette.gold_soft
                } else {
                    palette.surface_2.with_alpha(card_alpha)
                },
                if reset_hov { palette.gold } else { palette.border },
                if reset_hov {
                    palette.gold_deep
                } else {
                    palette.text_muted
                },
            )?;

            Ok(())
        })();

        unsafe {
            self.dc_target.PopAxisAlignedClip();
        }
        draw_res
    }

    fn draw_toggle_row(
        &self,
        rect: RectF,
        label: &str,
        progress: f32,
        hovered: bool,
        palette: ThemePalette,
        card_alpha: f32,
    ) -> Result<(), String> {
        let t = progress.clamp(0.0, 1.0);
        let row_rr = D2D1_ROUNDED_RECT {
            rect: rect.to_d2d(),
            radiusX: 8.0,
            radiusY: 8.0,
        };
        let off_bg = if hovered {
            palette.surface_hover
        } else {
            palette.surface_2.with_alpha(card_alpha)
        };
        let row_bg_color = lerp_rgba(off_bg, palette.primary_soft.with_alpha((card_alpha + 0.12).min(0.98)), t);
        let row_border_color = if hovered {
            lerp_rgba(palette.gold, palette.primary, t)
        } else {
            lerp_rgba(palette.border, palette.primary.with_alpha(0.75), t)
        };
        let row_bg = self.brush(row_bg_color)?;
        let row_border = self.brush(row_border_color)?;
        unsafe {
            self.dc_target.FillRoundedRectangle(&row_rr, &row_bg);
            self.dc_target
                .DrawRoundedRectangle(&row_rr, &row_border, 1.0, None);
        }

        let track_w = 34.0;
        let track_h = 18.0;
        let track_x = (rect.right - 10.0 - track_w).max(rect.left + 8.0);
        let track_y = rect.top + (rect.height() - track_h) * 0.5;
        let track_rect = RectF::from_xywh(track_x, track_y, track_w, track_h);
        let track_rr = D2D1_ROUNDED_RECT {
            rect: track_rect.to_d2d(),
            radiusX: track_h * 0.5,
            radiusY: track_h * 0.5,
        };
        let track_fill_color = lerp_rgba(palette.border, palette.primary, t);
        let track_border_color = lerp_rgba(palette.border_strong, palette.primary, t);
        let track_fill = self.brush(track_fill_color)?;
        let track_border = self.brush(track_border_color)?;

        let thumb_r = 6.8;
        let thumb_min_x = track_rect.left + 2.2 + thumb_r;
        let thumb_max_x = track_rect.right - 2.2 - thumb_r;
        let thumb_cx = lerp(thumb_min_x, thumb_max_x, t);
        let thumb_cy = (track_rect.top + track_rect.bottom) * 0.5;
        let thumb = D2D1_ELLIPSE {
            point: D2D_POINT_2F { x: thumb_cx, y: thumb_cy },
            radiusX: thumb_r,
            radiusY: thumb_r,
        };
        let thumb_fill = self.brush(palette.surface)?;
        let thumb_ring = self.brush(lerp_rgba(palette.border_strong, palette.gold, t))?;

        unsafe {
            self.dc_target.FillRoundedRectangle(&track_rr, &track_fill);
            self.dc_target
                .DrawRoundedRectangle(&track_rr, &track_border, 0.9, None);
            self.dc_target.FillEllipse(&thumb, &thumb_fill);
            self.dc_target.DrawEllipse(&thumb, &thumb_ring, 1.1, None);
        }

        let text_color = lerp_rgba(palette.text_muted, palette.primary, t);
        self.draw_text(
            label,
            &self.fmt_small,
            RectF::new(rect.left + 10.0, rect.top, (track_x - 8.0).max(rect.left + 12.0), rect.bottom),
            text_color,
        )?;
        Ok(())
    }

    fn draw_flat_slider(
        &self,
        track: RectF,
        ratio: f32,
        fill_color: Rgba,
        palette: ThemePalette,
        active_t: f32,
    ) -> Result<(), String> {
        let ratio = ratio.clamp(0.0, 1.0);
        let active_t = active_t.clamp(0.0, 1.0);
        let r = track.height() * 0.5;
        let track_rr = D2D1_ROUNDED_RECT {
            rect: track.to_d2d(),
            radiusX: r,
            radiusY: r,
        };

        let fill_x = track.left + track.width() * ratio;
        let fill_rect = RectF::new(track.left, track.top, fill_x.max(track.left + r), track.bottom);
        let fill_rr = D2D1_ROUNDED_RECT {
            rect: fill_rect.to_d2d(),
            radiusX: r,
            radiusY: r,
        };

        let track_b = self.brush(palette.surface_2)?;
        let border_b = self.brush(lerp_rgba(palette.border, palette.gold, active_t * 0.6))?;
        let fill_b = self.brush(fill_color)?;
        let thumb_bg = self.brush(palette.surface)?;
        let ring_b = self.brush(lerp_rgba(palette.gold, palette.primary, active_t))?;

        let cy = (track.top + track.bottom) * 0.5;
        let thumb_r = lerp(7.5, 8.8, active_t);
        let thumb = D2D1_ELLIPSE {
            point: D2D_POINT_2F { x: fill_x, y: cy },
            radiusX: thumb_r,
            radiusY: thumb_r,
        };
        let inner_dot = D2D1_ELLIPSE {
            point: D2D_POINT_2F { x: fill_x, y: cy },
            radiusX: lerp(2.4, 3.0, active_t),
            radiusY: lerp(2.4, 3.0, active_t),
        };

        unsafe {
            self.dc_target.FillRoundedRectangle(&track_rr, &track_b);
            self.dc_target
                .DrawRoundedRectangle(&track_rr, &border_b, 0.9, None);
            if ratio > 0.005 {
                self.dc_target.FillRoundedRectangle(&fill_rr, &fill_b);
            }
            if active_t > 0.02 {
                let halo = D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: fill_x, y: cy },
                    radiusX: thumb_r + 3.0 * active_t,
                    radiusY: thumb_r + 3.0 * active_t,
                };
                let halo_b = self.brush(fill_color.with_alpha(0.18 * active_t))?;
                self.dc_target.FillEllipse(&halo, &halo_b);
            }
            self.dc_target.FillEllipse(&thumb, &thumb_bg);
            self.dc_target.DrawEllipse(&thumb, &ring_b, lerp(1.6, 2.0, active_t), None);
            self.dc_target.FillEllipse(&inner_dot, &fill_b);
        }
        Ok(())
    }

    fn draw_gear_icon(&self, rect: RectF, color: Rgba) -> Result<(), String> {
        let cx = (rect.left + rect.right) * 0.5;
        let cy = (rect.top + rect.bottom) * 0.5;
        let brush = self.brush(color)?;

        unsafe {
            let outer_ring = D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: 4.4,
                radiusY: 4.4,
            };
            self.dc_target.DrawEllipse(&outer_ring, &brush, 1.5, None);

            let inner_dot = D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: 1.5,
                radiusY: 1.5,
            };
            self.dc_target.FillEllipse(&inner_dot, &brush);

            for i in 0..8 {
                let angle = (i as f32) * std::f32::consts::FRAC_PI_4;
                let (s, c) = angle.sin_cos();
                let p0 = D2D_POINT_2F {
                    x: cx + c * 5.0,
                    y: cy + s * 5.0,
                };
                let p1 = D2D_POINT_2F {
                    x: cx + c * 6.9,
                    y: cy + s * 6.9,
                };
                self.dc_target
                    .DrawLine(p0, p1, &brush, 1.5, &self.round_stroke);
            }
        }
        Ok(())
    }

    fn draw_background_motifs(
        &self,
        body: RectF,
        palette: ThemePalette,
        px: f32,
        py: f32,
    ) -> Result<(), String> {
        let halo_brush = self.brush(palette.moss.with_alpha(0.08))?;
        let halo_gold = self.brush(palette.gold.with_alpha(0.08))?;
        let vine_brush = self.brush(palette.moss.with_alpha(0.11))?;
        let leaf_brush = self.brush(palette.jade.with_alpha(0.10))?;

        let cx = body.right - 68.0 + px * 0.5;
        let cy = body.bottom - 76.0 + py * 0.5;
        unsafe {
            for (r, width, is_gold) in [
                (118.0, 1.2, false),
                (94.0, 1.0, true),
                (64.0, 1.0, false),
                (34.0, 1.0, true),
            ] {
                let ellipse = D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: r,
                    radiusY: r,
                };
                let b = if is_gold { &halo_gold } else { &halo_brush };
                self.dc_target.DrawEllipse(&ellipse, b, width, None);
            }

            for i in 0..8 {
                let angle = (i as f32) * std::f32::consts::FRAC_PI_4;
                let (sin, cos) = angle.sin_cos();
                let p0 = D2D_POINT_2F {
                    x: cx + cos * 38.0,
                    y: cy + sin * 38.0,
                };
                let p1 = D2D_POINT_2F {
                    x: cx + cos * 90.0,
                    y: cy + sin * 90.0,
                };
                self.dc_target.DrawLine(p0, p1, &halo_brush, 0.9, None);
            }
        }

        let vine_1 = self.build_vine_path(
            PointF {
                x: body.left + 26.0 + px,
                y: body.bottom - 18.0 + py,
            },
            &[
                (
                    PointF {
                        x: body.left + 68.0 + px,
                        y: body.bottom - 110.0 + py,
                    },
                    PointF {
                        x: body.left + 150.0 + px,
                        y: body.bottom - 170.0 + py,
                    },
                    PointF {
                        x: body.left + 206.0 + px,
                        y: body.bottom - 260.0 + py,
                    },
                ),
                (
                    PointF {
                        x: body.left + 248.0 + px,
                        y: body.bottom - 332.0 + py,
                    },
                    PointF {
                        x: body.right - 95.0 + px,
                        y: body.top + 96.0 + py,
                    },
                    PointF {
                        x: body.right - 36.0 + px,
                        y: body.top + 38.0 + py,
                    },
                ),
            ],
        )?;

        let vine_2 = self.build_vine_path(
            PointF {
                x: body.left + 96.0 + px,
                y: body.bottom - 14.0 + py,
            },
            &[(
                PointF {
                    x: body.left + 178.0 + px,
                    y: body.bottom - 52.0 + py,
                },
                PointF {
                    x: body.right - 118.0 + px,
                    y: body.bottom - 94.0 + py,
                },
                PointF {
                    x: body.right - 34.0 + px,
                    y: body.bottom - 184.0 + py,
                },
            )],
        )?;

        unsafe {
            self.dc_target
                .DrawGeometry(&vine_1, &vine_brush, 1.6, &self.round_stroke);
            self.dc_target
                .DrawGeometry(&vine_2, &vine_brush, 1.3, &self.round_stroke);
        }

        let leaves = [
            (body.left + 86.0 + px, body.bottom - 122.0 + py, -0.55, 18.0, 8.0),
            (body.left + 148.0 + px, body.bottom - 176.0 + py, 0.35, 16.0, 7.0),
            (body.left + 208.0 + px, body.bottom - 252.0 + py, -0.75, 19.0, 8.5),
            (body.right - 102.0 + px, body.top + 106.0 + py, 0.25, 17.0, 7.5),
            (body.right - 56.0 + px, body.top + 56.0 + py, -0.45, 14.0, 6.5),
            (body.right - 116.0 + px, body.bottom - 98.0 + py, -0.25, 16.0, 7.0),
            (body.right - 64.0 + px, body.bottom - 148.0 + py, 0.50, 15.0, 6.5),
        ];
        for (x, y, angle, len, half_w) in leaves {
            let leaf = self.build_leaf_path(x, y, angle, len, half_w)?;
            unsafe {
                self.dc_target.FillGeometry(&leaf, &leaf_brush, None);
            }
        }

        Ok(())
    }

    fn draw_header_contents(
        &self,
        regions: crate::layout::DrawerRegions,
        palette: ThemePalette,
        state: &DrawerRenderState<'_>,
        root_xform: Matrix3x2,
    ) -> Result<(), String> {
        let sigil_bg = if state.hover == DrawerHoverTarget::Sigil {
            palette.primary_soft
        } else {
            palette.surface
        };
        let sigil_rr = D2D1_ROUNDED_RECT {
            rect: regions.sigil_frame.to_d2d(),
            radiusX: 8.0,
            radiusY: 8.0,
        };
        let sigil_bg_brush = self.brush(sigil_bg)?;
        let gold_brush = self.brush(palette.gold)?;
        let primary_brush = self.brush(palette.primary)?;

        unsafe {
            self.dc_target
                .FillRoundedRectangle(&sigil_rr, &sigil_bg_brush);
            self.dc_target
                .DrawRoundedRectangle(&sigil_rr, &gold_brush, 1.2, None);
        }

        let scx = (regions.sigil_frame.left + regions.sigil_frame.right) * 0.5;
        let scy = (regions.sigil_frame.top + regions.sigil_frame.bottom) * 0.5;

        // Refresh gold halo glow (`320ms`)
        let halo_a = state.motion.sigil_halo_alpha();
        if halo_a > 0.01 {
            let halo_b = self.brush(palette.gold.with_alpha(halo_a))?;
            let halo_ellipse = D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: scx, y: scy },
                radiusX: 14.0,
                radiusY: 14.0,
            };
            unsafe {
                self.dc_target
                    .DrawEllipse(&halo_ellipse, &halo_b, 1.6, None);
            }
        }

        // Four-Leaf Sigil rotation (hover 45deg + refresh 360deg)
        let angle = state.motion.sigil_total_degrees();
        if angle.abs() > 0.01 {
            let rot_xf = mat_mul(mat_rotate_about(angle, scx, scy), root_xform);
            unsafe {
                self.dc_target.SetTransform(&rot_xf);
            }
        }

        let sigil_geo = self.build_four_leaf_sigil(scx, scy, 11.5, 3.0)?;
        unsafe {
            self.dc_target.FillGeometry(&sigil_geo, &primary_brush, None);
            let center_dot = D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: scx, y: scy },
                radiusX: 2.2,
                radiusY: 2.2,
            };
            self.dc_target.FillEllipse(&center_dot, &gold_brush);
            if angle.abs() > 0.01 {
                self.dc_target.SetTransform(&root_xform);
            }
        }

        let title_x = regions.sigil_frame.right + 12.0;
        let title_right = (regions.theme_button.left - 8.0).max(title_x + 20.0);
        let title_rect = RectF::new(
            title_x,
            regions.header.top + 9.0,
            title_right,
            regions.header.top + 32.0,
        );
        let sub_rect = RectF::new(
            title_x,
            regions.header.top + 32.0,
            title_right,
            regions.header.top + 50.0,
        );
        self.draw_text("SeedLine", &self.fmt_title, title_rect, palette.text)?;
        self.draw_text(
            palette.display_name,
            &self.fmt_subtitle,
            sub_rect,
            palette.gold_deep,
        )?;

        let theme_bg = if state.hover == DrawerHoverTarget::ThemeButton {
            palette.surface_hover
        } else {
            palette.gold_soft
        };
        let theme_btn_label = match palette.mode {
            ThemeMode::Light => "白草净善",
            ThemeMode::Dark => "幽林夜梦",
        };
        self.draw_button(
            regions.theme_button,
            theme_btn_label,
            theme_bg,
            palette.gold,
            palette.gold_deep,
        )?;

        // Flat gear/settings toggle button
        let in_settings = matches!(state.view, DrawerViewState::Settings { .. });
        let settings_hov = state.hover == DrawerHoverTarget::SettingsButton;
        let (set_bg, set_border, set_fg) = if in_settings {
            (palette.primary_soft, palette.primary, palette.primary)
        } else if settings_hov {
            (palette.surface_hover, palette.gold, palette.gold_deep)
        } else {
            (palette.surface, palette.border, palette.text_muted)
        };
        let set_rr = D2D1_ROUNDED_RECT {
            rect: regions.settings_button.to_d2d(),
            radiusX: 8.0,
            radiusY: 8.0,
        };
        let set_bg_b = self.brush(set_bg)?;
        let set_border_b = self.brush(set_border)?;
        unsafe {
            self.dc_target.FillRoundedRectangle(&set_rr, &set_bg_b);
            self.dc_target
                .DrawRoundedRectangle(&set_rr, &set_border_b, 1.0, None);
        }
        self.draw_gear_icon(regions.settings_button, set_fg)?;

        let close_bg = if state.hover == DrawerHoverTarget::CollapseButton {
            palette.surface_hover
        } else {
            palette.surface
        };
        self.draw_button(
            regions.collapse_button,
            "—",
            close_bg,
            palette.border,
            palette.text_muted,
        )?;

        Ok(())
    }

    fn draw_footer_contents(
        &self,
        footer: RectF,
        palette: ThemePalette,
        state: &DrawerRenderState<'_>,
    ) -> Result<(), String> {
        let edge_label = match state.prefs.dock_edge {
            DockEdge::Left => "左侧停靠",
            DockEdge::Right => "右侧停靠",
            DockEdge::Top => "顶部停靠",
            DockEdge::Bottom => "底部停靠",
        };
        let motion_label = if state.motion.reduced_motion {
            "减弱动画"
        } else {
            "60fps 按需"
        };
        let left_text = format!("{edge_label} · {motion_label}");
        let right_text = format!("共 {} 个项目 · Esc 收起", state.total_project_count);

        let mid_x = (footer.left + footer.right) * 0.52;
        let left_rect = RectF::new(footer.left + 14.0, footer.top, mid_x, footer.bottom);
        let right_rect = RectF::new(mid_x, footer.top, footer.right - 14.0, footer.bottom);

        self.draw_text(&left_text, &self.fmt_footer, left_rect, palette.text_subtle)?;
        self.draw_text(
            &right_text,
            &self.fmt_footer_right,
            right_rect,
            palette.text_subtle,
        )?;
        Ok(())
    }

    fn build_diamond_path(&self, cx: f32, cy: f32, r: f32) -> Result<ID2D1PathGeometry, String> {
        unsafe {
            let path = self
                .d2d_factory
                .CreatePathGeometry()
                .map_err(|e| format!("CreatePathGeometry failed: {e}"))?;
            let sink = path.Open().map_err(|e| format!("PathGeometry::Open failed: {e}"))?;
            sink.BeginFigure(D2D_POINT_2F { x: cx, y: cy - r }, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(D2D_POINT_2F { x: cx + r, y: cy });
            sink.AddLine(D2D_POINT_2F { x: cx, y: cy + r });
            sink.AddLine(D2D_POINT_2F { x: cx - r, y: cy });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close().map_err(|e| format!("GeometrySink::Close failed: {e}"))?;
            Ok(path)
        }
    }

    fn build_four_leaf_sigil(
        &self,
        cx: f32,
        cy: f32,
        outer_r: f32,
        inner_r: f32,
    ) -> Result<ID2D1PathGeometry, String> {
        unsafe {
            let path = self
                .d2d_factory
                .CreatePathGeometry()
                .map_err(|e| format!("CreatePathGeometry failed: {e}"))?;
            let sink = path.Open().map_err(|e| format!("PathGeometry::Open failed: {e}"))?;

            let top = D2D_POINT_2F { x: cx, y: cy - outer_r };
            let right = D2D_POINT_2F { x: cx + outer_r, y: cy };
            let bottom = D2D_POINT_2F { x: cx, y: cy + outer_r };
            let left = D2D_POINT_2F { x: cx - outer_r, y: cy };

            sink.BeginFigure(top, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: D2D_POINT_2F { x: cx + inner_r * 0.45, y: cy - inner_r * 1.15 },
                point2: D2D_POINT_2F { x: cx + inner_r * 1.15, y: cy - inner_r * 0.45 },
                point3: right,
            });
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: D2D_POINT_2F { x: cx + inner_r * 1.15, y: cy + inner_r * 0.45 },
                point2: D2D_POINT_2F { x: cx + inner_r * 0.45, y: cy + inner_r * 1.15 },
                point3: bottom,
            });
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: D2D_POINT_2F { x: cx - inner_r * 0.45, y: cy + inner_r * 1.15 },
                point2: D2D_POINT_2F { x: cx - inner_r * 1.15, y: cy + inner_r * 0.45 },
                point3: left,
            });
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: D2D_POINT_2F { x: cx - inner_r * 1.15, y: cy - inner_r * 0.45 },
                point2: D2D_POINT_2F { x: cx - inner_r * 0.45, y: cy - inner_r * 1.15 },
                point3: top,
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close().map_err(|e| format!("GeometrySink::Close failed: {e}"))?;
            Ok(path)
        }
    }

    fn build_vine_path(
        &self,
        start: PointF,
        segments: &[(PointF, PointF, PointF)],
    ) -> Result<ID2D1PathGeometry, String> {
        unsafe {
            let path = self
                .d2d_factory
                .CreatePathGeometry()
                .map_err(|e| format!("CreatePathGeometry failed: {e}"))?;
            let sink = path.Open().map_err(|e| format!("PathGeometry::Open failed: {e}"))?;
            sink.BeginFigure(
                D2D_POINT_2F {
                    x: start.x,
                    y: start.y,
                },
                D2D1_FIGURE_BEGIN_HOLLOW,
            );
            for (c1, c2, end) in segments {
                sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1: D2D_POINT_2F { x: c1.x, y: c1.y },
                    point2: D2D_POINT_2F { x: c2.x, y: c2.y },
                    point3: D2D_POINT_2F { x: end.x, y: end.y },
                });
            }
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close().map_err(|e| format!("GeometrySink::Close failed: {e}"))?;
            Ok(path)
        }
    }

    fn build_leaf_path(
        &self,
        x: f32,
        y: f32,
        angle: f32,
        length: f32,
        half_width: f32,
    ) -> Result<ID2D1PathGeometry, String> {
        let (sin, cos) = angle.sin_cos();
        let rot = |lx: f32, ly: f32| D2D_POINT_2F {
            x: x + lx * cos - ly * sin,
            y: y + lx * sin + ly * cos,
        };

        unsafe {
            let path = self
                .d2d_factory
                .CreatePathGeometry()
                .map_err(|e| format!("CreatePathGeometry failed: {e}"))?;
            let sink = path.Open().map_err(|e| format!("PathGeometry::Open failed: {e}"))?;
            sink.BeginFigure(rot(0.0, 0.0), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: rot(length * 0.35, -half_width),
                point2: rot(length * 0.72, -half_width * 0.65),
                point3: rot(length, 0.0),
            });
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: rot(length * 0.72, half_width * 0.65),
                point2: rot(length * 0.35, half_width),
                point3: rot(0.0, 0.0),
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close().map_err(|e| format!("GeometrySink::Close failed: {e}"))?;
            Ok(path)
        }
    }

    fn brush(
        &self,
        color: Rgba,
    ) -> Result<windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush, String> {
        unsafe {
            self.dc_target
                .CreateSolidColorBrush(&color.to_d2d(), None)
                .map_err(|e| format!("CreateSolidColorBrush failed: {e}"))
        }
    }

    fn draw_text(
        &self,
        text: &str,
        format: &IDWriteTextFormat,
        rect: RectF,
        color: Rgba,
    ) -> Result<(), String> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let brush = self.brush(color)?;
        unsafe {
            self.dc_target.DrawText(
                &wide,
                format,
                &rect.to_d2d(),
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
        Ok(())
    }

    fn present_layered<F>(
        &self,
        hwnd: HWND,
        rect: PixelRect,
        dpi_scale: f32,
        draw: F,
    ) -> Result<(), String>
    where
        F: FnOnce() -> Result<(), String>,
    {
        let width = rect.width().max(1);
        let height = rect.height().max(1);
        let _ = (&self.dwrite_factory, &self.fmt_body);

        unsafe {
            let screen_dc = GetDC(HWND::default());
            let mem_dc: HDC = CreateCompatibleDC(screen_dc);
            if mem_dc.is_invalid() {
                let _ = ReleaseDC(HWND::default(), screen_dc);
                return Err("CreateCompatibleDC failed".into());
            }

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let mut bits: *mut std::ffi::c_void = null_mut();
            let dib: HBITMAP = match CreateDIBSection(
                mem_dc,
                &bmi,
                DIB_RGB_COLORS,
                &mut bits,
                None,
                0,
            ) {
                Ok(bmp) => bmp,
                Err(e) => {
                    let _ = DeleteDC(mem_dc);
                    let _ = ReleaseDC(HWND::default(), screen_dc);
                    return Err(format!("CreateDIBSection failed: {e}"));
                }
            };

            let old_obj = SelectObject(mem_dc, dib);
            let bind_rect = RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            };

            let draw_result = (|| -> Result<(), String> {
                self.dc_target
                    .BindDC(mem_dc, &bind_rect)
                    .map_err(|e| format!("BindDC failed: {e}"))?;
                let dpi = (dpi_scale * 96.0).max(48.0);
                self.dc_target.SetDpi(dpi, dpi);
                self.dc_target.SetTransform(&Matrix3x2::identity());
                self.dc_target.BeginDraw();
                self.dc_target.Clear(Some(&Rgba::transparent().to_d2d()));

                let inner = draw();
                let end_res = self
                    .dc_target
                    .EndDraw(None, None)
                    .map_err(|e| format!("EndDraw failed: {e}"));
                inner?;
                end_res?;

                let pt_dst = POINT {
                    x: rect.left,
                    y: rect.top,
                };
                let size = SIZE {
                    cx: width,
                    cy: height,
                };
                let pt_src = POINT { x: 0, y: 0 };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };

                UpdateLayeredWindow(
                    hwnd,
                    screen_dc,
                    Some(&pt_dst),
                    Some(&size),
                    mem_dc,
                    Some(&pt_src),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                )
                .map_err(|e| format!("UpdateLayeredWindow failed: {e}"))?;

                Ok(())
            })();

            let _ = SelectObject(mem_dc, old_obj);
            let _ = DeleteObject(dib);
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(HWND::default(), screen_dc);

            draw_result
        }
    }
}

fn interpolate_tab_rect(tabs: &[RectF], pos: f32) -> RectF {
    let last = tabs.len().saturating_sub(1);
    let clamped = pos.clamp(0.0, last as f32);
    let idx = clamped.floor() as usize;
    let next = (idx + 1).min(last);
    let frac = clamped - idx as f32;
    let a = tabs[idx];
    let b = tabs[next];
    RectF::new(
        lerp(a.left, b.left, frac),
        lerp(a.top, b.top, frac),
        lerp(a.right, b.right, frac),
        lerp(a.bottom, b.bottom, frac),
    )
}

fn mat_translate(tx: f32, ty: f32) -> Matrix3x2 {
    Matrix3x2 {
        M11: 1.0,
        M12: 0.0,
        M21: 0.0,
        M22: 1.0,
        M31: tx,
        M32: ty,
    }
}

fn mat_scale_about(scale: f32, cx: f32, cy: f32) -> Matrix3x2 {
    Matrix3x2 {
        M11: scale,
        M12: 0.0,
        M21: 0.0,
        M22: scale,
        M31: cx * (1.0 - scale),
        M32: cy * (1.0 - scale),
    }
}

fn mat_rotate_about(degrees: f32, cx: f32, cy: f32) -> Matrix3x2 {
    let (s, c) = degrees.to_radians().sin_cos();
    Matrix3x2 {
        M11: c,
        M12: s,
        M21: -s,
        M22: c,
        M31: cx - cx * c + cy * s,
        M32: cy - cx * s - cy * c,
    }
}

fn mat_mul(a: Matrix3x2, b: Matrix3x2) -> Matrix3x2 {
    Matrix3x2 {
        M11: a.M11 * b.M11 + a.M12 * b.M21,
        M12: a.M11 * b.M12 + a.M12 * b.M22,
        M21: a.M21 * b.M11 + a.M22 * b.M21,
        M22: a.M21 * b.M12 + a.M22 * b.M22,
        M31: a.M31 * b.M11 + a.M32 * b.M21 + b.M31,
        M32: a.M31 * b.M12 + a.M32 * b.M22 + b.M32,
    }
}

fn status_colors(status: ProjectStatus, palette: ThemePalette) -> (Rgba, Rgba) {
    match status {
        ProjectStatus::Active => (palette.primary, palette.primary_soft),
        ProjectStatus::Paused => (palette.gold_deep, palette.gold_soft),
        ProjectStatus::Archived => (palette.text_subtle, palette.surface_2),
    }
}

fn event_type_colors(ty: EventType, palette: ThemePalette) -> (Rgba, Rgba, Rgba) {
    match ty {
        EventType::Init | EventType::Import => (palette.gold, palette.gold_soft, palette.gold_deep),
        EventType::Feat => (palette.primary, palette.primary_soft, palette.primary),
        EventType::Fix => (palette.fix, palette.fix_soft, palette.fix),
        EventType::Opt => (palette.jade, palette.primary_soft, palette.jade),
        EventType::Doc => (palette.moss, palette.primary_soft, palette.moss),
        EventType::Push | EventType::Release => (palette.push, palette.push_soft, palette.push),
        EventType::Correction => (palette.fix, palette.gold_soft, palette.fix),
    }
}

unsafe fn create_text_format(
    factory: &IDWriteFactory,
    size: f32,
    weight: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
    text_align: windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT,
    para_align: windows::Win32::Graphics::DirectWrite::DWRITE_PARAGRAPH_ALIGNMENT,
    wrapping: windows::Win32::Graphics::DirectWrite::DWRITE_WORD_WRAPPING,
) -> Result<IDWriteTextFormat, String> {
    create_text_format_with_family(
        factory,
        w!("Microsoft YaHei UI"),
        size,
        weight,
        text_align,
        para_align,
        wrapping,
    )
}

unsafe fn create_text_format_with_family(
    factory: &IDWriteFactory,
    family: PCWSTR,
    size: f32,
    weight: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
    text_align: windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT,
    para_align: windows::Win32::Graphics::DirectWrite::DWRITE_PARAGRAPH_ALIGNMENT,
    wrapping: windows::Win32::Graphics::DirectWrite::DWRITE_WORD_WRAPPING,
) -> Result<IDWriteTextFormat, String> {
    let fmt = factory
        .CreateTextFormat(
            family,
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!("zh-CN"),
        )
        .map_err(|e| format!("CreateTextFormat failed: {e}"))?;
    let _ = fmt.SetTextAlignment(text_align);
    let _ = fmt.SetParagraphAlignment(para_align);
    let _ = fmt.SetWordWrapping(wrapping);
    Ok(fmt)
}
