use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowW,
    KillTimer, PostMessageW, PostQuitMessage, RegisterClassW, SetTimer, ASFW_ANY, WM_APP, WM_CLOSE,
    WM_CONTEXTMENU, WM_DESTROY, WM_ENDSESSION, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_QUERYENDSESSION,
    WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_OVERLAPPED,
};

use crate::app;
use crate::platform::input::emergency_release_ctrl;
use crate::platform::to_wide_null;
use crate::ui::icon::TrayIconHandle;
use crate::ui::{main_window, tray_menu};

const TRAY_WINDOW_CLASS: &str = "AutoHotkeyBrowserTrayClass";
const TRAY_ICON_ID: u32 = 1;
const WATCHDOG_TIMER_ID: usize = 1;
const WATCHDOG_INTERVAL_MS: u32 = 100;
const WM_TRAY_CALLBACK: u32 = WM_APP + 1;
const WM_WAKE_MAIN_WINDOW: u32 = WM_APP + 2;

pub struct TrayWindow {
    hwnd: HWND,
    _icon: TrayIconHandle,
}

impl TrayWindow {
    pub fn create() -> Option<Self> {
        let class_name = to_wide_null(TRAY_WINDOW_CLASS);
        let window_title = to_wide_null("AutoHotkey-Browser");

        // SAFETY: `GetModuleHandleW(null)` returns the current executable module handle.
        let hinstance = unsafe { GetModuleHandleW(null()) };

        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(tray_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
        };

        // SAFETY: `wc` is valid and `class_name` remains alive through `RegisterClassW`.
        unsafe { RegisterClassW(&wc) };

        // Top-level invisible owner window receives `WM_QUERYENDSESSION`, tray, and wake messages.
        // SAFETY: Creating an invisible window belonging to the registered class.
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class_name.as_ptr(),
                window_title.as_ptr(),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                hinstance,
                null(),
            )
        };
        if hwnd.is_null() {
            return None;
        }

        let icon = TrayIconHandle::create_tab_icon();
        let mut nid = new_notify_icon_data(hwnd);
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY_CALLBACK;
        nid.hIcon = icon.raw();
        copy_wide_tip(&mut nid.szTip, "AutoHotkey-Browser");

        // SAFETY: `nid` is fully initialized with `cbSize` matching `NOTIFYICONDATAW`.
        let added = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) };
        if added == 0 {
            // SAFETY: Cleaning up window if adding the tray icon failed.
            unsafe { DestroyWindow(hwnd) };
            return None;
        }

        // SAFETY: Starting 100ms watchdog timer on `hwnd`.
        unsafe { SetTimer(hwnd, WATCHDOG_TIMER_ID, WATCHDOG_INTERVAL_MS, None) };

        Some(Self { hwnd, _icon: icon })
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }
}

impl Drop for TrayWindow {
    fn drop(&mut self) {
        if !self.hwnd.is_null() {
            let nid = new_notify_icon_data(self.hwnd);
            // SAFETY: Removing the tray icon if the window has not already destroyed it.
            unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) };
        }
    }
}

/// Signals an already-running instance to show and focus its main dashboard window.
pub fn wake_existing_instance() {
    let class_name = to_wide_null(TRAY_WINDOW_CLASS);
    // SAFETY: Finding the existing hidden tray owner window and posting wake message.
    unsafe {
        let hwnd = FindWindowW(class_name.as_ptr(), null());
        if !hwnd.is_null() {
            AllowSetForegroundWindow(ASFW_ANY);
            PostMessageW(hwnd, WM_WAKE_MAIN_WINDOW, 0, 0);
        }
    }
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let result = std::panic::catch_unwind(|| match msg {
        WM_TIMER if wparam == WATCHDOG_TIMER_ID => {
            app::handle_watchdog_tick();
            Some(0)
        }
        WM_WAKE_MAIN_WINDOW => {
            main_window::open_or_focus(hwnd);
            Some(0)
        }
        WM_TRAY_CALLBACK => {
            let event = lparam as u32;
            if event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
                tray_menu::show_at_cursor(hwnd);
            } else if event == WM_LBUTTONUP || event == WM_LBUTTONDBLCLK {
                tray_menu::hide();
                main_window::open_or_focus(hwnd);
            }
            Some(0)
        }
        WM_CLOSE => {
            // SAFETY: Cleanly destroying the tray owner window on Exit command.
            unsafe { DestroyWindow(hwnd) };
            Some(0)
        }
        WM_QUERYENDSESSION => Some(1),
        WM_ENDSESSION => {
            if wparam != 0 {
                app::prepare_shutdown();
                // SAFETY: `hwnd` is valid during session shutdown.
                unsafe { DestroyWindow(hwnd) };
            }
            Some(0)
        }
        WM_DESTROY => {
            app::prepare_shutdown();
            // SAFETY: Stopping timer and removing tray icon before quitting message loop.
            unsafe {
                KillTimer(hwnd, WATCHDOG_TIMER_ID);
                let nid = new_notify_icon_data(hwnd);
                Shell_NotifyIconW(NIM_DELETE, &nid);
                PostQuitMessage(0);
            }
            Some(0)
        }
        _ => None,
    });

    match result {
        Ok(Some(code)) => code,
        Ok(None) => {
            // SAFETY: Forwarding unhandled window messages to `DefWindowProcW`.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        Err(_) => {
            emergency_release_ctrl();
            // SAFETY: Forwarding to `DefWindowProcW` after unexpected panic.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

fn new_notify_icon_data(hwnd: HWND) -> NOTIFYICONDATAW {
    // SAFETY: `NOTIFYICONDATAW` is a C POD struct; zero-initialization is valid.
    let mut nid: NOTIFYICONDATAW = unsafe { zeroed() };
    nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = TRAY_ICON_ID;
    nid
}

fn copy_wide_tip(dst: &mut [u16; 128], text: &str) {
    let encoded: Vec<u16> = text.encode_utf16().take(127).collect();
    dst[..encoded.len()].copy_from_slice(&encoded);
    dst[encoded.len()] = 0;
}
