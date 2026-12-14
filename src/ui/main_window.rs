use core::cell::RefCell;
use core::mem::size_of;
use core::ptr::{null, null_mut};
use std::sync::Once;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    DeleteObject, ValidateRect, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT,
    DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, HFONT,
};
use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_BACK,
    VK_CONTROL, VK_DELETE, VK_END, VK_HOME, VK_LEFT, VK_RIGHT,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics, IsWindow, IsWindowVisible,
    KillTimer, LoadCursorW, PostMessageW, RegisterClassW, SendMessageW, SetCursor,
    SetForegroundWindow, SetTimer, ShowWindow, SystemParametersInfoW, HTCAPTION, ICON_BIG,
    ICON_SMALL, IDC_ARROW, IDC_HAND, IDC_IBEAM, SM_CXSCREEN, SM_CYSCREEN, SPI_GETWORKAREA, SW_HIDE,
    SW_MINIMIZE, SW_RESTORE, SW_SHOW, SW_SHOWNORMAL, WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE,
    WM_CREATE, WM_ERASEBKGND, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_NCDESTROY, WM_NCLBUTTONDOWN, WM_PAINT, WM_SETCURSOR, WM_SETICON, WM_SHOWWINDOW, WM_TIMER,
    WNDCLASSW, WS_EX_LAYERED, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU,
};

use crate::app;
use crate::config::UiLang;
use crate::core::browser_filter::BrowserFilter;
use crate::platform::{startup, to_wide_null};
use crate::ui::glass_canvas::{DibSurface, GlassCanvas, Rgba};
use crate::ui::icon::TrayIconHandle;
use crate::ui::{font, i18n, tray_menu};

// Floating frameless glass card (700x568) surrounded by 14px transparent drop-shadow margin
const SHELL_PAD: i32 = 14;
const CARD_W: i32 = 700;
const CARD_H: i32 = 568;
const LOGICAL_WIDTH: i32 = CARD_W + (SHELL_PAD * 2);
const LOGICAL_HEIGHT: i32 = CARD_H + (SHELL_PAD * 2);

const OX: i32 = SHELL_PAD; // Horizontal origin of glass card
const OY: i32 = SHELL_PAD + 20; // Content vertical origin below slim drag grabber

const TIMER_ANIM_ID: usize = 1;
const TIMER_CARET_ID: usize = 2;
const CF_UNICODETEXT_FORMAT: u32 = 13;

const GITHUB_PROFILE_URL: &str = "https://github.com/Tama-Roosevelt";
const MIT_LICENSE_URL: &str =
    "https://github.com/Tama-Roosevelt/AutoHotkey_Browser/blob/main/LICENSE";

