use std::env;
use std::ffi::OsStr;
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::ptr::null_mut;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    Arc, Condvar, Mutex,
};
use std::thread::{self, JoinHandle};

use seedline_core::{DockEdge, ThemeMode, UiPreferences};
use windows::core::{s, w, PCWSTR};
use windows::Win32::Foundation::{
    BOOL, CloseHandle, ERROR_SUCCESS, GlobalFree, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT,
    WPARAM,
};
use windows::Win32::Graphics::Dwm::{
    DwmEnableBlurBehindWindow, DwmGetCompositionTimingInfo, DwmSetWindowAttribute, DWMWCP_DEFAULT,
    DWMWCP_ROUND, DWMWA_WINDOW_CORNER_PREFERENCE, DWM_BB_ENABLE, DWM_BLURBEHIND, DWM_TIMING_INFO,
    DWM_WINDOW_CORNER_PREFERENCE,
};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DeleteObject, DEVMODEW,
    DIB_RGB_COLORS, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW, GetDC, GetMonitorInfoW, HBITMAP,
    HDC, MONITOR_DEFAULTTONEAREST, MONITORINFO, MONITORINFOEXW, MonitorFromPoint,
    MonitorFromWindow, ReleaseDC,
};
use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::System::Console::{FreeConsole, GetConsoleProcessList};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::System::Threading::{
    CreateWaitableTimerExW, CreateWaitableTimerW, SetWaitableTimer, WaitForSingleObject,
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, INFINITE, TIMER_ALL_ACCESS,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, QUNS_BUSY,
    QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState,
    ShellExecuteW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CallNextHookEx, CreateIconIndirect, CreatePopupMenu, DestroyIcon, DestroyMenu,
    GetClassNameW, GetCursorPos, GetForegroundWindow, GetWindowRect, HHOOK, HICON, ICONINFO,
    MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSLLHOOKSTRUCT, PostMessageW,
    SPI_GETCLIENTAREAANIMATION, SW_SHOWNORMAL, SetForegroundWindow, SetWindowsHookExW,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    TPM_RIGHTBUTTON, TrackPopupMenu, UnhookWindowsHookEx, WH_MOUSE_LL, WM_APP, WM_LBUTTONDOWN,
    WM_MBUTTONDOWN, WM_NCLBUTTONDOWN, WM_NCRBUTTONDOWN, WM_RBUTTONDOWN,
};

use crate::layout::PixelRect;
use crate::theme::{Rgba, ThemePalette};

pub const WM_TRAY_ICON: u32 = WM_APP + 101;
pub const WM_OUTSIDE_CLICK: u32 = WM_APP + 103;
pub const WM_ANIM_FRAME: u32 = WM_APP + 104;
const TRAY_ICON_ID: u32 = 1;

pub const MIN_REFRESH_RATE_HZ: u32 = 60;
pub const MAX_REFRESH_RATE_HZ: u32 = 240;

pub const CMD_TOGGLE_DRAWER: usize = 1001;
pub const CMD_THEME_LIGHT: usize = 1002;
pub const CMD_THEME_DARK: usize = 1003;
pub const CMD_DOCK_LEFT: usize = 1004;
pub const CMD_DOCK_RIGHT: usize = 1005;
pub const CMD_DOCK_TOP: usize = 1006;
pub const CMD_DOCK_BOTTOM: usize = 1007;
pub const CMD_TOGGLE_REDUCED_MOTION: usize = 1008;
pub const CMD_TOGGLE_AUTOSTART: usize = 1009;
pub const CMD_EXIT: usize = 1010;
pub const CMD_OPEN_SETTINGS: usize = 1011;

const RUN_REG_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE_NAME: PCWSTR = w!("SeedLine");

pub fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

static HOOK_TARGET_HWND: AtomicUsize = AtomicUsize::new(0);
static HOOK_SUPPRESSED: AtomicBool = AtomicBool::new(false);

pub fn set_outside_click_suppressed(suppressed: bool) {
    HOOK_SUPPRESSED.store(suppressed, Ordering::SeqCst);
}

/// Event-driven global low-level mouse hook installed ONLY while the drawer is expanded
/// and `auto_collapse_on_outside_click` is enabled (unhooked immediately on collapse for 0% idle overhead).
pub struct OutsideClickHook {
    hook: HHOOK,
}

