use std::collections::HashMap;

use crate::layout::PixelRect;
use crate::theme::Rgba;

// Timing constants calibrated from DESIGN.md section 4 & M10 specs (in seconds)
pub const PILL_HOVER_SECS: f32 = 0.140;
pub const PILL_SNAP_SECS: f32 = 0.180;
pub const PILL_PULSE_CYCLES: u32 = 3;
pub const PILL_PULSE_CYCLE_SECS: f32 = 0.360;

pub const DRAWER_EXPAND_SECS: f32 = 0.220;
pub const DRAWER_COLLAPSE_SECS: f32 = 0.160;
pub const VINE_PARALLAX_DELAY_SECS: f32 = 0.040;
pub const VINE_PARALLAX_OFFSET_DIPS: f32 = 6.0;

pub const SIGIL_HOVER_SECS: f32 = 0.160;
pub const SIGIL_REFRESH_SECS: f32 = 0.320;
pub const SEGMENT_SLIDE_SECS: f32 = 0.180;
pub const STATUS_SLIDE_SECS: f32 = 0.200;
pub const TOGGLE_SWITCH_SECS: f32 = 0.200;
pub const SLIDER_ACTIVE_SECS: f32 = 0.140;
pub const SLIDER_FOLLOW_SPEED: f32 = 28.0;
pub const SLIDER_FOLLOW_EPSILON: f32 = 0.0015;

pub const CARD_HOVER_SECS: f32 = 0.140;
pub const CARD_PRESS_SECS: f32 = 0.090;
pub const CARD_EXPAND_SECS: f32 = 0.200;
pub const VIEW_TRANSITION_SECS: f32 = 0.200;
pub const TOAST_TOTAL_SECS: f32 = 1.500;
pub const TOAST_IN_SECS: f32 = 0.180;
pub const TOAST_OUT_SECS: f32 = 0.220;

pub const DAG_CASCADE_TOTAL_SECS: f32 = 0.350;
pub const DAG_EDGE_DRAW_SECS: f32 = 0.240;
pub const DAG_NODE_POP_SECS: f32 = 0.110;

pub const README_PREVIEW_IN_SECS: f32 = 0.160;
pub const README_PREVIEW_OUT_SECS: f32 = 0.120;
pub const README_FOLLOW_SPEED: f32 = 16.0;
pub const README_FOLLOW_EPSILON_PX: f32 = 0.35;

pub const FRAME_INTERVAL_MS: u32 = 16; // ~60fps on-demand timer

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Easing {
    Linear,
    EaseOut,
    EaseIn,
}