const PRESET_BROWSERS: [(&str, &str); 5] = [
    ("Mozilla Firefox", "firefox"),
    ("Google Chrome", "chrome"),
    ("Microsoft Edge", "msedge"),
    ("Brave Browser", "brave"),
    ("Opera", "opera"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HitTarget {
    MinimizeBtn,
    CloseBtn,
    LangToggle,
    MasterToggle,
    BrowserRow(usize),
    CustomInput,
    StartupToggle,
    MitBadge,
    GithubBtn,
    HideToTrayBtn,
    SaveBtn,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum FeedbackKind {
    PortableDefault,
    Unsaved,
    Saved,
    EnabledOn,
    EnabledOff,
    StartupOn,
    StartupOff,
    LangSwitched,
    OpenMit,
    OpenGithub,
    RawError(String),
}

impl FeedbackKind {
    fn resolve<'a>(&'a self, t: &'a i18n::Strings) -> &'a str {
        match self {
            Self::PortableDefault => t.fb_portable_default,
            Self::Unsaved => t.fb_unsaved,
            Self::Saved => t.fb_saved,
            Self::EnabledOn => t.fb_enabled_on,
            Self::EnabledOff => t.fb_enabled_off,
            Self::StartupOn => t.fb_startup_on,
            Self::StartupOff => t.fb_startup_off,
            Self::LangSwitched => t.fb_lang_switched,
            Self::OpenMit => t.fb_open_mit,
            Self::OpenGithub => t.fb_open_github,
            Self::RawError(msg) => msg.as_str(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct BoxRect {
    l: i32,
    t: i32,
    r: i32,
    b: i32,
}

impl BoxRect {
    const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self {
            l: x,
            t: y,
            r: x + w,
            b: y + h,
        }
    }

    fn scaled(self, dpi: i32) -> RECT {
        RECT {
            left: s(self.l, dpi),
            top: s(self.t, dpi),
            right: s(self.r, dpi),
            bottom: s(self.b, dpi),
        }
    }

    fn contains(self, x: i32, y: i32, dpi: i32) -> bool {
        let rc = self.scaled(dpi);
        x >= rc.left && x < rc.right && y >= rc.top && y < rc.bottom
    }
}

const RECT_SHELL_CARD: BoxRect = BoxRect::new(SHELL_PAD, SHELL_PAD, CARD_W, CARD_H);
const RECT_BTN_MIN: BoxRect = BoxRect::new(OX + 626, SHELL_PAD + 10, 24, 24);
const RECT_BTN_CLOSE: BoxRect = BoxRect::new(OX + 656, SHELL_PAD + 10, 24, 24);
const RECT_LANG_TOGGLE: BoxRect = BoxRect::new(OX + 412, OY + 28, 76, 28);
const RECT_MASTER_TOGGLE: BoxRect = BoxRect::new(OX + 608, OY + 28, 68, 28);
const RECT_INPUT_BOX: BoxRect = BoxRect::new(OX + 24, OY + 368, 360, 36);
const RECT_STARTUP_ROW: BoxRect = BoxRect::new(OX + 424, OY + 322, 252, 48);
const RECT_STARTUP_TOGGLE: BoxRect = BoxRect::new(OX + 606, OY + 333, 58, 26);
const RECT_TRUST_STRIP: BoxRect = BoxRect::new(OX + 24, OY + 436, 652, 46);
const RECT_BTN_MIT: BoxRect = BoxRect::new(OX + 460, OY + 446, 50, 26);
const RECT_BTN_GITHUB: BoxRect = BoxRect::new(OX + 518, OY + 446, 148, 26);
const RECT_BTN_TRAY: BoxRect = BoxRect::new(OX + 422, OY + 502, 88, 34);
const RECT_BTN_SAVE: BoxRect = BoxRect::new(OX + 520, OY + 502, 156, 34);

fn browser_row_rect(idx: usize) -> BoxRect {
    BoxRect::new(OX + 24, OY + 126 + (idx as i32 * 42), 360, 36)
}

fn s(px: i32, dpi: i32) -> i32 {
    (px * dpi + 48) / 96
}

fn sf(px: f32, dpi: i32) -> f32 {
    px * (dpi as f32 / 96.0)
}

static REGISTER_CLASS: Once = Once::new();

struct MainWindowState {
    hwnd: HWND,
    dpi: i32,
    win_w: i32,
    win_h: i32,
    _icon: TrayIconHandle,
    font_title: HFONT,
    font_section: HFONT,
    font_body: HFONT,
    font_body_bold: HFONT,
    font_small: HFONT,
    font_small_bold: HFONT,
    font_mono: HFONT,
    frame_dib: Option<DibSurface>,
    text_dib: Option<DibSurface>,
    browser_checked: [bool; 5],
    custom_text: String,
    custom_caret: usize,
    input_focused: bool,
    caret_visible: bool,
    startup_enabled: bool,
    lang: UiLang,
    master_anim: f32,
    startup_anim: f32,
    lang_anim: f32,
    anim_timer_active: bool,
    hovered: Option<HitTarget>,
    pressed: Option<HitTarget>,
    drag_start_x: i32,
    drag_moved: bool,
    tracking_mouse: bool,
    feedback: FeedbackKind,
    feedback_success: bool,
}

thread_local! {
    static MAIN_WIN: RefCell<Option<MainWindowState>> = const { RefCell::new(None) };
}

pub fn active_window_hwnd() -> HWND {
    MAIN_WIN.with(|slot| {
        let borrow = slot.borrow();
        let Some(ref state) = *borrow else {
            return null_mut();
        };
        // SAFETY: `IsWindow` and `IsWindowVisible` safely inspect our window handle.
        unsafe {
            if IsWindow(state.hwnd) != 0 && IsWindowVisible(state.hwnd) != 0 {
                state.hwnd
            } else {
                null_mut()
            }
        }
    })
}

pub fn open_or_focus(owner: HWND) {
    let existing = MAIN_WIN.with(|slot| {
        let borrow = slot.borrow();
        let state = borrow.as_ref()?;
        // SAFETY: Checking window validity before reusing it.
        if unsafe { IsWindow(state.hwnd) } != 0 {
            Some(state.hwnd)
        } else {
            None
        }
    });

    if let Some(hwnd) = existing {
        sync_state_from_runtime(true);
        render_layered(hwnd);
        // SAFETY: Showing and bringing the existing glass window to the foreground.
        unsafe {
            ShowWindow(hwnd, SW_RESTORE);
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
        }
        return;
    }

    // SAFETY: `GetModuleHandleW(null)` returns current module handle.
    let hinstance = unsafe { GetModuleHandleW(null()) };
    let class_name = to_wide_null("AutoHotkeyBrowserMainWindow");

    REGISTER_CLASS.call_once(|| {
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(main_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
        };
        // SAFETY: Registering the frameless layered Liquid Glass window class once.
        unsafe { RegisterClassW(&wc) };
    });

    let initial_dpi = query_system_dpi(owner);
    let win_w = s(LOGICAL_WIDTH, initial_dpi);
    let win_h = s(LOGICAL_HEIGHT, initial_dpi);
    let (x, y) = centered_position(win_w, win_h);
    let title = to_wide_null("AutoHotkey-Browser");

    // SAFETY: Creating a frameless `WS_EX_LAYERED` window so `UpdateLayeredWindow` presents
    // genuine 32-bit per-pixel transparent Liquid Glass with zero grey titlebar.
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU,
            x,
            y,
            win_w,
            win_h,
            null_mut(),
            null_mut(),
            hinstance,
            null(),
        )
    };

    if !hwnd.is_null() {
        render_layered(hwnd);
        // SAFETY: Presenting the freshly rendered transparent glass window on first frame.
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
        }
    }
}

pub fn hide() {
    let hwnd = MAIN_WIN.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(ref mut state) = *borrow else {
            return null_mut();
        };
        state.input_focused = false;
        state.pressed = None;
        state.hovered = None;
        state.drag_moved = false;
        state.hwnd
    });
    if !hwnd.is_null() {
        // SAFETY: Killing transient timers and hiding window to tray while hook stays active.
        unsafe {
            KillTimer(hwnd, TIMER_CARET_ID);
            ShowWindow(hwnd, SW_HIDE);
        }
    }
}

pub fn refresh_if_open() {
    let hwnd = active_window_hwnd();
    if !hwnd.is_null() {
        sync_state_from_runtime(false);
        ensure_anim_timer(hwnd);
        render_layered(hwnd);
    }
}

pub fn trigger_save() {
    let parsed = MAIN_WIN.with(|slot| {
        let borrow = slot.borrow();
        let state = borrow.as_ref()?;
        let mut selected = Vec::with_capacity(PRESET_BROWSERS.len());
        for (idx, (_, proc_name)) in PRESET_BROWSERS.iter().enumerate() {
            if state.browser_checked[idx] {
                selected.push(*proc_name);
            }
        }
        Some((
            BrowserFilter::from_presets_and_custom(&selected, &state.custom_text),
            state.hwnd,
        ))
    });

    if let Some((filter, hwnd)) = parsed {
        app::apply_browser_filter(filter);
        set_feedback(hwnd, FeedbackKind::Saved, true);
    }
}

pub fn destroy() {
    let hwnd = MAIN_WIN.with(|slot| slot.borrow().as_ref().map(|s| s.hwnd).unwrap_or(null_mut()));
    if !hwnd.is_null() {
        // SAFETY: Destroying main window on application exit; `WM_NCDESTROY` releases resources.
        unsafe { DestroyWindow(hwnd) };
    }
}

unsafe extern "system" fn main_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let result = std::panic::catch_unwind(|| match msg {
        WM_CREATE => {
            init_window_state(hwnd);
            Some(0)
        }
        WM_ERASEBKGND => Some(1),
        WM_PAINT => {
            // Layered window pixels are presented atomically via `UpdateLayeredWindow`.
            // SAFETY: Validating client rect so `WM_PAINT` does not loop.
            unsafe { ValidateRect(hwnd, null()) };
            Some(0)
        }
        WM_SHOWWINDOW => {
            if wparam != 0 {
                render_layered(hwnd);
            }
            Some(0)
        }
        WM_TIMER => {
            handle_timer(hwnd, wparam);
            Some(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            handle_mouse_move(hwnd, x, y);
            Some(0)
        }
        WM_MOUSELEAVE => {
            let changed = MAIN_WIN.with(|slot| {
                let mut borrow = slot.borrow_mut();
                let Some(ref mut state) = *borrow else {
                    return false;
                };
                state.tracking_mouse = false;
                state.hovered.take().is_some()
            });
            if changed {
                render_layered(hwnd);
            }
            Some(0)
        }
        WM_SETCURSOR => {
            let hit_code = (lparam & 0xFFFF) as u16;
            if hit_code == 1 {
                let target = MAIN_WIN.with(|slot| slot.borrow().as_ref().and_then(|s| s.hovered));
                let cursor_id = match target {
                    Some(HitTarget::CustomInput) => IDC_IBEAM,
                    Some(_) => IDC_HAND,
                    None => IDC_ARROW,
                };
                // SAFETY: Loading standard system cursor and setting it for the client area.
                unsafe {
                    let hcursor = LoadCursorW(null_mut(), cursor_id);
                    SetCursor(hcursor);
                }
                return Some(1);
            }
            None
        }
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            handle_mouse_down(hwnd, x, y);
            Some(0)
        }
        WM_LBUTTONUP => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            handle_mouse_up(hwnd, x, y);
            Some(0)
        }
        WM_CAPTURECHANGED => {
            let had_press = MAIN_WIN.with(|slot| {
                let mut borrow = slot.borrow_mut();
                let Some(ref mut state) = *borrow else {
                    return false;
                };
                state.drag_moved = false;
                state.pressed.take().is_some()
            });
            if had_press {
                ensure_anim_timer(hwnd);
                render_layered(hwnd);
            }
            Some(0)
        }
        WM_KILLFOCUS => {
            set_input_focus(hwnd, false);
            Some(0)
        }
        WM_KEYDOWN => {
            handle_key_down(hwnd, wparam as u16);
            Some(0)
        }
        WM_CHAR => {
            handle_char_input(hwnd, wparam as u32);
            Some(0)
        }
        WM_CLOSE => {
            hide();
            Some(0)
        }
        WM_NCDESTROY => {
            cleanup_window_state();
            Some(0)
        }
        _ => None,
    });

    match result {
        Ok(Some(code)) => code,
        Ok(None) => {
            // SAFETY: Default window procedure for unhandled messages.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        Err(_) => {
            // SAFETY: Safe fallback to default window procedure after caught panic.
            unsafe {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
    }
}

fn init_window_state(hwnd: HWND) {
    let dpi = query_system_dpi(hwnd);
    let win_w = s(LOGICAL_WIDTH, dpi);
    let win_h = s(LOGICAL_HEIGHT, dpi);
    let font_title = font::create_antialiased(s(22, dpi), 700);
    let font_section = font::create_antialiased(s(14, dpi), 700);
    let font_body = font::create_antialiased(s(15, dpi), 400);
    let font_body_bold = font::create_antialiased(s(15, dpi), 700);
    let font_small = font::create_antialiased(s(13, dpi), 400);
    let font_small_bold = font::create_antialiased(s(13, dpi), 700);
    let font_mono = font::create_antialiased(s(13, dpi), 700);
    let icon = TrayIconHandle::create_tab_icon();

    // SAFETY: Assigning the brand icon to taskbar button.
    unsafe {
        SendMessageW(hwnd, WM_SETICON, ICON_BIG as WPARAM, icon.raw() as LPARAM);
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as WPARAM, icon.raw() as LPARAM);
    }

    let enabled_now = app::is_enabled();
    let startup_now = startup::is_startup_enabled();
    let lang_now = app::current_lang();

    MAIN_WIN.with(|slot| {
        *slot.borrow_mut() = Some(MainWindowState {
            hwnd,
            dpi,
            win_w,
            win_h,
            _icon: icon,
            font_title,
            font_section,
            font_body,
            font_body_bold,
            font_small,
            font_small_bold,
            font_mono,
            frame_dib: DibSurface::new(win_w, win_h),
            text_dib: DibSurface::new(win_w * 2, s(120, dpi).max(160)),
            browser_checked: [true; 5],
            custom_text: String::new(),
            custom_caret: 0,
            input_focused: false,
            caret_visible: true,
            startup_enabled: startup_now,
            lang: lang_now,
            master_anim: if enabled_now { 1.0 } else { 0.0 },
            startup_anim: if startup_now { 1.0 } else { 0.0 },
            lang_anim: if lang_now == UiLang::En { 1.0 } else { 0.0 },
            anim_timer_active: false,
            hovered: None,
            pressed: None,
            drag_start_x: 0,
            drag_moved: false,
            tracking_mouse: false,
            feedback: FeedbackKind::PortableDefault,
            feedback_success: false,
        });
    });

    sync_state_from_runtime(true);
}

