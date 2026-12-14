use core::cell::RefCell;
use core::mem::size_of;
use core::ptr::{null, null_mut};
use std::sync::Once;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    DeleteObject, ValidateRect, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, HFONT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, IsWindow, IsWindowVisible,
    KillTimer, LoadCursorW, PostMessageW, RegisterClassW, SetCursor, SetForegroundWindow, SetTimer,
    SetWindowPos, ShowWindow, SystemParametersInfoW, HWND_TOPMOST, IDC_ARROW, IDC_HAND,
    SPI_GETWORKAREA, SWP_SHOWWINDOW, SW_HIDE, WA_INACTIVE, WM_ACTIVATE, WM_CAPTURECHANGED,
    WM_CLOSE, WM_CREATE, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_NCDESTROY, WM_PAINT, WM_SETCURSOR, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

use crate::app;
use crate::platform::{startup, to_wide_null};
use crate::ui::glass_canvas::{DibSurface, GlassCanvas, Rgba};
use crate::ui::{font, i18n, main_window};

const MENU_PAD: i32 = 12;
const MENU_CARD_W: i32 = 258;
const MENU_CARD_H: i32 = 198;
const MENU_LOGICAL_W: i32 = MENU_CARD_W + (MENU_PAD * 2);
const MENU_LOGICAL_H: i32 = MENU_CARD_H + (MENU_PAD * 2);
const MENU_ANIM_TIMER_ID: usize = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MenuItem {
    OpenApp,
    ToggleEnabled,
    ToggleStartup,
    ExitApp,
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

    fn contains(self, x: i32, y: i32, dpi: i32) -> bool {
        x >= s(self.l, dpi) && x < s(self.r, dpi) && y >= s(self.t, dpi) && y < s(self.b, dpi)
    }
}

const RECT_OPEN: BoxRect = BoxRect::new(MENU_PAD + 8, MENU_PAD + 8, 242, 38);
const RECT_ENABLED: BoxRect = BoxRect::new(MENU_PAD + 8, MENU_PAD + 58, 242, 38);
const RECT_STARTUP: BoxRect = BoxRect::new(MENU_PAD + 8, MENU_PAD + 100, 242, 38);
const RECT_EXIT: BoxRect = BoxRect::new(MENU_PAD + 8, MENU_PAD + 150, 242, 38);

fn s(px: i32, dpi: i32) -> i32 {
    (px * dpi + 48) / 96
}

fn sf(px: f32, dpi: i32) -> f32 {
    px * (dpi as f32 / 96.0)
}

static REGISTER_MENU_CLASS: Once = Once::new();

struct GlassMenuState {
    hwnd: HWND,
    tray_owner: HWND,
    dpi: i32,
    win_w: i32,
    win_h: i32,
    font_item: HFONT,
    font_item_bold: HFONT,
    frame_dib: Option<DibSurface>,
    text_dib: Option<DibSurface>,
    hovered: Option<MenuItem>,
    pressed: Option<MenuItem>,
    tracking_mouse: bool,
    enabled_anim: f32,
    startup_anim: f32,
    anim_active: bool,
}

thread_local! {
    static GLASS_MENU: RefCell<Option<GlassMenuState>> = const { RefCell::new(None) };
}

pub fn show_at_cursor(tray_owner: HWND) {
    let mut pt = POINT { x: 0, y: 0 };
    // SAFETY: `pt` points to valid writable stack memory.
    unsafe { GetCursorPos(&mut pt) };
    show_at(tray_owner, pt.x, pt.y);
}

pub fn show_at(tray_owner: HWND, anchor_x: i32, anchor_y: i32) {
    let hwnd = ensure_menu_window(tray_owner);
    if hwnd.is_null() {
        return;
    }

    let dpi = query_dpi(hwnd);
    let win_w = s(MENU_LOGICAL_W, dpi);
    let win_h = s(MENU_LOGICAL_H, dpi);
    let (x, y) = clamped_menu_pos(anchor_x, anchor_y, win_w, win_h);

    let enabled_now = app::is_enabled();
    let startup_now = startup::is_startup_enabled();

    GLASS_MENU.with(|slot| {
        if let Some(ref mut state) = *slot.borrow_mut() {
            state.tray_owner = tray_owner;
            state.dpi = dpi;
            state.win_w = win_w;
            state.win_h = win_h;
            state.hovered = None;
            state.pressed = None;
            state.enabled_anim = if enabled_now { 1.0 } else { 0.0 };
            state.startup_anim = if startup_now { 1.0 } else { 0.0 };
        }
    });

    render_menu_layered(hwnd);

    // SAFETY: Positioning topmost layered Liquid Glass popup menu and taking focus
    // so clicking anywhere outside fires `WM_ACTIVATE(WA_INACTIVE)` to dismiss cleanly.
    unsafe {
        SetWindowPos(hwnd, HWND_TOPMOST, x, y, win_w, win_h, SWP_SHOWWINDOW);
        SetForegroundWindow(hwnd);
    }
}

