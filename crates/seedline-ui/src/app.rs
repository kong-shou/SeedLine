use std::collections::HashMap;
use std::mem::size_of;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::time::Instant;

use seedline_core::{
    project_log_dir, DockEdge, ProjectDetail, ProjectSummary, SeedLineError, SeedLineService,
    ThemeMode, UiPreferences,
};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
    GetWindowLongPtrW, GWLP_USERDATA, IDC_ARROW, IDC_HAND, KillTimer, LoadCursorW, MSG,
    PostQuitMessage, RegisterClassExW, SetCursor, SetTimer, SetWindowLongPtrW, ShowWindow, SW_HIDE,
    SW_SHOW, SW_SHOWNOACTIVATE, TranslateMessage, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_DPICHANGED,
    WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONUP,
    WM_SETCURSOR, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::anim::{DrawerAnimPhase, MotionEngine, FRAME_INTERVAL_MS};
use crate::layout::{
    compute_detail_view_layout, compute_drawer_regions, compute_drawer_window_rect,
    compute_list_view_layout, compute_pill_window_rect, compute_project_card_rect,
    compute_snap_preview_rect, detect_snap_edge, snap_to_nearest_edge, PixelRect, PointF, RectF,
    EVENT_CARD_GAP, EVENT_CARD_HEIGHT, PROJECT_CARD_GAP, PROJECT_CARD_HEIGHT, SNAP_THRESHOLD_DIPS,
};
use crate::model::{
    detect_new_events, filter_projects, format_agent_map_prompt, snapshot_event_counts, DagLayout,
    ProjectFilter, TimelineViewMode,
};
use crate::renderer::{DrawerHoverTarget, DrawerRenderState, DrawerViewState, Renderer};
use crate::system::{
    copy_text_to_clipboard, detach_standalone_console, enable_per_monitor_dpi,
    is_autostart_enabled, is_fullscreen_app_active, is_system_reduced_motion,
    monitor_work_area_for_point, monitor_work_area_for_window, open_path_or_url,
    set_autostart_enabled, window_dpi_scale, TrayIcon, CMD_DOCK_BOTTOM, CMD_DOCK_LEFT,
    CMD_DOCK_RIGHT, CMD_DOCK_TOP, CMD_EXIT, CMD_THEME_DARK, CMD_THEME_LIGHT, CMD_TOGGLE_AUTOSTART,
    CMD_TOGGLE_DRAWER, CMD_TOGGLE_REDUCED_MOTION, WM_TRAY_ICON,
};
use crate::theme::ThemePalette;
use crate::watcher::{FileWatcher, WM_DATA_CHANGED};

const MAIN_CLASS: PCWSTR = w!("SeedLineEdgeWindow");
const PREVIEW_CLASS: PCWSTR = w!("SeedLineSnapPreviewWindow");

const FULLSCREEN_TIMER_ID: usize = 1;
const FULLSCREEN_POLL_MS: u32 = 1500;
const ANIM_TIMER_ID: usize = 3;
const DRAG_THRESHOLD_PX: i32 = 4;

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_MOUSEHWHEEL: u32 = 0x020E;
const WM_SETTINGCHANGE: u32 = 0x001A;
const MK_SHIFT: usize = 0x0004;

struct AppState {
    service: SeedLineService,
    renderer: Renderer,
    hwnd: HWND,
    preview_hwnd: HWND,
    tray: Option<TrayIcon>,
    watcher: Option<FileWatcher>,
    prefs: UiPreferences,
    motion: MotionEngine,
    anim_timer_running: bool,
    last_anim_tick: Instant,
    expanded: bool,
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
    dag_layout: DagLayout,
    dag_scroll_x: f32,
    dag_scroll_y: f32,
    selected_event_id: Option<String>,
    toast_message: Option<String>,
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

