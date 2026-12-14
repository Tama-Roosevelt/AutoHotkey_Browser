use core::mem::{size_of, zeroed};
use std::rc::Rc;

use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows_sys::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, CopyIcon, DestroyIcon, EnumWindows, GetClassLongPtrW, GetForegroundWindow,
    GetWindow, GetWindowLongW, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
    IsIconic, IsWindow, IsWindowVisible, SendMessageTimeoutW, SetForegroundWindow, ShowWindow,
    SwitchToThisWindow, GCLP_HICON, GCLP_HICONSM, GWL_EXSTYLE, GW_OWNER, HICON, ICON_BIG,
    ICON_SMALL, ICON_SMALL2, SMTO_ABORTIFHUNG, SW_RESTORE, WM_GETICON, WS_EX_APPWINDOW,
    WS_EX_TOOLWINDOW,
};

use crate::platform::foreground::query_window_process_info;
use crate::platform::to_wide_null;

#[derive(Debug)]
pub struct OwnedIcon(HICON);

impl OwnedIcon {
    pub fn raw(&self) -> HICON {
        self.0
    }
}

impl Drop for OwnedIcon {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` is an owned icon handle (`CopyIcon` or `SHGetFileInfoW`) freed once.
            unsafe { DestroyIcon(self.0) };
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppWindow {
    pub hwnd: isize,
    pub process_name: String,
    pub title: String,
    pub icon: Option<Rc<OwnedIcon>>,
}

#[derive(Debug, Default)]
pub struct MruTracker {
    order: Vec<isize>,
}

impl MruTracker {
    pub fn record(&mut self, hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        self.order.retain(|&id| id != hwnd);
        self.order.insert(0, hwnd);
        if self.order.len() > 64 {
            self.order.truncate(64);
        }
    }

    pub fn snapshot(&self) -> Vec<isize> {
        self.order.clone()
    }
}

#[derive(Debug, Default)]
pub struct SwitchSession {
    windows: Vec<AppWindow>,
    selected: usize,
}

impl SwitchSession {
    pub fn is_active(&self) -> bool {
        !self.windows.is_empty()
    }

    pub fn begin(&mut self, windows: Vec<AppWindow>, reverse: bool) -> bool {
        if windows.is_empty() {
            self.clear();
            return false;
        }
        let len = windows.len();
        self.windows = windows;
        self.selected = if len == 1 {
            0
        } else if reverse {
            len - 1
        } else {
            1
        };
        true
    }

    pub fn step(&mut self, reverse: bool) {
        let len = self.windows.len();
        if len <= 1 {
            return;
        }
        self.selected = if reverse {
            (self.selected + len - 1) % len
        } else {
            (self.selected + 1) % len
        };
    }

    pub fn windows(&self) -> &[AppWindow] {
        &self.windows
    }

    pub fn selected_index(&self) -> usize {
        self.selected
    }

    pub fn selected_hwnd(&self) -> Option<isize> {
        self.windows.get(self.selected).map(|w| w.hwnd)
    }

    pub fn clear(&mut self) {
        self.windows.clear();
        self.selected = 0;
    }
}

pub fn current_foreground_hwnd() -> isize {
    // SAFETY: `GetForegroundWindow` takes no arguments and returns a handle or null.
    unsafe { GetForegroundWindow() as isize }
}

pub fn enumerate_app_windows(mru_order: &[isize]) -> Vec<AppWindow> {
    struct Collector {
        self_pid: u32,
        windows: Vec<AppWindow>,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let result = std::panic::catch_unwind(|| {
            if hwnd.is_null() || lparam == 0 {
                return 1;
            }
            // SAFETY: `lparam` points to the stack-local `Collector` alive for `EnumWindows`.
            let collector = unsafe { &mut *(lparam as *mut Collector) };
            if let Some(app_win) = inspect_candidate_window(hwnd, collector.self_pid) {
                collector.windows.push(app_win);
            }
            1
        });
        result.unwrap_or(1)
    }

    let mut collector = Collector {
        self_pid: std::process::id(),
        windows: Vec::new(),
    };

    // SAFETY: `collector` stays pinned on this stack frame for the full synchronous `EnumWindows` call.
    unsafe {
        EnumWindows(Some(enum_proc), (&raw mut collector) as LPARAM);
    }

    let fg = current_foreground_hwnd();
    sort_by_mru(&mut collector.windows, mru_order, fg);
    collector.windows
}

pub fn activate_window(hwnd_raw: isize) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = hwnd_raw as HWND;
    // SAFETY: Validating `hwnd` with `IsWindow` before restoring and activating it.
    unsafe {
        if IsWindow(hwnd) == 0 {
            return;
        }
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        SwitchToThisWindow(hwnd, 1);
        SetForegroundWindow(hwnd);
        BringWindowToTop(hwnd);
    }
}

fn inspect_candidate_window(hwnd: HWND, self_pid: u32) -> Option<AppWindow> {
    // SAFETY: `IsWindowVisible` safely checks visibility of `hwnd`.
    if unsafe { IsWindowVisible(hwnd) } == 0 {
        return None;
    }

    let mut pid: u32 = 0;
    // SAFETY: `pid` points to valid writable stack memory.
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == 0 || pid == self_pid {
        return None;
    }

    // SAFETY: Reading extended window style bits for Alt-Tab eligibility.
    let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
    if (ex_style & WS_EX_TOOLWINDOW) != 0 {
        return None;
    }

    // SAFETY: Checking window owner; owned windows are excluded unless marked `WS_EX_APPWINDOW`.
    let owner = unsafe { GetWindow(hwnd, GW_OWNER) };
    if !owner.is_null() && (ex_style & WS_EX_APPWINDOW) == 0 {
        return None;
    }

    if is_dwm_cloaked(hwnd) {
        return None;
    }

    let title = read_title(hwnd)?;
    if title == "Program Manager" {
        return None;
    }

    let (exe_path, process_name) = match query_window_process_info(hwnd) {
        Some((path, stem)) => (Some(path), stem),
        None => (None, "app".to_string()),
    };
    let icon = extract_window_icon(hwnd, exe_path.as_deref());

    Some(AppWindow {
        hwnd: hwnd as isize,
        process_name,
        title,
        icon,
    })
}

fn extract_window_icon(hwnd: HWND, exe_path: Option<&str>) -> Option<Rc<OwnedIcon>> {
    for icon_kind in [ICON_BIG, ICON_SMALL2, ICON_SMALL] {
        let mut result: usize = 0;
        // SAFETY: `SendMessageTimeoutW` avoids hanging if the target window is unresponsive.
        let ok = unsafe {
            SendMessageTimeoutW(
                hwnd,
                WM_GETICON,
                icon_kind as usize,
                0,
                SMTO_ABORTIFHUNG,
                25,
                &mut result,
            )
        };
        if ok != 0 && result != 0 {
            if let Some(owned) = copy_owned_icon(result as HICON) {
                return Some(owned);
            }
        }
    }

    for class_idx in [GCLP_HICON, GCLP_HICONSM] {
        // SAFETY: Reading class icon handle for a live window.
        let raw = unsafe { GetClassLongPtrW(hwnd, class_idx) };
        if raw != 0 {
            if let Some(owned) = copy_owned_icon(raw as HICON) {
                return Some(owned);
            }
        }
    }

    let path = exe_path?;
    let wide = to_wide_null(path);
    // SAFETY: `SHFILEINFOW` is C POD zero-initializable.
    let mut shfi: SHFILEINFOW = unsafe { zeroed() };
    // SAFETY: `SHGetFileInfoW` returns an owned `hIcon` when `SHGFI_ICON` succeeds.
    let ok = unsafe {
        SHGetFileInfoW(
            wide.as_ptr(),
            0,
            &mut shfi,
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if ok != 0 && !shfi.hIcon.is_null() {
        Some(Rc::new(OwnedIcon(shfi.hIcon)))
    } else {
        None
    }
}

fn copy_owned_icon(borrowed: HICON) -> Option<Rc<OwnedIcon>> {
    if borrowed.is_null() {
        return None;
    }
    // SAFETY: `CopyIcon` duplicates a borrowed `HICON` so `OwnedIcon::drop` can destroy it safely.
    let copied = unsafe { CopyIcon(borrowed) };
    if copied.is_null() {
        None
    } else {
        Some(Rc::new(OwnedIcon(copied)))
    }
}

fn is_dwm_cloaked(hwnd: HWND) -> bool {
    let mut cloaked: u32 = 0;
    // SAFETY: `cloaked` is a valid 4-byte output buffer matching `DWMWA_CLOAKED`.
    let hr = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as u32,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        )
    };
    hr >= 0 && cloaked != 0
}

fn read_title(hwnd: HWND) -> Option<String> {
    // SAFETY: Querying title length of a live window handle.
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return None;
    }
    let mut buf = vec![0u16; (len as usize) + 1];
    // SAFETY: `buf` has capacity `len + 1` writable UTF-16 units.
    let copied = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if copied <= 0 {
        return None;
    }
    let title = String::from_utf16_lossy(&buf[..copied as usize]);
    let trimmed = title.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

pub fn sort_by_mru(windows: &mut [AppWindow], mru_order: &[isize], foreground_hwnd: isize) {
    windows.sort_by_key(|w| {
        if w.hwnd == foreground_hwnd {
            (0usize, 0usize)
        } else if let Some(pos) = mru_order.iter().position(|&id| id == w.hwnd) {
            (1usize, pos)
        } else {
            (2usize, usize::MAX)
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_window(hwnd: isize, proc_name: &str) -> AppWindow {
        AppWindow {
            hwnd,
            process_name: proc_name.to_string(),
            title: format!("{proc_name} title"),
            icon: None,
        }
    }

    #[test]
    fn mru_puts_foreground_first_and_previous_app_second() {
        let mut tracker = MruTracker::default();
        tracker.record(10);
        tracker.record(20);
        tracker.record(30);

        let mut windows = vec![
            sample_window(40, "explorer"),
            sample_window(10, "wt"),
            sample_window(30, "firefox"),
            sample_window(20, "code"),
        ];

        sort_by_mru(&mut windows, &tracker.snapshot(), 30);
        let order: Vec<isize> = windows.iter().map(|w| w.hwnd).collect();
        assert_eq!(order, vec![30, 20, 10, 40]);
    }

    #[test]
    fn session_starts_on_previous_app_and_wraps_forward_and_backward() {
        let mut session = SwitchSession::default();
        let windows = vec![
            sample_window(30, "firefox"),
            sample_window(20, "code"),
            sample_window(10, "wt"),
        ];

        assert!(session.begin(windows, false));
        assert_eq!(session.selected_hwnd(), Some(20));

        session.step(false);
        assert_eq!(session.selected_hwnd(), Some(10));

        session.step(false);
        assert_eq!(session.selected_hwnd(), Some(30));

        session.step(true);
        assert_eq!(session.selected_hwnd(), Some(10));
    }
}