pub fn hide() {
    let hwnd = GLASS_MENU.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(ref mut state) = *borrow else {
            return null_mut();
        };
        state.hovered = None;
        state.pressed = None;
        state.anim_active = false;
        state.hwnd
    });
    if !hwnd.is_null() {
        // SAFETY: Stopping animation timer and hiding popup menu.
        unsafe {
            KillTimer(hwnd, MENU_ANIM_TIMER_ID);
            ShowWindow(hwnd, SW_HIDE);
        }
    }
}

pub fn refresh_if_open() {
    let hwnd = GLASS_MENU.with(|slot| {
        let borrow = slot.borrow();
        let state = borrow.as_ref()?;
        // SAFETY: Checking menu handle and visibility safely.
        unsafe {
            if IsWindow(state.hwnd) != 0 && IsWindowVisible(state.hwnd) != 0 {
                Some(state.hwnd)
            } else {
                None
            }
        }
    });
    if let Some(hwnd) = hwnd {
        render_menu_layered(hwnd);
    }
}

pub fn destroy() {
    let hwnd = GLASS_MENU.with(|slot| slot.borrow().as_ref().map(|s| s.hwnd).unwrap_or(null_mut()));
    if !hwnd.is_null() {
        // SAFETY: Destroying popup menu window on app shutdown; `WM_NCDESTROY` frees resources.
        unsafe { DestroyWindow(hwnd) };
    }
}

fn ensure_menu_window(tray_owner: HWND) -> HWND {
    let existing = GLASS_MENU.with(|slot| {
        let borrow = slot.borrow();
        let state = borrow.as_ref()?;
        // SAFETY: Checking window handle validity.
        if unsafe { IsWindow(state.hwnd) } != 0 {
            Some(state.hwnd)
        } else {
            None
        }
    });
    if let Some(hwnd) = existing {
        return hwnd;
    }

    // SAFETY: `GetModuleHandleW(null)` returns current module handle.
    let hinstance = unsafe { GetModuleHandleW(null()) };
    let class_name = to_wide_null("AutoHotkeyBrowserGlassMenu");

    REGISTER_MENU_CLASS.call_once(|| {
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(tray_menu_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
        };
        // SAFETY: Registering the layered Liquid Glass tray menu window class once.
        unsafe { RegisterClassW(&wc) };
    });

    let dpi = query_dpi(tray_owner);
    // SAFETY: Creating a hidden borderless topmost `WS_EX_LAYERED` popup for the glass menu.
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class_name.as_ptr(),
            null(),
            WS_POPUP,
            0,
            0,
            s(MENU_LOGICAL_W, dpi),
            s(MENU_LOGICAL_H, dpi),
            tray_owner,
            null_mut(),
            hinstance,
            null(),
        )
    };

    if !hwnd.is_null() {
        GLASS_MENU.with(|slot| {
            if let Some(ref mut state) = *slot.borrow_mut() {
                state.tray_owner = tray_owner;
            }
        });
    }
    hwnd
}