pub fn apply_easing(easing: Easing, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    match easing {
        Easing::Linear => t,
        Easing::EaseOut => {
            let inv = 1.0 - t;
            1.0 - inv * inv * inv
        }
        Easing::EaseIn => t * t * t,
    }
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn lerp_rgba(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    Rgba {
        r: lerp(a.r, b.r, t),
        g: lerp(a.g, b.g, t),
        b: lerp(a.b, b.b, t),
        a: lerp(a.a, b.a, t),
    }
}

pub fn lerp_pixel_rect(a: PixelRect, b: PixelRect, t: f32) -> PixelRect {
    let t = t.clamp(0.0, 1.0);
    PixelRect::new(
        lerp(a.left as f32, b.left as f32, t).round() as i32,
        lerp(a.top as f32, b.top as f32, t).round() as i32,
        lerp(a.right as f32, b.right as f32, t).round() as i32,
        lerp(a.bottom as f32, b.bottom as f32, t).round() as i32,
    )
}

/// Evaluates cubic Bezier subdivision `[0, t]` via de Casteljau's algorithm for smooth draw-in.
pub fn subdivide_cubic_bezier(
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    p3: (f32, f32),
    t: f32,
) -> ((f32, f32), (f32, f32), (f32, f32), (f32, f32)) {
    let t = t.clamp(0.0, 1.0);
    let p01 = (lerp(p0.0, p1.0, t), lerp(p0.1, p1.1, t));
    let p12 = (lerp(p1.0, p2.0, t), lerp(p1.1, p2.1, t));
    let p23 = (lerp(p2.0, p3.0, t), lerp(p2.1, p3.1, t));
    let p012 = (lerp(p01.0, p12.0, t), lerp(p01.1, p12.1, t));
    let p123 = (lerp(p12.0, p23.0, t), lerp(p12.1, p23.1, t));
    let p0123 = (lerp(p012.0, p123.0, t), lerp(p012.1, p123.1, t));
    (p0, p01, p012, p0123)
}

#[derive(Debug, Clone, Copy)]
pub struct ScalarTween {
    pub value: f32,
    start_val: f32,
    target_val: f32,
    elapsed: f32,
    duration: f32,
    easing: Easing,
    active: bool,
}

impl ScalarTween {
    pub const fn new(initial: f32) -> Self {
        Self {
            value: initial,
            start_val: initial,
            target_val: initial,
            elapsed: 0.0,
            duration: 0.0,
            easing: Easing::EaseOut,
            active: false,
        }
    }

    pub fn set_immediate(&mut self, value: f32) {
        self.value = value;
        self.start_val = value;
        self.target_val = value;
        self.elapsed = 0.0;
        self.duration = 0.0;
        self.active = false;
    }

    pub fn animate_to(&mut self, target: f32, duration: f32, easing: Easing, reduced_motion: bool) {
        if reduced_motion || duration <= 0.0 || (self.value - target).abs() < 1e-4 {
            self.set_immediate(target);
            return;
        }
        self.start_val = self.value;
        self.target_val = target;
        self.elapsed = 0.0;
        self.duration = duration;
        self.easing = easing;
        self.active = true;
    }

    pub fn tick(&mut self, dt: f32) -> bool {
        if !self.active {
            return false;
        }
        self.elapsed += dt.max(0.0);
        let raw = (self.elapsed / self.duration).clamp(0.0, 1.0);
        let eased = apply_easing(self.easing, raw);
        self.value = lerp(self.start_val, self.target_val, eased);
        if raw >= 1.0 {
            self.value = self.target_val;
            self.active = false;
        }
        true
    }

    pub const fn is_active(&self) -> bool {
        self.active
    }

    pub const fn target_value(&self) -> f32 {
        self.target_val
    }
}

/// Exponentially damped smooth follower for continuous pointer-linked positioning.
/// Strictly snaps to `target` within `epsilon` so the on-demand timer stops at rest (0% idle CPU).
#[derive(Debug, Clone, Copy)]
pub struct SmoothFollow {
    pub value: f32,
    pub target: f32,
    speed: f32,
    epsilon: f32,
    active: bool,
}

impl SmoothFollow {
    pub const fn new(initial: f32, speed: f32, epsilon: f32) -> Self {
        Self {
            value: initial,
            target: initial,
            speed,
            epsilon,
            active: false,
        }
    }

    pub fn snap_to(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.active = false;
    }

    pub fn freeze(&mut self) {
        self.target = self.value;
        self.active = false;
    }

    pub fn set_target(&mut self, target: f32, reduced_motion: bool) {
        if reduced_motion || (self.value - target).abs() <= self.epsilon {
            self.snap_to(target);
            return;
        }
        self.target = target;
        self.active = true;
    }

    pub fn tick(&mut self, dt: f32) -> bool {
        if !self.active {
            return false;
        }
        let dt = dt.max(0.0);
        let factor = 1.0 - (-self.speed * dt).exp();
        self.value += (self.target - self.value) * factor;
        if (self.target - self.value).abs() <= self.epsilon {
            self.value = self.target;
            self.active = false;
        }
        true
    }

    pub const fn is_active(&self) -> bool {
        self.active
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawerAnimPhase {
    Closed,
    Expanding,
    Open,
    Collapsing,
}

#[derive(Debug, Clone, Copy)]
pub struct SnapAnim {
    pub from: PixelRect,
    pub to: PixelRect,
    pub elapsed: f32,
    pub duration: f32,
}

impl SnapAnim {
    pub fn current_rect(&self) -> PixelRect {
        let t = apply_easing(Easing::EaseOut, self.elapsed / self.duration.max(0.001));
        lerp_pixel_rect(self.from, self.to, t)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DagGrowthKind {
    CascadeAll,
    NewNodes { first_new_index: usize },
}

#[derive(Debug, Clone, Copy)]
pub struct DagGrowthAnim {
    pub kind: DagGrowthKind,
    pub elapsed: f32,
    pub duration: f32,
    pub active: bool,
}

impl DagGrowthAnim {
    pub const fn idle() -> Self {
        Self {
            kind: DagGrowthKind::CascadeAll,
            elapsed: 0.0,
            duration: 0.0,
            active: false,
        }
    }

    pub fn start_cascade(&mut self, reduced_motion: bool) {
        if reduced_motion {
            self.active = false;
            return;
        }
        self.kind = DagGrowthKind::CascadeAll;
        self.elapsed = 0.0;
        self.duration = DAG_CASCADE_TOTAL_SECS;
        self.active = true;
    }

    pub fn start_new_nodes(&mut self, first_new_index: usize, reduced_motion: bool) {
        if reduced_motion {
            self.active = false;
            return;
        }
        self.kind = DagGrowthKind::NewNodes { first_new_index };
        self.elapsed = 0.0;
        self.duration = DAG_EDGE_DRAW_SECS + DAG_NODE_POP_SECS;
        self.active = true;
    }

    pub fn tick(&mut self, dt: f32) -> bool {
        if !self.active {
            return false;
        }
        self.elapsed += dt.max(0.0);
        if self.elapsed >= self.duration {
            self.elapsed = self.duration;
            self.active = false;
        }
        true
    }

    /// Returns edge draw-in fraction `0.0..=1.0` for an edge targeting `(to_idx, to_col)`.
    pub fn edge_progress(&self, to_idx: usize, to_col: usize, max_col: usize) -> f32 {
        if !self.active {
            return 1.0;
        }
        match self.kind {
            DagGrowthKind::NewNodes { first_new_index } => {
                if to_idx < first_new_index {
                    1.0
                } else {
                    apply_easing(Easing::EaseOut, self.elapsed / DAG_EDGE_DRAW_SECS)
                }
            }
            DagGrowthKind::CascadeAll => {
                // Cascade left-to-right within 350ms total
                let denom = max_col.max(1) as f32;
                let col_frac = (to_col.saturating_sub(1) as f32) / denom;
                let start = col_frac * 0.14;
                let dur = 0.16;
                apply_easing(Easing::EaseOut, (self.elapsed - start) / dur)
            }
        }
    }

    /// Returns `(scale, alpha)` for a DAG node at `(node_idx, col)`.
    pub fn node_transform(&self, node_idx: usize, col: usize, max_col: usize) -> (f32, f32) {
        if !self.active {
            return (1.0, 1.0);
        }
        let t = match self.kind {
            DagGrowthKind::NewNodes { first_new_index } => {
                if node_idx < first_new_index {
                    1.0
                } else {
                    // Follows the 240ms edge draw-in
                    apply_easing(
                        Easing::EaseOut,
                        (self.elapsed - DAG_EDGE_DRAW_SECS * 0.72) / (DAG_NODE_POP_SECS + 0.06),
                    )
                }
            }
            DagGrowthKind::CascadeAll => {
                let denom = max_col.max(1) as f32;
                let col_frac = (col as f32) / denom;
                let start = col_frac * 0.19;
                let dur = (DAG_CASCADE_TOTAL_SECS - start).clamp(0.11, 0.17);
                apply_easing(Easing::EaseOut, (self.elapsed - start) / dur)
            }
        };
        (lerp(0.86, 1.0, t), t)
    }

    /// Returns pop scale `0.0..=1.22 -> 1.0` for the midpoint antique gold bead on an edge.
    pub fn bead_scale(&self, to_idx: usize, to_col: usize, max_col: usize) -> f32 {
        let ep = self.edge_progress(to_idx, to_col, max_col);
        if ep < 0.45 {
            0.0
        } else {
            let local = ((ep - 0.45) / 0.55).clamp(0.0, 1.0);
            let overshoot = (local * std::f32::consts::PI).sin() * 0.22;
            (apply_easing(Easing::EaseOut, local) + overshoot).min(1.22)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadmePreviewAnimPhase {
    Hidden,
    Showing,
    Shown,
    Hiding,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TickEvents {
    pub needs_redraw: bool,
    pub collapse_finished: bool,
    pub toast_expired: bool,
    pub snap_rect_updated: Option<PixelRect>,
    pub readme_needs_redraw: bool,
    pub readme_position_updated: bool,
    pub readme_hide_finished: bool,
    pub timeline_layout_updated: bool,
}

/// Centralized, on-demand 60fps motion controller implementing all DESIGN.md section 4 specs.
/// When `has_active()` returns `false`, the host stops the Win32 `WM_TIMER` -> 0% idle CPU.
#[derive(Debug, Clone)]
pub struct MotionEngine {
    pub reduced_motion: bool,
    // 1. Edge Pill Bar
    pub pill_hover: ScalarTween,
    pub pill_pulse_elapsed: f32,
    pub pill_pulse_active: bool,
    pub snap_anim: Option<SnapAnim>,
    // 2. Drawer Expand / Collapse + Vine Parallax
    pub drawer_phase: DrawerAnimPhase,
    pub drawer_elapsed: f32,
    pub drawer_progress: f32,
    pub vine_parallax: f32,
    // 3. Four-Leaf Sigil & Segmented Sliders
    pub sigil_hover_deg: ScalarTween,
    pub sigil_spin_elapsed: f32,
    pub sigil_spin_active: bool,
    pub filter_pos: ScalarTween,
    pub status_pos: ScalarTween,
    pub view_pos: ScalarTween,
    // 4. Cards & Transitions & Copy Toast
    pub hovered_card_idx: Option<usize>,
    pub card_hover_t: ScalarTween,
    pub pressed_card_idx: Option<usize>,
    pub card_press_t: ScalarTween,
    pub page_transition: ScalarTween,
    pub page_transition_dir: f32, // +1.0 -> into Detail, -1.0 -> back to List
    pub copy_check_remaining: f32,
    pub toast_elapsed: f32,
    pub toast_active: bool,
    // 5. SeedLine DAG Growth
    pub dag_growth: DagGrowthAnim,
    // 6. README Preview Side Popover
    pub readme_phase: ReadmePreviewAnimPhase,
    pub readme_elapsed: f32,
    pub readme_progress: f32,
    pub readme_card_top: SmoothFollow,
    pub readme_drawer_anchor_y: SmoothFollow,
    // 7. Settings Controls (toggle switches & sliders) + Vertical Timeline Card Expand/Collapse
    pub toggle_auto_collapse: ScalarTween,
    pub toggle_autostart: ScalarTween,
    pub toggle_reduced_motion: ScalarTween,
    pub slider_opacity: SmoothFollow,
    pub slider_blur: SmoothFollow,
    pub slider_readme_delay: SmoothFollow,
    pub slider_readme_lines: SmoothFollow,
    pub slider_active_t: [ScalarTween; 4],
    pub event_expand_tweens: HashMap<String, ScalarTween>,
}

impl MotionEngine {
    pub fn new(reduced_motion: bool, start_expanded: bool) -> Self {
        Self {
            reduced_motion,
            pill_hover: ScalarTween::new(0.0),
            pill_pulse_elapsed: 0.0,
            pill_pulse_active: false,
            snap_anim: None,
            drawer_phase: if start_expanded {
                DrawerAnimPhase::Open
            } else {
                DrawerAnimPhase::Closed
            },
            drawer_elapsed: if start_expanded { DRAWER_EXPAND_SECS } else { 0.0 },
            drawer_progress: if start_expanded { 1.0 } else { 0.0 },
            vine_parallax: 0.0,
            sigil_hover_deg: ScalarTween::new(0.0),
            sigil_spin_elapsed: 0.0,
            sigil_spin_active: false,
            filter_pos: ScalarTween::new(0.0),
            status_pos: ScalarTween::new(0.0),
            view_pos: ScalarTween::new(0.0),
            hovered_card_idx: None,
            card_hover_t: ScalarTween::new(0.0),
            pressed_card_idx: None,
            card_press_t: ScalarTween::new(0.0),
            page_transition: ScalarTween::new(1.0),
            page_transition_dir: 1.0,
            copy_check_remaining: 0.0,
            toast_elapsed: 0.0,
            toast_active: false,
            dag_growth: DagGrowthAnim::idle(),
            readme_phase: ReadmePreviewAnimPhase::Hidden,
            readme_elapsed: 0.0,
            readme_progress: 0.0,
            readme_card_top: SmoothFollow::new(0.0, README_FOLLOW_SPEED, README_FOLLOW_EPSILON_PX),
            readme_drawer_anchor_y: SmoothFollow::new(
                0.0,
                README_FOLLOW_SPEED,
                README_FOLLOW_EPSILON_PX,
            ),
            toggle_auto_collapse: ScalarTween::new(1.0),
            toggle_autostart: ScalarTween::new(0.0),
            toggle_reduced_motion: ScalarTween::new(if reduced_motion { 1.0 } else { 0.0 }),
            slider_opacity: SmoothFollow::new(0.9, SLIDER_FOLLOW_SPEED, SLIDER_FOLLOW_EPSILON),
            slider_blur: SmoothFollow::new(0.0, SLIDER_FOLLOW_SPEED, SLIDER_FOLLOW_EPSILON),
            slider_readme_delay: SmoothFollow::new(0.375, SLIDER_FOLLOW_SPEED, SLIDER_FOLLOW_EPSILON),
            slider_readme_lines: SmoothFollow::new(0.21, SLIDER_FOLLOW_SPEED, SLIDER_FOLLOW_EPSILON),
            slider_active_t: [
                ScalarTween::new(0.0),
                ScalarTween::new(0.0),
                ScalarTween::new(0.0),
                ScalarTween::new(0.0),
            ],
            event_expand_tweens: HashMap::new(),
        }
    }

    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced_motion = reduced;
        if reduced {
            self.snap_all_to_rest();
        }
    }

    pub fn snap_all_to_rest(&mut self) {
        self.pill_hover.set_immediate(self.pill_hover.target_val);
        self.pill_pulse_active = false;
        self.snap_anim = None;
        match self.drawer_phase {
            DrawerAnimPhase::Expanding => {
                self.drawer_phase = DrawerAnimPhase::Open;
                self.drawer_progress = 1.0;
                self.vine_parallax = 0.0;
            }
            DrawerAnimPhase::Collapsing => {
                self.drawer_phase = DrawerAnimPhase::Closed;
                self.drawer_progress = 0.0;
                self.vine_parallax = 0.0;
            }
            _ => {}
        }
        self.sigil_hover_deg.set_immediate(self.sigil_hover_deg.target_val);
        self.sigil_spin_active = false;
        self.filter_pos.set_immediate(self.filter_pos.target_val);
        self.status_pos.set_immediate(self.status_pos.target_val);
        self.view_pos.set_immediate(self.view_pos.target_val);
        self.card_hover_t.set_immediate(self.card_hover_t.target_val);
        self.card_press_t.set_immediate(0.0);
        self.pressed_card_idx = None;
        self.page_transition.set_immediate(1.0);
        self.dag_growth.active = false;
        match self.readme_phase {
            ReadmePreviewAnimPhase::Showing => {
                self.readme_phase = ReadmePreviewAnimPhase::Shown;
                self.readme_progress = 1.0;
            }
            ReadmePreviewAnimPhase::Hiding => {
                self.readme_phase = ReadmePreviewAnimPhase::Hidden;
                self.readme_progress = 0.0;
            }
            _ => {}
        }
        self.readme_card_top.snap_to(self.readme_card_top.target);
        self.readme_drawer_anchor_y
            .snap_to(self.readme_drawer_anchor_y.target);
        self.toggle_auto_collapse
            .set_immediate(self.toggle_auto_collapse.target_val);
        self.toggle_autostart
            .set_immediate(self.toggle_autostart.target_val);
        self.toggle_reduced_motion
            .set_immediate(self.toggle_reduced_motion.target_val);
        self.slider_opacity.snap_to(self.slider_opacity.target);
        self.slider_blur.snap_to(self.slider_blur.target);
        self.slider_readme_delay
            .snap_to(self.slider_readme_delay.target);
        self.slider_readme_lines
            .snap_to(self.slider_readme_lines.target);
        for s in &mut self.slider_active_t {
            s.set_immediate(s.target_val);
        }
        self.event_expand_tweens.retain(|_, tween| {
            tween.set_immediate(tween.target_val);
            tween.value > 1e-4
        });
    }

    pub fn has_active(&self) -> bool {
        self.pill_hover.is_active()
            || self.pill_pulse_active
            || self.snap_anim.is_some()
            || matches!(
                self.drawer_phase,
                DrawerAnimPhase::Expanding | DrawerAnimPhase::Collapsing
            )
            || matches!(
                self.readme_phase,
                ReadmePreviewAnimPhase::Showing | ReadmePreviewAnimPhase::Hiding
            )
            || self.readme_card_top.is_active()
            || self.readme_drawer_anchor_y.is_active()
            || self.toggle_auto_collapse.is_active()
            || self.toggle_autostart.is_active()
            || self.toggle_reduced_motion.is_active()
            || self.slider_opacity.is_active()
            || self.slider_blur.is_active()
            || self.slider_readme_delay.is_active()
            || self.slider_readme_lines.is_active()
            || self.slider_active_t.iter().any(|s| s.is_active())
            || self.event_expand_tweens.values().any(|t| t.is_active())
            || self.sigil_hover_deg.is_active()
            || self.sigil_spin_active
            || self.filter_pos.is_active()
            || self.status_pos.is_active()
            || self.view_pos.is_active()
            || self.card_hover_t.is_active()
            || self.card_press_t.is_active()
            || self.page_transition.is_active()
            || self.copy_check_remaining > 0.0
            || self.toast_active
            || self.dag_growth.active
    }

    pub fn start_readme_show(&mut self) {
        if self.reduced_motion {
            self.readme_phase = ReadmePreviewAnimPhase::Shown;
            self.readme_progress = 1.0;
            self.readme_elapsed = README_PREVIEW_IN_SECS;
            return;
        }
        self.readme_phase = ReadmePreviewAnimPhase::Showing;
        self.readme_elapsed = 0.0;
        self.readme_progress = 0.0;
    }

    /// Starts hiding the README preview popover. Returns `true` if hidden immediately.
    pub fn start_readme_hide(&mut self) -> bool {
        if self.reduced_motion || self.readme_phase == ReadmePreviewAnimPhase::Hidden {
            self.readme_phase = ReadmePreviewAnimPhase::Hidden;
            self.readme_progress = 0.0;
            self.readme_elapsed = 0.0;
            return true;
        }
        if self.readme_phase == ReadmePreviewAnimPhase::Hiding {
            return false;
        }
        self.readme_phase = ReadmePreviewAnimPhase::Hiding;
        self.readme_elapsed = 0.0;
        false
    }

    pub fn snap_readme_hidden(&mut self) {
        self.readme_phase = ReadmePreviewAnimPhase::Hidden;
        self.readme_elapsed = 0.0;
        self.readme_progress = 0.0;
        self.readme_card_top.freeze();
        self.readme_drawer_anchor_y.freeze();
    }

    pub fn snap_readme_position(&mut self, card_top_px: f32, drawer_anchor_y_px: f32) {
        self.readme_card_top.snap_to(card_top_px);
        self.readme_drawer_anchor_y.snap_to(drawer_anchor_y_px);
    }

    pub fn set_readme_position_target(&mut self, card_top_px: f32, drawer_anchor_y_px: f32) {
        self.readme_card_top
            .set_target(card_top_px, self.reduced_motion);
        self.readme_drawer_anchor_y
            .set_target(drawer_anchor_y_px, self.reduced_motion);
    }

    pub fn freeze_readme_position(&mut self) {
        self.readme_card_top.freeze();
        self.readme_drawer_anchor_y.freeze();
    }

    pub fn readme_alpha(&self) -> f32 {
        self.readme_progress.clamp(0.0, 1.0)
    }

    pub fn readme_slide_dips(&self) -> f32 {
        (1.0 - self.readme_progress.clamp(0.0, 1.0)) * 10.0
    }

    pub fn set_pill_hovered(&mut self, hovered: bool) {
        self.pill_hover.animate_to(
            if hovered { 1.0 } else { 0.0 },
            PILL_HOVER_SECS,
            Easing::EaseOut,
            self.reduced_motion,
        );
    }

    pub fn trigger_pill_pulse(&mut self) {
        if self.reduced_motion {
            self.pill_pulse_active = false;
            return;
        }
        self.pill_pulse_elapsed = 0.0;
        self.pill_pulse_active = true;
    }

    pub fn start_snap_settle(&mut self, from: PixelRect, to: PixelRect) {
        if self.reduced_motion || from == to {
            self.snap_anim = None;
            return;
        }
        self.snap_anim = Some(SnapAnim {
            from,
            to,
            elapsed: 0.0,
            duration: PILL_SNAP_SECS,
        });
    }

    pub fn start_drawer_expand(&mut self) {
        self.pill_pulse_active = false;
        self.snap_anim = None;
        if self.reduced_motion {
            self.drawer_phase = DrawerAnimPhase::Open;
            self.drawer_progress = 1.0;
            self.vine_parallax = 0.0;
            return;
        }
        self.drawer_phase = DrawerAnimPhase::Expanding;
        self.drawer_elapsed = 0.0;
        self.drawer_progress = 0.0;
        self.vine_parallax = VINE_PARALLAX_OFFSET_DIPS;
    }

    /// Begins drawer collapse animation. Returns `true` if reduced motion snapped immediately to closed.
    pub fn start_drawer_collapse(&mut self) -> bool {
        if self.reduced_motion {
            self.drawer_phase = DrawerAnimPhase::Closed;
            self.drawer_progress = 0.0;
            self.vine_parallax = 0.0;
            return true;
        }
        self.drawer_phase = DrawerAnimPhase::Collapsing;
        self.drawer_elapsed = 0.0;
        self.drawer_progress = 1.0;
        false
    }

    pub fn set_sigil_hovered(&mut self, hovered: bool) {
        self.sigil_hover_deg.animate_to(
            if hovered { 45.0 } else { 0.0 },
            SIGIL_HOVER_SECS,
            Easing::EaseOut,
            self.reduced_motion,
        );
    }

    pub fn trigger_sigil_refresh(&mut self) {
        if self.reduced_motion {
            self.sigil_spin_active = false;
            return;
        }
        self.sigil_spin_elapsed = 0.0;
        self.sigil_spin_active = true;
    }

    pub fn set_filter_index(&mut self, index: usize) {
        self.filter_pos.animate_to(
            index as f32,
            SEGMENT_SLIDE_SECS,
            Easing::EaseOut,
            self.reduced_motion,
        );
    }

    pub fn set_status_index(&mut self, index: usize) {
        self.status_pos.animate_to(
            index as f32,
            STATUS_SLIDE_SECS,
            Easing::EaseOut,
            self.reduced_motion,
        );
    }

    pub fn set_status_index_immediate(&mut self, index: usize) {
        self.status_pos.set_immediate(index as f32);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sync_settings_immediate(
        &mut self,
        opacity_ratio: f32,
        blur_ratio: f32,
        delay_ratio: f32,
        lines_ratio: f32,
        auto_collapse: bool,
        autostart: bool,
        reduced_motion_pref: bool,
    ) {
        self.slider_opacity.snap_to(opacity_ratio.clamp(0.0, 1.0));
        self.slider_blur.snap_to(blur_ratio.clamp(0.0, 1.0));
        self.slider_readme_delay.snap_to(delay_ratio.clamp(0.0, 1.0));
        self.slider_readme_lines.snap_to(lines_ratio.clamp(0.0, 1.0));
        self.toggle_auto_collapse
            .set_immediate(if auto_collapse { 1.0 } else { 0.0 });
        self.toggle_autostart
            .set_immediate(if autostart { 1.0 } else { 0.0 });
        self.toggle_reduced_motion
            .set_immediate(if reduced_motion_pref { 1.0 } else { 0.0 });
    }

    pub fn set_toggle_auto_collapse(&mut self, enabled: bool) {
        self.toggle_auto_collapse.animate_to(
            if enabled { 1.0 } else { 0.0 },
            TOGGLE_SWITCH_SECS,
            Easing::EaseOut,
            self.reduced_motion,
        );
    }

    pub fn set_toggle_autostart(&mut self, enabled: bool) {
        self.toggle_autostart.animate_to(
            if enabled { 1.0 } else { 0.0 },
            TOGGLE_SWITCH_SECS,
            Easing::EaseOut,
            self.reduced_motion,
        );
    }

    pub fn set_toggle_reduced_motion(&mut self, enabled: bool) {
        self.toggle_reduced_motion.animate_to(
            if enabled { 1.0 } else { 0.0 },
            TOGGLE_SWITCH_SECS,
            Easing::EaseOut,
            self.reduced_motion,
        );
    }

    pub fn set_slider_targets(
        &mut self,
        opacity_ratio: f32,
        blur_ratio: f32,
        delay_ratio: f32,
        lines_ratio: f32,
    ) {
        self.slider_opacity
            .set_target(opacity_ratio.clamp(0.0, 1.0), self.reduced_motion);
        self.slider_blur
            .set_target(blur_ratio.clamp(0.0, 1.0), self.reduced_motion);
        self.slider_readme_delay
            .set_target(delay_ratio.clamp(0.0, 1.0), self.reduced_motion);
        self.slider_readme_lines
            .set_target(lines_ratio.clamp(0.0, 1.0), self.reduced_motion);
    }

    pub fn set_slider_active_states(&mut self, active: [bool; 4]) {
        for (slot, is_active) in self.slider_active_t.iter_mut().zip(active) {
            let target = if is_active { 1.0 } else { 0.0 };
            if (slot.target_val - target).abs() > 1e-4 {
                slot.animate_to(target, SLIDER_ACTIVE_SECS, Easing::EaseOut, self.reduced_motion);
            }
        }
    }

    pub fn set_event_expanded(&mut self, event_id: &str, expanded: bool) {
        let target = if expanded { 1.0 } else { 0.0 };
        let initial = if expanded { 0.0 } else { 1.0 };
        let tween = self
            .event_expand_tweens
            .entry(event_id.to_string())
            .or_insert_with(|| ScalarTween::new(initial));
        tween.animate_to(target, CARD_EXPAND_SECS, Easing::EaseOut, self.reduced_motion);
        if !tween.is_active() && tween.value <= 1e-4 {
            self.event_expand_tweens.remove(event_id);
        }
    }

    pub fn event_expand_progress(&self, event_id: &str, is_expanded: bool) -> f32 {
        if let Some(tween) = self.event_expand_tweens.get(event_id) {
            tween.value.clamp(0.0, 1.0)
        } else if is_expanded {
            1.0
        } else {
            0.0
        }
    }

    pub fn clear_event_expand_tweens(&mut self) {
        self.event_expand_tweens.clear();
    }

    pub fn set_view_index(&mut self, index: usize) {
        self.view_pos.animate_to(
            index as f32,
            SEGMENT_SLIDE_SECS,
            Easing::EaseOut,
            self.reduced_motion,
        );
    }

    pub fn set_hovered_card(&mut self, card_idx: Option<usize>) {
        if card_idx != self.hovered_card_idx {
            self.hovered_card_idx = card_idx;
            if card_idx.is_some() {
                self.card_hover_t.set_immediate(0.0);
                self.card_hover_t
                    .animate_to(1.0, CARD_HOVER_SECS, Easing::EaseOut, self.reduced_motion);
            } else {
                self.card_hover_t.set_immediate(0.0);
            }
        }
    }

    pub fn set_pressed_card(&mut self, card_idx: Option<usize>) {
        if let Some(idx) = card_idx {
            self.pressed_card_idx = Some(idx);
            self.card_press_t
                .animate_to(1.0, CARD_PRESS_SECS, Easing::EaseOut, self.reduced_motion);
        } else if self.pressed_card_idx.is_some() {
            self.card_press_t
                .animate_to(0.0, CARD_PRESS_SECS, Easing::EaseOut, self.reduced_motion);
        }
    }

    pub fn start_page_transition(&mut self, entering_detail: bool) {
        self.page_transition_dir = if entering_detail { 1.0 } else { -1.0 };
        if self.reduced_motion {
            self.page_transition.set_immediate(1.0);
            return;
        }
        self.page_transition.set_immediate(0.0);
        self.page_transition
            .animate_to(1.0, VIEW_TRANSITION_SECS, Easing::EaseOut, false);
    }

    pub fn trigger_copy_feedback(&mut self) {
        self.copy_check_remaining = TOAST_TOTAL_SECS;
    }

    pub fn trigger_toast(&mut self) {
        self.toast_elapsed = 0.0;
        self.toast_active = true;
    }

    pub fn trigger_dag_cascade(&mut self) {
        self.dag_growth.start_cascade(self.reduced_motion);
    }

    pub fn trigger_dag_new_nodes(&mut self, first_new_index: usize) {
        self.dag_growth
            .start_new_nodes(first_new_index, self.reduced_motion);
    }

    pub fn pill_pulse_intensity(&self) -> f32 {
        if !self.pill_pulse_active {
            return 0.0;
        }
        let phase = (self.pill_pulse_elapsed / PILL_PULSE_CYCLE_SECS) * std::f32::consts::TAU;
        0.5 - 0.5 * phase.cos()
    }

    pub fn sigil_total_degrees(&self) -> f32 {
        let spin = if self.sigil_spin_active {
            let t = apply_easing(Easing::EaseOut, self.sigil_spin_elapsed / SIGIL_REFRESH_SECS);
            t * 360.0
        } else {
            0.0
        };
        self.sigil_hover_deg.value + spin
    }

    pub fn sigil_halo_alpha(&self) -> f32 {
        if !self.sigil_spin_active {
            return 0.0;
        }
        let t = (self.sigil_spin_elapsed / SIGIL_REFRESH_SECS).clamp(0.0, 1.0);
        (t * std::f32::consts::PI).sin() * 0.85
    }

    pub fn drawer_scale(&self) -> f32 {
        lerp(0.97, 1.0, self.drawer_progress)
    }

    pub fn drawer_alpha(&self) -> f32 {
        self.drawer_progress.clamp(0.0, 1.0)
    }

    pub fn drawer_slide_dips(&self) -> f32 {
        (1.0 - self.drawer_progress) * 18.0
    }

    pub fn page_slide_x_dips(&self) -> f32 {
        (1.0 - self.page_transition.value) * 26.0 * self.page_transition_dir
    }

    pub fn page_alpha(&self) -> f32 {
        self.page_transition.value.clamp(0.0, 1.0)
    }

    pub fn card_scale(&self, card_idx: usize) -> f32 {
        if self.pressed_card_idx == Some(card_idx) {
            lerp(1.0, 0.985, self.card_press_t.value)
        } else {
            1.0
        }
    }

    pub fn card_hover_progress(&self, card_idx: usize) -> f32 {
        if self.hovered_card_idx == Some(card_idx) {
            self.card_hover_t.value
        } else {
            0.0
        }
    }

    pub fn is_copy_checked(&self) -> bool {
        self.copy_check_remaining > 0.0
    }

    /// Returns `(alpha, y_offset_dips)` for the toast banner.
    pub fn toast_visual(&self) -> (f32, f32) {
        if !self.toast_active {
            return (0.0, 0.0);
        }
        if self.reduced_motion {
            return (1.0, 0.0);
        }
        let e = self.toast_elapsed;
        if e < TOAST_IN_SECS {
            let t = apply_easing(Easing::EaseOut, e / TOAST_IN_SECS);
            (t, (1.0 - t) * 10.0)
        } else if e > TOAST_TOTAL_SECS - TOAST_OUT_SECS {
            let rem = ((TOAST_TOTAL_SECS - e) / TOAST_OUT_SECS).clamp(0.0, 1.0);
            let t = apply_easing(Easing::EaseIn, rem);
            (t, (1.0 - t) * 6.0)
        } else {
            (1.0, 0.0)
        }
    }

    /// Advances all running animations by `dt` seconds.
    pub fn tick(&mut self, dt: f32) -> TickEvents {
        let dt = dt.clamp(0.0, 0.1);
        let mut events = TickEvents::default();

        if self.pill_hover.tick(dt) {
            events.needs_redraw = true;
        }

        if self.pill_pulse_active {
            self.pill_pulse_elapsed += dt;
            let total = (PILL_PULSE_CYCLES as f32) * PILL_PULSE_CYCLE_SECS;
            if self.pill_pulse_elapsed >= total {
                self.pill_pulse_active = false;
                self.pill_pulse_elapsed = 0.0;
            }
            events.needs_redraw = true;
        }

        if let Some(mut snap) = self.snap_anim {
            snap.elapsed += dt;
            let rect = snap.current_rect();
            events.snap_rect_updated = Some(rect);
            events.needs_redraw = true;
            if snap.elapsed >= snap.duration {
                events.snap_rect_updated = Some(snap.to);
                self.snap_anim = None;
            } else {
                self.snap_anim = Some(snap);
            }
        }

        match self.drawer_phase {
            DrawerAnimPhase::Expanding => {
                self.drawer_elapsed += dt;
                let raw = (self.drawer_elapsed / DRAWER_EXPAND_SECS).clamp(0.0, 1.0);
                self.drawer_progress = apply_easing(Easing::EaseOut, raw);

                let vine_raw = ((self.drawer_elapsed - VINE_PARALLAX_DELAY_SECS)
                    / (DRAWER_EXPAND_SECS - VINE_PARALLAX_DELAY_SECS))
                    .clamp(0.0, 1.0);
                let vine_eased = apply_easing(Easing::EaseOut, vine_raw);
                self.vine_parallax = (1.0 - vine_eased) * VINE_PARALLAX_OFFSET_DIPS;

                if raw >= 1.0 {
                    self.drawer_phase = DrawerAnimPhase::Open;
                    self.drawer_progress = 1.0;
                    self.vine_parallax = 0.0;
                }
                events.needs_redraw = true;
            }
            DrawerAnimPhase::Collapsing => {
                self.drawer_elapsed += dt;
                let raw = (self.drawer_elapsed / DRAWER_COLLAPSE_SECS).clamp(0.0, 1.0);
                self.drawer_progress = 1.0 - apply_easing(Easing::EaseIn, raw);
                self.vine_parallax = (1.0 - self.drawer_progress) * 4.0;
                if raw >= 1.0 {
                    self.drawer_phase = DrawerAnimPhase::Closed;
                    self.drawer_progress = 0.0;
                    self.vine_parallax = 0.0;
                    events.collapse_finished = true;
                }
                events.needs_redraw = true;
            }
            _ => {}
        }

        if self.sigil_hover_deg.tick(dt) {
            events.needs_redraw = true;
        }

        if self.sigil_spin_active {
            self.sigil_spin_elapsed += dt;
            if self.sigil_spin_elapsed >= SIGIL_REFRESH_SECS {
                self.sigil_spin_active = false;
                self.sigil_spin_elapsed = 0.0;
            }
            events.needs_redraw = true;
        }

        if self.filter_pos.tick(dt) {
            events.needs_redraw = true;
        }
        if self.status_pos.tick(dt) {
            events.needs_redraw = true;
        }
        if self.view_pos.tick(dt) {
            events.needs_redraw = true;
        }
        if self.card_hover_t.tick(dt) {
            events.needs_redraw = true;
        }
        if self.card_press_t.tick(dt) {
            if !self.card_press_t.is_active() && self.card_press_t.value <= 1e-3 {
                self.pressed_card_idx = None;
            }
            events.needs_redraw = true;
        }
        if self.page_transition.tick(dt) {
            events.needs_redraw = true;
        }

        if self.copy_check_remaining > 0.0 {
            self.copy_check_remaining = (self.copy_check_remaining - dt).max(0.0);
            if self.copy_check_remaining == 0.0 {
                events.needs_redraw = true;
            }
        }

        if self.toast_active {
            self.toast_elapsed += dt;
            if self.toast_elapsed >= TOAST_TOTAL_SECS {
                self.toast_active = false;
                self.toast_elapsed = 0.0;
                events.toast_expired = true;
                events.needs_redraw = true;
            } else if !self.reduced_motion
                && (self.toast_elapsed <= TOAST_IN_SECS + dt
                    || self.toast_elapsed >= TOAST_TOTAL_SECS - TOAST_OUT_SECS - dt)
            {
                events.needs_redraw = true;
            }
        }

        if self.dag_growth.tick(dt) {
            events.needs_redraw = true;
        }

        match self.readme_phase {
            ReadmePreviewAnimPhase::Showing => {
                self.readme_elapsed += dt;
                let raw = (self.readme_elapsed / README_PREVIEW_IN_SECS).clamp(0.0, 1.0);
                self.readme_progress = apply_easing(Easing::EaseOut, raw);
                if raw >= 1.0 {
                    self.readme_phase = ReadmePreviewAnimPhase::Shown;
                    self.readme_progress = 1.0;
                }
                events.readme_needs_redraw = true;
            }
            ReadmePreviewAnimPhase::Hiding => {
                self.readme_elapsed += dt;
                let raw = (self.readme_elapsed / README_PREVIEW_OUT_SECS).clamp(0.0, 1.0);
                self.readme_progress = 1.0 - apply_easing(Easing::EaseIn, raw);
                if raw >= 1.0 {
                    self.readme_phase = ReadmePreviewAnimPhase::Hidden;
                    self.readme_progress = 0.0;
                    events.readme_hide_finished = true;
                }
                events.readme_needs_redraw = true;
            }
            _ => {}
        }

        let mut readme_pos_moved = false;
        if self.readme_card_top.tick(dt) {
            readme_pos_moved = true;
        }
        if self.readme_drawer_anchor_y.tick(dt) {
            readme_pos_moved = true;
        }
        if readme_pos_moved {
            events.readme_position_updated = true;
            events.readme_needs_redraw = true;
        }

        if self.toggle_auto_collapse.tick(dt) {
            events.needs_redraw = true;
        }
        if self.toggle_autostart.tick(dt) {
            events.needs_redraw = true;
        }
        if self.toggle_reduced_motion.tick(dt) {
            events.needs_redraw = true;
        }
        if self.slider_opacity.tick(dt)
            | self.slider_blur.tick(dt)
            | self.slider_readme_delay.tick(dt)
            | self.slider_readme_lines.tick(dt)
        {
            events.needs_redraw = true;
        }
        for s in &mut self.slider_active_t {
            if s.tick(dt) {
                events.needs_redraw = true;
            }
        }
        let mut any_card_moved = false;
        self.event_expand_tweens.retain(|_, tween| {
            if tween.tick(dt) {
                any_card_moved = true;
            }
            tween.is_active() || tween.value > 1e-4
        });
        if any_card_moved {
            events.timeline_layout_updated = true;
            events.needs_redraw = true;
        }

        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_curves_hit_endpoints_and_monotonic_shape() {
        assert_eq!(apply_easing(Easing::EaseOut, 0.0), 0.0);
        assert_eq!(apply_easing(Easing::EaseOut, 1.0), 1.0);
        assert!(apply_easing(Easing::EaseOut, 0.5) > 0.5);

        assert_eq!(apply_easing(Easing::EaseIn, 0.0), 0.0);
        assert_eq!(apply_easing(Easing::EaseIn, 1.0), 1.0);
        assert!(apply_easing(Easing::EaseIn, 0.5) < 0.5);
    }

    #[test]
    fn drawer_expand_collapse_and_vine_parallax_finish_cleanly() {
        let mut engine = MotionEngine::new(false, false);
        assert!(!engine.has_active());

        engine.start_drawer_expand();
        assert!(engine.has_active());
        assert_eq!(engine.drawer_phase, DrawerAnimPhase::Expanding);

        // At 30ms (< 40ms vine delay), vine parallax hasn't started moving yet
        engine.tick(0.03);
        assert!((engine.vine_parallax - VINE_PARALLAX_OFFSET_DIPS).abs() < 1e-4);
        assert!(engine.drawer_scale() > 0.97 && engine.drawer_scale() < 1.0);

        // Advance past 220ms -> fully open, idle (0% CPU)
        for _ in 0..15 {
            engine.tick(0.016);
        }
        assert_eq!(engine.drawer_phase, DrawerAnimPhase::Open);
        assert_eq!(engine.drawer_progress, 1.0);
        assert_eq!(engine.vine_parallax, 0.0);
        assert!(!engine.has_active());

        // Collapse over 160ms -> signals collapse_finished and becomes idle
        assert!(!engine.start_drawer_collapse());
        let mut finished = false;
        for _ in 0..15 {
            let ev = engine.tick(0.016);
            if ev.collapse_finished {
                finished = true;
            }
        }
        assert!(finished);
        assert_eq!(engine.drawer_phase, DrawerAnimPhase::Closed);
        assert!(!engine.has_active());
    }

    #[test]
    fn reduced_motion_snaps_all_animations_immediately_with_zero_active_timers() {
        let mut engine = MotionEngine::new(true, false);

        engine.set_pill_hovered(true);
        assert_eq!(engine.pill_hover.value, 1.0);
        assert!(!engine.has_active());

        engine.trigger_pill_pulse();
        assert!(!engine.pill_pulse_active);

        engine.start_drawer_expand();
        assert_eq!(engine.drawer_phase, DrawerAnimPhase::Open);
        assert_eq!(engine.drawer_progress, 1.0);

        engine.set_sigil_hovered(true);
        assert_eq!(engine.sigil_total_degrees(), 45.0);
        engine.trigger_sigil_refresh();
        assert!(!engine.sigil_spin_active);

        engine.set_filter_index(2);
        assert_eq!(engine.filter_pos.value, 2.0);
        engine.set_view_index(1);
        assert_eq!(engine.view_pos.value, 1.0);

        engine.start_page_transition(true);
        assert_eq!(engine.page_transition.value, 1.0);

        engine.trigger_dag_cascade();
        assert!(!engine.dag_growth.active);

        assert!(engine.start_drawer_collapse());
        assert_eq!(engine.drawer_phase, DrawerAnimPhase::Closed);
        assert!(!engine.has_active());
    }

    #[test]
    fn dag_cascade_grows_left_to_right_within_350ms_and_new_nodes_animate_independently() {
        let mut engine = MotionEngine::new(false, true);
        engine.trigger_dag_cascade();
        assert!(engine.dag_growth.active);

        // At 80ms, col 0 (seed) is further along than col 3
        engine.tick(0.08);
        let (s0, a0) = engine.dag_growth.node_transform(0, 0, 3);
        let (s3, a3) = engine.dag_growth.node_transform(3, 3, 3);
        assert!(a0 > a3);
        assert!(s0 > s3);
        assert!(s3 >= 0.86);

        // At 350ms total, cascade finishes and goes completely idle
        for _ in 0..20 {
            engine.tick(0.016);
        }
        assert!(!engine.dag_growth.active);
        assert_eq!(engine.dag_growth.node_transform(3, 3, 3), (1.0, 1.0));

        // New node arrival keeps existing nodes (idx < 3) at 1.0 while growing edge -> new node
        engine.trigger_dag_new_nodes(3);
        engine.tick(0.12);
        assert_eq!(engine.dag_growth.node_transform(0, 0, 3), (1.0, 1.0));
        let ep = engine.dag_growth.edge_progress(3, 3, 3);
        assert!(ep > 0.0 && ep < 1.0);
    }

    #[test]
    fn bezier_subdivision_and_snap_settle_interpolate_accurately() {
        let (p0, _, _, p3_half) =
            subdivide_cubic_bezier((0.0, 0.0), (50.0, 0.0), (50.0, 100.0), (100.0, 100.0), 0.5);
        assert_eq!(p0, (0.0, 0.0));
        assert!((p3_half.0 - 50.0).abs() < 1e-3);
        assert!((p3_half.1 - 50.0).abs() < 1e-3);

        let mut engine = MotionEngine::new(false, false);
        let from = PixelRect::new(100, 100, 114, 220);
        let to = PixelRect::new(1906, 400, 1920, 520);
        engine.start_snap_settle(from, to);
        assert!(engine.snap_anim.is_some());

        let mid = engine.tick(0.09).snap_rect_updated.unwrap();
        assert!(mid.left > from.left && mid.left < to.left);

        let end = engine.tick(0.10).snap_rect_updated.unwrap();
        assert_eq!(end, to);
        assert!(engine.snap_anim.is_none());
    }

    #[test]
    fn readme_smooth_follow_settles_to_idle_and_respects_reduced_motion_and_freeze() {
        let mut engine = MotionEngine::new(false, true);
        engine.snap_readme_position(200.0, 360.0);
        assert!(!engine.has_active());

        engine.set_readme_position_target(320.0, 520.0);
        assert!(engine.has_active());

        let first = engine.tick(0.016);
        assert!(first.readme_position_updated);
        assert!(first.readme_needs_redraw);
        assert!(engine.readme_card_top.value > 200.0 && engine.readme_card_top.value < 320.0);

        // Freezing locks current position & drawer anchor immediately (anti-chase guard)
        let locked_top = engine.readme_card_top.value;
        let locked_anchor = engine.readme_drawer_anchor_y.value;
        engine.freeze_readme_position();
        assert!(!engine.has_active());
        assert_eq!(engine.readme_card_top.value, locked_top);
        assert_eq!(engine.readme_drawer_anchor_y.value, locked_anchor);

        // Resuming settles smoothly to target and returns to 0% idle CPU
        engine.set_readme_position_target(320.0, 520.0);
        for _ in 0..40 {
            engine.tick(0.016);
        }
        assert!(!engine.has_active());
        assert_eq!(engine.readme_card_top.value, 320.0);
        assert_eq!(engine.readme_drawer_anchor_y.value, 520.0);

        // Reduced motion snaps immediately with zero active timers
        let mut reduced = MotionEngine::new(true, true);
        reduced.snap_readme_position(100.0, 200.0);
        reduced.set_readme_position_target(280.0, 460.0);
        assert!(!reduced.has_active());
        assert_eq!(reduced.readme_card_top.value, 280.0);
        assert_eq!(reduced.readme_drawer_anchor_y.value, 460.0);
    }

    #[test]
    fn status_toggle_and_slider_animations_converge_and_respect_reduced_motion() {
        let mut engine = MotionEngine::new(false, true);
        engine.sync_settings_immediate(0.9, 0.0, 0.375, 0.21, true, false, false);
        assert!(!engine.has_active());

        // 3-option status segmented control animates smoothly across 0 -> 2
        engine.set_status_index(2);
        assert!(engine.has_active());
        assert_eq!(engine.status_pos.target_value(), 2.0);
        engine.tick(0.05);
        assert!(engine.status_pos.value > 0.0 && engine.status_pos.value < 2.0);

        // Settings toggles & sliders animate smoothly
        engine.set_toggle_auto_collapse(false);
        engine.set_toggle_autostart(true);
        engine.set_slider_targets(0.5, 0.8, 0.0, 1.0);
        engine.set_slider_active_states([true, false, false, false]);
        assert!(engine.has_active());

        // Tick at 144Hz (6.944ms steps) for ~350ms -> everything settles cleanly to rest (0% idle CPU)
        for _ in 0..55 {
            engine.tick(1.0 / 144.0);
        }
        assert!(!engine.has_active());
        assert_eq!(engine.status_pos.value, 2.0);
        assert_eq!(engine.toggle_auto_collapse.value, 0.0);
        assert_eq!(engine.toggle_autostart.value, 1.0);
        assert_eq!(engine.slider_opacity.value, 0.5);
        assert_eq!(engine.slider_blur.value, 0.8);
        assert_eq!(engine.slider_readme_delay.value, 0.0);
        assert_eq!(engine.slider_readme_lines.value, 1.0);
        assert_eq!(engine.slider_active_t[0].value, 1.0);

        // Reduced motion snaps everything immediately with zero active timers
        let mut reduced = MotionEngine::new(true, true);
        reduced.set_status_index(1);
        reduced.set_toggle_autostart(true);
        reduced.set_slider_targets(0.25, 0.75, 0.5, 0.5);
        assert!(!reduced.has_active());
        assert_eq!(reduced.status_pos.value, 1.0);
        assert_eq!(reduced.toggle_autostart.value, 1.0);
        assert_eq!(reduced.slider_opacity.value, 0.25);
    }

    #[test]
    fn timeline_card_expand_and_collapse_animation_interpolates_and_settles_to_idle() {
        let mut engine = MotionEngine::new(false, true);
        assert_eq!(engine.event_expand_progress("ev_0001", false), 0.0);

        // Expand ev_0001
        engine.set_event_expanded("ev_0001", true);
        assert!(engine.has_active());
        let ev1 = engine.tick(0.08);
        assert!(ev1.timeline_layout_updated);
        assert!(ev1.needs_redraw);
        let mid_expand = engine.event_expand_progress("ev_0001", true);
        assert!(mid_expand > 0.1 && mid_expand < 0.99);

        // Finish expanding (200ms total) -> settles cleanly to 1.0 and 0% idle CPU
        for _ in 0..25 {
            engine.tick(1.0 / 120.0);
        }
        assert!(!engine.has_active());
        assert_eq!(engine.event_expand_progress("ev_0001", true), 1.0);

        // Collapse ev_0001 -> smoothly interpolates back to 0.0 and prunes entry
        engine.set_event_expanded("ev_0001", false);
        assert!(engine.has_active());
        engine.tick(0.08);
        let mid_collapse = engine.event_expand_progress("ev_0001", false);
        assert!(mid_collapse > 0.01 && mid_collapse < 0.9);

        for _ in 0..25 {
            engine.tick(1.0 / 120.0);
        }
        assert!(!engine.has_active());
        assert_eq!(engine.event_expand_progress("ev_0001", false), 0.0);
        assert!(!engine.event_expand_tweens.contains_key("ev_0001"));

        // Reduced motion toggles instantaneously without starting timers
        let mut reduced = MotionEngine::new(true, true);
        reduced.set_event_expanded("ev_0002", true);
        assert!(!reduced.has_active());
        assert_eq!(reduced.event_expand_progress("ev_0002", true), 1.0);
        reduced.set_event_expanded("ev_0002", false);
        assert!(!reduced.has_active());
        assert_eq!(reduced.event_expand_progress("ev_0002", false), 0.0);
    }
}