impl OutsideClickHook {
    pub fn install(target_hwnd: HWND) -> Option<Self> {
        HOOK_TARGET_HWND.store(target_hwnd.0 as usize, Ordering::SeqCst);
        let hook = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(low_level_mouse_proc), None, 0) };
        match hook {
            Ok(h) if !h.is_invalid() => Some(Self { hook: h }),
            _ => None,
        }
    }
}

impl Drop for OutsideClickHook {
    fn drop(&mut self) {
        unsafe {
            let _ = UnhookWindowsHookEx(self.hook);
        }
        HOOK_TARGET_HWND.store(0, Ordering::SeqCst);
    }
}

unsafe extern "system" fn low_level_mouse_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 && !HOOK_SUPPRESSED.load(Ordering::Relaxed) {
        let msg = wparam.0 as u32;
        if matches!(
            msg,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN
        ) {
            let target = HOOK_TARGET_HWND.load(Ordering::Relaxed);
            if target != 0 && lparam.0 != 0 {
                let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
                let _ = PostMessageW(
                    HWND(target as *mut std::ffi::c_void),
                    WM_OUTSIDE_CLICK,
                    WPARAM(info.pt.x as isize as usize),
                    LPARAM(info.pt.y as isize),
                );
            }
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

const CF_UNICODETEXT: u32 = 13;

pub fn copy_text_to_clipboard(hwnd: HWND, text: &str) -> Result<(), String> {
    let wide = to_wide_null(text);
    let byte_len = wide.len() * size_of::<u16>();

    unsafe {
        OpenClipboard(hwnd).map_err(|e| format!("OpenClipboard failed: {e}"))?;
        let res = (|| -> Result<(), String> {
            EmptyClipboard().map_err(|e| format!("EmptyClipboard failed: {e}"))?;
            let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len)
                .map_err(|e| format!("GlobalAlloc failed: {e}"))?;
            let ptr = GlobalLock(hmem) as *mut u16;
            if ptr.is_null() {
                let _ = GlobalFree(hmem);
                return Err("GlobalLock returned null".into());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
            let _ = GlobalUnlock(hmem);

            if let Err(err) = SetClipboardData(CF_UNICODETEXT, HANDLE(hmem.0)) {
                let _ = GlobalFree(hmem);
                return Err(format!("SetClipboardData failed: {err}"));
            }
            Ok(())
        })();
        let _ = CloseClipboard();
        res
    }
}

pub fn open_path_or_url(hwnd: HWND, target: &str) -> Result<(), String> {
    let wide_target = to_wide_null(target);
    let ret = unsafe {
        ShellExecuteW(
            hwnd,
            w!("open"),
            PCWSTR(wide_target.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (ret.0 as isize) > 32 {
        Ok(())
    } else {
        Err(format!(
            "ShellExecuteW failed with code {} for '{}'",
            ret.0 as isize, target
        ))
    }
}

pub fn enable_per_monitor_dpi() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// Returns `true` when `GetConsoleProcessList` indicates this process is the sole owner of a
/// standalone console window (e.g. double-clicking the executable in Explorer).
pub fn should_detach_console(attached_process_count: u32) -> bool {
    attached_process_count == 1
}

/// Hides the console window via `FreeConsole()` when launched standalone (double-click),
/// while preserving normal terminal/script output when sharing a parent console (`count >= 2`).
pub fn detach_standalone_console() -> bool {
    unsafe {
        let mut pids = [0u32; 2];
        let count = GetConsoleProcessList(&mut pids);
        if should_detach_console(count) {
            FreeConsole().is_ok()
        } else {
            false
        }
    }
}

/// Encodes `ThemePalette::surface`, `window_opacity`, and `blur_amount` into `AABBGGRR` format
/// for `SetWindowCompositionAttribute`'s `AccentPolicy::gradient_color`.
pub fn encode_accent_gradient_color(
    surface: Rgba,
    window_opacity: f32,
    blur_amount: f32,
) -> u32 {
    let op = UiPreferences::clamp_window_opacity(window_opacity);
    let b = UiPreferences::clamp_backdrop_blur(blur_amount);
    let a = ((op * b * 96.0).round() as u32).clamp(0, 255);
    let r = ((surface.r * 255.0).round() as u32).clamp(0, 255);
    let g = ((surface.g * 255.0).round() as u32).clamp(0, 255);
    let bl = ((surface.b * 255.0).round() as u32).clamp(0, 255);
    (a << 24) | (bl << 16) | (g << 8) | r
}

#[repr(C)]
struct AccentPolicy {
    accent_state: u32,
    accent_flags: u32,
    gradient_color: u32,
    animation_id: u32,
}

#[repr(C)]
struct WindowCompositionAttribData {
    attrib: u32,
    pv_data: *mut std::ffi::c_void,
    cb_data: usize,
}

const WCA_ACCENT_POLICY: u32 = 19;
const ACCENT_DISABLED: u32 = 0;
const ACCENT_ENABLE_BLURBEHIND: u32 = 3;

type SetWindowCompositionAttributeFn =
    unsafe extern "system" fn(HWND, *mut WindowCompositionAttribData) -> BOOL;

/// Applies (or disables) real Windows DWM backdrop blur behind `hwnd`.
///
/// Uses `ACCENT_ENABLE_BLURBEHIND` (`3`) rather than `ACCENT_ENABLE_ACRYLICBLURBEHIND` (`4`)
/// because Acrylic injects an opaque luminosity layer on `UpdateLayeredWindow` (`WS_EX_LAYERED`)
/// surfaces that overrides low `window_opacity` values. `ACCENT_ENABLE_BLURBEHIND` performs pure
/// native DWM Gaussian blur while letting our Direct2D premultiplied per-pixel alpha control
/// translucency cleanly from 45% to 100%, with graceful fallback to `DwmEnableBlurBehindWindow`.
pub fn apply_window_backdrop_blur(
    hwnd: HWND,
    enabled: bool,
    window_opacity: f32,
    blur_amount: f32,
    palette: ThemePalette,
) {
    let active = enabled && blur_amount > 0.01;
    let _gradient_hint = encode_accent_gradient_color(palette.surface, window_opacity, blur_amount);
    unsafe {
        // Clip DWM backdrop to rounded corners on Windows 11 (harmlessly ignored on Windows 10)
        let corner_pref: DWM_WINDOW_CORNER_PREFERENCE = if active {
            DWMWCP_ROUND
        } else {
            DWMWCP_DEFAULT
        };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner_pref as *const _ as *const std::ffi::c_void,
            size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );

        let mut policy = if active {
            AccentPolicy {
                accent_state: ACCENT_ENABLE_BLURBEHIND,
                accent_flags: 0,
                gradient_color: 0,
                animation_id: 0,
            }
        } else {
            AccentPolicy {
                accent_state: ACCENT_DISABLED,
                accent_flags: 0,
                gradient_color: 0,
                animation_id: 0,
            }
        };

        let mut wca_ok = false;
        if let Ok(user32) = GetModuleHandleW(w!("user32.dll")) {
            if let Some(proc_addr) = GetProcAddress(user32, s!("SetWindowCompositionAttribute")) {
                let func: SetWindowCompositionAttributeFn = std::mem::transmute(proc_addr);
                let mut data = WindowCompositionAttribData {
                    attrib: WCA_ACCENT_POLICY,
                    pv_data: &mut policy as *mut AccentPolicy as *mut std::ffi::c_void,
                    cb_data: size_of::<AccentPolicy>(),
                };
                wca_ok = func(hwnd, &mut data).as_bool();
            }
        }

        // Graceful fallback to DwmEnableBlurBehindWindow if WCA is unavailable or rejected
        if !wca_ok {
            let bb = DWM_BLURBEHIND {
                dwFlags: DWM_BB_ENABLE,
                fEnable: BOOL(if active { 1 } else { 0 }),
                ..Default::default()
            };
            let _ = DwmEnableBlurBehindWindow(hwnd, &bb);
        }
    }
}

/// Queries Windows accessibility preference `SPI_GETCLIENTAREAANIMATION`.
/// Returns `true` when the OS requests reduced / disabled client-area animations.
pub fn is_system_reduced_motion() -> bool {
    unsafe {
        let mut enabled: BOOL = BOOL(1);
        let ok = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut enabled as *mut BOOL as *mut std::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        if ok.is_ok() {
            !enabled.as_bool()
        } else {
            false
        }
    }
}

/// Clamps a queried display refresh rate to `[60, 240]` Hz, falling back to `60` Hz for
/// invalid / default (`0` or `1`) values reported by virtual or remote adapters.
pub fn clamp_refresh_rate_hz(raw_hz: u32) -> u32 {
    if raw_hz <= 1 {
        MIN_REFRESH_RATE_HZ
    } else {
        raw_hz.clamp(MIN_REFRESH_RATE_HZ, MAX_REFRESH_RATE_HZ)
    }
}

/// Computes the rounded target frame interval in microseconds for a given monitor refresh rate.
pub fn frame_interval_us_for_hz(hz: u32) -> u64 {
    let clamped = clamp_refresh_rate_hz(hz) as u64;
    (1_000_000 + clamped / 2) / clamped
}

/// Queries the native refresh rate (Hz) of the monitor hosting `hwnd` via `EnumDisplaySettingsW`,
/// falling back to `DwmGetCompositionTimingInfo` and clamping within `60..=240` Hz.
pub fn monitor_refresh_rate_hz_for_window(hwnd: HWND) -> u32 {
    unsafe {
        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(hmon, &mut info.monitorInfo).as_bool() {
            let mut devmode = DEVMODEW {
                dmSize: size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            if EnumDisplaySettingsW(
                PCWSTR(info.szDevice.as_ptr()),
                ENUM_CURRENT_SETTINGS,
                &mut devmode,
            )
            .as_bool()
                && devmode.dmDisplayFrequency > 1
            {
                return clamp_refresh_rate_hz(devmode.dmDisplayFrequency);
            }
        }

        let mut timing = DWM_TIMING_INFO {
            cbSize: size_of::<DWM_TIMING_INFO>() as u32,
            ..Default::default()
        };
        if DwmGetCompositionTimingInfo(HWND::default(), &mut timing).is_ok()
            && timing.rateRefresh.uiDenominator > 0
            && timing.rateRefresh.uiNumerator > 0
        {
            let hz = ((timing.rateRefresh.uiNumerator as f64
                / timing.rateRefresh.uiDenominator as f64)
                .round() as u32)
                .max(1);
            return clamp_refresh_rate_hz(hz);
        }
    }
    MIN_REFRESH_RATE_HZ
}

/// High-resolution monotonic delta-time clock backed by Win32 `QueryPerformanceCounter`.
#[derive(Debug, Clone, Copy)]
pub struct QpcClock {
    freq: i64,
    last: i64,
}

impl QpcClock {
    pub fn new() -> Self {
        let mut freq = 0i64;
        let mut now = 0i64;
        unsafe {
            let _ = QueryPerformanceFrequency(&mut freq);
            let _ = QueryPerformanceCounter(&mut now);
        }
        Self {
            freq: freq.max(1),
            last: now,
        }
    }

    pub fn reset(&mut self) {
        let mut now = 0i64;
        unsafe {
            let _ = QueryPerformanceCounter(&mut now);
        }
        self.last = now;
    }

    /// Returns elapsed seconds since the previous `reset()` / `tick_secs()`, clamped to `0..=0.1s`.
    pub fn tick_secs(&mut self) -> f32 {
        let mut now = 0i64;
        unsafe {
            let _ = QueryPerformanceCounter(&mut now);
        }
        let delta = (now - self.last).max(0);
        self.last = now;
        (delta as f64 / self.freq as f64).clamp(0.0, 0.1) as f32
    }
}

struct HighResTimerPeriod(bool);

impl HighResTimerPeriod {
    fn acquire() -> Self {
        let ok = unsafe { timeBeginPeriod(1) == 0 };
        Self(ok)
    }
}

impl Drop for HighResTimerPeriod {
    fn drop(&mut self) {
        if self.0 {
            unsafe {
                let _ = timeEndPeriod(1);
            }
            self.0 = false;
        }
    }
}

struct PacerState {
    active: bool,
    shutdown: bool,
}

struct FramePacerShared {
    state: Mutex<PacerState>,
    condvar: Condvar,
    interval_us: AtomicU64,
    frame_pending: AtomicBool,
}

/// Adaptive high-refresh-rate on-demand animation frame driver (60–240Hz).
///
/// - When idle (`set_active(false)`), the worker thread parks on a kernel `Condvar` and releases
///   `timeEndPeriod(1)` immediately -> **0% idle CPU**.
/// - While active (`set_active(true)`), acquires `timeBeginPeriod(1)` and paces frames via
///   `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION` + `QueryPerformanceCounter`, coalescing `WM_ANIM_FRAME`
///   via `frame_pending` so the Win32 message queue is never flooded.
pub struct FramePacer {
    shared: Arc<FramePacerShared>,
    handle: Option<JoinHandle<()>>,
}

impl FramePacer {
    pub fn new(hwnd: HWND, initial_hz: u32) -> Self {
        let shared = Arc::new(FramePacerShared {
            state: Mutex::new(PacerState {
                active: false,
                shutdown: false,
            }),
            condvar: Condvar::new(),
            interval_us: AtomicU64::new(frame_interval_us_for_hz(initial_hz)),
            frame_pending: AtomicBool::new(false),
        });
        let thread_shared = Arc::clone(&shared);
        let hwnd_raw = hwnd.0 as usize;

        let handle = thread::Builder::new()
            .name("seedline-frame-pacer".into())
            .spawn(move || frame_pacer_loop(hwnd_raw, thread_shared))
            .ok();

        Self { shared, handle }
    }

    pub fn set_refresh_rate_hz(&self, hz: u32) {
        self.shared
            .interval_us
            .store(frame_interval_us_for_hz(hz), Ordering::Relaxed);
    }

    pub fn set_active(&self, active: bool) {
        let mut guard = self
            .shared
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if guard.active != active {
            guard.active = active;
            if !active {
                self.shared.frame_pending.store(false, Ordering::Release);
            }
            self.shared.condvar.notify_one();
        }
    }

    pub fn mark_frame_consumed(&self) {
        self.shared.frame_pending.store(false, Ordering::Release);
    }
}

impl Drop for FramePacer {
    fn drop(&mut self) {
        {
            let mut guard = self
                .shared
                .state
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            guard.active = false;
            guard.shutdown = true;
            self.shared.condvar.notify_all();
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn frame_pacer_loop(hwnd_raw: usize, shared: Arc<FramePacerShared>) {
    let mut freq = 0i64;
    unsafe {
        let _ = QueryPerformanceFrequency(&mut freq);
    }
    let freq = freq.max(1);

    loop {
        {
            let mut guard = shared.state.lock().unwrap_or_else(|e| e.into_inner());
            while !guard.active && !guard.shutdown {
                guard = shared.condvar.wait(guard).unwrap_or_else(|e| e.into_inner());
            }
            if guard.shutdown {
                return;
            }
        }

        // Acquire 1ms timer resolution strictly while animating; released on scope exit.
        let _period_guard = HighResTimerPeriod::acquire();
        let timer = unsafe {
            CreateWaitableTimerExW(
                None,
                PCWSTR::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )
            .or_else(|_| CreateWaitableTimerW(None, true, PCWSTR::null()))
            .ok()
        };

        let mut next_qpc = 0i64;
        unsafe {
            let _ = QueryPerformanceCounter(&mut next_qpc);
        }

        loop {
            {
                let guard = shared.state.lock().unwrap_or_else(|e| e.into_inner());
                if !guard.active || guard.shutdown {
                    break;
                }
            }

            let interval_us = shared.interval_us.load(Ordering::Relaxed).max(4_000);
            let interval_ticks = ((freq as i128 * interval_us as i128) / 1_000_000) as i64;
            let interval_ticks = interval_ticks.max(1);

            let mut now_qpc = 0i64;
            unsafe {
                let _ = QueryPerformanceCounter(&mut now_qpc);
            }
            next_qpc += interval_ticks;
            if next_qpc + interval_ticks * 2 < now_qpc {
                next_qpc = now_qpc + interval_ticks;
            }
            let remaining_ticks = (next_qpc - now_qpc).max(0);
            let remaining_100ns =
                ((remaining_ticks as i128 * 10_000_000) / freq as i128).max(5_000) as i64;

            if let Some(h_timer) = timer {
                let due_time = -remaining_100ns;
                unsafe {
                    if SetWaitableTimer(h_timer, &due_time, 0, None, None, false).is_ok() {
                        let _ = WaitForSingleObject(h_timer, INFINITE);
                    } else {
                        thread::sleep(std::time::Duration::from_micros(interval_us));
                    }
                }
            } else {
                thread::sleep(std::time::Duration::from_micros(interval_us));
            }

            {
                let guard = shared.state.lock().unwrap_or_else(|e| e.into_inner());
                if !guard.active || guard.shutdown {
                    break;
                }
            }

            if !shared.frame_pending.swap(true, Ordering::AcqRel) {
                unsafe {
                    if PostMessageW(
                        HWND(hwnd_raw as *mut std::ffi::c_void),
                        WM_ANIM_FRAME,
                        WPARAM(0),
                        LPARAM(0),
                    )
                    .is_err()
                    {
                        shared.frame_pending.store(false, Ordering::Release);
                    }
                }
            }
        }

        if let Some(h_timer) = timer {
            unsafe {
                let _ = CloseHandle(h_timer);
            }
        }
    }
}

pub fn window_dpi_scale(hwnd: HWND) -> f32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 {
        1.0
    } else {
        dpi as f32 / 96.0
    }
}

pub fn monitor_work_area_for_window(hwnd: HWND) -> PixelRect {
    unsafe {
        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        monitor_work_area(hmon)
    }
}

pub fn monitor_work_area_for_point(x: i32, y: i32) -> PixelRect {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        monitor_work_area(hmon)
    }
}

unsafe fn monitor_work_area(
    hmon: windows::Win32::Graphics::Gdi::HMONITOR,
) -> PixelRect {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(hmon, &mut info).as_bool() {
        let r = info.rcWork;
        PixelRect::new(r.left, r.top, r.right, r.bottom)
    } else {
        PixelRect::new(0, 0, 1920, 1040)
    }
}

/// Returns `true` when another application or game is running fullscreen on the active monitor.
pub fn is_fullscreen_app_active(own_hwnds: &[HWND]) -> bool {
    unsafe {
        if let Ok(state) = SHQueryUserNotificationState() {
            if state == QUNS_RUNNING_D3D_FULL_SCREEN
                || state == QUNS_PRESENTATION_MODE
                || state == QUNS_BUSY
            {
                return true;
            }
        }

        let fg = GetForegroundWindow();
        if fg.0.is_null() || own_hwnds.contains(&fg) {
            return false;
        }

        let mut class_buf = [0u16; 64];
        let len = GetClassNameW(fg, &mut class_buf);
        if len > 0 {
            let class_name = String::from_utf16_lossy(&class_buf[..len as usize]);
            if matches!(
                class_name.as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            ) {
                return false;
            }
        }

        let mut fg_rect = RECT::default();
        if GetWindowRect(fg, &mut fg_rect).is_err() {
            return false;
        }

        let hmon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(hmon, &mut info).as_bool() {
            return false;
        }

        let mon = info.rcMonitor;
        fg_rect.left <= mon.left
            && fg_rect.top <= mon.top
            && fg_rect.right >= mon.right
            && fg_rect.bottom >= mon.bottom
    }
}

pub fn is_autostart_enabled() -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_REG_KEY, 0, KEY_QUERY_VALUE, &mut hkey)
            != ERROR_SUCCESS
        {
            return false;
        }
        let exists =
            RegQueryValueExW(hkey, RUN_VALUE_NAME, None, None, None, None) == ERROR_SUCCESS;
        let _ = RegCloseKey(hkey);
        exists
    }
}

pub fn set_autostart_enabled(enabled: bool) -> Result<(), String> {
    unsafe {
        let mut hkey = HKEY::default();
        let open_err =
            RegOpenKeyExW(HKEY_CURRENT_USER, RUN_REG_KEY, 0, KEY_SET_VALUE, &mut hkey);
        if open_err != ERROR_SUCCESS {
            return Err(format!("failed to open HKCU Run registry key: {open_err:?}"));
        }

        let result = if enabled {
            let exe = env::current_exe()
                .map_err(|e| format!("failed to locate seedline executable: {e}"))?;
            let command = format!("\"{}\" ui", exe.display());
            let wide = to_wide_null(&command);
            let bytes = std::slice::from_raw_parts(
                wide.as_ptr() as *const u8,
                wide.len() * size_of::<u16>(),
            );
            let err = RegSetValueExW(hkey, RUN_VALUE_NAME, 0, REG_SZ, Some(bytes));
            if err == ERROR_SUCCESS {
                Ok(())
            } else {
                Err(format!("failed to write autostart value: {err:?}"))
            }
        } else {
            let err = RegDeleteValueW(hkey, RUN_VALUE_NAME);
            // Deleting a non-existent value is fine.
            if err == ERROR_SUCCESS || err.0 == 2 {
                Ok(())
            } else {
                Err(format!("failed to remove autostart value: {err:?}"))
            }
        };

        let _ = RegCloseKey(hkey);
        result
    }
}

pub struct TrayIcon {
    hwnd: HWND,
    icon: HICON,
    added: bool,
}

impl TrayIcon {
    pub fn new(hwnd: HWND) -> Result<Self, String> {
        let icon = create_four_leaf_tray_icon()?;
        let mut nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAY_ICON,
            hIcon: icon,
            ..Default::default()
        };

        let tip = to_wide_null("SeedLine — 项目生命线");
        let copy_len = tip.len().min(nid.szTip.len());
        nid.szTip[..copy_len].copy_from_slice(&tip[..copy_len]);

        let added = unsafe { Shell_NotifyIconW(NIM_ADD, &nid).as_bool() };
        Ok(Self { hwnd, icon, added })
    }

    pub fn show_context_menu(&self, expanded: bool, prefs: &UiPreferences) {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return;
            };
            let Ok(dock_submenu) = CreatePopupMenu() else {
                let _ = DestroyMenu(menu);
                return;
            };

            let toggle_label = if expanded {
                w!("收起抽屉")
            } else {
                w!("展开抽屉")
            };
            let _ = AppendMenuW(menu, MF_STRING, CMD_TOGGLE_DRAWER, toggle_label);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

            let light_flags = MF_STRING
                | if prefs.theme_mode == ThemeMode::Light {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                };
            let dark_flags = MF_STRING
                | if prefs.theme_mode == ThemeMode::Dark {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                };
            let _ = AppendMenuW(menu, light_flags, CMD_THEME_LIGHT, w!("主题：白草净善"));
            let _ = AppendMenuW(menu, dark_flags, CMD_THEME_DARK, w!("主题：幽林夜梦"));

            let dock_items = [
                (DockEdge::Left, CMD_DOCK_LEFT, w!("屏幕左侧")),
                (DockEdge::Right, CMD_DOCK_RIGHT, w!("屏幕右侧")),
                (DockEdge::Top, CMD_DOCK_TOP, w!("屏幕顶部")),
                (DockEdge::Bottom, CMD_DOCK_BOTTOM, w!("屏幕底部")),
            ];
            for (edge, cmd, label) in dock_items {
                let flags = MF_STRING
                    | if prefs.dock_edge == edge {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    };
                let _ = AppendMenuW(dock_submenu, flags, cmd, label);
            }
            let _ = AppendMenuW(
                menu,
                MF_POPUP,
                dock_submenu.0 as usize,
                w!("停靠边缘"),
            );
            let _ = AppendMenuW(menu, MF_STRING, CMD_OPEN_SETTINGS, w!("外观设置..."));

            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

            let motion_flags = MF_STRING
                | if prefs.reduced_motion {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                };
            let _ = AppendMenuW(
                menu,
                motion_flags,
                CMD_TOGGLE_REDUCED_MOTION,
                w!("减弱动画"),
            );

            let autostart_flags = MF_STRING
                | if prefs.autostart {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                };
            let _ = AppendMenuW(
                menu,
                autostart_flags,
                CMD_TOGGLE_AUTOSTART,
                w!("开机自启"),
            );

            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, CMD_EXIT, w!("退出 SeedLine"));

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                None,
            );

            // DestroyMenu also frees attached submenus.
            let _ = DestroyMenu(menu);
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        unsafe {
            if self.added {
                let nid = NOTIFYICONDATAW {
                    cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: self.hwnd,
                    uID: TRAY_ICON_ID,
                    ..Default::default()
                };
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            if !self.icon.is_invalid() {
                let _ = DestroyIcon(self.icon);
            }
        }
    }
}

