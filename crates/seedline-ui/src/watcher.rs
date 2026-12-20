use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::thread::{self, JoinHandle};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::Storage::FileSystem::{
    FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
    FILE_NOTIFY_CHANGE_CREATION, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
    FILE_NOTIFY_CHANGE_SIZE,
};
use windows::Win32::System::Threading::{
    CreateEventW, SetEvent, WaitForMultipleObjects, INFINITE,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use crate::system::to_wide_null;

pub const WM_DATA_CHANGED: u32 = WM_APP + 102;

/// Maximum directory handles watched simultaneously (Windows `MAXIMUM_WAIT_OBJECTS` is 64;
/// slot 0 is reserved for the wake/shutdown event).
const MAX_WATCH_DIRS: usize = 62;

/// Event-driven Windows directory watcher (`FindFirstChangeNotificationW` + `WaitForMultipleObjects`).
///
/// Consumes 0% CPU while idle because the background thread blocks in the kernel until either
/// a watched directory (`registry.json` parent or `.project-log`) changes or `update_paths` /
/// `Drop` signals the wake event.
pub struct FileWatcher {
    stop_flag: Arc<AtomicBool>,
    watched_dirs: Arc<Mutex<Vec<PathBuf>>>,
    wake_event_raw: usize,
    handle: Option<JoinHandle<()>>,
}

impl FileWatcher {
    pub fn start(target_hwnd: HWND, initial_dirs: Vec<PathBuf>) -> Result<Self, String> {
        let wake_event = unsafe {
            CreateEventW(None, false, false, PCWSTR::null())
                .map_err(|e| format!("CreateEventW failed: {e}"))?
        };
        let wake_raw = wake_event.0 as usize;
        let hwnd_raw = target_hwnd.0 as usize;

        let stop_flag = Arc::new(AtomicBool::new(false));
        let watched_dirs = Arc::new(Mutex::new(dedup_existing_dirs(initial_dirs)));

        let thread_stop = Arc::clone(&stop_flag);
        let thread_dirs = Arc::clone(&watched_dirs);

        let handle = thread::Builder::new()
            .name("seedline-file-watcher".into())
            .spawn(move || {
                watcher_loop(hwnd_raw, wake_raw, thread_stop, thread_dirs);
            })
            .map_err(|e| {
                unsafe {
                    let _ = CloseHandle(wake_event);
                }
                format!("failed to spawn watcher thread: {e}")
            })?;

        Ok(Self {
            stop_flag,
            watched_dirs,
            wake_event_raw: wake_raw,
            handle: Some(handle),
        })
    }

    pub fn update_dirs(&self, dirs: Vec<PathBuf>) {
        let deduped = dedup_existing_dirs(dirs);
        let changed = {
            let mut guard = self.watched_dirs.lock().unwrap();
            if *guard != deduped {
                *guard = deduped;
                true
            } else {
                false
            }
        };
        if changed {
            self.signal_wake();
        }
    }

    fn signal_wake(&self) {
        unsafe {
            let _ = SetEvent(HANDLE(self.wake_event_raw as *mut std::ffi::c_void));
        }
    }
}

impl Drop for FileWatcher {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        self.signal_wake();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        unsafe {
            let _ = CloseHandle(HANDLE(self.wake_event_raw as *mut std::ffi::c_void));
        }
    }
}

fn dedup_existing_dirs(dirs: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for dir in dirs {
        if dir.is_dir() {
            let key = dir.to_string_lossy().to_ascii_lowercase();
            if seen.insert(key) {
                out.push(dir);
                if out.len() >= MAX_WATCH_DIRS {
                    break;
                }
            }
        }
    }
    out
}

fn watcher_loop(
    hwnd_raw: usize,
    wake_raw: usize,
    stop_flag: Arc<AtomicBool>,
    watched_dirs: Arc<Mutex<Vec<PathBuf>>>,
) {
    let wake_handle = HANDLE(wake_raw as *mut std::ffi::c_void);
    let target_hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
    let flags = FILE_NOTIFY_CHANGE_FILE_NAME
        | FILE_NOTIFY_CHANGE_LAST_WRITE
        | FILE_NOTIFY_CHANGE_SIZE
        | FILE_NOTIFY_CHANGE_CREATION;

    while !stop_flag.load(Ordering::SeqCst) {
        let dirs = watched_dirs.lock().unwrap().clone();
        let mut handles: Vec<HANDLE> = Vec::with_capacity(dirs.len() + 1);
        handles.push(wake_handle);

        for dir in &dirs {
            let wide = to_wide_null(&dir.to_string_lossy());
            let res = unsafe { FindFirstChangeNotificationW(PCWSTR(wide.as_ptr()), false, flags) };
            if let Ok(h) = res {
                if !h.is_invalid() {
                    handles.push(h);
                }
            }
        }

        loop {
            if stop_flag.load(Ordering::SeqCst) {
                break;
            }
            let wait_res = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
            if stop_flag.load(Ordering::SeqCst) {
                break;
            }

            let base = WAIT_OBJECT_0.0;
            if wait_res.0 == base {
                // Wake event signaled: rebuild watch handles for updated directory set.
                break;
            }

            let idx = wait_res.0.saturating_sub(base) as usize;
            if idx >= 1 && idx < handles.len() {
                unsafe {
                    let _ = PostMessageW(target_hwnd, WM_DATA_CHANGED, WPARAM(0), LPARAM(0));
                    if FindNextChangeNotification(handles[idx]).is_err() {
                        break;
                    }
                }
            } else {
                // Wait failed or abandoned handle: recreate watch set.
                break;
            }
        }

        for h in handles.into_iter().skip(1) {
            unsafe {
                let _ = FindCloseChangeNotification(h);
            }
        }
    }
}