unsafe extern "system" fn tray_menu_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let result = std::panic::catch_unwind(|| match msg {
        WM_CREATE => {
            init_menu_state(hwnd);
            Some(0)
        }
        WM_ERASEBKGND => Some(1),
        WM_PAINT => {
            // SAFETY: Validating layered menu paint rect; presentation uses `UpdateLayeredWindow`.
            unsafe { ValidateRect(hwnd, null()) };
            Some(0)
        }
        WM_ACTIVATE => {
            let state_code = (wparam & 0xFFFF) as u32;
            if state_code == WA_INACTIVE {
                hide();
            }
            Some(0)
        }
        WM_KEYDOWN => {
            if (wparam as u16) == VK_ESCAPE {
                hide();
            }
            Some(0)
        }
        WM_TIMER if wparam == MENU_ANIM_TIMER_ID => {
            step_menu_animation(hwnd);
            Some(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            handle_menu_move(hwnd, x, y);
            Some(0)
        }
        WM_MOUSELEAVE => {
            let changed = GLASS_MENU.with(|slot| {
                let mut borrow = slot.borrow_mut();
                let Some(ref mut state) = *borrow else {
                    return false;
                };
                state.tracking_mouse = false;
                state.hovered.take().is_some()
            });
            if changed {
                render_menu_layered(hwnd);
            }
            Some(0)
        }
        WM_SETCURSOR => {
            let hit_code = (lparam & 0xFFFF) as u16;
            if hit_code == 1 {
                let over_item = GLASS_MENU
                    .with(|slot| slot.borrow().as_ref().and_then(|s| s.hovered).is_some());
                let cursor_id = if over_item { IDC_HAND } else { IDC_ARROW };
                // SAFETY: Setting pointer cursor over interactive glass menu items.
                unsafe { SetCursor(LoadCursorW(null_mut(), cursor_id)) };
                return Some(1);
            }
            None
        }
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let hit = GLASS_MENU.with(|slot| {
                let mut borrow = slot.borrow_mut();
                let state = borrow.as_mut()?;
                let item = hit_test(x, y, state.dpi);
                state.pressed = item;
                item
            });
            if hit.is_some() {
                // SAFETY: Capturing mouse for tactile press feedback on glass menu items.
                unsafe { SetCapture(hwnd) };
                render_menu_layered(hwnd);
            }
            Some(0)
        }
        WM_LBUTTONUP => {
            let x = (lparam & 0xFFFF) as i16 as i32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            // Extract pressed item BEFORE `ReleaseCapture()` (which synchronously fires WM_CAPTURECHANGED).
            let (activated, tray_owner) = GLASS_MENU.with(|slot| {
                let mut borrow = slot.borrow_mut();
                let Some(ref mut state) = *borrow else {
                    return (None, null_mut());
                };
                let pressed = state.pressed.take();
                let released = hit_test(x, y, state.dpi);
                let act = if pressed == released { pressed } else { None };
                (act, state.tray_owner)
            });
            // SAFETY: Releasing pointer capture after extracting pressed item.
            unsafe { ReleaseCapture() };

            if let Some(item) = activated {
                execute_menu_item(hwnd, tray_owner, item);
            } else {
                render_menu_layered(hwnd);
            }
            Some(0)
        }
        WM_CAPTURECHANGED => {
            let had = GLASS_MENU.with(|slot| {
                slot.borrow_mut()
                    .as_mut()
                    .and_then(|s| s.pressed.take())
                    .is_some()
            });
            if had {
                render_menu_layered(hwnd);
            }
            Some(0)
        }
        WM_NCDESTROY => {
            cleanup_menu_state();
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
            // SAFETY: Safe fallback after caught panic.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

fn init_menu_state(hwnd: HWND) {
    let dpi = query_dpi(hwnd);
    let win_w = s(MENU_LOGICAL_W, dpi);
    let win_h = s(MENU_LOGICAL_H, dpi);
    let font_item = font::create_antialiased(s(14, dpi), 400);
    let font_item_bold = font::create_antialiased(s(14, dpi), 700);

    GLASS_MENU.with(|slot| {
        *slot.borrow_mut() = Some(GlassMenuState {
            hwnd,
            tray_owner: null_mut(),
            dpi,
            win_w,
            win_h,
            font_item,
            font_item_bold,
            frame_dib: DibSurface::new(win_w, win_h),
            text_dib: DibSurface::new(win_w * 2, s(120, dpi).max(160)),
            hovered: None,
            pressed: None,
            tracking_mouse: false,
            enabled_anim: if app::is_enabled() { 1.0 } else { 0.0 },
            startup_anim: if startup::is_startup_enabled() {
                1.0
            } else {
                0.0
            },
            anim_active: false,
        });
    });
}

fn execute_menu_item(hwnd: HWND, tray_owner: HWND, item: MenuItem) {
    match item {
        MenuItem::OpenApp => {
            hide();
            main_window::open_or_focus(tray_owner);
        }
        MenuItem::ToggleEnabled => {
            app::toggle_enabled();
            main_window::refresh_if_open();
            start_menu_anim(hwnd);
            render_menu_layered(hwnd);
        }
        MenuItem::ToggleStartup => {
            let next = !startup::is_startup_enabled();
            let _ = startup::set_startup_enabled(next);
            main_window::refresh_if_open();
            start_menu_anim(hwnd);
            render_menu_layered(hwnd);
        }
        MenuItem::ExitApp => {
            hide();
            if !tray_owner.is_null() {
                // SAFETY: Posting close to the tray owner window to exit cleanly.
                unsafe { PostMessageW(tray_owner, WM_CLOSE, 0, 0) };
            }
        }
    }
}

fn start_menu_anim(hwnd: HWND) {
    let start = GLASS_MENU.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(ref mut state) = *borrow else {
            return false;
        };
        if state.anim_active {
            false
        } else {
            state.anim_active = true;
            true
        }
    });
    if start {
        // SAFETY: Starting 60fps animation timer only while menu toggle glides.
        unsafe { SetTimer(hwnd, MENU_ANIM_TIMER_ID, 16, None) };
    }
}

fn step_menu_animation(hwnd: HWND) {
    let target_en = if app::is_enabled() { 1.0f32 } else { 0.0f32 };
    let target_st = if startup::is_startup_enabled() {
        1.0f32
    } else {
        0.0f32
    };
    let done = GLASS_MENU.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(ref mut state) = *borrow else {
            return true;
        };
        let d1 = step_spring(&mut state.enabled_anim, target_en);
        let d2 = step_spring(&mut state.startup_anim, target_st);
        let all = d1 && d2;
        if all {
            state.anim_active = false;
        }
        all
    });
    if done {
        // SAFETY: Stopping menu animation timer once settled.
        unsafe { KillTimer(hwnd, MENU_ANIM_TIMER_ID) };
    }
    render_menu_layered(hwnd);
}

