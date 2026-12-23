use std::collections::{HashMap, HashSet};
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::time::Instant;

use seedline_core::{
    project_log_dir, DockEdge, ProjectDetail, ProjectSortMode, ProjectStatus, ProjectSummary,
    SeedLineError, SeedLineService, ThemeMode, UiPreferences,
    DEFAULT_AUTO_COLLAPSE_ON_OUTSIDE_CLICK, DEFAULT_BACKDROP_BLUR,
    DEFAULT_README_PREVIEW_DELAY_MS, DEFAULT_README_PREVIEW_LINES, DEFAULT_WINDOW_OPACITY,
};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    VK_CONTROL, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
    GetWindowLongPtrW, GWLP_USERDATA, IDC_ARROW, IDC_HAND, IDC_SIZENS, KillTimer, LoadCursorW,
    MSG,
    PostQuitMessage, RegisterClassExW, SetCursor, SetTimer, SetWindowLongPtrW, ShowWindow, SW_HIDE,
    SW_SHOW, SW_SHOWNOACTIVATE, TranslateMessage, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_DPICHANGED,
    WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONUP,
    WM_SETCURSOR, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::anim::{DrawerAnimPhase, MotionEngine, ReadmePreviewAnimPhase};
use crate::layout::{
    build_readme_preview_placement, compute_dag_inspector_summary_rect, compute_detail_view_layout,
    compute_drag_insert_index, compute_drawer_regions, compute_drawer_window_rect,
    compute_list_view_layout, compute_pill_window_rect, compute_project_card_rect,
    compute_readme_preview_placement, compute_settings_view_layout, compute_snap_preview_rect,
    compute_text_link_rects, compute_variable_event_card_rects, detect_snap_edge,
    is_point_outside_windows, snap_to_nearest_edge, PixelRect, PointF, ReadmePreviewPlacement,
    RectF, DRAWER_BORDER_WIDTH, PROJECT_CARD_GAP, PROJECT_CARD_HEIGHT, README_FOOTER_HEIGHT,
    README_HEADER_HEIGHT, SNAP_THRESHOLD_DIPS,
};
use crate::model::{
    apply_filtered_reorder, clamp_readme_scroll, clamp_vertical_scroll, detect_new_events,
    filter_and_sort_projects, format_agent_map_prompt, format_github_link_text,
    load_readme_preview, next_project_sort_mode, opacity_to_ratio, project_sort_mode_label,
    ratio_to_opacity, ratio_to_readme_delay_ms, ratio_to_readme_lines, readme_delay_ms_to_ratio,
    readme_lines_to_ratio, slider_x_to_ratio, snapshot_event_counts, status_from_index,
    status_index, status_label, toggle_expanded_event, DagLayout, ProjectFilter,
    ReadmePreviewContent, SettingsSlider, TimelineViewMode,
};
use crate::renderer::{
    DrawerHoverTarget, DrawerRenderState, DrawerViewState, ListDragRenderState, Renderer,
};
use crate::system::{
    apply_window_backdrop_blur, copy_text_to_clipboard, detach_standalone_console,
    enable_per_monitor_dpi, is_autostart_enabled, is_fullscreen_app_active,
    is_system_reduced_motion, monitor_refresh_rate_hz_for_window, monitor_work_area_for_point,
    monitor_work_area_for_window, open_path_or_url, set_autostart_enabled,
    set_outside_click_suppressed, window_dpi_scale, FramePacer, OutsideClickHook, QpcClock,
    TrayIcon, CMD_DOCK_BOTTOM, CMD_DOCK_LEFT, CMD_DOCK_RIGHT, CMD_DOCK_TOP, CMD_EXIT,
    CMD_OPEN_SETTINGS, CMD_THEME_DARK, CMD_THEME_LIGHT, CMD_TOGGLE_AUTOSTART, CMD_TOGGLE_DRAWER,
    CMD_TOGGLE_REDUCED_MOTION, WM_ANIM_FRAME, WM_OUTSIDE_CLICK, WM_TRAY_ICON,
};
use crate::theme::ThemePalette;
use crate::watcher::{FileWatcher, WM_DATA_CHANGED};

const MAIN_CLASS: PCWSTR = w!("SeedLineEdgeWindow");
const PREVIEW_CLASS: PCWSTR = w!("SeedLineSnapPreviewWindow");
const README_CLASS: PCWSTR = w!("SeedLineReadmePreviewWindow");

const FULLSCREEN_TIMER_ID: usize = 1;
const FULLSCREEN_POLL_MS: u32 = 1500;
const PREFS_SAVE_TIMER_ID: usize = 4;
const PREFS_SAVE_DEBOUNCE_MS: u32 = 250;
const README_HOVER_TIMER_ID: usize = 5;
const README_CLOSE_GRACE_TIMER_ID: usize = 6;
const README_CLOSE_GRACE_MS: u32 = 240;
const LIST_DRAG_HOLD_TIMER_ID: usize = 7;
const LIST_DRAG_HOLD_MS: u32 = 260;
const LIST_DRAG_SCROLL_TIMER_ID: usize = 8;
const LIST_DRAG_SCROLL_MS: u32 = 16;
const DRAG_THRESHOLD_PX: i32 = 4;

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_MOUSEHWHEEL: u32 = 0x020E;
const WM_SETTINGCHANGE: u32 = 0x001A;
const WM_DISPLAYCHANGE: u32 = 0x007E;
const MK_SHIFT: usize = 0x0004;
const MK_CONTROL: usize = 0x0008;

struct AppState {
    service: SeedLineService,
    renderer: Renderer,
    hwnd: HWND,
    preview_hwnd: HWND,
    readme_hwnd: HWND,
    connector_hwnd: HWND,
    tray: Option<TrayIcon>,
    watcher: Option<FileWatcher>,
    outside_click_hook: Option<OutsideClickHook>,
    last_outside_collapse: Option<Instant>,
    prefs: UiPreferences,
    prefs_save_pending: bool,
    motion: MotionEngine,
    frame_pacer: Option<FramePacer>,
    anim_running: bool,
    qpc_clock: QpcClock,
    refresh_rate_hz: u32,
    expanded: bool,
    settings_open: bool,
    settings_scroll_y: f32,
    active_slider: Option<SettingsSlider>,
    pill_hovered: bool,
    tracking_mouse: bool,
    has_unread_node: bool,
    fullscreen_hidden: bool,
    drawer_hover: DrawerHoverTarget,
    window_rect: PixelRect,
    dpi_scale: f32,
    // Project & timeline data
    projects: Vec<ProjectSummary>,
    event_counts: HashMap<String, usize>,
    active_filter: ProjectFilter,
    list_scroll_y: f32,
    selected_project: Option<ProjectDetail>,
    timeline_mode: TimelineViewMode,
    timeline_scroll_y: f32,
    expanded_event_ids: HashSet<String>,
    dag_layout: DagLayout,
    dag_scroll_x: f32,
    dag_scroll_y: f32,
    dag_inspector_scroll_y: f32,
    selected_event_id: Option<String>,
    toast_message: Option<String>,
    // Hover README.md preview popover state
    readme_hover_project_id: Option<String>,
    readme_hover_card_idx: Option<usize>,
    readme_content: Option<ReadmePreviewContent>,
    readme_placement: Option<ReadmePreviewPlacement>,
    readme_last_pointer_y_screen: Option<i32>,
    readme_close_grace_active: bool,
    readme_scroll_y: f32,
    readme_mouse_inside: bool,
    readme_tracking_mouse: bool,
    readme_visible: bool,
    // Drag state for edge pill repositioning & 4-edge docking
    pointer_down: bool,
    dragging: bool,
    drag_start_screen: POINT,
    snap_preview: Option<(DockEdge, f32, PixelRect)>,
    // Drag-to-pan state for horizontal DAG canvas
    dag_pointer_down: bool,
    dag_dragging: bool,
    dag_drag_start: PointF,
    dag_drag_origin_scroll: (f32, f32),
    // Long-press drag-to-reorder state for project list
    list_drag_candidate: Option<(usize, PointF, f32)>,
    list_drag_active: Option<ListDragRenderState>,
    list_drag_scroll_timer: bool,
    list_drag_just_finished: bool,
    last_list_drag_drop: Option<Instant>,
}

impl AppState {
    fn palette(&self) -> ThemePalette {
        ThemePalette::for_mode(self.prefs.theme_mode)
    }

    fn effective_reduced_motion(&self) -> bool {
        self.prefs.reduced_motion || is_system_reduced_motion()
    }

    fn refresh_reduced_motion(&mut self) {
        let reduced = self.effective_reduced_motion();
        self.motion.set_reduced_motion(reduced);
        self.sync_anim_timer();
    }

    fn sync_outside_click_hook(&mut self) {
        let want_hook = self.expanded
            && self.prefs.auto_collapse_on_outside_click
            && self.motion.drawer_phase != DrawerAnimPhase::Collapsing;
        if want_hook && self.outside_click_hook.is_none() {
            self.outside_click_hook = OutsideClickHook::install(self.hwnd);
        } else if !want_hook && self.outside_click_hook.is_some() {
            self.outside_click_hook = None;
        }
    }

    fn show_tray_context_menu(&mut self) {
        if let Some(ref tray) = self.tray {
            set_outside_click_suppressed(true);
            tray.show_context_menu(self.expanded, &self.prefs);
            set_outside_click_suppressed(false);
        }
    }

    fn sync_backdrop_blur(&self) {
        let enable_blur = self.expanded
            && self.motion.drawer_phase != DrawerAnimPhase::Closed
            && self.prefs.backdrop_blur > 0.01;
        apply_window_backdrop_blur(
            self.hwnd,
            enable_blur,
            self.prefs.window_opacity,
            self.prefs.backdrop_blur,
            self.palette(),
        );
        if self.readme_visible {
            apply_window_backdrop_blur(
                self.readme_hwnd,
                enable_blur,
                self.prefs.window_opacity,
                self.prefs.backdrop_blur,
                self.palette(),
            );
        }
    }

    /// Drives the adaptive high-refresh-rate frame pacer ONLY while at least one animation is
    /// running, and parks it (releasing `timeEndPeriod(1)`) immediately at rest -> 0% idle CPU.
    fn sync_anim_timer(&mut self) {
        let active = self.motion.has_active();
        if active && !self.anim_running {
            self.refresh_monitor_rate();
            self.qpc_clock.reset();
            if let Some(ref pacer) = self.frame_pacer {
                pacer.set_active(true);
            }
            self.anim_running = true;
        } else if !active && self.anim_running {
            if let Some(ref pacer) = self.frame_pacer {
                pacer.set_active(false);
            }
            self.anim_running = false;
        }
    }

    fn refresh_monitor_rate(&mut self) {
        let hz = monitor_refresh_rate_hz_for_window(self.hwnd);
        if hz != self.refresh_rate_hz {
            self.refresh_rate_hz = hz;
            if let Some(ref pacer) = self.frame_pacer {
                pacer.set_refresh_rate_hz(hz);
            }
        }
    }

    fn sync_settings_motion_immediate(&mut self) {
        self.motion.sync_settings_immediate(
            opacity_to_ratio(self.prefs.window_opacity),
            self.prefs.backdrop_blur,
            readme_delay_ms_to_ratio(self.prefs.readme_preview_delay_ms),
            readme_lines_to_ratio(self.prefs.readme_preview_lines),
            self.prefs.auto_collapse_on_outside_click,
            self.prefs.autostart,
            self.prefs.reduced_motion,
        );
    }