fn sync_state_from_runtime(snap_animation: bool) {
    let filter = app::current_browser_filter();
    let startup_on = startup::is_startup_enabled();
    let enabled_on = app::is_enabled();
    let lang_now = app::current_lang();

    MAIN_WIN.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(ref mut state) = *borrow else {
            return;
        };
        for (idx, (_, proc_name)) in PRESET_BROWSERS.iter().enumerate() {
            state.browser_checked[idx] = filter.contains_preset(proc_name);
        }
        state.startup_enabled = startup_on;
        state.lang = lang_now;
        state.custom_text = filter.custom_entries().join(", ");
        state.custom_caret = state.custom_text.chars().count();
        if snap_animation {
            state.master_anim = if enabled_on { 1.0 } else { 0.0 };
            state.startup_anim = if startup_on { 1.0 } else { 0.0 };
            state.lang_anim = if lang_now == UiLang::En { 1.0 } else { 0.0 };
        }
    });
}

fn ensure_anim_timer(hwnd: HWND) {
    let should_start = MAIN_WIN.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(ref mut state) = *borrow else {
            return false;
        };
        if state.anim_timer_active {
            false
        } else {
            state.anim_timer_active = true;
            true
        }
    });
    if should_start {
        // SAFETY: Starting 60fps spring animation timer strictly while a toggle transitions.
        unsafe { SetTimer(hwnd, TIMER_ANIM_ID, 16, None) };
    }
}

fn handle_timer(hwnd: HWND, timer_id: WPARAM) {
    if timer_id == TIMER_ANIM_ID {
        let target_master = if app::is_enabled() { 1.0f32 } else { 0.0f32 };
        let (done, should_repaint) = MAIN_WIN.with(|slot| {
            let mut borrow = slot.borrow_mut();
            let Some(ref mut state) = *borrow else {
                return (true, false);
            };
            let dragging_master =
                state.pressed == Some(HitTarget::MasterToggle) && state.drag_moved;
            let dragging_startup =
                state.pressed == Some(HitTarget::StartupToggle) && state.drag_moved;
            let m_done = if dragging_master {
                false
            } else {
                step_spring(&mut state.master_anim, target_master)
            };
            let target_startup = if state.startup_enabled {
                1.0f32
            } else {
                0.0f32
            };
            let s_done = if dragging_startup {
                false
            } else {
                step_spring(&mut state.startup_anim, target_startup)
            };
            let target_lang = if state.lang == UiLang::En {
                1.0f32
            } else {
                0.0f32
            };
            let l_done = step_spring(&mut state.lang_anim, target_lang);
            let all_done = m_done && s_done && l_done;
            if all_done {
                state.anim_timer_active = false;
            }
            (all_done, true)
        });
        if done {
            // SAFETY: Killing animation timer immediately once settled (0% idle CPU).
            unsafe { KillTimer(hwnd, TIMER_ANIM_ID) };
        }
        if should_repaint {
            render_layered(hwnd);
        }
    } else if timer_id == TIMER_CARET_ID {
        let active = MAIN_WIN.with(|slot| {
            let mut borrow = slot.borrow_mut();
            let Some(ref mut state) = *borrow else {
                return false;
            };
            if !state.input_focused {
                return false;
            }
            state.caret_visible = !state.caret_visible;
            true
        });
        if active {
            render_layered(hwnd);
        } else {
            // SAFETY: Killing caret blink timer when input is unfocused.
            unsafe { KillTimer(hwnd, TIMER_CARET_ID) };
        }
    }
}

fn step_spring(current: &mut f32, target: f32) -> bool {
    let diff = target - *current;
    if diff.abs() < 0.012 {
        *current = target;
        true
    } else {
        *current = (*current + diff * 0.28).clamp(0.0, 1.0);
        false
    }
}

fn handle_mouse_move(hwnd: HWND, x: i32, y: i32) {
    let (changed, needs_track) = MAIN_WIN.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(ref mut state) = *borrow else {
            return (false, false);
        };
        let hit = hit_test(x, y, state.dpi);
        let mut changed = hit != state.hovered;
        state.hovered = hit;

        if matches!(
            state.pressed,
            Some(HitTarget::MasterToggle | HitTarget::StartupToggle)
        ) && (x - state.drag_start_x).abs() >= s(4, state.dpi).max(3)
        {
            state.drag_moved = true;
            let track = if state.pressed == Some(HitTarget::MasterToggle) {
                RECT_MASTER_TOGGLE.scaled(state.dpi)
            } else {
                RECT_STARTUP_TOGGLE.scaled(state.dpi)
            };
            let usable_left = track.left as f32 + (track.bottom - track.top) as f32 * 0.45;
            let usable_right = track.right as f32 - (track.bottom - track.top) as f32 * 0.45;
            let t =
                ((x as f32 - usable_left) / (usable_right - usable_left).max(1.0)).clamp(0.0, 1.0);
            if state.pressed == Some(HitTarget::MasterToggle) {
                state.master_anim = t;
            } else {
                state.startup_anim = t;
            }
            changed = true;
        }

        let needs_track = !state.tracking_mouse;
        if needs_track {
            state.tracking_mouse = true;
        }
        (changed, needs_track)
    });

    if needs_track {
        let mut tme = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: hwnd,
            dwHoverTime: 0,
        };
        // SAFETY: Registering `WM_MOUSELEAVE` so hover clears when pointer exits client area.
        unsafe { TrackMouseEvent(&mut tme) };
    }

    if changed {
        render_layered(hwnd);
    }
}

fn handle_mouse_down(hwnd: HWND, x: i32, y: i32) {
    let (hit, inside_shell) = MAIN_WIN.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(ref mut state) = *borrow else {
            return (None, false);
        };
        let target = hit_test(x, y, state.dpi);
        let in_card = RECT_SHELL_CARD.contains(x, y, state.dpi);
        state.pressed = target;
        state.drag_start_x = x;
        state.drag_moved = false;
        if target == Some(HitTarget::CustomInput) {
            state.custom_caret = state.custom_text.chars().count();
            state.caret_visible = true;
        }
        (target, in_card)
    });

    set_input_focus(hwnd, hit == Some(HitTarget::CustomInput));

    if hit.is_some() {
        // SAFETY: Capturing pointer so Liquid Glass droplet expansion and drag work smoothly.
        unsafe { SetCapture(hwnd) };
        render_layered(hwnd);
    } else if inside_shell {
        // Grabbing any non-interactive glass area drags the frameless glass window natively.
        // SAFETY: Invoking standard OS caption move loop cleanly without holding any RefCell borrow.
        unsafe {
            ReleaseCapture();
            SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as WPARAM, 0);
        }
    }
}

