use std::collections::HashSet;
use std::mem::{size_of, ManuallyDrop};
use std::ptr::null_mut;

use seedline_core::{
    DockEdge, EventType, ProjectDetail, ProjectStatus, ProjectSummary, TimelineEvent, UiPreferences,
};
use windows::core::{w, Interface};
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
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP,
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
    compute_detail_view_layout, compute_drawer_regions, compute_event_card_rect,
    compute_list_view_layout, compute_pill_tip_cap_rect, compute_pill_visual_rect_animated,
    compute_project_card_rect, PixelRect, PointF, RectF, DRAWER_BORDER_WIDTH, DRAWER_RADIUS,
};
use crate::model::{
    event_type_label, format_short_timestamp, status_label, DagLayout, ProjectFilter,
    TimelineViewMode,
};
use crate::theme::{Rgba, ThemePalette};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawerHoverTarget {
    None,
    Sigil,
    ThemeButton,
    CollapseButton,
    FilterTab(usize),
    ProjectCard(usize),
    BackButton,
    CopyPromptButton,
    OpenFolderButton,
    OpenGithubButton,
    ViewTab(usize),
    DagNode(usize),
}

pub enum DrawerViewState<'a> {
    List {
        filter: ProjectFilter,
        projects: &'a [&'a ProjectSummary],
        scroll_y: f32,
    },
    Detail {
        detail: &'a ProjectDetail,
        mode: TimelineViewMode,
        timeline_scroll_y: f32,
        dag: &'a DagLayout,
        dag_scroll_x: f32,
        dag_scroll_y: f32,
        selected_event_index: Option<usize>,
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

            let surface_brush = self.brush(palette.surface)?;
            let surface2_brush = self.brush(palette.surface_2)?;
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

                // 1. Base backdrop
                self.dc_target.FillRoundedRectangle(&outer_rr, &surface_brush);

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
                        projects,
                        scroll_y,
                    } => {
                        self.draw_project_list_view(
                            regions.body,
                            palette,
                            *filter,
                            projects,
                            *scroll_y,
                            state.hover,
                            state.motion,
                            body_xform,
                        )?;
                    }
                    DrawerViewState::Detail {
                        detail,
                        mode,
                        timeline_scroll_y,
                        dag,
                        dag_scroll_x,
                        dag_scroll_y,
                        selected_event_index,
                    } => {
                        self.draw_project_detail_view(
                            regions.body,
                            palette,
                            detail,
                            *mode,
                            *timeline_scroll_y,
                            dag,
                            *dag_scroll_x,
                            *dag_scroll_y,
                            *selected_event_index,
                            state.hover,
                            state.motion,
                            body_xform,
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

    #[allow(clippy::too_many_arguments)]
    fn draw_project_list_view(
        &self,
        body: RectF,
        palette: ThemePalette,
        active_filter: ProjectFilter,
        projects: &[&ProjectSummary],
        scroll_y: f32,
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
        let bar_bg = self.brush(palette.surface_2)?;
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
                let bg = self.brush(palette.surface.with_alpha(0.92))?;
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

            for (idx, item) in projects.iter().enumerate() {
                let card = compute_project_card_rect(layout.list_viewport, idx, scroll_y);
                if card.bottom < layout.list_viewport.top || card.top > layout.list_viewport.bottom
                {
                    continue;
                }

                let hover_t = motion.card_hover_progress(idx);
                let press_scale = motion.card_scale(idx);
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
                    palette.surface.with_alpha(0.92),
                    palette.surface_hover.with_alpha(0.96),
                    hover_t,
                ))?;
                let card_border = self.brush(lerp_rgba(palette.border, palette.gold, hover_t))?;

                unsafe {
                    self.dc_target.FillRoundedRectangle(&card_rr, &bg);
                    self.dc_target.DrawRoundedRectangle(
                        &card_rr,
                        &card_border,
                        lerp(1.0, 1.45, hover_t),
                        None,
                    );
                }

                // Row 1: Project Name + Status Badge + Node Count Pill + Right Arrow (+3px on hover)
                let (st_fg, st_bg) = status_colors(item.project.status, palette);
                let badge_w = 50.0;
                let count_w = 54.0;
                let arrow_x = card.right - 17.0 + 3.0 * hover_t;

                let count_rect = RectF::from_xywh(card.right - 27.0 - count_w, card.top + 10.0, count_w, 20.0);
                let status_rect = RectF::from_xywh(count_rect.left - 6.0 - badge_w, card.top + 10.0, badge_w, 20.0);
                let name_rect = RectF::new(
                    card.left + 12.0,
                    card.top + 8.0,
                    (status_rect.left - 6.0).max(card.left + 40.0),
                    card.top + 32.0,
                );

                self.draw_text(&item.project.name, &self.fmt_card_title, name_rect, palette.text)?;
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
                let maint_rect = RectF::new(card.left + 12.0, card.top + 36.0, card.right - 12.0, card.top + 56.0);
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
                let mid = (card.left + card.right) * 0.56;
                self.draw_text(
                    &left_meta,
                    &self.fmt_small,
                    RectF::new(card.left + 12.0, card.top + 60.0, mid, card.bottom - 8.0),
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
            }

            Ok(())
        })();

        unsafe {
            self.dc_target.PopAxisAlignedClip();
        }

        draw_res
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_project_detail_view(
        &self,
        body: RectF,
        palette: ThemePalette,
        detail: &ProjectDetail,
        mode: TimelineViewMode,
        timeline_scroll_y: f32,
        dag: &DagLayout,
        dag_scroll_x: f32,
        dag_scroll_y: f32,
        selected_event_index: Option<usize>,
        hover: DrawerHoverTarget,
        motion: &MotionEngine,
        base_xform: Matrix3x2,
    ) -> Result<(), String> {
        let layout = compute_detail_view_layout(body);
        let p = &detail.project;

        // 1. Sub-header: Back button + Project Name + Status badge
        let back_hovered = hover == DrawerHoverTarget::BackButton;
        self.draw_button(
            layout.back_button,
            "← 列表",
            if back_hovered { palette.surface_hover } else { palette.surface },
            if back_hovered { palette.gold } else { palette.border },
            palette.text,
        )?;

        let (st_fg, st_bg) = status_colors(p.status, palette);
        let st_rect = RectF::from_xywh(layout.title_area.right - 52.0, layout.title_area.top + 4.0, 52.0, 20.0);
        let name_rect = RectF::new(
            layout.title_area.left,
            layout.title_area.top,
            (st_rect.left - 6.0).max(layout.title_area.left + 20.0),
            layout.title_area.bottom,
        );
        self.draw_text(&p.name, &self.fmt_card_title, name_rect, palette.text)?;
        self.draw_pill_badge(st_rect, status_label(p.status), st_fg, st_bg)?;

        // 2. Metadata card + 3 quick action buttons
        let meta_rr = D2D1_ROUNDED_RECT {
            rect: layout.meta_card.to_d2d(),
            radiusX: 12.0,
            radiusY: 12.0,
        };
        let card_bg = self.brush(palette.surface.with_alpha(0.93))?;
        let border_brush = self.brush(palette.border)?;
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
            RectF::new(m_left, layout.meta_card.top + 8.0, m_right, layout.meta_card.top + 25.0),
            if detail.path_exists { palette.text_muted } else { palette.fix },
        )?;

        let gh_label = match &p.github_url {
            Some(url) => format!("GitHub：{url}"),
            None => "GitHub：尚未关联仓库".to_string(),
        };
        self.draw_text(
            &gh_label,
            &self.fmt_small,
            RectF::new(m_left, layout.meta_card.top + 26.0, m_right, layout.meta_card.top + 43.0),
            if p.github_url.is_some() { palette.push } else { palette.text_subtle },
        )?;

        let time_line = format!(
            "创建 {} · 更新 {}",
            format_short_timestamp(&p.created_at),
            format_short_timestamp(&p.updated_at)
        );
        self.draw_text(
            &time_line,
            &self.fmt_small,
            RectF::new(m_left, layout.meta_card.top + 44.0, m_right, layout.meta_card.top + 61.0),
            palette.text_subtle,
        )?;

        let maint_line = format!("最近维护：{} / {}", p.last_harness, p.last_session);
        self.draw_text(
            &maint_line,
            &self.fmt_small,
            RectF::new(m_left, layout.meta_card.top + 62.0, m_right, layout.meta_card.top + 79.0),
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
            if folder_hovered { palette.surface_hover } else { palette.surface_2 },
            if folder_hovered { palette.gold } else { palette.border },
            palette.text,
        )?;

        // Quick action 3: Open GitHub URL
        let has_gh = p.github_url.is_some();
        let gh_hovered = has_gh && hover == DrawerHoverTarget::OpenGithubButton;
        self.draw_button(
            layout.btn_open_github,
            "GitHub",
            if gh_hovered {
                palette.push_soft
            } else if has_gh {
                palette.surface_2
            } else {
                palette.surface
            },
            if gh_hovered { palette.push } else { palette.border },
            if has_gh { palette.push } else { palette.text_subtle },
        )?;

        // 3. Dual timeline segmented switcher with sliding indicator (`180ms ease-out`)
        let sw_rr = D2D1_ROUNDED_RECT {
            rect: layout.view_switcher.to_d2d(),
            radiusX: 9.0,
            radiusY: 9.0,
        };
        let surface2_b = self.brush(palette.surface_2)?;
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
                    &detail.events,
                    timeline_scroll_y,
                )?;
            }
            TimelineViewMode::BranchDag => {
                self.draw_branch_dag_view(
                    layout.dag_canvas,
                    layout.dag_inspector,
                    palette,
                    &detail.events,
                    dag,
                    dag_scroll_x,
                    dag_scroll_y,
                    selected_event_index,
                    hover,
                    motion,
                    base_xform,
                )?;
            }
        }

        Ok(())
    }

    fn draw_vertical_timeline(
        &self,
        viewport: RectF,
        palette: ThemePalette,
        events: &[TimelineEvent],
        scroll_y: f32,
    ) -> Result<(), String> {
        let border_brush = self.brush(palette.border)?;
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

            let trunk_x = viewport.left + 10.0;
            let total = events.len();
            for (display_idx, ev) in events.iter().rev().enumerate() {
                let slot = compute_event_card_rect(viewport, display_idx, scroll_y);
                if slot.bottom < viewport.top || slot.top > viewport.bottom {
                    continue;
                }

                let node_y = slot.top + 18.0;
                unsafe {
                    if display_idx > 0 {
                        self.dc_target.DrawLine(
                            D2D_POINT_2F { x: trunk_x, y: slot.top - 8.0 },
                            D2D_POINT_2F { x: trunk_x, y: node_y - 6.0 },
                            &trunk_brush,
                            1.6,
                            None,
                        );
                    }
                    if display_idx + 1 < total {
                        self.dc_target.DrawLine(
                            D2D_POINT_2F { x: trunk_x, y: node_y + 6.0 },
                            D2D_POINT_2F { x: trunk_x, y: slot.bottom + 8.0 },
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
                let bg = self.brush(palette.surface.with_alpha(0.93))?;
                unsafe {
                    self.dc_target.FillRoundedRectangle(&card_rr, &bg);
                    self.dc_target
                        .DrawRoundedRectangle(&card_rr, &border_brush, 1.0, None);
                }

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

                self.draw_text(
                    &ev.summary,
                    &self.fmt_body_top,
                    RectF::new(card.left + 10.0, card.top + 29.0, card.right - 10.0, card.bottom - 22.0),
                    palette.text,
                )?;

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
                let footer_color = if ev.ref_node_id.is_some() {
                    palette.fix
                } else {
                    palette.text_subtle
                };
                self.draw_text(
                    &footer_line,
                    &self.fmt_small,
                    RectF::new(card.left + 10.0, card.bottom - 20.0, card.right - 10.0, card.bottom - 5.0),
                    footer_color,
                )?;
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
        events: &[TimelineEvent],
        dag: &DagLayout,
        scroll_x: f32,
        scroll_y: f32,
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
        let canvas_bg = self.brush(palette.surface_2.with_alpha(0.76))?;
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
        let insp_bg = self.brush(palette.surface.with_alpha(0.95))?;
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

            self.draw_text(
                &ev.summary,
                &self.fmt_body_top,
                RectF::new(inspector.left + 10.0, inspector.top + 30.0, inspector.right - 10.0, inspector.bottom - 38.0),
                palette.text,
            )?;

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
                RectF::new(inspector.left + 10.0, inspector.bottom - 34.0, inspector.right - 10.0, inspector.bottom - 8.0),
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
            seedline_core::ThemeMode::Light => "切夜梦",
            seedline_core::ThemeMode::Dark => "切净善",
        };
        self.draw_button(
            regions.theme_button,
            theme_btn_label,
            theme_bg,
            palette.gold,
            palette.gold_deep,
        )?;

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
    let fmt = factory
        .CreateTextFormat(
            w!("Microsoft YaHei UI"),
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