    fn update_settings_slider_hover_motion(&mut self) {
        let active = [
            self.active_slider == Some(SettingsSlider::Opacity)
                || self.drawer_hover == DrawerHoverTarget::OpacitySlider,
            self.active_slider == Some(SettingsSlider::Blur)
                || self.drawer_hover == DrawerHoverTarget::BlurSlider,
            self.active_slider == Some(SettingsSlider::ReadmeDelay)
                || self.drawer_hover == DrawerHoverTarget::ReadmeDelaySlider,
            self.active_slider == Some(SettingsSlider::ReadmeLines)
                || self.drawer_hover == DrawerHoverTarget::ReadmeLinesSlider,
        ];
        self.motion.set_slider_active_states(active);
    }

    fn schedule_prefs_save(&mut self) {
        self.prefs_save_pending = true;
        unsafe {
            SetTimer(self.hwnd, PREFS_SAVE_TIMER_ID, PREFS_SAVE_DEBOUNCE_MS, None);
        }
    }

    fn flush_prefs_save(&mut self) {
        if self.prefs_save_pending {
            self.prefs_save_pending = false;
            unsafe {
                let _ = KillTimer(self.hwnd, PREFS_SAVE_TIMER_ID);
            }
            self.persist_preferences();
        }
    }

    fn drawer_dips(&self) -> (f32, f32) {
        (
            self.window_rect.width() as f32 / self.dpi_scale,
            self.window_rect.height() as f32 / self.dpi_scale,
        )
    }

    fn visible_readme_rect(&self) -> Option<PixelRect> {
        if self.readme_visible {
            self.readme_placement.map(|p| p.card_rect)
        } else {
            None
        }
    }

    fn cancel_readme_hover_timer(&mut self) {
        unsafe {
            let _ = KillTimer(self.hwnd, README_HOVER_TIMER_ID);
        }
        self.readme_hover_project_id = None;
        self.readme_hover_card_idx = None;
    }

    fn is_readme_trigger_suppressed(&self) -> bool {
        !self.expanded
            || self.settings_open
            || self.selected_project.is_some()
            || self.motion.drawer_phase == DrawerAnimPhase::Collapsing
            || self.list_drag_active.is_some()
            || self.list_drag_candidate.is_some()
            || self
                .last_list_drag_drop
                .is_some_and(|t| t.elapsed().as_millis() < 400)
    }

    fn is_readme_position_locked(&self) -> bool {
        self.readme_mouse_inside
            || self.readme_close_grace_active
            || self.motion.readme_phase == ReadmePreviewAnimPhase::Hiding
    }

    fn cancel_readme_close_grace(&mut self) {
        self.readme_close_grace_active = false;
        unsafe {
            let _ = KillTimer(self.hwnd, README_CLOSE_GRACE_TIMER_ID);
        }
    }

    fn schedule_readme_close_grace(&mut self) {
        if self.readme_visible {
            self.readme_close_grace_active = true;
            // Anti-chase lock: freeze popover & connector endpoints while pointer transits out
            self.motion.freeze_readme_position();
            unsafe {
                SetTimer(
                    self.hwnd,
                    README_CLOSE_GRACE_TIMER_ID,
                    README_CLOSE_GRACE_MS,
                    None,
                );
            }
        }
    }

    fn apply_animated_readme_placement(&mut self) {
        if !self.readme_visible {
            return;
        }
        let work_area = monitor_work_area_for_window(self.hwnd);
        let placement = build_readme_preview_placement(
            work_area,
            self.window_rect,
            self.prefs.dock_edge,
            self.motion.readme_card_top.value.round() as i32,
            self.motion.readme_drawer_anchor_y.value.round() as i32,
            self.dpi_scale,
        );
        self.readme_placement = Some(placement);
    }

    fn update_readme_follow_target(&mut self, pointer_y_screen: i32, snap_immediate: bool) {
        let work_area = monitor_work_area_for_window(self.hwnd);
        let target = compute_readme_preview_placement(
            work_area,
            self.window_rect,
            self.prefs.dock_edge,
            pointer_y_screen,
            self.dpi_scale,
        );
        if snap_immediate || self.motion.reduced_motion {
            self.motion.snap_readme_position(
                target.card_rect.top as f32,
                target.drawer_anchor_y_screen as f32,
            );
            self.readme_placement = Some(target);
        } else {
            self.motion.set_readme_position_target(
                target.card_rect.top as f32,
                target.drawer_anchor_y_screen as f32,
            );
            if self.readme_placement.is_none()
                || (!self.motion.readme_card_top.is_active()
                    && !self.motion.readme_drawer_anchor_y.is_active())
            {
                self.readme_placement = Some(target);
            }
        }
    }

    fn visible_projects(&self) -> Vec<&ProjectSummary> {
        filter_and_sort_projects(
            &self.projects,
            self.active_filter,
            self.prefs.project_sort_mode,
            self.prefs.project_sort_desc,
            &self.prefs.custom_project_order,
        )
    }

    fn cancel_list_drag(&mut self) {
        unsafe {
            let _ = KillTimer(self.hwnd, LIST_DRAG_HOLD_TIMER_ID);
            if self.list_drag_scroll_timer {
                let _ = KillTimer(self.hwnd, LIST_DRAG_SCROLL_TIMER_ID);
                self.list_drag_scroll_timer = false;
            }
        }
        let was_active = self.list_drag_active.take().is_some();
        self.list_drag_candidate = None;
        if was_active {
            self.last_list_drag_drop = Some(Instant::now());
            unsafe {
                let _ = ReleaseCapture();
            }
            self.render_current();
        }
    }

    fn update_list_drag_scroll_timer(&mut self) {
        let need_timer = self.list_drag_active.is_some_and(|d| {
            let (w_dips, h_dips) = self.drawer_dips();
            let regions = compute_drawer_regions(w_dips, h_dips);
            let vp = compute_list_view_layout(regions.body).list_viewport;
            d.current_y_dips < vp.top + 36.0 || d.current_y_dips > vp.bottom - 36.0
        });
        if need_timer && !self.list_drag_scroll_timer {
            unsafe {
                SetTimer(
                    self.hwnd,
                    LIST_DRAG_SCROLL_TIMER_ID,
                    LIST_DRAG_SCROLL_MS,
                    None,
                );
            }
            self.list_drag_scroll_timer = true;
        } else if !need_timer && self.list_drag_scroll_timer {
            unsafe {
                let _ = KillTimer(self.hwnd, LIST_DRAG_SCROLL_TIMER_ID);
            }
            self.list_drag_scroll_timer = false;
        }
    }

    fn arm_readme_hover_for_card(&mut self, card_idx: usize, pointer_y_screen: i32) {
        if self.is_readme_trigger_suppressed() {
            self.cancel_readme_hover_timer();
            return;
        }
        self.cancel_readme_close_grace();
        let Some(item) = self.visible_projects().get(card_idx).copied() else {
            self.cancel_readme_hover_timer();
            return;
        };
        let project_id = item.project.id.clone();
        self.readme_last_pointer_y_screen = Some(pointer_y_screen);

        if self.readme_visible
            && self
                .readme_content
                .as_ref()
                .is_some_and(|c| c.project_id == project_id)
        {
            if self.motion.readme_phase == ReadmePreviewAnimPhase::Hiding {
                self.motion.start_readme_show();
            }
            self.readme_hover_project_id = Some(project_id);
            self.readme_hover_card_idx = Some(card_idx);
            self.update_readme_follow_target(pointer_y_screen, false);
            self.sync_anim_timer();
            self.render_readme_windows();
            return;
        }

        let delay = UiPreferences::clamp_readme_preview_delay_ms(
            self.prefs.readme_preview_delay_ms,
        );
        if delay == 0 {
            self.readme_hover_project_id = Some(project_id);
            self.readme_hover_card_idx = Some(card_idx);
            self.open_readme_preview_for_hovered_card();
            return;
        }

        if self.readme_visible {
            self.close_readme_preview(true);
        }

        if self.readme_hover_project_id.as_deref() != Some(&project_id)
            || self.readme_hover_card_idx != Some(card_idx)
        {
            self.readme_hover_project_id = Some(project_id);
            self.readme_hover_card_idx = Some(card_idx);
            unsafe {
                SetTimer(self.hwnd, README_HOVER_TIMER_ID, delay, None);
            }
        }
    }

    fn open_readme_preview_for_hovered_card(&mut self) {
        unsafe {
            let _ = KillTimer(self.hwnd, README_HOVER_TIMER_ID);
        }
        if self.is_readme_trigger_suppressed() {
            return;
        }
        let Some(card_idx) = self.readme_hover_card_idx else {
            return;
        };
        if self.drawer_hover != DrawerHoverTarget::ProjectCard(card_idx) {
            return;
        }

        let (proj_id, proj_name, proj_path) = {
            let filtered = self.visible_projects();
            let Some(item) = filtered.get(card_idx) else {
                return;
            };
            if self.readme_hover_project_id.as_deref() != Some(item.project.id.as_str()) {
                return;
            }
            (
                item.project.id.clone(),
                item.project.name.clone(),
                item.project.path.clone(),
            )
        };

        let (w_dips, h_dips) = self.drawer_dips();
        let regions = compute_drawer_regions(w_dips, h_dips);
        let list_layout = compute_list_view_layout(regions.body);
        let card_rect =
            compute_project_card_rect(list_layout.list_viewport, card_idx, self.list_scroll_y);
        let card_mid_y_dips = ((card_rect.top + card_rect.bottom) * 0.5).clamp(
            list_layout.list_viewport.top + 8.0,
            list_layout.list_viewport.bottom - 8.0,
        );
        let vp_top_screen = self.window_rect.top
            + ((list_layout.list_viewport.top + 8.0) * self.dpi_scale).round() as i32;
        let vp_bottom_screen = self.window_rect.top
            + ((list_layout.list_viewport.bottom - 8.0) * self.dpi_scale).round() as i32;
        let fallback_y_screen =
            self.window_rect.top + (card_mid_y_dips * self.dpi_scale).round() as i32;
        let pointer_y_screen = self
            .readme_last_pointer_y_screen
            .unwrap_or(fallback_y_screen)
            .clamp(vp_top_screen, vp_bottom_screen.max(vp_top_screen));

        let content = load_readme_preview(
            &proj_id,
            &proj_name,
            Path::new(&proj_path),
            self.prefs.readme_preview_lines,
        );

        let was_visible = self.readme_visible;
        self.readme_content = Some(content);
        self.readme_scroll_y = 0.0;
        self.readme_visible = true;
        self.cancel_readme_close_grace();

        if was_visible {
            // Seamless content switch (e.g. instant 0ms preview gliding across cards)
            if self.motion.readme_phase == ReadmePreviewAnimPhase::Hiding {
                self.motion.start_readme_show();
            }
            self.update_readme_follow_target(pointer_y_screen, false);
            self.sync_anim_timer();
            self.render_readme_windows();
        } else {
            self.update_readme_follow_target(pointer_y_screen, true);
            self.motion.start_readme_show();
            self.sync_anim_timer();

            self.render_readme_windows();
            unsafe {
                let _ = ShowWindow(self.readme_hwnd, SW_SHOWNOACTIVATE);
                let _ = ShowWindow(self.connector_hwnd, SW_SHOWNOACTIVATE);
            }
            self.sync_backdrop_blur();
        }
    }

    fn close_readme_preview(&mut self, immediate: bool) {
        self.cancel_readme_hover_timer();
        self.cancel_readme_close_grace();
        self.readme_mouse_inside = false;
        self.readme_tracking_mouse = false;

        if !self.readme_visible {
            self.motion.snap_readme_hidden();
            return;
        }

        if immediate || self.motion.start_readme_hide() {
            self.hide_readme_windows_now();
        } else {
            self.sync_anim_timer();
            self.render_readme_windows();
        }
    }