fn handle_mouse_up(hwnd: HWND, x: i32, y: i32) {
    // CRITICAL: Extract pressed state BEFORE calling `ReleaseCapture()`, because
    // `ReleaseCapture()` synchronously dispatches `WM_CAPTURECHANGED` which clears `pressed`.
    let release_info = MAIN_WIN.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let state = borrow.as_mut()?;
        let pressed = state.pressed.take()?;
        let dragged = state.drag_moved;
        state.drag_moved = false;
        let released = hit_test(x, y, state.dpi);
        let drag_pos = match pressed {
            HitTarget::MasterToggle => state.master_anim,
            HitTarget::StartupToggle => state.startup_anim,
            _ => 0.0,
        };
        Some((pressed, released, dragged, drag_pos))
    });

    // SAFETY: Releasing pointer capture after extracting press state.
    unsafe { ReleaseCapture() };

    if let Some((pressed, released, dragged, drag_pos)) = release_info {
        match pressed {
            HitTarget::MasterToggle => {
                if dragged {
                    let desired = drag_pos >= 0.5;
                    if app::is_enabled() != desired {
                        app::toggle_enabled();
                    }
                    ensure_anim_timer(hwnd);
                    set_feedback(
                        hwnd,
                        if app::is_enabled() {
                            FeedbackKind::EnabledOn
                        } else {
                            FeedbackKind::EnabledOff
                        },
                        app::is_enabled(),
                    );
                } else if released == Some(HitTarget::MasterToggle) {
                    execute_target_action(hwnd, HitTarget::MasterToggle);
                } else {
                    ensure_anim_timer(hwnd);
                }
            }
            HitTarget::StartupToggle => {
                if dragged {
                    let desired = drag_pos >= 0.5;
                    apply_startup_toggle(hwnd, desired);
                } else if released == Some(HitTarget::StartupToggle) {
                    execute_target_action(hwnd, HitTarget::StartupToggle);
                } else {
                    ensure_anim_timer(hwnd);
                }
            }
            other if released == Some(other) => {
                execute_target_action(hwnd, other);
            }
            _ => {}
        }
    }

    render_layered(hwnd);
}

fn apply_startup_toggle(hwnd: HWND, next: bool) {
    let current = startup::is_startup_enabled();
    if next == current {
        ensure_anim_timer(hwnd);
        return;
    }
    match startup::set_startup_enabled(next) {
        Ok(()) => {
            MAIN_WIN.with(|slot| {
                if let Some(ref mut state) = *slot.borrow_mut() {
                    state.startup_enabled = next;
                }
            });
            ensure_anim_timer(hwnd);
            set_feedback(
                hwnd,
                if next {
                    FeedbackKind::StartupOn
                } else {
                    FeedbackKind::StartupOff
                },
                next,
            );
        }
        Err(err) => {
            ensure_anim_timer(hwnd);
            set_feedback(hwnd, FeedbackKind::RawError(err), false);
        }
    }
}

fn execute_target_action(hwnd: HWND, target: HitTarget) {
    match target {
        HitTarget::MinimizeBtn => {
            // SAFETY: Minimizing window to taskbar.
            unsafe { ShowWindow(hwnd, SW_MINIMIZE) };
        }
        HitTarget::CloseBtn | HitTarget::HideToTrayBtn => hide(),
        HitTarget::LangToggle => {
            let next = app::current_lang().toggled();
            app::set_lang(next);
            MAIN_WIN.with(|slot| {
                if let Some(ref mut state) = *slot.borrow_mut() {
                    state.lang = next;
                }
            });
            tray_menu::refresh_if_open();
            ensure_anim_timer(hwnd);
            set_feedback(hwnd, FeedbackKind::LangSwitched, true);
        }
        HitTarget::MasterToggle => {
            app::toggle_enabled();
            ensure_anim_timer(hwnd);
            set_feedback(
                hwnd,
                if app::is_enabled() {
                    FeedbackKind::EnabledOn
                } else {
                    FeedbackKind::EnabledOff
                },
                app::is_enabled(),
            );
        }
        HitTarget::BrowserRow(idx) => {
            MAIN_WIN.with(|slot| {
                if let Some(ref mut state) = *slot.borrow_mut() {
                    if idx < state.browser_checked.len() {
                        state.browser_checked[idx] = !state.browser_checked[idx];
                        mark_unsaved(state);
                    }
                }
            });
            render_layered(hwnd);
        }
        HitTarget::CustomInput => {}
        HitTarget::StartupToggle => {
            let next = !startup::is_startup_enabled();
            apply_startup_toggle(hwnd, next);
        }
        HitTarget::MitBadge => {
            open_external_url(hwnd, MIT_LICENSE_URL);
            set_feedback(hwnd, FeedbackKind::OpenMit, true);
        }
        HitTarget::GithubBtn => {
            open_external_url(hwnd, GITHUB_PROFILE_URL);
            set_feedback(hwnd, FeedbackKind::OpenGithub, true);
        }
        HitTarget::SaveBtn => trigger_save(),
    }
}

fn set_input_focus(hwnd: HWND, focused: bool) {
    let changed = MAIN_WIN.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(ref mut state) = *borrow else {
            return false;
        };
        if state.input_focused == focused {
            return false;
        }
        state.input_focused = focused;
        state.caret_visible = focused;
        true
    });
    if changed {
        // SAFETY: Managing caret blink timer strictly while custom input is focused.
        unsafe {
            if focused {
                SetTimer(hwnd, TIMER_CARET_ID, 530, None);
            } else {
                KillTimer(hwnd, TIMER_CARET_ID);
            }
        }
        render_layered(hwnd);
    }
}

fn handle_key_down(hwnd: HWND, vk: u16) {
    // SAFETY: Reading Control modifier state for Ctrl+V / Ctrl+A in focused custom input.
    let ctrl_down = unsafe { (GetKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0 };

    let clipboard_paste = if ctrl_down && vk == b'V' as u16 {
        read_clipboard_text(hwnd)
    } else {
        None
    };

    let changed = MAIN_WIN.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(ref mut state) = *borrow else {
            return false;
        };
        if !state.input_focused {
            return false;
        }

        let len = state.custom_text.chars().count();
        state.custom_caret = state.custom_caret.min(len);
        state.caret_visible = true;

        if ctrl_down && vk == b'A' as u16 {
            state.custom_caret = len;
            return true;
        }
        if let Some(pasted) = clipboard_paste {
            let clean: String = pasted
                .chars()
                .filter(|c| !c.is_control() && *c != '\r' && *c != '\n')
                .take(80)
                .collect();
            if !clean.is_empty() {
                insert_chars_at(&mut state.custom_text, &mut state.custom_caret, &clean);
                mark_unsaved(state);
                return true;
            }
            return false;
        }

        match vk {
            VK_BACK => {
                if state.custom_caret > 0 {
                    remove_char_before(&mut state.custom_text, &mut state.custom_caret);
                    mark_unsaved(state);
                    return true;
                }
            }
            VK_DELETE => {
                if state.custom_caret < len {
                    remove_char_at(&mut state.custom_text, state.custom_caret);
                    mark_unsaved(state);
                    return true;
                }
            }
            VK_LEFT => {
                if state.custom_caret > 0 {
                    state.custom_caret -= 1;
                    return true;
                }
            }
            VK_RIGHT => {
                if state.custom_caret < len {
                    state.custom_caret += 1;
                    return true;
                }
            }
            VK_HOME => {
                state.custom_caret = 0;
                return true;
            }
            VK_END => {
                state.custom_caret = len;
                return true;
            }
            _ => {}
        }
        false
    });

    if changed {
        render_layered(hwnd);
    }
}

