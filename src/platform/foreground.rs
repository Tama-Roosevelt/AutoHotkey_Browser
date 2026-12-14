use std::path::Path;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use crate::core::browser_filter::BrowserFilter;

#[derive(Default)]
pub struct ForegroundCache {
    cached: Option<(isize, bool)>,
}

impl ForegroundCache {
    pub fn new() -> Self {
        Self { cached: None }
    }

    pub fn invalidate(&mut self) {
        self.cached = None;
    }

    pub fn is_target_browser(&mut self, filter: &BrowserFilter) -> bool {
        // SAFETY: `GetForegroundWindow` takes no arguments and returns a handle or null.
        let hwnd: HWND = unsafe { GetForegroundWindow() };
        if hwnd.is_null() {
            self.cached = None;
            return false;
        }

        let hwnd_key = hwnd as isize;
        if let Some((cached_hwnd, matched)) = self.cached {
            if cached_hwnd == hwnd_key {
                return matched;
            }
        }

        let matched = query_window_process_stem(hwnd)
            .map(|stem| filter.matches(&stem))
            .unwrap_or(false);
        self.cached = Some((hwnd_key, matched));
        matched
    }
}

struct ProcessHandle(HANDLE);

impl Drop for ProcessHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` is an owned process handle opened by `OpenProcess`.
            unsafe { CloseHandle(self.0) };
        }
    }
}

pub fn query_window_process_info(hwnd: HWND) -> Option<(String, String)> {
    let mut pid: u32 = 0;
    // SAFETY: `hwnd` is non-null and `pid` points to a valid mutable `u32`.
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == 0 {
        return None;
    }

    // SAFETY: `OpenProcess` with `PROCESS_QUERY_LIMITED_INFORMATION` returns null or a valid handle.
    let raw_handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if raw_handle.is_null() {
        return None;
    }
    let handle = ProcessHandle(raw_handle);

    let mut buffer = [0u16; 1024];
    let mut len = buffer.len() as u32;
    // SAFETY: `handle.0` is valid and `buffer` holds `len` writable `u16` elements.
    let ok = unsafe { QueryFullProcessImageNameW(handle.0, 0, buffer.as_mut_ptr(), &mut len) };
    if ok == 0 || len == 0 {
        return None;
    }

    let path_str = String::from_utf16_lossy(&buffer[..len as usize]);
    let stem = Path::new(&path_str)
        .file_stem()
        .and_then(|stem| stem.to_str())?
        .to_string();
    Some((path_str, stem))
}

pub fn query_window_process_stem(hwnd: HWND) -> Option<String> {
    query_window_process_info(hwnd).map(|(_, stem)| stem)
}