    fn hide_readme_windows_now(&mut self) {
        self.readme_visible = false;
        self.readme_content = None;
        self.readme_placement = None;
        self.readme_last_pointer_y_screen = None;
        self.readme_close_grace_active = false;
        self.readme_scroll_y = 0.0;
        self.readme_mouse_inside = false;
        self.readme_tracking_mouse = false;
        self.motion.snap_readme_hidden();
        apply_window_backdrop_blur(
            self.readme_hwnd,
            false,
            self.prefs.window_opacity,
            0.0,
            self.palette(),
        );
        unsafe {
            let _ = ShowWindow(self.readme_hwnd, SW_HIDE);
            let _ = ShowWindow(self.connector_hwnd, SW_HIDE);
        }
    }

    fn render_readme_windows(&self) {
        if !self.readme_visible {
            return;
        }
        let (Some(content), Some(placement)) = (&self.readme_content, self.readme_placement) else {
            return;
        };
        let palette = self.palette();
        let alpha = self.motion.readme_alpha();
        let slide = self.motion.readme_slide_dips();

        let _ = self.renderer.render_readme_preview(
            self.readme_hwnd,
            placement.card_rect,
            self.dpi_scale,
            palette,
            &self.prefs,
            content,
            self.readme_scroll_y,
            placement.side,
            alpha,
            slide,
        );
        let _ = self.renderer.render_readme_connector(
            self.connector_hwnd,
            placement.connector_rect,
            self.dpi_scale,
            palette,
            placement.side,
            placement.card_anchor_y_dips,
            placement.drawer_anchor_y_dips,
            alpha,
        );
    }

    fn scroll_readme(&mut self, delta_notches: f32) {
        if !self.readme_visible {
            return;
        }
        let (Some(content), Some(placement)) = (&self.readme_content, self.readme_placement) else {
            return;
        };
        if !content.exists || content.display_text.is_empty() {
            return;
        }
        let w_dips = placement.card_rect.width() as f32 / self.dpi_scale;
        let h_dips = placement.card_rect.height() as f32 / self.dpi_scale;
        let inset = DRAWER_BORDER_WIDTH * 0.5 + 0.5;
        let inner_w = (w_dips - inset * 2.0 - 34.0).max(20.0);
        let inner_h = (h_dips - inset * 2.0 - README_HEADER_HEIGHT - README_FOOTER_HEIGHT - 20.0)
            .max(20.0);
        let content_h = self
            .renderer
            .measure_readme_markdown_height(&content.document, inner_w);
        self.readme_scroll_y = clamp_readme_scroll(
            self.readme_scroll_y - delta_notches * 48.0,
            content_h,
            inner_h,
        );
        self.render_readme_windows();
    }