fn handle_char_input(hwnd: HWND, code_unit: u32) {
    let Some(ch) = char::from_u32(code_unit) else {
        return;
    };
    if ch.is_control() {
        return;
    }

    let changed = MAIN_WIN.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(ref mut state) = *borrow else {
            return false;
        };
        if !state.input_focused || state.custom_text.chars().count() >= 120 {
            return false;
        }
        let mut buf = [0u8; 4];
        let s_ch = ch.encode_utf8(&mut buf);
        insert_chars_at(&mut state.custom_text, &mut state.custom_caret, s_ch);
        state.caret_visible = true;
        mark_unsaved(state);
        true
    });

    if changed {
        render_layered(hwnd);
    }
}

fn mark_unsaved(state: &mut MainWindowState) {
    state.feedback = FeedbackKind::Unsaved;
    state.feedback_success = false;
}

fn char_to_byte_idx(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(s.len())
}

fn insert_chars_at(text: &mut String, caret: &mut usize, insert: &str) {
    let byte_pos = char_to_byte_idx(text, *caret);
    text.insert_str(byte_pos, insert);
    *caret += insert.chars().count();
}

fn remove_char_before(text: &mut String, caret: &mut usize) {
    if *caret == 0 {
        return;
    }
    let start = char_to_byte_idx(text, *caret - 1);
    let end = char_to_byte_idx(text, *caret);
    text.replace_range(start..end, "");
    *caret -= 1;
}

fn remove_char_at(text: &mut String, caret: usize) {
    let start = char_to_byte_idx(text, caret);
    let end = char_to_byte_idx(text, caret + 1);
    if start < end {
        text.replace_range(start..end, "");
    }
}

fn read_clipboard_text(hwnd: HWND) -> Option<String> {
    // SAFETY: Opening Windows clipboard, reading CF_UNICODETEXT if available, and always closing.
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return None;
        }
        let handle = GetClipboardData(CF_UNICODETEXT_FORMAT);
        let result = if !handle.is_null() {
            let ptr = GlobalLock(handle) as *const u16;
            if !ptr.is_null() {
                let mut len = 0usize;
                while len < 256 && *ptr.add(len) != 0 {
                    len += 1;
                }
                let slice = core::slice::from_raw_parts(ptr, len);
                let text = String::from_utf16_lossy(slice);
                GlobalUnlock(handle);
                Some(text)
            } else {
                None
            }
        } else {
            None
        };
        CloseClipboard();
        result
    }
}

fn open_external_url(hwnd: HWND, url: &str) {
    let verb = to_wide_null("open");
    let target = to_wide_null(url);
    // SAFETY: Launching a static hardcoded HTTPS URL via native Win32 ShellExecuteW.
    unsafe {
        ShellExecuteW(
            hwnd,
            verb.as_ptr(),
            target.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
    }
}

fn set_feedback(hwnd: HWND, feedback: FeedbackKind, success: bool) {
    MAIN_WIN.with(|slot| {
        if let Some(ref mut state) = *slot.borrow_mut() {
            state.feedback = feedback;
            state.feedback_success = success;
        }
    });
    render_layered(hwnd);
}

fn hit_test(x: i32, y: i32, dpi: i32) -> Option<HitTarget> {
    if RECT_BTN_CLOSE.contains(x, y, dpi) {
        return Some(HitTarget::CloseBtn);
    }
    if RECT_BTN_MIN.contains(x, y, dpi) {
        return Some(HitTarget::MinimizeBtn);
    }
    if RECT_LANG_TOGGLE.contains(x, y, dpi) {
        return Some(HitTarget::LangToggle);
    }
    if RECT_MASTER_TOGGLE.contains(x, y, dpi) {
        return Some(HitTarget::MasterToggle);
    }
    for idx in 0..PRESET_BROWSERS.len() {
        if browser_row_rect(idx).contains(x, y, dpi) {
            return Some(HitTarget::BrowserRow(idx));
        }
    }
    if RECT_INPUT_BOX.contains(x, y, dpi) {
        return Some(HitTarget::CustomInput);
    }
    if RECT_STARTUP_ROW.contains(x, y, dpi) {
        return Some(HitTarget::StartupToggle);
    }
    if RECT_BTN_MIT.contains(x, y, dpi) {
        return Some(HitTarget::MitBadge);
    }
    if RECT_BTN_GITHUB.contains(x, y, dpi) {
        return Some(HitTarget::GithubBtn);
    }
    if RECT_BTN_TRAY.contains(x, y, dpi) {
        return Some(HitTarget::HideToTrayBtn);
    }
    if RECT_BTN_SAVE.contains(x, y, dpi) {
        return Some(HitTarget::SaveBtn);
    }
    None
}

fn render_layered(hwnd: HWND) {
    let enabled = app::is_enabled();
    MAIN_WIN.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(ref mut state) = *borrow else {
            return;
        };

        let scratch_h = s(120, state.dpi).max(160);
        let needs_alloc = match (&state.frame_dib, &state.text_dib) {
            (Some(f), Some(t)) => {
                f.width() != state.win_w
                    || f.height() != state.win_h
                    || t.width() != state.win_w * 2
                    || t.height() != scratch_h
            }
            _ => true,
        };
        if needs_alloc {
            state.frame_dib = DibSurface::new(state.win_w, state.win_h);
            state.text_dib = DibSurface::new(state.win_w * 2, scratch_h);
        }

        if let (Some(frame), Some(text_scratch)) = (&mut state.frame_dib, &mut state.text_dib) {
            let mut canvas = GlassCanvas::new(frame, text_scratch);
            let t = i18n::strings(state.lang);
            let feedback_str = state.feedback.resolve(t);
            draw_liquid_glass_dashboard(
                &mut canvas,
                state.dpi,
                t,
                enabled,
                state.master_anim,
                state.startup_anim,
                state.lang_anim,
                state.startup_enabled,
                &state.browser_checked,
                &state.custom_text,
                state.custom_caret,
                state.input_focused,
                state.caret_visible,
                state.hovered,
                state.pressed,
                feedback_str,
                state.feedback_success,
                &Fonts {
                    title: state.font_title,
                    section: state.font_section,
                    body: state.font_body,
                    body_bold: state.font_body_bold,
                    small: state.font_small,
                    small_bold: state.font_small_bold,
                    mono: state.font_mono,
                },
            );
            frame.present_layered(hwnd);
        }
    });
}

struct Fonts {
    title: HFONT,
    section: HFONT,
    body: HFONT,
    body_bold: HFONT,
    small: HFONT,
    small_bold: HFONT,
    mono: HFONT,
}