fn step_spring(cur: &mut f32, target: f32) -> bool {
    let diff = target - *cur;
    if diff.abs() < 0.015 {
        *cur = target;
        true
    } else {
        *cur = (*cur + diff * 0.30).clamp(0.0, 1.0);
        false
    }
}

fn handle_menu_move(hwnd: HWND, x: i32, y: i32) {
    let (changed, needs_track) = GLASS_MENU.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(ref mut state) = *borrow else {
            return (false, false);
        };
        let hit = hit_test(x, y, state.dpi);
        let changed = hit != state.hovered;
        state.hovered = hit;
        let track = !state.tracking_mouse;
        if track {
            state.tracking_mouse = true;
        }
        (changed, track)
    });

    if needs_track {
        let mut tme = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: hwnd,
            dwHoverTime: 0,
        };
        // SAFETY: Tracking pointer leave on popup menu.
        unsafe { TrackMouseEvent(&mut tme) };
    }

    if changed {
        render_menu_layered(hwnd);
    }
}

fn hit_test(x: i32, y: i32, dpi: i32) -> Option<MenuItem> {
    if RECT_OPEN.contains(x, y, dpi) {
        return Some(MenuItem::OpenApp);
    }
    if RECT_ENABLED.contains(x, y, dpi) {
        return Some(MenuItem::ToggleEnabled);
    }
    if RECT_STARTUP.contains(x, y, dpi) {
        return Some(MenuItem::ToggleStartup);
    }
    if RECT_EXIT.contains(x, y, dpi) {
        return Some(MenuItem::ExitApp);
    }
    None
}