    fn collect_watch_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        if let Some(parent) = self.service.registry_store().path().parent() {
            dirs.push(parent.to_path_buf());
        }
        for item in &self.projects {
            let root = PathBuf::from(&item.project.path);
            let log_dir = project_log_dir(&root);
            if log_dir.is_dir() {
                dirs.push(log_dir);
            } else if root.is_dir() {
                dirs.push(root);
            }
        }
        dirs
    }

    fn reload_data(&mut self, from_watcher: bool) {
        let Ok(next_projects) = self.service.list_projects(None) else {
            return;
        };

        let arrived_new =
            from_watcher && detect_new_events(&self.event_counts, &next_projects);
        if arrived_new && !self.expanded {
            self.has_unread_node = true;
            self.motion.trigger_pill_pulse();
        }

        self.event_counts = snapshot_event_counts(&next_projects);
        self.projects = next_projects;
        self.clamp_list_scroll();

        if let Some(ref current) = self.selected_project {
            let id = current.project.id.clone();
            let prev_event_len = current.events.len();
            match self.service.show_project(&id) {
                Ok(detail) => {
                    let grew = from_watcher && detail.events.len() > prev_event_len;
                    self.dag_layout = DagLayout::build(&detail.events);
                    let keep_selected = self
                        .selected_event_id
                        .as_deref()
                        .is_some_and(|eid| detail.events.iter().any(|e| e.id == eid));
                    if !keep_selected || grew {
                        self.selected_event_id = detail.events.last().map(|e| e.id.clone());
                        self.dag_inspector_scroll_y = 0.0;
                    }
                    let target_st = status_index(detail.project.status);
                    if !self.motion.status_pos.is_active()
                        || (self.motion.status_pos.target_value() - target_st as f32).abs() > 0.01
                    {
                        if from_watcher {
                            self.motion.set_status_index(target_st);
                        } else {
                            self.motion.set_status_index_immediate(target_st);
                        }
                    }
                    self.selected_project = Some(detail);
                    self.clamp_detail_scrolls();
                    if grew && self.timeline_mode == TimelineViewMode::BranchDag {
                        self.motion.trigger_dag_new_nodes(prev_event_len);
                    }
                }
                Err(_) => {
                    self.selected_project = None;
                    self.expanded_event_ids.clear();
                    self.motion.clear_event_expand_tweens();
                    self.dag_layout = DagLayout::default();
                    self.dag_inspector_scroll_y = 0.0;
                    self.selected_event_id = None;
                }
            }
        }

        if let Some(ref watcher) = self.watcher {
            watcher.update_dirs(self.collect_watch_dirs());
        }
        self.sync_anim_timer();
    }

    fn open_project_detail(&mut self, project_id: &str) {
        self.close_readme_preview(true);
        match self.service.show_project(project_id) {
            Ok(detail) => {
                self.dag_layout = DagLayout::build(&detail.events);
                self.selected_event_id = detail.events.last().map(|e| e.id.clone());
                self.motion
                    .set_status_index_immediate(status_index(detail.project.status));
                self.selected_project = Some(detail);
                self.expanded_event_ids.clear();
                self.motion.clear_event_expand_tweens();
                self.settings_open = false;
                self.timeline_scroll_y = 0.0;
                self.dag_scroll_y = 0.0;
                self.dag_inspector_scroll_y = 0.0;
                let (w_dips, h_dips) = self.drawer_dips();
                let regions = compute_drawer_regions(w_dips, h_dips);
                let dlayout = compute_detail_view_layout(regions.body);
                self.dag_scroll_x =
                    (self.dag_layout.content_width - dlayout.dag_canvas.width()).max(0.0);
                self.drawer_hover = DrawerHoverTarget::None;
                self.motion.set_hovered_card(None);
                self.motion.set_pressed_card(None);
                self.motion.start_page_transition(true);
                if self.timeline_mode == TimelineViewMode::BranchDag {
                    self.motion.trigger_dag_cascade();
                }
                self.sync_anim_timer();
                self.render_current();
            }
            Err(err) => {
                self.show_toast(format!("读取项目失败：{err}"));
            }
        }
    }

    fn set_selected_project_status(&mut self, status: ProjectStatus) {
        let Some(id) = self.selected_project.as_ref().map(|d| d.project.id.clone()) else {
            return;
        };
        if self
            .selected_project
            .as_ref()
            .is_some_and(|d| d.project.status == status)
        {
            return;
        }

        match self.service.set_project_status(&id, status) {
            Ok(updated_meta) => {
                if let Some(ref mut detail) = self.selected_project {
                    detail.project = updated_meta.clone();
                }
                if let Ok(next_projects) = self.service.list_projects(None) {
                    self.event_counts = snapshot_event_counts(&next_projects);
                    self.projects = next_projects;
                    self.clamp_list_scroll();
                }
                self.motion.set_status_index(status_index(status));
                self.sync_anim_timer();
                self.show_toast(format!("✓ 状态已切换为「{}」", status_label(status)));
            }
            Err(err) => {
                self.show_toast(format!("状态更新失败：{err}"));
            }
        }
    }

    fn open_selected_github(&mut self) {
        if let Some(ref detail) = self.selected_project {
            match detail.project.github_url.clone() {
                Some(url) => match open_path_or_url(self.hwnd, &url) {
                    Ok(()) => self.show_toast("✓ 已在浏览器打开 GitHub"),
                    Err(_) => self.show_toast("无法打开 GitHub 链接"),
                },
                None => self.show_toast("该项目尚未关联 GitHub 仓库"),
            }
        }
    }

    fn open_settings_panel(&mut self) {
        self.close_readme_preview(true);
        if !self.expanded {
            self.toggle_expanded();
        }
        if !self.settings_open {
            self.settings_open = true;
            self.settings_scroll_y = 0.0;
            self.active_slider = None;
            self.drawer_hover = DrawerHoverTarget::None;
            self.sync_settings_motion_immediate();
            self.update_settings_slider_hover_motion();
            self.motion.start_page_transition(true);
            self.sync_anim_timer();
            self.sync_backdrop_blur();
            self.render_current();
        }
    }

    fn toggle_settings_panel(&mut self) {
        self.close_readme_preview(true);
        self.settings_open = !self.settings_open;
        if self.settings_open {
            self.settings_scroll_y = 0.0;
            self.sync_settings_motion_immediate();
        }
        self.active_slider = None;
        self.drawer_hover = DrawerHoverTarget::None;
        self.update_settings_slider_hover_motion();
        self.motion.start_page_transition(self.settings_open);
        self.sync_anim_timer();
        self.render_current();
    }

    fn toggle_auto_collapse_on_outside_click(&mut self) {
        self.prefs.auto_collapse_on_outside_click = !self.prefs.auto_collapse_on_outside_click;
        self.persist_preferences();
        self.sync_outside_click_hook();
        self.motion
            .set_toggle_auto_collapse(self.prefs.auto_collapse_on_outside_click);
        let msg = if self.prefs.auto_collapse_on_outside_click {
            "✓ 已开启点击外部自动收起"
        } else {
            "已关闭点击外部自动收起"
        };
        self.show_toast(msg);
    }

    fn update_slider_from_x(&mut self, slider: SettingsSlider, x_dips: f32) {
        let (w_dips, h_dips) = self.drawer_dips();
        let regions = compute_drawer_regions(w_dips, h_dips);
        let slayout = compute_settings_view_layout(regions.body, self.settings_scroll_y);

        match slider {
            SettingsSlider::Opacity => {
                let ratio = slider_x_to_ratio(x_dips, slayout.opacity_slider_track);
                let next = ratio_to_opacity(ratio);
                if (self.prefs.window_opacity - next).abs() > 1e-4 {
                    self.prefs.window_opacity = next;
                    self.motion.set_slider_targets(
                        opacity_to_ratio(self.prefs.window_opacity),
                        self.prefs.backdrop_blur,
                        readme_delay_ms_to_ratio(self.prefs.readme_preview_delay_ms),
                        readme_lines_to_ratio(self.prefs.readme_preview_lines),
                    );
                    self.sync_backdrop_blur();
                    self.schedule_prefs_save();
                    self.sync_anim_timer();
                    self.render_current();
                }
            }
            SettingsSlider::Blur => {
                let ratio = slider_x_to_ratio(x_dips, slayout.blur_slider_track);
                let next = UiPreferences::clamp_backdrop_blur(ratio);
                if (self.prefs.backdrop_blur - next).abs() > 1e-4 {
                    self.prefs.backdrop_blur = next;
                    self.motion.set_slider_targets(
                        opacity_to_ratio(self.prefs.window_opacity),
                        self.prefs.backdrop_blur,
                        readme_delay_ms_to_ratio(self.prefs.readme_preview_delay_ms),
                        readme_lines_to_ratio(self.prefs.readme_preview_lines),
                    );
                    self.sync_backdrop_blur();
                    self.schedule_prefs_save();
                    self.sync_anim_timer();
                    self.render_current();
                }
            }
            SettingsSlider::ReadmeDelay => {
                let ratio = slider_x_to_ratio(x_dips, slayout.readme_delay_slider_track);
                let next = ratio_to_readme_delay_ms(ratio);
                if self.prefs.readme_preview_delay_ms != next {
                    self.prefs.readme_preview_delay_ms = next;
                    self.motion.set_slider_targets(
                        opacity_to_ratio(self.prefs.window_opacity),
                        self.prefs.backdrop_blur,
                        readme_delay_ms_to_ratio(self.prefs.readme_preview_delay_ms),
                        readme_lines_to_ratio(self.prefs.readme_preview_lines),
                    );
                    self.schedule_prefs_save();
                    self.sync_anim_timer();
                    self.render_current();
                }
            }
            SettingsSlider::ReadmeLines => {
                let ratio = slider_x_to_ratio(x_dips, slayout.readme_lines_slider_track);
                let next = ratio_to_readme_lines(ratio);
                if self.prefs.readme_preview_lines != next {
                    self.prefs.readme_preview_lines = next;
                    self.motion.set_slider_targets(
                        opacity_to_ratio(self.prefs.window_opacity),
                        self.prefs.backdrop_blur,
                        readme_delay_ms_to_ratio(self.prefs.readme_preview_delay_ms),
                        readme_lines_to_ratio(self.prefs.readme_preview_lines),
                    );
                    self.schedule_prefs_save();
                    self.sync_anim_timer();
                    self.render_current();
                }
            }
        }
    }

    fn reset_appearance_defaults(&mut self) {
        self.prefs.window_opacity = DEFAULT_WINDOW_OPACITY;
        self.prefs.backdrop_blur = DEFAULT_BACKDROP_BLUR;
        self.prefs.theme_mode = ThemeMode::Light;
        self.prefs.reduced_motion = false;
        self.prefs.auto_collapse_on_outside_click = DEFAULT_AUTO_COLLAPSE_ON_OUTSIDE_CLICK;
        self.prefs.readme_preview_delay_ms = DEFAULT_README_PREVIEW_DELAY_MS;
        self.prefs.readme_preview_lines = DEFAULT_README_PREVIEW_LINES;
        self.persist_preferences();
        self.refresh_reduced_motion();
        self.motion.set_slider_targets(
            opacity_to_ratio(self.prefs.window_opacity),
            self.prefs.backdrop_blur,
            readme_delay_ms_to_ratio(self.prefs.readme_preview_delay_ms),
            readme_lines_to_ratio(self.prefs.readme_preview_lines),
        );
        self.motion
            .set_toggle_auto_collapse(self.prefs.auto_collapse_on_outside_click);
        self.motion
            .set_toggle_reduced_motion(self.prefs.reduced_motion);
        self.sync_outside_click_hook();
        self.sync_backdrop_blur();
        self.show_toast("✓ 已恢复默认设置");
    }

    fn show_toast(&mut self, message: impl Into<String>) {
        self.toast_message = Some(message.into());
        self.motion.trigger_toast();
        self.sync_anim_timer();
        self.render_current();
    }

    fn persist_preferences(&self) {
        let _ = self.service.set_preferences(self.prefs.clone());
    }

    fn selected_event_index(&self) -> Option<usize> {
        let detail = self.selected_project.as_ref()?;
        let id = self.selected_event_id.as_deref()?;
        detail.events.iter().position(|e| e.id == id)
    }

    fn clamp_list_scroll(&mut self) {
        let (w_dips, h_dips) = self.drawer_dips();
        let regions = compute_drawer_regions(w_dips, h_dips);
        let layout = compute_list_view_layout(regions.body);
        let count = self.visible_projects().len();
        let content_h = if count == 0 {
            0.0
        } else {
            (count as f32) * (PROJECT_CARD_HEIGHT + PROJECT_CARD_GAP) - PROJECT_CARD_GAP
        };
        let max_scroll = (content_h - layout.list_viewport.height()).max(0.0);
        self.list_scroll_y = self.list_scroll_y.clamp(0.0, max_scroll);
    }

    fn clamp_settings_scroll(&mut self) {
        let (w_dips, h_dips) = self.drawer_dips();
        let regions = compute_drawer_regions(w_dips, h_dips);
        let layout = compute_settings_view_layout(regions.body, 0.0);
        let max_scroll = (layout.content_height - layout.viewport.height()).max(0.0);
        self.settings_scroll_y = self.settings_scroll_y.clamp(0.0, max_scroll);
    }

    fn clamp_detail_scrolls(&mut self) {
        let (w_dips, h_dips) = self.drawer_dips();
        let regions = compute_drawer_regions(w_dips, h_dips);
        let layout = compute_detail_view_layout(regions.body);

        let list_h = if let Some(ref detail) = self.selected_project {
            let metrics = self.renderer.compute_vertical_timeline_metrics(
                layout.timeline_viewport,
                &detail.events,
                &self.expanded_event_ids,
                &self.motion,
            );
            let heights: Vec<f32> = metrics.iter().map(|m| m.card_height).collect();
            let (_, total_h) = compute_variable_event_card_rects(
                layout.timeline_viewport,
                &heights,
                self.timeline_scroll_y,
            );
            total_h
        } else {
            0.0
        };
        self.timeline_scroll_y = clamp_vertical_scroll(
            self.timeline_scroll_y,
            list_h,
            layout.timeline_viewport.height(),
        );

        let max_dx = (self.dag_layout.content_width - layout.dag_canvas.width()).max(0.0);
        let max_dy = (self.dag_layout.content_height - layout.dag_canvas.height()).max(0.0);
        self.dag_scroll_x = self.dag_scroll_x.clamp(0.0, max_dx);
        self.dag_scroll_y = self.dag_scroll_y.clamp(0.0, max_dy);

        let summary_vp = compute_dag_inspector_summary_rect(layout.dag_inspector);
        let insp_h = self
            .selected_project
            .as_ref()
            .and_then(|detail| {
                self.selected_event_index()
                    .and_then(|idx| detail.events.get(idx))
                    .or_else(|| detail.events.last())
            })
            .map(|ev| {
                self.renderer
                    .measure_body_text_height(&ev.summary, summary_vp.width())
            })
            .unwrap_or(0.0);
        self.dag_inspector_scroll_y =
            clamp_vertical_scroll(self.dag_inspector_scroll_y, insp_h, summary_vp.height());
    }

    fn layout_and_render(&mut self) {
        if self.fullscreen_hidden && !self.expanded {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            return;
        }

        self.dpi_scale = window_dpi_scale(self.hwnd);
        let work_area = monitor_work_area_for_window(self.hwnd);

        self.window_rect = if self.expanded {
            compute_drawer_window_rect(
                work_area,
                self.prefs.dock_edge,
                self.prefs.vertical_position,
                self.dpi_scale,
            )
        } else {
            compute_pill_window_rect(
                work_area,
                self.prefs.dock_edge,
                self.prefs.vertical_position,
                self.dpi_scale,
            )
        };

        if self.expanded {
            self.clamp_list_scroll();
            self.clamp_settings_scroll();
            self.clamp_detail_scrolls();
        } else {
            self.close_readme_preview(true);
        }

        self.sync_outside_click_hook();
        self.sync_backdrop_blur();
        self.render_current();

        unsafe {
            let show_cmd = if self.expanded {
                SW_SHOW
            } else {
                SW_SHOWNOACTIVATE
            };
            let _ = ShowWindow(self.hwnd, show_cmd);
        }
    }

    fn render_current(&self) {
        let palette = self.palette();
        let res = if self.expanded {
            let filtered = self.visible_projects();
            let view = if self.settings_open {
                DrawerViewState::Settings {
                    active_slider: self.active_slider,
                    scroll_y: self.settings_scroll_y,
                }
            } else {
                match &self.selected_project {
                    Some(detail) => DrawerViewState::Detail {
                        detail,
                        mode: self.timeline_mode,
                        timeline_scroll_y: self.timeline_scroll_y,
                        expanded_event_ids: &self.expanded_event_ids,
                        dag: &self.dag_layout,
                        dag_scroll_x: self.dag_scroll_x,
                        dag_scroll_y: self.dag_scroll_y,
                        dag_inspector_scroll_y: self.dag_inspector_scroll_y,
                        selected_event_index: self.selected_event_index(),
                    },
                    None => DrawerViewState::List {
                        filter: self.active_filter,
                        sort_mode: self.prefs.project_sort_mode,
                        sort_desc: self.prefs.project_sort_desc,
                        projects: &filtered,
                        scroll_y: self.list_scroll_y,
                        drag: self.list_drag_active,
                    },
                }
            };

            let state = DrawerRenderState {
                prefs: &self.prefs,
                total_project_count: self.projects.len(),
                hover: self.drawer_hover,
                view,
                toast: self.toast_message.as_deref(),
                motion: &self.motion,
            };
            self.renderer
                .render_drawer(self.hwnd, self.window_rect, self.dpi_scale, palette, &state)
        } else {
            let hover_t = if self.dragging {
                1.0
            } else {
                self.motion.pill_hover.value
            };
            self.renderer.render_pill(
                self.hwnd,
                self.window_rect,
                self.dpi_scale,
                self.prefs.dock_edge,
                palette,
                hover_t,
                self.has_unread_node,
                self.motion.pill_pulse_intensity(),
            )
        };

        if let Err(err) = res {
            eprintln!("seedline-ui render warning: {err}");
        }
    }

    fn toggle_expanded(&mut self) {
        self.pill_hovered = false;
        self.motion.set_pill_hovered(false);
        self.drawer_hover = DrawerHoverTarget::None;
        self.motion.set_sigil_hovered(false);
        self.motion.set_hovered_card(None);
        self.motion.set_pressed_card(None);
        self.dag_pointer_down = false;
        self.dag_dragging = false;
        self.cancel_list_drag();
        self.active_slider = None;
        self.close_readme_preview(true);
        self.hide_snap_preview();

        if self.expanded {
            self.flush_prefs_save();
            if self.motion.drawer_phase == DrawerAnimPhase::Collapsing {
                return;
            }
            let immediate = self.motion.start_drawer_collapse();
            self.sync_outside_click_hook();
            if immediate {
                self.expanded = false;
                self.layout_and_render();
            } else {
                self.sync_anim_timer();
                self.render_current();
            }
        } else {
            self.expanded = true;
            self.has_unread_node = false;
            self.fullscreen_hidden = false;
            self.reload_data(false);
            self.motion.start_drawer_expand();
            if !self.settings_open
                && self.selected_project.is_some()
                && self.timeline_mode == TimelineViewMode::BranchDag
            {
                self.motion.trigger_dag_cascade();
            }
            self.sync_anim_timer();
            self.layout_and_render();
        }
    }

    fn set_theme(&mut self, mode: ThemeMode) {
        if self.prefs.theme_mode != mode {
            self.prefs.theme_mode = mode;
            self.persist_preferences();
            self.sync_backdrop_blur();
            self.render_current();
            self.render_readme_windows();
        }
    }

    fn set_dock_edge(&mut self, edge: DockEdge) {
        self.close_readme_preview(true);
        self.prefs.dock_edge = edge;
        self.persist_preferences();
        self.layout_and_render();
    }

    fn toggle_reduced_motion(&mut self) {
        self.prefs.reduced_motion = !self.prefs.reduced_motion;
        self.persist_preferences();
        self.refresh_reduced_motion();
        self.motion
            .set_toggle_reduced_motion(self.prefs.reduced_motion);
        self.sync_anim_timer();
        self.render_current();
    }

    fn toggle_autostart(&mut self) {
        let next = !self.prefs.autostart;
        if set_autostart_enabled(next).is_ok() {
            self.prefs.autostart = next;
            self.persist_preferences();
            self.motion.set_toggle_autostart(next);
            let msg = if next {
                "✓ 已开启开机自启"
            } else {
                "已关闭开机自启"
            };
            self.show_toast(msg);
        } else {
            self.show_toast("更新开机自启失败");
        }
    }

    fn show_snap_preview(&mut self, edge: DockEdge, ratio: f32, work_area: PixelRect) {
        let preview_rect = compute_snap_preview_rect(work_area, edge, self.dpi_scale);
        let needs_redraw = match self.snap_preview {
            Some((prev_edge, _, prev_rect)) => prev_edge != edge || prev_rect != preview_rect,
            None => true,
        };
        self.snap_preview = Some((edge, ratio, preview_rect));
        if needs_redraw {
            let _ = self.renderer.render_snap_preview(
                self.preview_hwnd,
                preview_rect,
                self.dpi_scale,
                self.palette(),
            );
            unsafe {
                let _ = ShowWindow(self.preview_hwnd, SW_SHOWNOACTIVATE);
            }
        }
    }

    fn hide_snap_preview(&mut self) {
        if self.snap_preview.take().is_some() {
            unsafe {
                let _ = ShowWindow(self.preview_hwnd, SW_HIDE);
            }
        }
    }

    fn update_fullscreen_visibility(&mut self) {
        if self.expanded || self.dragging {
            return;
        }
        let own = [
            self.hwnd,
            self.preview_hwnd,
            self.readme_hwnd,
            self.connector_hwnd,
        ];
        let should_hide = is_fullscreen_app_active(&own);
        if should_hide != self.fullscreen_hidden {
            self.fullscreen_hidden = should_hide;
            unsafe {
                if should_hide {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                } else {
                    let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                }
            }
        }
    }

    fn client_to_dips(&self, client_x: i32, client_y: i32) -> PointF {
        PointF {
            x: client_x as f32 / self.dpi_scale,
            y: client_y as f32 / self.dpi_scale,
        }
    }

    fn drawer_hit_test(&self, pt: PointF) -> DrawerHoverTarget {
        let (w_dips, h_dips) = self.drawer_dips();
        let regions = compute_drawer_regions(w_dips, h_dips);

        if regions.collapse_button.contains(pt) {
            return DrawerHoverTarget::CollapseButton;
        }
        if regions.settings_button.contains(pt) {
            return DrawerHoverTarget::SettingsButton;
        }
        if regions.theme_button.contains(pt) {
            return DrawerHoverTarget::ThemeButton;
        }
        if regions.sigil_frame.contains(pt) {
            return DrawerHoverTarget::Sigil;
        }

        if self.settings_open {
            let layout = compute_settings_view_layout(regions.body, self.settings_scroll_y);
            if layout.back_button.contains(pt) {
                return DrawerHoverTarget::SettingsBackButton;
            }
            if layout.viewport.contains(pt) {
                if layout.opacity_slider_hit.contains(pt) {
                    return DrawerHoverTarget::OpacitySlider;
                }
                if layout.blur_slider_hit.contains(pt) {
                    return DrawerHoverTarget::BlurSlider;
                }
                if layout.btn_auto_collapse.contains(pt) {
                    return DrawerHoverTarget::SettingsAutoCollapse;
                }
                if layout.readme_delay_slider_hit.contains(pt) {
                    return DrawerHoverTarget::ReadmeDelaySlider;
                }
                if layout.readme_lines_slider_hit.contains(pt) {
                    return DrawerHoverTarget::ReadmeLinesSlider;
                }
                if layout.btn_theme_light.contains(pt) {
                    return DrawerHoverTarget::SettingsThemeLight;
                }
                if layout.btn_theme_dark.contains(pt) {
                    return DrawerHoverTarget::SettingsThemeDark;
                }
                if layout.btn_autostart.contains(pt) {
                    return DrawerHoverTarget::SettingsAutostart;
                }
                if layout.btn_reduced_motion.contains(pt) {
                    return DrawerHoverTarget::SettingsReducedMotion;
                }
                if layout.btn_reset_defaults.contains(pt) {
                    return DrawerHoverTarget::SettingsResetDefaults;
                }
            }
            return DrawerHoverTarget::None;
        }

        if self.selected_project.is_none() {
            let layout = compute_list_view_layout(regions.body);
            for (i, tab) in layout.filter_tabs.iter().enumerate() {
                if tab.contains(pt) {
                    return DrawerHoverTarget::FilterTab(i);
                }
            }
            if layout.sort_mode_button.contains(pt) {
                return DrawerHoverTarget::SortModeButton;
            }
            if layout.sort_dir_button.contains(pt) {
                return DrawerHoverTarget::SortDirButton;
            }
            if layout.list_viewport.contains(pt) {
                let filtered = self.visible_projects();
                for i in 0..filtered.len() {
                    let card = compute_project_card_rect(layout.list_viewport, i, self.list_scroll_y);
                    if card.contains(pt) {
                        return DrawerHoverTarget::ProjectCard(i);
                    }
                }
            }
        } else {
            let layout = compute_detail_view_layout(regions.body);
            if layout.back_button.contains(pt) {
                return DrawerHoverTarget::BackButton;
            }
            for (i, tab) in layout.status_tabs.iter().enumerate() {
                if tab.contains(pt) {
                    return DrawerHoverTarget::StatusTab(i);
                }
            }
            if let Some(url) = self
                .selected_project
                .as_ref()
                .and_then(|d| d.project.github_url.as_deref())
            {
                let gh_label = format_github_link_text(url);
                let measured_w = self.renderer.measure_small_text_width(
                    &gh_label,
                    layout.github_link.width(),
                    layout.github_link.height(),
                );
                let (_, hit_rect) = compute_text_link_rects(layout.github_link, measured_w, 6.0);
                if hit_rect.contains(pt) {
                    return DrawerHoverTarget::GithubLink;
                }
            }
            if layout.btn_copy_prompt.contains(pt) {
                return DrawerHoverTarget::CopyPromptButton;
            }
            if layout.btn_open_folder.contains(pt) {
                return DrawerHoverTarget::OpenFolderButton;
            }
            if layout.btn_open_github.contains(pt) {
                return DrawerHoverTarget::OpenGithubButton;
            }
            for (i, tab) in layout.view_tabs.iter().enumerate() {
                if tab.contains(pt) {
                    return DrawerHoverTarget::ViewTab(i);
                }
            }
            if self.timeline_mode == TimelineViewMode::VerticalList
                && layout.timeline_viewport.contains(pt)
            {
                if let Some(ref detail) = self.selected_project {
                    let metrics = self.renderer.compute_vertical_timeline_metrics(
                        layout.timeline_viewport,
                        &detail.events,
                        &self.expanded_event_ids,
                        &self.motion,
                    );
                    let heights: Vec<f32> = metrics.iter().map(|m| m.card_height).collect();
                    let (slots, _) = compute_variable_event_card_rects(
                        layout.timeline_viewport,
                        &heights,
                        self.timeline_scroll_y,
                    );
                    for (metric, slot) in metrics.iter().zip(slots.iter()) {
                        let card = RectF::new(slot.left + 22.0, slot.top, slot.right, slot.bottom);
                        if card.contains(pt) {
                            return DrawerHoverTarget::TimelineEventCard(metric.event_index);
                        }
                    }
                }
            }
            if self.timeline_mode == TimelineViewMode::BranchDag && layout.dag_canvas.contains(pt) {
                let ox = layout.dag_canvas.left - self.dag_scroll_x;
                let oy = layout.dag_canvas.top - self.dag_scroll_y;
                for node in &self.dag_layout.nodes {
                    let rect = RectF::new(
                        ox + node.rect.left,
                        oy + node.rect.top,
                        ox + node.rect.right,
                        oy + node.rect.bottom,
                    );
                    if rect.contains(pt) {
                        return DrawerHoverTarget::DagNode(node.event_index);
                    }
                }
            }
        }

        DrawerHoverTarget::None
    }

    fn on_anim_tick(&mut self) {
        if let Some(ref pacer) = self.frame_pacer {
            pacer.mark_frame_consumed();
        }
        let dt = self.qpc_clock.tick_secs();

        let events = self.motion.tick(dt);
        if events.toast_expired {
            self.toast_message = None;
        }
        if let Some(rect) = events.snap_rect_updated {
            self.window_rect = rect;
        }
        if events.timeline_layout_updated {
            self.clamp_detail_scrolls();
        }
        if events.readme_hide_finished {
            self.hide_readme_windows_now();
        } else {
            if events.readme_position_updated && self.readme_visible {
                self.apply_animated_readme_placement();
            }
            if events.readme_needs_redraw {
                self.render_readme_windows();
            }
        }
        if events.collapse_finished {
            self.expanded = false;
            self.layout_and_render();
        } else if events.needs_redraw {
            self.render_current();
        }
        self.sync_anim_timer();
    }

    fn on_outside_click(&mut self, screen_x: i32, screen_y: i32) {
        if !self.expanded
            || !self.prefs.auto_collapse_on_outside_click
            || self.dragging
            || self.active_slider.is_some()
            || self.dag_pointer_down
            || self.list_drag_active.is_some()
            || self.motion.drawer_phase == DrawerAnimPhase::Collapsing
        {
            return;
        }
        if is_point_outside_windows(screen_x, screen_y, self.window_rect, self.visible_readme_rect())
        {
            self.last_outside_collapse = Some(Instant::now());
            self.toggle_expanded();
        }
    }

    fn on_mouse_move(&mut self, client_x: i32, client_y: i32) {
        if !self.tracking_mouse {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.hwnd,
                dwHoverTime: 0,
            };
            unsafe {
                let _ = TrackMouseEvent(&mut tme);
            }
            self.tracking_mouse = true;
        }

        if self.expanded {
            let pt = self.client_to_dips(client_x, client_y);

            if let Some(slider) = self.active_slider {
                self.update_slider_from_x(slider, pt.x);
                return;
            }

            if self.list_drag_active.is_some() {
                let (w_dips, h_dips) = self.drawer_dips();
                let regions = compute_drawer_regions(w_dips, h_dips);
                let vp = compute_list_view_layout(regions.body).list_viewport;
                let count = self.visible_projects().len();
                let insert_idx = compute_drag_insert_index(vp, count, self.list_scroll_y, pt.y);
                if let Some(ref mut d) = self.list_drag_active {
                    d.current_y_dips = pt.y;
                    d.insert_idx = insert_idx;
                }
                self.update_list_drag_scroll_timer();
                self.render_current();
                return;
            }

            if let Some((_, start_pt, _)) = self.list_drag_candidate {
                let dist_x = (pt.x - start_pt.x).abs();
                let dist_y = (pt.y - start_pt.y).abs();
                if dist_x > 8.0 || dist_y > 8.0 {
                    unsafe {
                        let _ = KillTimer(self.hwnd, LIST_DRAG_HOLD_TIMER_ID);
                    }
                    self.list_drag_candidate = None;
                }
            }

            if self.dag_pointer_down {
                let dx = pt.x - self.dag_drag_start.x;
                let dy = pt.y - self.dag_drag_start.y;
                if !self.dag_dragging && (dx.abs() >= 4.0 || dy.abs() >= 4.0) {
                    self.dag_dragging = true;
                }
                if self.dag_dragging {
                    self.dag_scroll_x = self.dag_drag_origin_scroll.0 - dx;
                    self.dag_scroll_y = self.dag_drag_origin_scroll.1 - dy;
                    self.clamp_detail_scrolls();
                    self.render_current();
                }
                return;
            }

            let pointer_y_screen = self.window_rect.top + client_y;
            let next_hover = self.drawer_hit_test(pt);
            if next_hover != self.drawer_hover {
                self.drawer_hover = next_hover;
                self.motion
                    .set_sigil_hovered(next_hover == DrawerHoverTarget::Sigil);
                let hovered_card = match next_hover {
                    DrawerHoverTarget::ProjectCard(i) => Some(i),
                    _ => None,
                };
                self.motion.set_hovered_card(hovered_card);
                if self.settings_open {
                    self.update_settings_slider_hover_motion();
                }

                if !self.settings_open && self.selected_project.is_none() {
                    if let Some(card_idx) = hovered_card {
                        self.arm_readme_hover_for_card(card_idx, pointer_y_screen);
                    } else {
                        self.cancel_readme_hover_timer();
                        if self.readme_visible && !self.readme_mouse_inside {
                            self.schedule_readme_close_grace();
                        }
                    }
                } else {
                    self.cancel_readme_hover_timer();
                }

                self.sync_anim_timer();
                self.render_current();
            } else if !self.settings_open && self.selected_project.is_none() {
                if let DrawerHoverTarget::ProjectCard(card_idx) = next_hover {
                    self.readme_last_pointer_y_screen = Some(pointer_y_screen);
                    if !self.readme_visible {
                        if self.prefs.readme_preview_delay_ms == 0
                            && !self.is_readme_trigger_suppressed()
                        {
                            self.arm_readme_hover_for_card(card_idx, pointer_y_screen);
                        }
                    } else if !self.is_readme_position_locked() {
                        self.update_readme_follow_target(pointer_y_screen, false);
                        self.sync_anim_timer();
                        if self.motion.reduced_motion
                            || (!self.motion.readme_card_top.is_active()
                                && !self.motion.readme_drawer_anchor_y.is_active())
                        {
                            self.render_readme_windows();
                        }
                    }
                }
            }
            return;
        }

        if self.pointer_down {
            let mut cursor = POINT::default();
            unsafe {
                let _ = GetCursorPos(&mut cursor);
            }
            let dx = (cursor.x - self.drag_start_screen.x).abs();
            let dy = (cursor.y - self.drag_start_screen.y).abs();
            if !self.dragging && (dx >= DRAG_THRESHOLD_PX || dy >= DRAG_THRESHOLD_PX) {
                self.dragging = true;
                self.motion.snap_anim = None;
            }
            if self.dragging {
                let work_area = monitor_work_area_for_point(cursor.x, cursor.y);
                let threshold = (SNAP_THRESHOLD_DIPS * self.dpi_scale).round() as i32;
                if let Some((edge, ratio)) =
                    detect_snap_edge(cursor.x, cursor.y, work_area, threshold)
                {
                    self.show_snap_preview(edge, ratio, work_area);
                } else {
                    self.hide_snap_preview();
                }

                let w = self.window_rect.width();
                let h = self.window_rect.height();
                let left = cursor.x - w / 2;
                let top = cursor.y - h / 2;
                self.window_rect = PixelRect::new(left, top, left + w, top + h);
                self.render_current();
            }
            return;
        }

        if !self.pill_hovered {
            self.pill_hovered = true;
            self.motion.set_pill_hovered(true);
            self.sync_anim_timer();
            self.render_current();
        }
    }

    fn on_mouse_leave(&mut self) {
        self.tracking_mouse = false;
        if self.expanded {
            self.cancel_readme_hover_timer();
            if self.readme_visible && !self.readme_mouse_inside {
                self.schedule_readme_close_grace();
            }
            if self.drawer_hover != DrawerHoverTarget::None
                && !self.dag_dragging
                && self.active_slider.is_none()
            {
                self.drawer_hover = DrawerHoverTarget::None;
                self.motion.set_sigil_hovered(false);
                self.motion.set_hovered_card(None);
                self.motion.set_pressed_card(None);
                if self.settings_open {
                    self.update_settings_slider_hover_motion();
                }
                self.sync_anim_timer();
                self.render_current();
            }
        } else if self.pill_hovered && !self.dragging {
            self.pill_hovered = false;
            self.motion.set_pill_hovered(false);
            self.sync_anim_timer();
            self.render_current();
        }
    }

    fn on_readme_mouse_move(&mut self) {
        self.readme_mouse_inside = true;
        self.cancel_readme_close_grace();
        // Anti-chase lock: keep popover & connector anchored while pointer is inside README window
        self.motion.freeze_readme_position();
        self.sync_anim_timer();
        if !self.readme_tracking_mouse {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.readme_hwnd,
                dwHoverTime: 0,
            };
            unsafe {
                let _ = TrackMouseEvent(&mut tme);
            }
            self.readme_tracking_mouse = true;
        }
    }

    fn on_readme_mouse_leave(&mut self) {
        self.readme_mouse_inside = false;
        self.readme_tracking_mouse = false;
        let back_on_card = matches!(self.drawer_hover, DrawerHoverTarget::ProjectCard(_));
        if self.readme_visible && !back_on_card {
            self.schedule_readme_close_grace();
        }
    }

    fn on_mouse_wheel(&mut self, wparam: WPARAM, horizontal: bool) {
        if !self.expanded {
            return;
        }
        let delta = ((wparam.0 >> 16) as u16 as i16) as f32 / 120.0;
        let shift = (wparam.0 & MK_SHIFT) != 0;
        let ctrl = is_ctrl_pressed(wparam);
        let step = 44.0;

        // When README preview is open and Ctrl is held, scroll README smoothly without moving list
        if self.readme_visible && ctrl && !horizontal {
            self.scroll_readme(delta);
            return;
        }

        if self.settings_open {
            if !horizontal {
                self.settings_scroll_y -= delta * step;
                self.clamp_settings_scroll();
                self.render_current();
            }
            return;
        }

        if self.selected_project.is_none() {
            if self.readme_visible {
                self.close_readme_preview(true);
            } else {
                self.cancel_readme_hover_timer();
            }
            self.list_scroll_y -= delta * step;
            self.clamp_list_scroll();
            self.render_current();
            return;
        }

        match self.timeline_mode {
            TimelineViewMode::VerticalList => {
                self.timeline_scroll_y -= delta * step;
                self.clamp_detail_scrolls();
                self.render_current();
            }
            TimelineViewMode::BranchDag => {
                let mut cursor = POINT::default();
                let over_inspector = unsafe { GetCursorPos(&mut cursor).is_ok() } && {
                    let pt = PointF {
                        x: (cursor.x - self.window_rect.left) as f32 / self.dpi_scale,
                        y: (cursor.y - self.window_rect.top) as f32 / self.dpi_scale,
                    };
                    let (w_dips, h_dips) = self.drawer_dips();
                    let regions = compute_drawer_regions(w_dips, h_dips);
                    let dlayout = compute_detail_view_layout(regions.body);
                    dlayout.dag_inspector.contains(pt)
                };

                if over_inspector && !horizontal {
                    self.dag_inspector_scroll_y -= delta * 32.0;
                    self.clamp_detail_scrolls();
                    self.render_current();
                } else {
                    if horizontal {
                        self.dag_scroll_x += delta * step;
                    } else if shift {
                        self.dag_scroll_y -= delta * step;
                    } else {
                        self.dag_scroll_x -= delta * step;
                    }
                    self.clamp_detail_scrolls();
                    self.render_current();
                }
            }
        }
    }

    fn on_lbutton_down(&mut self, client_x: i32, client_y: i32) {
        if self.expanded {
            let pt = self.client_to_dips(client_x, client_y);

            if self.settings_open {
                let hit_slider = match self.drawer_hit_test(pt) {
                    DrawerHoverTarget::OpacitySlider => Some(SettingsSlider::Opacity),
                    DrawerHoverTarget::BlurSlider => Some(SettingsSlider::Blur),
                    DrawerHoverTarget::ReadmeDelaySlider => Some(SettingsSlider::ReadmeDelay),
                    DrawerHoverTarget::ReadmeLinesSlider => Some(SettingsSlider::ReadmeLines),
                    _ => None,
                };
                if let Some(slider) = hit_slider {
                    self.active_slider = Some(slider);
                    self.update_settings_slider_hover_motion();
                    unsafe {
                        SetCapture(self.hwnd);
                    }
                    self.update_slider_from_x(slider, pt.x);
                }
                return;
            }

            if self.selected_project.is_none() {
                if let DrawerHoverTarget::ProjectCard(idx) = self.drawer_hit_test(pt) {
                    self.motion.set_pressed_card(Some(idx));
                    let count = self.visible_projects().len();
                    if count >= 2 {
                        let (w_dips, h_dips) = self.drawer_dips();
                        let regions = compute_drawer_regions(w_dips, h_dips);
                        let vp = compute_list_view_layout(regions.body).list_viewport;
                        let card = compute_project_card_rect(vp, idx, self.list_scroll_y);
                        let grab_offset = (pt.y - card.top).clamp(0.0, PROJECT_CARD_HEIGHT);
                        self.list_drag_candidate = Some((idx, pt, grab_offset));
                        unsafe {
                            SetTimer(
                                self.hwnd,
                                LIST_DRAG_HOLD_TIMER_ID,
                                LIST_DRAG_HOLD_MS,
                                None,
                            );
                        }
                    }
                    self.sync_anim_timer();
                    self.render_current();
                }
                return;
            }

            if self.timeline_mode == TimelineViewMode::BranchDag {
                let (w_dips, h_dips) = self.drawer_dips();
                let regions = compute_drawer_regions(w_dips, h_dips);
                let dlayout = compute_detail_view_layout(regions.body);
                if dlayout.dag_canvas.contains(pt) {
                    self.dag_pointer_down = true;
                    self.dag_dragging = false;
                    self.dag_drag_start = pt;
                    self.dag_drag_origin_scroll = (self.dag_scroll_x, self.dag_scroll_y);
                    unsafe {
                        SetCapture(self.hwnd);
                    }
                }
            }
            return;
        }

        self.pointer_down = true;
        self.dragging = false;
        unsafe {
            let _ = GetCursorPos(&mut self.drag_start_screen);
            SetCapture(self.hwnd);
        }
    }

    fn on_lbutton_up(&mut self, client_x: i32, client_y: i32) {
        if self.expanded {
            let pt = self.client_to_dips(client_x, client_y);
            self.motion.set_pressed_card(None);

            if self.active_slider.take().is_some() {
                unsafe {
                    let _ = ReleaseCapture();
                }
                self.update_settings_slider_hover_motion();
                self.schedule_prefs_save();
                self.sync_anim_timer();
                self.render_current();
                return;
            }

            // Cancel any pending hold timer before handling normal click
            unsafe {
                let _ = KillTimer(self.hwnd, LIST_DRAG_HOLD_TIMER_ID);
            }
            self.list_drag_candidate = None;

            if let Some(drag) = self.list_drag_active.take() {
                if self.list_drag_scroll_timer {
                    unsafe {
                        let _ = KillTimer(self.hwnd, LIST_DRAG_SCROLL_TIMER_ID);
                    }
                    self.list_drag_scroll_timer = false;
                }
                unsafe {
                    let _ = ReleaseCapture();
                }
                self.list_drag_just_finished = true;
                self.last_list_drag_drop = Some(Instant::now());

                let all_sorted_ids: Vec<String> = filter_and_sort_projects(
                    &self.projects,
                    ProjectFilter::All,
                    self.prefs.project_sort_mode,
                    self.prefs.project_sort_desc,
                    &self.prefs.custom_project_order,
                )
                .into_iter()
                .map(|p| p.project.id.clone())
                .collect();
                let visible_ids: Vec<String> = self
                    .visible_projects()
                    .into_iter()
                    .map(|p| p.project.id.clone())
                    .collect();

                if let Some(new_order) = apply_filtered_reorder(
                    &all_sorted_ids,
                    &visible_ids,
                    drag.from_idx,
                    drag.insert_idx,
                ) {
                    self.prefs.project_sort_mode = ProjectSortMode::Custom;
                    self.prefs.custom_project_order = new_order;
                    self.persist_preferences();
                    self.show_toast("✓ 已保存自定义顺序");
                } else {
                    self.render_current();
                }
                return;
            }

            if self.dag_pointer_down {
                self.dag_pointer_down = false;
                unsafe {
                    let _ = ReleaseCapture();
                }
                if self.dag_dragging {
                    self.dag_dragging = false;
                    return;
                }
            }

            match self.drawer_hit_test(pt) {
                DrawerHoverTarget::CollapseButton => self.toggle_expanded(),
                DrawerHoverTarget::SettingsButton | DrawerHoverTarget::SettingsBackButton => {
                    self.toggle_settings_panel();
                }
                DrawerHoverTarget::ThemeButton => {
                    let next = ThemePalette::toggled_mode(self.prefs.theme_mode);
                    self.set_theme(next);
                }
                DrawerHoverTarget::Sigil => {
                    self.motion.trigger_sigil_refresh();
                    self.reload_data(false);
                    self.show_toast("✓ 已刷新项目与时间线");
                }
                DrawerHoverTarget::SettingsAutoCollapse => {
                    self.toggle_auto_collapse_on_outside_click();
                }
                DrawerHoverTarget::SettingsThemeLight => self.set_theme(ThemeMode::Light),
                DrawerHoverTarget::SettingsThemeDark => self.set_theme(ThemeMode::Dark),
                DrawerHoverTarget::SettingsAutostart => self.toggle_autostart(),
                DrawerHoverTarget::SettingsReducedMotion => self.toggle_reduced_motion(),
                DrawerHoverTarget::SettingsResetDefaults => self.reset_appearance_defaults(),
                DrawerHoverTarget::OpacitySlider
                | DrawerHoverTarget::BlurSlider
                | DrawerHoverTarget::ReadmeDelaySlider
                | DrawerHoverTarget::ReadmeLinesSlider => {}
                DrawerHoverTarget::FilterTab(i) => {
                    if let Some(&filter) = ProjectFilter::ALL_VARIANTS.get(i) {
                        self.close_readme_preview(true);
                        self.active_filter = filter;
                        self.list_scroll_y = 0.0;
                        self.motion.set_filter_index(i);
                        self.sync_anim_timer();
                        self.render_current();
                    }
                }
                DrawerHoverTarget::SortModeButton => {
                    let (next_mode, default_desc) =
                        next_project_sort_mode(self.prefs.project_sort_mode);
                    self.prefs.project_sort_mode = next_mode;
                    self.prefs.project_sort_desc = default_desc;
                    self.list_scroll_y = 0.0;
                    self.persist_preferences();
                    self.show_toast(format!(
                        "排序：{}",
                        project_sort_mode_label(next_mode)
                    ));
                }
                DrawerHoverTarget::SortDirButton => {
                    if self.prefs.project_sort_mode != ProjectSortMode::Custom {
                        self.prefs.project_sort_desc = !self.prefs.project_sort_desc;
                        self.list_scroll_y = 0.0;
                        self.persist_preferences();
                        self.render_current();
                    } else {
                        self.show_toast("自定义模式请长按卡片拖拽排序");
                    }
                }
                DrawerHoverTarget::ProjectCard(i) => {
                    if self.list_drag_just_finished {
                        self.list_drag_just_finished = false;
                        return;
                    }
                    let target_id = self
                        .visible_projects()
                        .get(i)
                        .map(|p| p.project.id.clone());
                    if let Some(id) = target_id {
                        self.open_project_detail(&id);
                    }
                }
                DrawerHoverTarget::BackButton => {
                    self.selected_project = None;
                    self.selected_event_id = None;
                    self.expanded_event_ids.clear();
                    self.motion.clear_event_expand_tweens();
                    self.dag_layout = DagLayout::default();
                    self.dag_inspector_scroll_y = 0.0;
                    self.drawer_hover = DrawerHoverTarget::None;
                    self.motion.start_page_transition(false);
                    self.sync_anim_timer();
                    self.render_current();
                }
                DrawerHoverTarget::StatusTab(i) => {
                    if let Some(status) = status_from_index(i) {
                        self.set_selected_project_status(status);
                    }
                }
                DrawerHoverTarget::GithubLink | DrawerHoverTarget::OpenGithubButton => {
                    self.open_selected_github();
                }
                DrawerHoverTarget::CopyPromptButton => {
                    if let Some(ref detail) = self.selected_project {
                        let prompt = format_agent_map_prompt(detail);
                        match copy_text_to_clipboard(self.hwnd, &prompt) {
                            Ok(()) => {
                                self.motion.trigger_copy_feedback();
                                self.show_toast("✓ 已复制 AGENT_MAP 开场提示");
                            }
                            Err(e) => self.show_toast(format!("复制失败：{e}")),
                        }
                    }
                }
                DrawerHoverTarget::OpenFolderButton => {
                    if let Some(ref detail) = self.selected_project {
                        let path = detail.project.path.clone();
                        match open_path_or_url(self.hwnd, &path) {
                            Ok(()) => self.show_toast("✓ 已打开项目目录"),
                            Err(_) => self.show_toast("无法打开项目目录"),
                        }
                    }
                }
                DrawerHoverTarget::ViewTab(i) => {
                    if let Some(&mode) = TimelineViewMode::ALL_VARIANTS.get(i) {
                        if self.timeline_mode != mode {
                            self.timeline_mode = mode;
                            self.motion.set_view_index(i);
                            if mode == TimelineViewMode::BranchDag {
                                self.motion.trigger_dag_cascade();
                            }
                            self.clamp_detail_scrolls();
                            self.sync_anim_timer();
                            self.render_current();
                        }
                    }
                }
                DrawerHoverTarget::TimelineEventCard(ev_idx) => {
                    let event_id = self
                        .selected_project
                        .as_ref()
                        .and_then(|d| d.events.get(ev_idx))
                        .map(|ev| ev.id.clone());
                    if let Some(id) = event_id {
                        let now_expanded = toggle_expanded_event(&mut self.expanded_event_ids, &id);
                        self.motion.set_event_expanded(&id, now_expanded);
                        self.clamp_detail_scrolls();
                        self.sync_anim_timer();
                        self.render_current();
                    }
                }
                DrawerHoverTarget::DagNode(ev_idx) => {
                    if let Some(ref detail) = self.selected_project {
                        if let Some(ev) = detail.events.get(ev_idx) {
                            if self.selected_event_id.as_deref() != Some(ev.id.as_str()) {
                                self.selected_event_id = Some(ev.id.clone());
                                self.dag_inspector_scroll_y = 0.0;
                                self.clamp_detail_scrolls();
                            }
                            self.render_current();
                        }
                    }
                }
                DrawerHoverTarget::None => {
                    self.sync_anim_timer();
                    self.render_current();
                }
            }
            return;
        }

        if !self.pointer_down {
            return;
        }
        self.pointer_down = false;
        unsafe {
            let _ = ReleaseCapture();
        }

        if self.dragging {
            self.dragging = false;
            self.hide_snap_preview();

            let mut cursor = POINT::default();
            unsafe {
                let _ = GetCursorPos(&mut cursor);
            }
            let work_area = monitor_work_area_for_point(cursor.x, cursor.y);
            let (edge, ratio) = snap_to_nearest_edge(cursor.x, cursor.y, work_area);
            self.prefs.dock_edge = edge;
            self.prefs.vertical_position = ratio;
            self.persist_preferences();

            self.dpi_scale = window_dpi_scale(self.hwnd);
            let target_rect = compute_pill_window_rect(work_area, edge, ratio, self.dpi_scale);
            let from_rect = self.window_rect;
            self.motion.start_snap_settle(from_rect, target_rect);
            if self.motion.snap_anim.is_none() {
                self.window_rect = target_rect;
            }
            self.sync_anim_timer();
            self.render_current();
        } else {
            self.toggle_expanded();
        }
    }

    fn on_command(&mut self, cmd_id: usize) {
        match cmd_id {
            CMD_TOGGLE_DRAWER => self.toggle_expanded(),
            CMD_THEME_LIGHT => self.set_theme(ThemeMode::Light),
            CMD_THEME_DARK => self.set_theme(ThemeMode::Dark),
            CMD_DOCK_LEFT => self.set_dock_edge(DockEdge::Left),
            CMD_DOCK_RIGHT => self.set_dock_edge(DockEdge::Right),
            CMD_DOCK_TOP => self.set_dock_edge(DockEdge::Top),
            CMD_DOCK_BOTTOM => self.set_dock_edge(DockEdge::Bottom),
            CMD_OPEN_SETTINGS => self.open_settings_panel(),
            CMD_TOGGLE_REDUCED_MOTION => self.toggle_reduced_motion(),
            CMD_TOGGLE_AUTOSTART => self.toggle_autostart(),
            CMD_EXIT => unsafe {
                let _ = DestroyWindow(self.hwnd);
            },
            _ => {}
        }
    }
}