/// Programmatically builds a crisp 32x32 Sumeru Four-Leaf Sigil tray icon (zero external assets).
fn create_four_leaf_tray_icon() -> Result<HICON, String> {
    const SIZE: i32 = 32;
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIZE,
            biHeight: -SIZE,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    unsafe {
        let screen_dc = GetDC(HWND::default());
        let mut bits: *mut std::ffi::c_void = null_mut();
        let color_bmp: HBITMAP = CreateDIBSection(
            screen_dc,
            &bmi,
            DIB_RGB_COLORS,
            &mut bits,
            None,
            0,
        )
        .map_err(|e| format!("CreateDIBSection failed: {e}"))?;
        let _ = ReleaseDC(HWND::default(), screen_dc);

        if bits.is_null() {
            let _ = DeleteObject(color_bmp);
            return Err("CreateDIBSection returned null pixel buffer".into());
        }

        let pixels =
            std::slice::from_raw_parts_mut(bits as *mut u8, (SIZE * SIZE * 4) as usize);

        let center = (SIZE as f32 - 1.0) * 0.5;
        for y in 0..SIZE {
            for x in 0..SIZE {
                let dx = x as f32 - center;
                let dy = y as f32 - center;
                let dist = (dx * dx + dy * dy).sqrt();
                let adx = dx.abs();
                let ady = dy.abs();

                let idx = ((y * SIZE + x) * 4) as usize;
                let (r, g, b, a): (u8, u8, u8, u8) = if dist > 15.2 {
                    (0, 0, 0, 0)
                } else if dist > 13.3 {
                    // Sumeru antique gold rim (#C4AE6A)
                    (0xC4, 0xAE, 0x6A, 255)
                } else {
                    // Four-leaf star (astroid-like geometric sigil)
                    let star_metric = (adx / 10.5).powf(0.62) + (ady / 10.5).powf(0.62);
                    if dist < 2.2 {
                        // Central antique gold dot
                        (0xD6, 0xC2, 0x85, 255)
                    } else if star_metric <= 1.02 {
                        // Dendro emerald leaf (#5FA838)
                        (0x5F, 0xA8, 0x38, 255)
                    } else {
                        // Warm porcelain ivory disc (#FCFDF8)
                        (0xFC, 0xFD, 0xF8, 255)
                    }
                };

                // BGRA premultiplied
                pixels[idx] = b;
                pixels[idx + 1] = g;
                pixels[idx + 2] = r;
                pixels[idx + 3] = a;
            }
        }

        let mask_bmp = CreateBitmap(SIZE, SIZE, 1, 1, None);
        let icon_info = ICONINFO {
            fIcon: BOOL(1),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask_bmp,
            hbmColor: color_bmp,
        };
        let icon = CreateIconIndirect(&icon_info)
            .map_err(|e| format!("CreateIconIndirect failed: {e}"))?;

        let _ = DeleteObject(color_bmp);
        let _ = DeleteObject(mask_bmp);
        let _ = HDC::default();

        Ok(icon)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        clamp_refresh_rate_hz, encode_accent_gradient_color, frame_interval_us_for_hz,
        should_detach_console, MAX_REFRESH_RATE_HZ, MIN_REFRESH_RATE_HZ,
    };
    use crate::theme::ThemePalette;

    #[test]
    fn detach_console_only_for_standalone_single_process_console() {
        assert!(!should_detach_console(0));
        assert!(should_detach_console(1));
        assert!(!should_detach_console(2));
        assert!(!should_detach_console(5));
    }

    #[test]
    fn refresh_rate_clamping_and_frame_intervals_cover_60_to_240hz() {
        // Fallback and lower clamping
        assert_eq!(clamp_refresh_rate_hz(0), MIN_REFRESH_RATE_HZ);
        assert_eq!(clamp_refresh_rate_hz(1), MIN_REFRESH_RATE_HZ);
        assert_eq!(clamp_refresh_rate_hz(30), MIN_REFRESH_RATE_HZ);
        // Native high-refresh monitors preserved accurately
        assert_eq!(clamp_refresh_rate_hz(60), 60);
        assert_eq!(clamp_refresh_rate_hz(120), 120);
        assert_eq!(clamp_refresh_rate_hz(144), 144);
        assert_eq!(clamp_refresh_rate_hz(165), 165);
        assert_eq!(clamp_refresh_rate_hz(240), 240);
        // Upper clamping
        assert_eq!(clamp_refresh_rate_hz(360), MAX_REFRESH_RATE_HZ);

        // Microsecond intervals strictly decrease for higher refresh rates
        let us_60 = frame_interval_us_for_hz(60);
        let us_120 = frame_interval_us_for_hz(120);
        let us_144 = frame_interval_us_for_hz(144);
        let us_240 = frame_interval_us_for_hz(240);
        assert_eq!(us_60, 16_667);
        assert_eq!(us_120, 8_333);
        assert_eq!(us_144, 6_944);
        assert_eq!(us_240, 4_167);
        assert!(us_60 > us_120 && us_120 > us_144 && us_144 > us_240);
        assert_eq!(frame_interval_us_for_hz(0), us_60);
        assert_eq!(frame_interval_us_for_hz(500), us_240);
    }

    #[test]
    fn accent_gradient_color_encodes_aabbggrr_with_monotonic_alpha() {
        let low = encode_accent_gradient_color(ThemePalette::LIGHT.surface, 0.45, 0.42);
        let high_op = encode_accent_gradient_color(ThemePalette::LIGHT.surface, 1.0, 0.42);
        let high_blur = encode_accent_gradient_color(ThemePalette::LIGHT.surface, 1.0, 1.0);
        let low_a = (low >> 24) & 0xFF;
        let high_op_a = (high_op >> 24) & 0xFF;
        let high_blur_a = (high_blur >> 24) & 0xFF;
        assert!(high_op_a > low_a);
        assert!(high_blur_a > high_op_a);
        // Low byte is Red channel of #FCFDF8 (0xFC)
        assert_eq!(low & 0xFF, 0xFC);
        assert_eq!((low >> 8) & 0xFF, 0xFD);
        assert_eq!((low >> 16) & 0xFF, 0xF8);
    }
}