#[allow(clippy::too_many_arguments)]
fn draw_liquid_glass_dashboard(
    canvas: &mut GlassCanvas<'_>,
    dpi: i32,
    t: &i18n::Strings,
    enabled: bool,
    master_anim: f32,
    startup_anim: f32,
    lang_anim: f32,
    startup_enabled: bool,
    browser_checked: &[bool; 5],
    custom_text: &str,
    custom_caret: usize,
    input_focused: bool,
    caret_visible: bool,
    hovered: Option<HitTarget>,
    pressed: Option<HitTarget>,
    feedback_text: &str,
    feedback_success: bool,
    fonts: &Fonts,
) {
    // 1. Clear to pure transparent alpha=0, then render floating Liquid Glass shell
    canvas.clear_transparent();
    canvas.draw_liquid_glass_shell(
        sf(SHELL_PAD as f32, dpi),
        sf(SHELL_PAD as f32, dpi),
        sf(CARD_W as f32, dpi),
        sf(CARD_H as f32, dpi),
        sf(22.0, dpi),
        sf(SHELL_PAD as f32, dpi),
        Rgba::new(16, 22, 34, 134),
        Rgba::new(10, 14, 24, 154),
    );

    // Subtle top drag pill indicator centered in header
    canvas.draw_glass_panel(
        sf((SHELL_PAD + CARD_W / 2 - 22) as f32, dpi),
        sf((SHELL_PAD + 8) as f32, dpi),
        sf(44.0, dpi),
        sf(4.0, dpi),
        sf(2.0, dpi),
        Rgba::new(255, 255, 255, 96),
        Rgba::new(255, 255, 255, 58),
        Rgba::rgb(255, 255, 255),
        0.0,
    );

    // Top-right frosted glass circular window buttons (minimize & hide to tray)
    canvas.draw_window_glyph_btn(
        sf((RECT_BTN_MIN.l + 12) as f32, dpi),
        sf((RECT_BTN_MIN.t + 12) as f32, dpi),
        sf(11.5, dpi),
        false,
        hovered == Some(HitTarget::MinimizeBtn),
        pressed == Some(HitTarget::MinimizeBtn),
    );
    canvas.draw_window_glyph_btn(
        sf((RECT_BTN_CLOSE.l + 12) as f32, dpi),
        sf((RECT_BTN_CLOSE.t + 12) as f32, dpi),
        sf(11.5, dpi),
        true,
        hovered == Some(HitTarget::CloseBtn),
        pressed == Some(HitTarget::CloseBtn),
    );

    let text_primary = Rgba::new(252, 254, 255, 254);
    let text_secondary = Rgba::new(228, 236, 248, 246);
    let text_muted = Rgba::new(192, 206, 226, 236);
    let hairline = Rgba::new(255, 255, 255, 38);

    // 2. Header: brand icon + title + subtitle + glass status pill + Liquid Glass toggle
    canvas.draw_brand_icon(
        sf((OX + 24) as f32, dpi),
        sf((OY + 24) as f32, dpi),
        sf(36.0, dpi),
    );

    canvas.draw_text(
        fonts.title,
        text_primary,
        "AutoHotkey-Browser",
        s(OX + 72, dpi),
        s(OY + 16, dpi),
        s(260, dpi),
        s(28, dpi),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    canvas.draw_text(
        fonts.small,
        text_muted,
        t.subtitle,
        s(OX + 72, dpi),
        s(OY + 46, dpi),
        s(334, dpi),
        s(20, dpi),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
    );

    // Language toggle pill (ID | EN)
    canvas.draw_lang_toggle(
        sf(RECT_LANG_TOGGLE.l as f32, dpi),
        sf(RECT_LANG_TOGGLE.t as f32, dpi),
        sf((RECT_LANG_TOGGLE.r - RECT_LANG_TOGGLE.l) as f32, dpi),
        sf((RECT_LANG_TOGGLE.b - RECT_LANG_TOGGLE.t) as f32, dpi),
        lang_anim,
        hovered == Some(HitTarget::LangToggle),
        fonts.small_bold,
    );

    // Status frosted glass capsule
    let pill_x = sf((OX + 498) as f32, dpi);
    let pill_y = sf((OY + 28) as f32, dpi);
    let pill_w = sf(98.0, dpi);
    let pill_h = sf(28.0, dpi);
    if enabled {
        canvas.draw_glass_panel(
            pill_x,
            pill_y,
            pill_w,
            pill_h,
            pill_h * 0.5,
            Rgba::new(52, 199, 89, 54),
            Rgba::new(36, 168, 72, 34),
            Rgba::new(164, 255, 194, 255),
            0.90,
        );
    } else {
        canvas.draw_glass_panel(
            pill_x,
            pill_y,
            pill_w,
            pill_h,
            pill_h * 0.5,
            Rgba::new(255, 255, 255, 28),
            Rgba::new(255, 255, 255, 12),
            Rgba::rgb(255, 255, 255),
            0.70,
        );
    }
    canvas.draw_circle(
        sf((OX + 513) as f32, dpi),
        sf((OY + 42) as f32, dpi),
        sf(3.5, dpi),
        if enabled {
            Rgba::rgb(64, 232, 108)
        } else {
            Rgba::rgb(176, 188, 208)
        },
    );
    canvas.draw_text(
        fonts.small_bold,
        if enabled { text_primary } else { text_muted },
        if enabled {
            t.status_active
        } else {
            t.status_paused
        },
        s(OX + 524, dpi),
        s(OY + 28, dpi),
        s(64, dpi),
        s(28, dpi),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );

    // Liquid Glass Master Toggle
    canvas.draw_liquid_toggle(
        sf(RECT_MASTER_TOGGLE.l as f32, dpi),
        sf(RECT_MASTER_TOGGLE.t as f32, dpi),
        sf((RECT_MASTER_TOGGLE.r - RECT_MASTER_TOGGLE.l) as f32, dpi),
        sf((RECT_MASTER_TOGGLE.b - RECT_MASTER_TOGGLE.t) as f32, dpi),
        master_anim,
        hovered == Some(HitTarget::MasterToggle),
        pressed == Some(HitTarget::MasterToggle),
    );

    // Header divider
    canvas.fill_rect(s(OX + 24, dpi), s(OY + 86, dpi), s(652, dpi), 1, hairline);

    // 3. Left column: Browser target list (sheer frosted glass rows)
    canvas.draw_text(
        fonts.section,
        text_secondary,
        t.section_browsers,
        s(OX + 24, dpi),
        s(OY + 100, dpi),
        s(240, dpi),
        s(20, dpi),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );

    for (idx, (display_name, proc_name)) in PRESET_BROWSERS.iter().enumerate() {
        let checked = browser_checked[idx];
        let is_hover = hovered == Some(HitTarget::BrowserRow(idx));
        let row = browser_row_rect(idx);
        let (top_f, bot_f, rim_int) = if is_hover {
            (
                Rgba::new(255, 255, 255, 48),
                Rgba::new(255, 255, 255, 22),
                0.96,
            )
        } else if checked {
            (
                Rgba::new(255, 255, 255, 30),
                Rgba::new(255, 255, 255, 12),
                0.76,
            )
        } else {
            (
                Rgba::new(255, 255, 255, 14),
                Rgba::new(255, 255, 255, 6),
                0.42,
            )
        };
        canvas.draw_glass_panel(
            sf(row.l as f32, dpi),
            sf(row.t as f32, dpi),
            sf((row.r - row.l) as f32, dpi),
            sf((row.b - row.t) as f32, dpi),
            sf(12.0, dpi),
            top_f,
            bot_f,
            Rgba::rgb(255, 255, 255),
            rim_int,
        );

        let chk_sz = sf(18.0, dpi);
        let chk_x = sf(row.l as f32 + 12.0, dpi);
        let chk_y = sf(row.t as f32 + 9.0, dpi);
        canvas.draw_glass_checkbox(chk_x, chk_y, chk_sz, checked, is_hover);

        canvas.draw_text(
            fonts.body,
            if checked { text_primary } else { text_muted },
            display_name,
            s(row.l + 42, dpi),
            s(row.t, dpi),
            s(226, dpi),
            s(36, dpi),
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );

        canvas.draw_text(
            fonts.mono,
            if checked {
                Rgba::new(212, 226, 244, 232)
            } else {
                Rgba::new(152, 166, 188, 190)
            },
            proc_name,
            s(row.r - 92, dpi),
            s(row.t, dpi),
            s(80, dpi),
            s(36, dpi),
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
    }

    // Custom browser sheer glass input field
    canvas.draw_text(
        fonts.section,
        text_secondary,
        t.section_custom,
        s(OX + 24, dpi),
        s(OY + 344, dpi),
        s(260, dpi),
        s(20, dpi),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );

    let input_hover = hovered == Some(HitTarget::CustomInput);
    let (in_top, in_bot, in_rim, in_int) = if input_focused {
        (
            Rgba::new(0, 0, 0, 66),
            Rgba::new(0, 0, 0, 44),
            Rgba::new(255, 168, 96, 255),
            1.0,
        )
    } else if input_hover {
        (
            Rgba::new(0, 0, 0, 50),
            Rgba::new(0, 0, 0, 32),
            Rgba::rgb(255, 255, 255),
            0.88,
        )
    } else {
        (
            Rgba::new(0, 0, 0, 42),
            Rgba::new(0, 0, 0, 26),
            Rgba::rgb(255, 255, 255),
            0.62,
        )
    };
    canvas.draw_glass_panel(
        sf(RECT_INPUT_BOX.l as f32, dpi),
        sf(RECT_INPUT_BOX.t as f32, dpi),
        sf((RECT_INPUT_BOX.r - RECT_INPUT_BOX.l) as f32, dpi),
        sf((RECT_INPUT_BOX.b - RECT_INPUT_BOX.t) as f32, dpi),
        sf(12.0, dpi),
        in_top,
        in_bot,
        in_rim,
        in_int,
    );

    let text_x = s(RECT_INPUT_BOX.l + 12, dpi);
    let text_y = s(RECT_INPUT_BOX.t, dpi);
    let text_w = s((RECT_INPUT_BOX.r - RECT_INPUT_BOX.l) - 24, dpi);
    let text_h = s(RECT_INPUT_BOX.b - RECT_INPUT_BOX.t, dpi);

    if custom_text.is_empty() && !input_focused {
        canvas.draw_text(
            fonts.body,
            Rgba::new(168, 184, 206, 205),
            "zen, vivaldi, arc",
            text_x,
            text_y,
            text_w,
            text_h,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    } else {
        canvas.draw_text(
            fonts.body,
            text_primary,
            custom_text,
            text_x,
            text_y,
            text_w,
            text_h,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    }

    if input_focused && caret_visible {
        let prefix_bytes = char_to_byte_idx(custom_text, custom_caret);
        let prefix = &custom_text[..prefix_bytes];
        let caret_offset = canvas.measure_text_width(fonts.body, prefix).min(text_w);
        canvas.fill_rect(
            text_x + caret_offset,
            s(RECT_INPUT_BOX.t + 9, dpi),
            s(2, dpi).max(1),
            s(18, dpi),
            Rgba::rgb(255, 148, 64),
        );
    }

    canvas.draw_text(
        fonts.small,
        text_muted,
        t.custom_hint,
        s(OX + 24, dpi),
        s(OY + 408, dpi),
        s(360, dpi),
        s(18, dpi),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );

    // Column separator
    canvas.fill_rect(s(OX + 404, dpi), s(OY + 100, dpi), 1, s(324, dpi), hairline);

    // 4. Right column: Keyboard shortcuts with crystal glass keycaps
    canvas.draw_text(
        fonts.section,
        text_secondary,
        t.section_shortcuts,
        s(OX + 424, dpi),
        s(OY + 100, dpi),
        s(220, dpi),
        s(20, dpi),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );

    draw_shortcut_row(
        canvas,
        fonts,
        OY + 128,
        &[("Alt", false), ("Tab", true)],
        t.sc_next_tab,
        dpi,
    );
    draw_shortcut_row(
        canvas,
        fonts,
        OY + 166,
        &[("Alt", false), ("Shift", false), ("Tab", false)],
        t.sc_prev_tab,
        dpi,
    );
    draw_shortcut_row(
        canvas,
        fonts,
        OY + 204,
        &[("Alt", false), ("` / ~", true)],
        t.sc_switch_app,
        dpi,
    );
    draw_shortcut_row(
        canvas,
        fonts,
        OY + 242,
        &[("Esc", false)],
        t.sc_cancel_overlay,
        dpi,
    );

    canvas.fill_rect(s(OX + 424, dpi), s(OY + 282, dpi), s(252, dpi), 1, hairline);

    // Right column: Startup automation card with Liquid Glass toggle
    canvas.draw_text(
        fonts.section,
        text_secondary,
        t.section_automation,
        s(OX + 424, dpi),
        s(OY + 296, dpi),
        s(220, dpi),
        s(20, dpi),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );

    let st_hover = hovered == Some(HitTarget::StartupToggle);
    canvas.draw_glass_panel(
        sf(RECT_STARTUP_ROW.l as f32, dpi),
        sf(RECT_STARTUP_ROW.t as f32, dpi),
        sf((RECT_STARTUP_ROW.r - RECT_STARTUP_ROW.l) as f32, dpi),
        sf((RECT_STARTUP_ROW.b - RECT_STARTUP_ROW.t) as f32, dpi),
        sf(14.0, dpi),
        Rgba::new(255, 255, 255, if st_hover { 46 } else { 30 }),
        Rgba::new(255, 255, 255, if st_hover { 20 } else { 12 }),
        Rgba::rgb(255, 255, 255),
        if st_hover { 0.96 } else { 0.76 },
    );
    canvas.draw_text(
        fonts.body,
        text_primary,
        t.startup_label,
        s(RECT_STARTUP_ROW.l + 14, dpi),
        s(RECT_STARTUP_ROW.t, dpi),
        s(164, dpi),
        s(48, dpi),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    canvas.draw_liquid_toggle(
        sf(RECT_STARTUP_TOGGLE.l as f32, dpi),
        sf(RECT_STARTUP_TOGGLE.t as f32, dpi),
        sf((RECT_STARTUP_TOGGLE.r - RECT_STARTUP_TOGGLE.l) as f32, dpi),
        sf((RECT_STARTUP_TOGGLE.b - RECT_STARTUP_TOGGLE.t) as f32, dpi),
        startup_anim,
        st_hover,
        pressed == Some(HitTarget::StartupToggle),
    );

    let startup_hint = if startup_enabled {
        t.startup_hint_on
    } else {
        t.startup_hint_off
    };
    canvas.draw_text(
        fonts.small,
        text_muted,
        startup_hint,
        s(OX + 424, dpi),
        s(OY + 376, dpi),
        s(252, dpi),
        s(42, dpi),
        DT_LEFT | DT_WORDBREAK | DT_NOPREFIX,
    );

    // 5. Open Source · MIT License · Zero Data Collection Glass Strip
    canvas.draw_glass_panel(
        sf(RECT_TRUST_STRIP.l as f32, dpi),
        sf(RECT_TRUST_STRIP.t as f32, dpi),
        sf((RECT_TRUST_STRIP.r - RECT_TRUST_STRIP.l) as f32, dpi),
        sf((RECT_TRUST_STRIP.b - RECT_TRUST_STRIP.t) as f32, dpi),
        sf(14.0, dpi),
        Rgba::new(52, 199, 89, 44),
        Rgba::new(28, 128, 62, 24),
        Rgba::new(168, 255, 198, 255),
        0.84,
    );
    canvas.draw_shield_check_icon(
        sf((OX + 36) as f32, dpi),
        sf((OY + 446) as f32, dpi),
        sf(26.0, dpi),
    );

    canvas.draw_text(
        fonts.small_bold,
        text_primary,
        t.trust_title,
        s(OX + 72, dpi),
        s(OY + 441, dpi),
        s(380, dpi),
        s(18, dpi),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    canvas.draw_text(
        fonts.small,
        Rgba::new(212, 232, 222, 238),
        t.trust_sub,
        s(OX + 72, dpi),
        s(OY + 459, dpi),
        s(380, dpi),
        s(17, dpi),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );

    // Clickable MIT License glass pill
    let mit_hover = hovered == Some(HitTarget::MitBadge);
    canvas.draw_glass_panel(
        sf(RECT_BTN_MIT.l as f32, dpi),
        sf(RECT_BTN_MIT.t as f32, dpi),
        sf((RECT_BTN_MIT.r - RECT_BTN_MIT.l) as f32, dpi),
        sf((RECT_BTN_MIT.b - RECT_BTN_MIT.t) as f32, dpi),
        sf(13.0, dpi),
        Rgba::new(255, 255, 255, if mit_hover { 58 } else { 32 }),
        Rgba::new(255, 255, 255, if mit_hover { 28 } else { 14 }),
        Rgba::rgb(255, 255, 255),
        if mit_hover { 1.0 } else { 0.80 },
    );
    canvas.draw_text(
        fonts.small_bold,
        text_primary,
        "MIT",
        s(RECT_BTN_MIT.l, dpi),
        s(RECT_BTN_MIT.t, dpi),
        s(RECT_BTN_MIT.r - RECT_BTN_MIT.l, dpi),
        s(RECT_BTN_MIT.b - RECT_BTN_MIT.t, dpi),
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );

    // Clickable GitHub Profile glass pill -> https://github.com/Tama-Roosevelt
    let gh_hover = hovered == Some(HitTarget::GithubBtn);
    canvas.draw_glass_panel(
        sf(RECT_BTN_GITHUB.l as f32, dpi),
        sf(RECT_BTN_GITHUB.t as f32, dpi),
        sf((RECT_BTN_GITHUB.r - RECT_BTN_GITHUB.l) as f32, dpi),
        sf((RECT_BTN_GITHUB.b - RECT_BTN_GITHUB.t) as f32, dpi),
        sf(13.0, dpi),
        Rgba::new(255, 255, 255, if gh_hover { 62 } else { 36 }),
        Rgba::new(255, 255, 255, if gh_hover { 30 } else { 16 }),
        Rgba::rgb(255, 255, 255),
        if gh_hover { 1.0 } else { 0.85 },
    );
    canvas.draw_github_icon(
        sf(RECT_BTN_GITHUB.l as f32 + 10.0, dpi),
        sf(RECT_BTN_GITHUB.t as f32 + 5.5, dpi),
        sf(15.0, dpi),
        text_primary,
    );
    canvas.draw_text(
        fonts.small_bold,
        text_primary,
        "Tama-Roosevelt",
        s(RECT_BTN_GITHUB.l + 29, dpi),
        s(RECT_BTN_GITHUB.t, dpi),
        s((RECT_BTN_GITHUB.r - RECT_BTN_GITHUB.l) - 34, dpi),
        s(RECT_BTN_GITHUB.b - RECT_BTN_GITHUB.t, dpi),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );

    // 6. Seamless Glass Footer Bar inside rounded glass shell
    canvas.fill_rect(s(OX + 24, dpi), s(OY + 492, dpi), s(652, dpi), 1, hairline);

    canvas.draw_text(
        fonts.small,
        if feedback_success {
            Rgba::rgb(130, 248, 170)
        } else {
            text_muted
        },
        feedback_text,
        s(OX + 24, dpi),
        s(OY + 494, dpi),
        s(386, dpi),
        s(50, dpi),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
    );

    // Secondary Liquid Glass pill button: Ke Tray
    let tray_hover = hovered == Some(HitTarget::HideToTrayBtn);
    canvas.draw_glass_panel(
        sf(RECT_BTN_TRAY.l as f32, dpi),
        sf(RECT_BTN_TRAY.t as f32, dpi),
        sf((RECT_BTN_TRAY.r - RECT_BTN_TRAY.l) as f32, dpi),
        sf((RECT_BTN_TRAY.b - RECT_BTN_TRAY.t) as f32, dpi),
        sf(17.0, dpi),
        Rgba::new(255, 255, 255, if tray_hover { 56 } else { 32 }),
        Rgba::new(255, 255, 255, if tray_hover { 26 } else { 14 }),
        Rgba::rgb(255, 255, 255),
        if tray_hover { 1.0 } else { 0.80 },
    );
    canvas.draw_text(
        fonts.body,
        text_primary,
        t.btn_to_tray,
        s(RECT_BTN_TRAY.l, dpi),
        s(RECT_BTN_TRAY.t, dpi),
        s(RECT_BTN_TRAY.r - RECT_BTN_TRAY.l, dpi),
        s(RECT_BTN_TRAY.b - RECT_BTN_TRAY.t, dpi),
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );

    // Primary Liquid Glass orange capsule CTA: Save changes
    let save_hover = hovered == Some(HitTarget::SaveBtn);
    let save_pressed = pressed == Some(HitTarget::SaveBtn);
    let (s_top, s_bot) = if save_pressed {
        (Rgba::new(224, 82, 14, 232), Rgba::new(204, 72, 10, 238))
    } else if save_hover {
        (Rgba::new(255, 142, 56, 236), Rgba::new(242, 96, 22, 240))
    } else {
        (Rgba::new(255, 126, 38, 224), Rgba::new(232, 86, 16, 232))
    };
    canvas.draw_glass_panel(
        sf(RECT_BTN_SAVE.l as f32, dpi),
        sf(RECT_BTN_SAVE.t as f32, dpi),
        sf((RECT_BTN_SAVE.r - RECT_BTN_SAVE.l) as f32, dpi),
        sf((RECT_BTN_SAVE.b - RECT_BTN_SAVE.t) as f32, dpi),
        sf(17.0, dpi),
        s_top,
        s_bot,
        Rgba::new(255, 240, 224, 255),
        0.95,
    );
    canvas.draw_text(
        fonts.body_bold,
        Rgba::rgb(255, 255, 255),
        t.btn_save,
        s(RECT_BTN_SAVE.l, dpi),
        s(RECT_BTN_SAVE.t, dpi),
        s(RECT_BTN_SAVE.r - RECT_BTN_SAVE.l, dpi),
        s(RECT_BTN_SAVE.b - RECT_BTN_SAVE.t, dpi),
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
}

fn draw_shortcut_row(
    canvas: &mut GlassCanvas<'_>,
    fonts: &Fonts,
    logical_y: i32,
    keys: &[(&str, bool)],
    label: &str,
    dpi: i32,
) {
    let mut x = OX + 424;
    let h = 26;
    for (idx, (key, accent)) in keys.iter().enumerate() {
        let w = match key.len() {
            1..=3 => 34,
            4 => 42,
            5 => 52,
            _ => (key.len() as i32 * 8 + 14).max(52),
        };
        let (top_f, bot_f, rim_c, rim_int) = if *accent {
            (
                Rgba::new(255, 126, 40, 60),
                Rgba::new(232, 86, 16, 34),
                Rgba::new(255, 204, 156, 255),
                0.95,
            )
        } else {
            (
                Rgba::new(255, 255, 255, 32),
                Rgba::new(255, 255, 255, 14),
                Rgba::rgb(255, 255, 255),
                0.80,
            )
        };
        canvas.draw_glass_panel(
            sf(x as f32, dpi),
            sf((logical_y + 2) as f32, dpi),
            sf(w as f32, dpi),
            sf(h as f32, dpi),
            sf(8.0, dpi),
            top_f,
            bot_f,
            rim_c,
            rim_int,
        );
        canvas.draw_text(
            fonts.mono,
            if *accent {
                Rgba::rgb(255, 202, 148)
            } else {
                Rgba::new(250, 252, 255, 252)
            },
            key,
            s(x, dpi),
            s(logical_y + 2, dpi),
            s(w, dpi),
            s(h, dpi),
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        x += w + 5;
        if idx + 1 < keys.len() && keys.len() == 2 {
            x += 2;
        }
    }

    canvas.draw_text(
        fonts.small,
        Rgba::new(202, 214, 232, 240),
        label,
        s(OX + 560, dpi),
        s(logical_y + 2, dpi),
        s(116, dpi),
        s(h, dpi),
        DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
}

fn cleanup_window_state() {
    MAIN_WIN.with(|slot| {
        if let Some(state) = slot.borrow_mut().take() {
            // SAFETY: Freeing every GDI font owned by the main window (`DibSurface`s drop via RAII).
            unsafe {
                for obj in [
                    state.font_title,
                    state.font_section,
                    state.font_body,
                    state.font_body_bold,
                    state.font_small,
                    state.font_small_bold,
                    state.font_mono,
                ] {
                    if !obj.is_null() {
                        DeleteObject(obj);
                    }
                }
            }
        }
    });
}

fn query_system_dpi(hwnd: HWND) -> i32 {
    if !hwnd.is_null() {
        // SAFETY: `GetDpiForWindow` returns DPI (>= 96) or 0 on error.
        let dpi = unsafe { GetDpiForWindow(hwnd) } as i32;
        if dpi >= 96 {
            return dpi;
        }
    }
    96
}

fn centered_position(width: i32, height: i32) -> (i32, i32) {
    let mut work = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: `work` is a valid writable `RECT`.
    let ok = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut work).cast(), 0) };
    if ok != 0 {
        let x = work.left + ((work.right - work.left - width) / 2).max(0);
        let y = work.top + ((work.bottom - work.top - height) / 2).max(0);
        return (x, y);
    }

    // SAFETY: `GetSystemMetrics` returns primary screen dimensions.
    let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    // SAFETY: `GetSystemMetrics` returns primary screen height.
    let sh = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    (((sw - width) / 2).max(0), ((sh - height) / 2).max(0))
}