fn is_ctrl_pressed(wparam: WPARAM) -> bool {
    if (wparam.0 & MK_CONTROL) != 0 {
        return true;
    }
    unsafe { (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 }
}

pub fn run(service: SeedLineService, start_expanded: bool) -> seedline_core::Result<()> {
    detach_standalone_console();
    enable_per_monitor_dpi();

    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let result = run_inner(service, start_expanded);

    unsafe {
        CoUninitialize();
    }

    result
}

fn run_inner(service: SeedLineService, start_expanded: bool) -> seedline_core::Result<()> {
    let mut prefs = service.get_preferences()?;
    prefs.autostart = is_autostart_enabled();
    let initial_reduced = prefs.reduced_motion || is_system_reduced_motion();

    let renderer = Renderer::new().map_err(SeedLineError::InvalidInput)?;

    unsafe {
        let hmodule = GetModuleHandleW(None)
            .map_err(|e| SeedLineError::InvalidInput(format!("GetModuleHandleW failed: {e}")))?;
        let hinstance: HINSTANCE = hmodule.into();
        let arrow = LoadCursorW(None, IDC_ARROW).unwrap_or_default();

        let main_wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(main_wnd_proc),
            hInstance: hinstance,
            hCursor: arrow,
            lpszClassName: MAIN_CLASS,
            ..Default::default()
        };
        RegisterClassExW(&main_wc);

        let preview_wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(preview_wnd_proc),
            hInstance: hinstance,
            hCursor: arrow,
            lpszClassName: PREVIEW_CLASS,
            ..Default::default()
        };
        RegisterClassExW(&preview_wc);

        let readme_wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(readme_wnd_proc),
            hInstance: hinstance,
            hCursor: arrow,
            lpszClassName: README_CLASS,
            ..Default::default()
        };
        RegisterClassExW(&readme_wc);

        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            MAIN_CLASS,
            w!("SeedLine"),
            WS_POPUP,
            0,
            0,
            14,
            120,
            None,
            None,
            hinstance,
            None,
        )
        .map_err(|e| SeedLineError::InvalidInput(format!("CreateWindowExW failed: {e}")))?;

        let preview_hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
            PREVIEW_CLASS,
            w!("SeedLineSnapPreview"),
            WS_POPUP,
            0,
            0,
            12,
            200,
            None,
            None,
            hinstance,
            None,
        )
        .map_err(|e| {
            let _ = DestroyWindow(hwnd);
            SeedLineError::InvalidInput(format!("CreateWindowExW(preview) failed: {e}"))
        })?;

        let readme_hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            README_CLASS,
            w!("SeedLineReadmePreview"),
            WS_POPUP,
            0,
            0,
            348,
            432,
            None,
            None,
            hinstance,
            None,
        )
        .map_err(|e| {
            let _ = DestroyWindow(preview_hwnd);
            let _ = DestroyWindow(hwnd);
            SeedLineError::InvalidInput(format!("CreateWindowExW(readme) failed: {e}"))
        })?;

        let connector_hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
            PREVIEW_CLASS,
            w!("SeedLineReadmeConnector"),
            WS_POPUP,
            0,
            0,
            40,
            60,
            None,
            None,
            hinstance,
            None,
        )
        .map_err(|e| {
            let _ = DestroyWindow(readme_hwnd);
            let _ = DestroyWindow(preview_hwnd);
            let _ = DestroyWindow(hwnd);
            SeedLineError::InvalidInput(format!("CreateWindowExW(connector) failed: {e}"))
        })?;

        let tray = TrayIcon::new(hwnd).ok();
        let initial_hz = monitor_refresh_rate_hz_for_window(hwnd);
        let frame_pacer = Some(FramePacer::new(hwnd, initial_hz));

        let mut app = Box::new(AppState {
            service,
            renderer,
            hwnd,
            preview_hwnd,
            readme_hwnd,
            connector_hwnd,
            tray,
            watcher: None,
            outside_click_hook: None,
            last_outside_collapse: None,
            prefs,
            prefs_save_pending: false,
            motion: MotionEngine::new(initial_reduced, start_expanded),
            frame_pacer,
            anim_running: false,
            qpc_clock: QpcClock::new(),
            refresh_rate_hz: initial_hz,
            expanded: start_expanded,
            settings_open: false,
            settings_scroll_y: 0.0,
            active_slider: None,
            pill_hovered: false,
            tracking_mouse: false,
            has_unread_node: false,
            fullscreen_hidden: false,
            drawer_hover: DrawerHoverTarget::None,
            window_rect: PixelRect::new(0, 0, 14, 120),
            dpi_scale: 1.0,
            projects: Vec::new(),
            event_counts: HashMap::new(),
            active_filter: ProjectFilter::All,
            list_scroll_y: 0.0,
            selected_project: None,
            timeline_mode: TimelineViewMode::VerticalList,
            timeline_scroll_y: 0.0,
            expanded_event_ids: HashSet::new(),
            dag_layout: DagLayout::default(),
            dag_scroll_x: 0.0,
            dag_scroll_y: 0.0,
            dag_inspector_scroll_y: 0.0,
            selected_event_id: None,
            toast_message: None,
            readme_hover_project_id: None,
            readme_hover_card_idx: None,
            readme_content: None,
            readme_placement: None,
            readme_last_pointer_y_screen: None,
            readme_close_grace_active: false,
            readme_scroll_y: 0.0,
            readme_mouse_inside: false,
            readme_tracking_mouse: false,
            readme_visible: false,
            pointer_down: false,
            dragging: false,
            drag_start_screen: POINT::default(),
            snap_preview: None,
            dag_pointer_down: false,
            dag_dragging: false,
            dag_drag_start: PointF { x: 0.0, y: 0.0 },
            dag_drag_origin_scroll: (0.0, 0.0),
            list_drag_candidate: None,
            list_drag_active: None,
            list_drag_scroll_timer: false,
            list_drag_just_finished: false,
            last_list_drag_drop: None,
        });

        app.sync_settings_motion_immediate();
        app.reload_data(false);
        let initial_dirs = app.collect_watch_dirs();
        app.watcher = FileWatcher::start(hwnd, initial_dirs).ok();
        app.layout_and_render();

        let state_ptr = Box::into_raw(app);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
        SetWindowLongPtrW(readme_hwnd, GWLP_USERDATA, state_ptr as isize);

        SetTimer(hwnd, FULLSCREEN_TIMER_ID, FULLSCREEN_POLL_MS, None);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;
        if !ptr.is_null() {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            let _ = Box::from_raw(ptr);
        }
    }

    Ok(())
}