    /// Starts the 60fps `WM_TIMER` ONLY while at least one animation is running,
    /// and kills it immediately when idle so SeedLine consumes 0% CPU at rest.
    fn sync_anim_timer(&mut self) {
        let active = self.motion.has_active();
        if active && !self.anim_timer_running {
            self.last_anim_tick = Instant::now();
            unsafe {
                SetTimer(self.hwnd, ANIM_TIMER_ID, FRAME_INTERVAL_MS, None);
            }
            self.anim_timer_running = true;
        } else if !active && self.anim_timer_running {
            unsafe {
                let _ = KillTimer(self.hwnd, ANIM_TIMER_ID);
            }
            self.anim_timer_running = false;
        }
    }

    fn drawer_dips(&self) -> (f32, f32) {
        (
            self.window_rect.width() as f32 / self.dpi_scale,
            self.window_rect.height() as f32 / self.dpi_scale,
        )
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
                    }
                    self.selected_project = Some(detail);
                    self.clamp_detail_scrolls();
                    if grew && self.timeline_mode == TimelineViewMode::BranchDag {
                        self.motion.trigger_dag_new_nodes(prev_event_len);
                    }
                }
                Err(_) => {
                    self.selected_project = None;
                    self.dag_layout = DagLayout::default();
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
        match self.service.show_project(project_id) {
            Ok(detail) => {
                self.dag_layout = DagLayout::build(&detail.events);
                self.selected_event_id = detail.events.last().map(|e| e.id.clone());
                self.selected_project = Some(detail);
                self.timeline_scroll_y = 0.0;
                self.dag_scroll_y = 0.0;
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
        let count = filter_projects(&self.projects, self.active_filter).len();
        let content_h = if count == 0 {
            0.0
        } else {
            (count as f32) * (PROJECT_CARD_HEIGHT + PROJECT_CARD_GAP) - PROJECT_CARD_GAP
        };
        let max_scroll = (content_h - layout.list_viewport.height()).max(0.0);
        self.list_scroll_y = self.list_scroll_y.clamp(0.0, max_scroll);
    }

    fn clamp_detail_scrolls(&mut self) {
        let (w_dips, h_dips) = self.drawer_dips();
        let regions = compute_drawer_regions(w_dips, h_dips);
        let layout = compute_detail_view_layout(regions.body);

        let ev_count = self
            .selected_project
            .as_ref()
            .map(|d| d.events.len())
            .unwrap_or(0);
        let list_h = if ev_count == 0 {
            0.0
        } else {
            (ev_count as f32) * (EVENT_CARD_HEIGHT + EVENT_CARD_GAP) - EVENT_CARD_GAP
        };
        let max_v = (list_h - layout.timeline_viewport.height()).max(0.0);
        self.timeline_scroll_y = self.timeline_scroll_y.clamp(0.0, max_v);

        let max_dx = (self.dag_layout.content_width - layout.dag_canvas.width()).max(0.0);
        let max_dy = (self.dag_layout.content_height - layout.dag_canvas.height()).max(0.0);
        self.dag_scroll_x = self.dag_scroll_x.clamp(0.0, max_dx);
        self.dag_scroll_y = self.dag_scroll_y.clamp(0.0, max_dy);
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
            self.clamp_detail_scrolls();
        }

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
            let filtered = filter_projects(&self.projects, self.active_filter);
            let view = match &self.selected_project {
                Some(detail) => DrawerViewState::Detail {
                    detail,
                    mode: self.timeline_mode,
                    timeline_scroll_y: self.timeline_scroll_y,
                    dag: &self.dag_layout,
                    dag_scroll_x: self.dag_scroll_x,
                    dag_scroll_y: self.dag_scroll_y,
                    selected_event_index: self.selected_event_index(),
                },
                None => DrawerViewState::List {
                    filter: self.active_filter,
                    projects: &filtered,
                    scroll_y: self.list_scroll_y,
                },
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
        self.hide_snap_preview();

        if self.expanded {
            if self.motion.drawer_phase == DrawerAnimPhase::Collapsing {
                return;
            }
            let immediate = self.motion.start_drawer_collapse();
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
            if self.selected_project.is_some() && self.timeline_mode == TimelineViewMode::BranchDag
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
            self.render_current();
        }
    }

    fn set_dock_edge(&mut self, edge: DockEdge) {
        self.prefs.dock_edge = edge;
        self.persist_preferences();
        self.layout_and_render();
    }

    fn toggle_reduced_motion(&mut self) {
        self.prefs.reduced_motion = !self.prefs.reduced_motion;
        self.persist_preferences();
        self.refresh_reduced_motion();
        self.render_current();
    }

    fn toggle_autostart(&mut self) {
        let next = !self.prefs.autostart;
        if set_autostart_enabled(next).is_ok() {
            self.prefs.autostart = next;
            self.persist_preferences();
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
        let own = [self.hwnd, self.preview_hwnd];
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
        if regions.theme_button.contains(pt) {
            return DrawerHoverTarget::ThemeButton;
        }
        if regions.sigil_frame.contains(pt) {
            return DrawerHoverTarget::Sigil;
        }

        if self.selected_project.is_none() {
            let layout = compute_list_view_layout(regions.body);
            for (i, tab) in layout.filter_tabs.iter().enumerate() {
                if tab.contains(pt) {
                    return DrawerHoverTarget::FilterTab(i);
                }
            }
            if layout.list_viewport.contains(pt) {
                let filtered = filter_projects(&self.projects, self.active_filter);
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
        let now = Instant::now();
        let dt = now.duration_since(self.last_anim_tick).as_secs_f32();
        self.last_anim_tick = now;

        let events = self.motion.tick(dt);
        if events.toast_expired {
            self.toast_message = None;
        }
        if let Some(rect) = events.snap_rect_updated {
            self.window_rect = rect;
        }
        if events.collapse_finished {
            self.expanded = false;
            self.layout_and_render();
        } else if events.needs_redraw {
            self.render_current();
        }
        self.sync_anim_timer();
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
                self.sync_anim_timer();
                self.render_current();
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
            if self.drawer_hover != DrawerHoverTarget::None && !self.dag_dragging {
                self.drawer_hover = DrawerHoverTarget::None;
                self.motion.set_sigil_hovered(false);
                self.motion.set_hovered_card(None);
                self.motion.set_pressed_card(None);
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

    fn on_mouse_wheel(&mut self, wparam: WPARAM, horizontal: bool) {
        if !self.expanded {
            return;
        }
        let delta = ((wparam.0 >> 16) as u16 as i16) as f32 / 120.0;
        let shift = (wparam.0 & MK_SHIFT) != 0;
        let step = 44.0;

        if self.selected_project.is_none() {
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

    fn on_lbutton_down(&mut self, client_x: i32, client_y: i32) {
        if self.expanded {
            let pt = self.client_to_dips(client_x, client_y);
            if self.selected_project.is_none() {
                if let DrawerHoverTarget::ProjectCard(idx) = self.drawer_hit_test(pt) {
                    self.motion.set_pressed_card(Some(idx));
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
                DrawerHoverTarget::ThemeButton => {
                    let next = ThemePalette::toggled_mode(self.prefs.theme_mode);
                    self.set_theme(next);
                }
                DrawerHoverTarget::Sigil => {
                    self.motion.trigger_sigil_refresh();
                    self.reload_data(false);
                    self.show_toast("✓ 已刷新项目与时间线");
                }
                DrawerHoverTarget::FilterTab(i) => {
                    if let Some(&filter) = ProjectFilter::ALL_VARIANTS.get(i) {
                        self.active_filter = filter;
                        self.list_scroll_y = 0.0;
                        self.motion.set_filter_index(i);
                        self.sync_anim_timer();
                        self.render_current();
                    }
                }
                DrawerHoverTarget::ProjectCard(i) => {
                    let target_id = filter_projects(&self.projects, self.active_filter)
                        .get(i)
                        .map(|p| p.project.id.clone());
                    if let Some(id) = target_id {
                        self.open_project_detail(&id);
                    }
                }
                DrawerHoverTarget::BackButton => {
                    self.selected_project = None;
                    self.selected_event_id = None;
                    self.dag_layout = DagLayout::default();
                    self.drawer_hover = DrawerHoverTarget::None;
                    self.motion.start_page_transition(false);
                    self.sync_anim_timer();
                    self.render_current();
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
                DrawerHoverTarget::OpenGithubButton => {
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
                DrawerHoverTarget::DagNode(ev_idx) => {
                    if let Some(ref detail) = self.selected_project {
                        if let Some(ev) = detail.events.get(ev_idx) {
                            self.selected_event_id = Some(ev.id.clone());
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
            CMD_TOGGLE_REDUCED_MOTION => self.toggle_reduced_motion(),
            CMD_TOGGLE_AUTOSTART => self.toggle_autostart(),
            CMD_EXIT => unsafe {
                let _ = DestroyWindow(self.hwnd);
            },
            _ => {}
        }
    }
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

        let tray = TrayIcon::new(hwnd).ok();

        let mut app = Box::new(AppState {
            service,
            renderer,
            hwnd,
            preview_hwnd,
            tray,
            watcher: None,
            prefs,
            motion: MotionEngine::new(initial_reduced, start_expanded),
            anim_timer_running: false,
            last_anim_tick: Instant::now(),
            expanded: start_expanded,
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
            dag_layout: DagLayout::default(),
            dag_scroll_x: 0.0,
            dag_scroll_y: 0.0,
            selected_event_id: None,
            toast_message: None,
            pointer_down: false,
            dragging: false,
            drag_start_screen: POINT::default(),
            snap_preview: None,
            dag_pointer_down: false,
            dag_dragging: false,
            dag_drag_start: PointF { x: 0.0, y: 0.0 },
            dag_drag_origin_scroll: (0.0, 0.0),
        });

        app.reload_data(false);
        let initial_dirs = app.collect_watch_dirs();
        app.watcher = FileWatcher::start(hwnd, initial_dirs).ok();
        app.layout_and_render();

        let state_ptr = Box::into_raw(app);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);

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
            if let Some(ref tray) = state.tray {
                tray.show_context_menu(state.expanded, &state.prefs);
            }
            LRESULT(0)
        }
        WM_SETCURSOR => {
            let use_hand = !state.expanded || state.drawer_hover != DrawerHoverTarget::None;
            let cursor_id = if use_hand { IDC_HAND } else { IDC_ARROW };
            if let Ok(cursor) = LoadCursorW(None, cursor_id) {
                SetCursor(cursor);
            }
            LRESULT(1)
        }
        WM_KEYDOWN => {
            if wparam.0 == VK_ESCAPE.0 as usize && state.expanded {
                if state.selected_project.is_some() {
                    state.selected_project = None;
                    state.selected_event_id = None;
                    state.dag_layout = DagLayout::default();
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
            state.layout_and_render();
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
        WM_TIMER => {
            if wparam.0 == ANIM_TIMER_ID {
                state.on_anim_tick();
            } else if wparam.0 == FULLSCREEN_TIMER_ID {
                state.update_fullscreen_visibility();
            }
            LRESULT(0)
        }
        WM_TRAY_ICON => {
            let event = (lparam.0 & 0xFFFF) as u32;
            match event {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => state.toggle_expanded(),
                WM_RBUTTONUP => {
                    if let Some(ref tray) = state.tray {
                        tray.show_context_menu(state.expanded, &state.prefs);
                    }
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
            let _ = KillTimer(hwnd, FULLSCREEN_TIMER_ID);
            if state.anim_timer_running {
                let _ = KillTimer(hwnd, ANIM_TIMER_ID);
                state.anim_timer_running = false;
            }
            state.watcher = None;
            state.tray = None;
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
