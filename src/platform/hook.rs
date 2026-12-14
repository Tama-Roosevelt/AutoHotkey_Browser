use core::ptr::null_mut;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    VK_ESCAPE, VK_LMENU, VK_LSHIFT, VK_MENU, VK_OEM_3, VK_RMENU, VK_RSHIFT, VK_SHIFT, VK_TAB,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, SetWindowsHookExW, UnhookWindowsHookEx, EVENT_SYSTEM_FOREGROUND, HHOOK,
    KBDLLHOOKSTRUCT, LLKHF_ALTDOWN, LLKHF_INJECTED, LLKHF_LOWER_IL_INJECTED, WH_KEYBOARD_LL,
    WINEVENT_OUTOFCONTEXT, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use crate::app;
use crate::core::state_machine::{KeyEventKind, PhysicalKey};
use crate::platform::input::{emergency_release_ctrl, INJECTED_SIGNATURE};

pub struct KeyboardHook {
    hhook: HHOOK,
}

impl KeyboardHook {
    pub fn install() -> Option<Self> {
        // SAFETY: `GetModuleHandleW(null)` returns the current executable module handle.
        let hmod = unsafe { GetModuleHandleW(core::ptr::null()) };
        // SAFETY: `keyboard_proc` has `extern "system"` ABI matching `HOOKPROC`.
        let hhook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), hmod, 0) };
        if hhook.is_null() {
            None
        } else {
            Some(Self { hhook })
        }
    }
}

impl Drop for KeyboardHook {
    fn drop(&mut self) {
        if !self.hhook.is_null() {
            // SAFETY: `self.hhook` was returned by `SetWindowsHookExW` and is unhooked once.
            unsafe { UnhookWindowsHookEx(self.hhook) };
        }
    }
}

pub struct ForegroundEventHook {
    hook: HWINEVENTHOOK,
}

impl ForegroundEventHook {
    pub fn install() -> Option<Self> {
        // SAFETY: `WINEVENT_OUTOFCONTEXT` delivers events to our message loop via `win_event_proc`.
        let hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                null_mut(),
                Some(win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        if hook.is_null() {
            None
        } else {
            Some(Self { hook })
        }
    }
}

impl Drop for ForegroundEventHook {
    fn drop(&mut self) {
        if !self.hook.is_null() {
            // SAFETY: `self.hook` was returned by `SetWinEventHook` and is unhooked once.
            unsafe { UnhookWinEvent(self.hook) };
        }
    }
}

unsafe extern "system" fn keyboard_proc(ncode: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if ncode < 0 || lparam == 0 {
        // SAFETY: Forwarding unprocessed hook events to the next hook in chain.
        return unsafe { CallNextHookEx(null_mut(), ncode, wparam, lparam) };
    }

    // Never unwind across an extern "system" FFI boundary.
    let result = std::panic::catch_unwind(|| {
        // SAFETY: When `ncode >= 0`, Windows guarantees `lparam` points to a valid `KBDLLHOOKSTRUCT`.
        let kbd = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };

        let is_injected = (kbd.flags & LLKHF_INJECTED) != 0
            || (kbd.flags & LLKHF_LOWER_IL_INJECTED) != 0
            || kbd.dwExtraInfo == INJECTED_SIGNATURE;
        if is_injected {
            return false;
        }

        let Some(kind) = classify_event_kind(wparam) else {
            return false;
        };
        let key = classify_virtual_key(kbd.vkCode);
        let llkhf_altdown = (kbd.flags & LLKHF_ALTDOWN) != 0;

        app::handle_keyboard_hook(key, kind, llkhf_altdown)
    });

    match result {
        Ok(true) => 1,
        Ok(false) => {
            // SAFETY: Passing through non-suppressed keyboard events.
            unsafe { CallNextHookEx(null_mut(), ncode, wparam, lparam) }
        }
        Err(_) => {
            emergency_release_ctrl();
            // SAFETY: Returning control cleanly to the next hook if an unexpected panic occurred.
            unsafe { CallNextHookEx(null_mut(), ncode, wparam, lparam) }
        }
    }
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    let result = std::panic::catch_unwind(app::handle_foreground_changed);
    if result.is_err() {
        emergency_release_ctrl();
    }
}

fn classify_event_kind(wparam: WPARAM) -> Option<KeyEventKind> {
    let msg = wparam as u32;
    if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
        Some(KeyEventKind::Down)
    } else if msg == WM_KEYUP || msg == WM_SYSKEYUP {
        Some(KeyEventKind::Up)
    } else {
        None
    }
}

fn classify_virtual_key(vk_code: u32) -> PhysicalKey {
    let vk = vk_code as u16;
    if vk == VK_TAB {
        PhysicalKey::Tab
    } else if vk == VK_OEM_3 {
        PhysicalKey::Backtick
    } else if vk == VK_ESCAPE {
        PhysicalKey::Escape
    } else if vk == VK_LMENU {
        PhysicalKey::LeftAlt
    } else if vk == VK_RMENU {
        PhysicalKey::RightAlt
    } else if vk == VK_MENU {
        PhysicalKey::GenericAlt
    } else if vk == VK_LSHIFT {
        PhysicalKey::LeftShift
    } else if vk == VK_RSHIFT {
        PhysicalKey::RightShift
    } else if vk == VK_SHIFT {
        PhysicalKey::GenericShift
    } else {
        PhysicalKey::Other
    }
}