unsafe extern "system" fn main_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *state_ptr;

    match msg {
        WM_MOUSEMOVE => {
            let (x, y) = unpack_lparam_xy(lparam);
            state.on_mouse_move(x, y);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            state.on_mouse_leave();
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            state.on_mouse_wheel(wparam, false);
            LRESULT(0)
        }
        WM_MOUSEHWHEEL => {
            state.on_mouse_wheel(wparam, true);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = unpack_lparam_xy(lparam);
            state.on_lbutton_down(x, y);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (x, y) = unpack_lparam_xy(lparam);
            state.on_lbutton_up(x, y);
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            state.show_tray_context_menu();
            LRESULT(0)
        }
        WM_SETCURSOR => {
            let unlinked_gh_btn = state.drawer_hover == DrawerHoverTarget::OpenGithubButton
                && state
                    .selected_project
                    .as_ref()
                    .is_some_and(|d| d.project.github_url.is_none());
            let cursor_id = if state.list_drag_active.is_some() {
                IDC_SIZENS
            } else if !state.expanded
                || state.active_slider.is_some()
                || (state.drawer_hover != DrawerHoverTarget::None && !unlinked_gh_btn)
            {
                IDC_HAND
            } else {
                IDC_ARROW
            };
            if let Ok(cursor) = LoadCursorW(None, cursor_id) {
                SetCursor(cursor);
            }
            LRESULT(1)
        }
        WM_KEYDOWN => {
            if wparam.0 == VK_ESCAPE.0 as usize && state.expanded {
                if state.list_drag_active.is_some() {
                    state.cancel_list_drag();
                } else if state.readme_visible {
                    state.close_readme_preview(false);
                } else if state.settings_open {
                    state.toggle_settings_panel();
                } else if state.selected_project.is_some() {
                    state.selected_project = None;
                    state.selected_event_id = None;
                    state.expanded_event_ids.clear();
                    state.motion.clear_event_expand_tweens();
                    state.dag_layout = DagLayout::default();
                    state.dag_inspector_scroll_y = 0.0;
                    state.motion.start_page_transition(false);
                    state.sync_anim_timer();
                    state.render_current();
                } else {
                    state.toggle_expanded();
                }
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_DPICHANGED => {
            state.close_readme_preview(true);
            state.refresh_monitor_rate();
            state.layout_and_render();
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            state.refresh_monitor_rate();
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            state.refresh_reduced_motion();
            state.render_current();
            LRESULT(0)
        }
        WM_DATA_CHANGED => {
            state.reload_data(true);
            state.render_current();
            LRESULT(0)
        }
        WM_OUTSIDE_CLICK => {
            let x = wparam.0 as isize as i32;
            let y = lparam.0 as isize as i32;
            state.on_outside_click(x, y);
            LRESULT(0)
        }
        WM_ANIM_FRAME => {
            state.on_anim_tick();
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == FULLSCREEN_TIMER_ID {
                state.update_fullscreen_visibility();
            } else if wparam.0 == PREFS_SAVE_TIMER_ID {
                state.flush_prefs_save();
            } else if wparam.0 == README_HOVER_TIMER_ID {
                state.open_readme_preview_for_hovered_card();
            } else if wparam.0 == LIST_DRAG_HOLD_TIMER_ID {
                unsafe {
                    let _ = KillTimer(hwnd, LIST_DRAG_HOLD_TIMER_ID);
                }
                if state.expanded && !state.settings_open && state.selected_project.is_none() {
                    if let Some((from_idx, start_pt, grab_offset)) =
                        state.list_drag_candidate.take()
                    {
                        let count = state.visible_projects().len();
                        if from_idx < count && count >= 2 {
                            state.close_readme_preview(true);
                            let (w_dips, h_dips) = state.drawer_dips();
                            let regions = compute_drawer_regions(w_dips, h_dips);
                            let vp = compute_list_view_layout(regions.body).list_viewport;
                            let insert_idx = compute_drag_insert_index(
                                vp,
                                count,
                                state.list_scroll_y,
                                start_pt.y,
                            );
                            state.list_drag_active = Some(ListDragRenderState {
                                from_idx,
                                insert_idx,
                                current_y_dips: start_pt.y,
                                grab_offset_y_dips: grab_offset,
                            });
                            unsafe {
                                SetCapture(state.hwnd);
                            }
                            state.update_list_drag_scroll_timer();
                            state.render_current();
                        }
                    }
                }
            } else if wparam.0 == LIST_DRAG_SCROLL_TIMER_ID {
                if let Some(d) = state.list_drag_active {
                    let (w_dips, h_dips) = state.drawer_dips();
                    let regions = compute_drawer_regions(w_dips, h_dips);
                    let vp = compute_list_view_layout(regions.body).list_viewport;
                    let delta: f32 = if d.current_y_dips < vp.top + 36.0 {
                        -8.0
                    } else if d.current_y_dips > vp.bottom - 36.0 {
                        8.0
                    } else {
                        0.0
                    };
                    if delta.abs() > 0.0 {
                        let prev = state.list_scroll_y;
                        state.list_scroll_y += delta;
                        state.clamp_list_scroll();
                        if (state.list_scroll_y - prev).abs() > 0.01 {
                            let count = state.visible_projects().len();
                            if let Some(ref mut d2) = state.list_drag_active {
                                d2.insert_idx = compute_drag_insert_index(
                                    vp,
                                    count,
                                    state.list_scroll_y,
                                    d2.current_y_dips,
                                );
                            }
                            state.render_current();
                        }
                    }
                } else {
                    state.update_list_drag_scroll_timer();
                }
            } else if wparam.0 == README_CLOSE_GRACE_TIMER_ID {
                state.cancel_readme_close_grace();
                let on_same_card = matches!(state.drawer_hover, DrawerHoverTarget::ProjectCard(_))
                    && state.readme_hover_project_id.as_deref()
                        == state.readme_content.as_ref().map(|c| c.project_id.as_str());
                if !state.readme_mouse_inside && !on_same_card {
                    state.close_readme_preview(false);
                }
            }
            LRESULT(0)
        }
        WM_TRAY_ICON => {
            let event = (lparam.0 & 0xFFFF) as u32;
            match event {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                    // Avoid immediately re-opening if an outside-click on the tray icon just collapsed it
                    let recently_collapsed = !state.expanded
                        && state
                            .last_outside_collapse
                            .is_some_and(|t| t.elapsed().as_millis() < 350);
                    if recently_collapsed {
                        state.last_outside_collapse = None;
                    } else {
                        state.toggle_expanded();
                    }
                }
                WM_RBUTTONUP => {
                    state.show_tray_context_menu();
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd_id = wparam.0 & 0xFFFF;
            state.on_command(cmd_id);
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            state.flush_prefs_save();
            state.outside_click_hook = None;
            let _ = KillTimer(hwnd, FULLSCREEN_TIMER_ID);
            let _ = KillTimer(hwnd, README_HOVER_TIMER_ID);
            let _ = KillTimer(hwnd, README_CLOSE_GRACE_TIMER_ID);
            let _ = KillTimer(hwnd, LIST_DRAG_HOLD_TIMER_ID);
            let _ = KillTimer(hwnd, LIST_DRAG_SCROLL_TIMER_ID);
            state.anim_running = false;
            state.frame_pacer = None;
            state.watcher = None;
            state.tray = None;
            if !state.readme_hwnd.0.is_null() {
                SetWindowLongPtrW(state.readme_hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(state.readme_hwnd);
                state.readme_hwnd = HWND(null_mut());
            }
            if !state.connector_hwnd.0.is_null() {
                let _ = DestroyWindow(state.connector_hwnd);
                state.connector_hwnd = HWND(null_mut());
            }
            if !state.preview_hwnd.0.is_null() {
                let _ = DestroyWindow(state.preview_hwnd);
                state.preview_hwnd = HWND(null_mut());
            }
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn readme_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *state_ptr;

    match msg {
        WM_MOUSEMOVE => {
            state.on_readme_mouse_move();
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            state.on_readme_mouse_leave();
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            state.on_mouse_wheel(wparam, false);
            LRESULT(0)
        }
        WM_SETCURSOR => {
            if let Ok(cursor) = LoadCursorW(None, IDC_ARROW) {
                SetCursor(cursor);
            }
            LRESULT(1)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn unpack_lparam_xy(lparam: LPARAM) -> (i32, i32) {
    let raw = lparam.0 as u32;
    let x = (raw & 0xFFFF) as i16 as i32;
    let y = ((raw >> 16) & 0xFFFF) as i16 as i32;
    (x, y)
}

unsafe extern "system" fn preview_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