fn render_menu_layered(hwnd: HWND) {
    GLASS_MENU.with(|slot| {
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
            let dpi = state.dpi;
            let t = i18n::strings(app::current_lang());

            canvas.clear_transparent();
            canvas.draw_liquid_glass_shell(
                sf(MENU_PAD as f32, dpi),
                sf(MENU_PAD as f32, dpi),
                sf(MENU_CARD_W as f32, dpi),
                sf(MENU_CARD_H as f32, dpi),
                sf(18.0, dpi),
                sf(MENU_PAD as f32, dpi),
                Rgba::new(18, 24, 38, 138),
                Rgba::new(10, 15, 25, 156),
            );

            let text_primary = Rgba::new(252, 254, 255, 254);
            let hairline = Rgba::new(255, 255, 255, 42);

            // Item 1: Buka AutoHotkey-Browser
            draw_menu_hover(
                &mut canvas,
                RECT_OPEN,
                state.hovered == Some(MenuItem::OpenApp),
                false,
                dpi,
            );
            canvas.draw_brand_icon(
                sf((MENU_PAD + 18) as f32, dpi),
                sf((MENU_PAD + 18) as f32, dpi),
                sf(18.0, dpi),
            );
            canvas.draw_text(
                state.font_item_bold,
                text_primary,
                t.menu_open_app,
                s(MENU_PAD + 44, dpi),
                s(RECT_OPEN.t, dpi),
                s(198, dpi),
                s(38, dpi),
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );

            canvas.fill_rect(
                s(MENU_PAD + 14, dpi),
                s(MENU_PAD + 52, dpi),
                s(230, dpi),
                1,
                hairline,
            );

            // Item 2: Aktifkan Pengalihan + live mini Liquid Glass toggle
            let en_hover = state.hovered == Some(MenuItem::ToggleEnabled);
            draw_menu_hover(&mut canvas, RECT_ENABLED, en_hover, false, dpi);
            canvas.draw_text(
                state.font_item,
                text_primary,
                t.menu_enable_remap,
                s(MENU_PAD + 18, dpi),
                s(RECT_ENABLED.t, dpi),
                s(164, dpi),
                s(38, dpi),
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            canvas.draw_liquid_toggle(
                sf((MENU_PAD + 192) as f32, dpi),
                sf((MENU_PAD + 66) as f32, dpi),
                sf(48.0, dpi),
                sf(22.0, dpi),
                state.enabled_anim,
                en_hover,
                state.pressed == Some(MenuItem::ToggleEnabled),
            );

            // Item 3: Buka saat menyala + live mini Liquid Glass toggle
            let st_hover = state.hovered == Some(MenuItem::ToggleStartup);
            draw_menu_hover(&mut canvas, RECT_STARTUP, st_hover, false, dpi);
            canvas.draw_text(
                state.font_item,
                text_primary,
                t.menu_startup,
                s(MENU_PAD + 18, dpi),
                s(RECT_STARTUP.t, dpi),
                s(164, dpi),
                s(38, dpi),
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            canvas.draw_liquid_toggle(
                sf((MENU_PAD + 192) as f32, dpi),
                sf((MENU_PAD + 108) as f32, dpi),
                sf(48.0, dpi),
                sf(22.0, dpi),
                state.startup_anim,
                st_hover,
                state.pressed == Some(MenuItem::ToggleStartup),
            );

            canvas.fill_rect(
                s(MENU_PAD + 14, dpi),
                s(MENU_PAD + 144, dpi),
                s(230, dpi),
                1,
                hairline,
            );

            // Item 4: Keluar (destructive translucent red hover)
            let ex_hover = state.hovered == Some(MenuItem::ExitApp);
            draw_menu_hover(&mut canvas, RECT_EXIT, ex_hover, true, dpi);
            canvas.draw_text(
                state.font_item_bold,
                Rgba::rgb(255, 126, 126),
                t.menu_exit,
                s(MENU_PAD + 18, dpi),
                s(RECT_EXIT.t, dpi),
                s(220, dpi),
                s(38, dpi),
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );

            frame.present_layered(hwnd);
        }
    });
}

fn draw_menu_hover(
    canvas: &mut GlassCanvas<'_>,
    rect: BoxRect,
    hovered: bool,
    destructive: bool,
    dpi: i32,
) {
    if !hovered {
        return;
    }
    let (top, bot, rim) = if destructive {
        (
            Rgba::new(255, 76, 76, 66),
            Rgba::new(220, 48, 48, 34),
            Rgba::new(255, 172, 172, 255),
        )
    } else {
        (
            Rgba::new(255, 255, 255, 50),
            Rgba::new(255, 255, 255, 22),
            Rgba::rgb(255, 255, 255),
        )
    };
    canvas.draw_glass_panel(
        sf(rect.l as f32, dpi),
        sf(rect.t as f32, dpi),
        sf((rect.r - rect.l) as f32, dpi),
        sf((rect.b - rect.t) as f32, dpi),
        sf(11.0, dpi),
        top,
        bot,
        rim,
        0.88,
    );
}

fn cleanup_menu_state() {
    GLASS_MENU.with(|slot| {
        if let Some(state) = slot.borrow_mut().take() {
            // SAFETY: Freeing GDI fonts owned by the glass popup menu.
            unsafe {
                if !state.font_item.is_null() {
                    DeleteObject(state.font_item);
                }
                if !state.font_item_bold.is_null() {
                    DeleteObject(state.font_item_bold);
                }
            }
        }
    });
}

fn query_dpi(hwnd: HWND) -> i32 {
    if !hwnd.is_null() {
        // SAFETY: Querying window DPI (>= 96) with fallback to 96.
        let dpi = unsafe { GetDpiForWindow(hwnd) } as i32;
        if dpi >= 96 {
            return dpi;
        }
    }
    96
}

fn clamped_menu_pos(cursor_x: i32, cursor_y: i32, w: i32, h: i32) -> (i32, i32) {
    let mut work = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    };
    // SAFETY: Querying desktop work area to keep popup menu fully visible above taskbar.
    unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut work).cast(), 0) };

    let margin = 4;
    let preferred_x = cursor_x - (w / 2);
    let preferred_y = cursor_y - h - 4;

    let x = preferred_x.clamp(work.left + margin, (work.right - w - margin).max(work.left));
    let y = if preferred_y >= work.top + margin {
        preferred_y.min(work.bottom - h - margin)
    } else {
        (cursor_y + 4)
            .min(work.bottom - h - margin)
            .max(work.top + margin)
    };
    (x, y)
}
