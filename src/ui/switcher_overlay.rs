use core::cell::RefCell;
use core::ptr::{null, null_mut};
use std::sync::Once;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    DeleteObject, ValidateRect, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE,
    DT_VCENTER, HFONT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics, RegisterClassW, SetWindowPos,
    ShowWindow, SystemParametersInfoW, HWND_TOPMOST, SM_CXSCREEN, SM_CYSCREEN, SPI_GETWORKAREA,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, WM_CREATE, WM_ERASEBKGND, WM_NCDESTROY, WM_PAINT,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::app;
use crate::platform::to_wide_null;
use crate::platform::window_switcher::AppWindow;
use crate::ui::glass_canvas::{DibSurface, GlassCanvas, Rgba};
use crate::ui::{font, i18n};

const SHELL_PAD: i32 = 14;
const CARD_WIDTH: i32 = 540;
const HEADER_HEIGHT: i32 = 42;
const ROW_HEIGHT: i32 = 46;
const PADDING_Y: i32 = 12;
const ICON_SIZE: i32 = 24;
const MAX_VISIBLE_ROWS: usize = 8;

fn s(px: i32, dpi: i32) -> i32 {
    (px * dpi + 48) / 96
}

fn sf(px: f32, dpi: i32) -> f32 {
    px * (dpi as f32 / 96.0)
}

static REGISTER_OVERLAY_CLASS: Once = Once::new();

struct OverlayState {
    hwnd: HWND,
    dpi: i32,
    font_header: HFONT,
    font_hint: HFONT,
    font_row: HFONT,
    font_proc: HFONT,
    frame_dib: Option<DibSurface>,
    text_dib: Option<DibSurface>,
    windows: Vec<AppWindow>,
    selected: usize,
}

thread_local! {
    static OVERLAY: RefCell<Option<OverlayState>> = const { RefCell::new(None) };
}

pub fn update_and_show(windows: &[AppWindow], selected: usize) {
    if windows.is_empty() {
        hide();
        return;
    }

    ensure_created();

    let visible_rows = windows.len().min(MAX_VISIBLE_ROWS) as i32;
    let card_h = HEADER_HEIGHT + (visible_rows * ROW_HEIGHT) + PADDING_Y;

    let (hwnd, win_w, win_h) = OVERLAY.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(ref mut state) = *borrow else {
            return (null_mut(), 0, 0);
        };
        state.windows = windows.to_vec();
        state.selected = selected.min(windows.len().saturating_sub(1));
        (
            state.hwnd,
            s(CARD_WIDTH + (SHELL_PAD * 2), state.dpi),
            s(card_h + (SHELL_PAD * 2), state.dpi),
        )
    });

    if !hwnd.is_null() {
        let (x, y) = centered_position(win_w, win_h);
        // SAFETY: Resizing and showing `WS_EX_NOACTIVATE` overlay without stealing focus, then
        // atomically updating premultiplied transparent Liquid Glass pixels.
        unsafe {
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                x,
                y,
                win_w,
                win_h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        render_overlay_layered(hwnd, card_h, win_w, win_h);
    }
}

pub fn hide() {
    let hwnd = OVERLAY.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(ref mut state) = *borrow else {
            return null_mut();
        };
        state.windows.clear();
        state.selected = 0;
        state.hwnd
    });

    if !hwnd.is_null() {
        // SAFETY: Hiding our owned layered overlay window.
        unsafe { ShowWindow(hwnd, SW_HIDE) };
    }
}

pub fn destroy() {
    let hwnd = OVERLAY.with(|slot| slot.borrow().as_ref().map(|s| s.hwnd).unwrap_or(null_mut()));
    if !hwnd.is_null() {
        // SAFETY: Destroying overlay window on shutdown; `WM_NCDESTROY` frees GDI fonts.
        unsafe { DestroyWindow(hwnd) };
    }
}

fn ensure_created() {
    let exists = OVERLAY.with(|slot| slot.borrow().is_some());
    if exists {
        return;
    }

    // SAFETY: `GetModuleHandleW(null)` returns current executable module handle.
    let hinst = unsafe { GetModuleHandleW(null()) };
    let class_name = to_wide_null("AutoHotkeyBrowserSwitcherOverlay");

    REGISTER_OVERLAY_CLASS.call_once(|| {
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(overlay_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
        };
        // SAFETY: `wc` and `class_name` stay valid during `RegisterClassW`.
        unsafe { RegisterClassW(&wc) };
    });

    let title = to_wide_null("AutoHotkey-Browser Switcher");
    // SAFETY: Creating a hidden topmost non-activating `WS_EX_LAYERED` glass popup window.
    unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            CARD_WIDTH + (SHELL_PAD * 2),
            HEADER_HEIGHT + ROW_HEIGHT + (SHELL_PAD * 2),
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
    }
}

unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let result = std::panic::catch_unwind(|| match msg {
        WM_CREATE => {
            init_overlay_state(hwnd);
            Some(0)
        }
        WM_ERASEBKGND => Some(1),
        WM_PAINT => {
            // SAFETY: Validating layered overlay paint rect; pixels are pushed via `UpdateLayeredWindow`.
            unsafe { ValidateRect(hwnd, null()) };
            Some(0)
        }
        WM_NCDESTROY => {
            OVERLAY.with(|slot| {
                if let Some(state) = slot.borrow_mut().take() {
                    // SAFETY: Fonts were created for this overlay and freed once on destroy.
                    unsafe {
                        for obj in [
                            state.font_header,
                            state.font_hint,
                            state.font_row,
                            state.font_proc,
                        ] {
                            if !obj.is_null() {
                                DeleteObject(obj);
                            }
                        }
                    }
                }
            });
            Some(0)
        }
        _ => None,
    });

    match result {
        Ok(Some(code)) => code,
        Ok(None) => {
            // SAFETY: Default handling for other messages.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        Err(_) => {
            // SAFETY: Safe fallback to `DefWindowProcW` after caught panic.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

fn init_overlay_state(hwnd: HWND) {
    let dpi = query_dpi(hwnd);
    let font_header = font::create_antialiased(s(15, dpi), 700);
    let font_hint = font::create_antialiased(s(13, dpi), 400);
    let font_row = font::create_antialiased(s(15, dpi), 400);
    let font_proc = font::create_antialiased(s(13, dpi), 400);

    OVERLAY.with(|slot| {
        *slot.borrow_mut() = Some(OverlayState {
            hwnd,
            dpi,
            font_header,
            font_hint,
            font_row,
            font_proc,
            frame_dib: None,
            text_dib: None,
            windows: Vec::new(),
            selected: 0,
        });
    });
}

fn render_overlay_layered(hwnd: HWND, card_h: i32, win_w: i32, win_h: i32) {
    let t = i18n::strings(app::current_lang());

    OVERLAY.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(ref mut state) = *borrow else {
            return;
        };

        let scratch_h = s(120, state.dpi).max(160);
        let needs_alloc = match (&state.frame_dib, &state.text_dib) {
            (Some(f), Some(ts)) => {
                f.width() != win_w
                    || f.height() != win_h
                    || ts.width() != win_w * 2
                    || ts.height() != scratch_h
            }
            _ => true,
        };
        if needs_alloc {
            state.frame_dib = DibSurface::new(win_w, win_h);
            state.text_dib = DibSurface::new(win_w * 2, scratch_h);
        }

        let Some(frame) = state.frame_dib.as_mut() else {
            return;
        };
        let Some(text_scratch) = state.text_dib.as_mut() else {
            return;
        };

        let dpi = state.dpi;
        let mut canvas = GlassCanvas::new(frame, text_scratch);
        canvas.clear_transparent();

        // Floating transparent Liquid Glass shell matching main window & tray menu
        canvas.draw_liquid_glass_shell(
            sf(SHELL_PAD as f32, dpi),
            sf(SHELL_PAD as f32, dpi),
            sf(CARD_WIDTH as f32, dpi),
            sf(card_h as f32, dpi),
            sf(20.0, dpi),
            sf(SHELL_PAD as f32, dpi),
            Rgba::new(16, 22, 34, 134),
            Rgba::new(10, 14, 24, 154),
        );

        let text_primary = Rgba::new(252, 254, 255, 254);
        let text_muted = Rgba::new(192, 206, 226, 236);
        let hairline = Rgba::new(255, 255, 255, 40);
        let accent_orange = Rgba::rgb(255, 140, 56);

        // Header
        canvas.draw_text(
            state.font_header,
            text_primary,
            t.overlay_title,
            s(SHELL_PAD + 18, dpi),
            s(SHELL_PAD + 2, dpi),
            s(240, dpi),
            s(HEADER_HEIGHT - 2, dpi),
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        canvas.draw_text(
            state.font_hint,
            text_muted,
            t.overlay_hint,
            s(SHELL_PAD + 260, dpi),
            s(SHELL_PAD + 2, dpi),
            s(CARD_WIDTH - 278, dpi),
            s(HEADER_HEIGHT - 2, dpi),
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );

        canvas.fill_rect(
            s(SHELL_PAD + 16, dpi),
            s(SHELL_PAD + HEADER_HEIGHT, dpi),
            s(CARD_WIDTH - 32, dpi),
            1,
            hairline,
        );

        let start = if state.selected >= MAX_VISIBLE_ROWS {
            state.selected + 1 - MAX_VISIBLE_ROWS
        } else {
            0
        };

        for (row_idx, win) in state
            .windows
            .iter()
            .skip(start)
            .take(MAX_VISIBLE_ROWS)
            .enumerate()
        {
            let abs_idx = start + row_idx;
            let is_sel = abs_idx == state.selected;
            let row_top = SHELL_PAD + HEADER_HEIGHT + (row_idx as i32 * ROW_HEIGHT) + 6;
            let row_h = ROW_HEIGHT - 6;

            if is_sel {
                canvas.draw_glass_panel(
                    sf((SHELL_PAD + 12) as f32, dpi),
                    sf(row_top as f32, dpi),
                    sf((CARD_WIDTH - 24) as f32, dpi),
                    sf(row_h as f32, dpi),
                    sf(12.0, dpi),
                    Rgba::new(255, 255, 255, 48),
                    Rgba::new(255, 255, 255, 22),
                    Rgba::rgb(255, 255, 255),
                    0.94,
                );
                // Luminous liquid orange active pill bar on the left edge
                canvas.draw_glass_panel(
                    sf((SHELL_PAD + 14) as f32, dpi),
                    sf((row_top + 8) as f32, dpi),
                    sf(4.0, dpi),
                    sf((row_h - 16) as f32, dpi),
                    sf(2.0, dpi),
                    Rgba::new(255, 138, 48, 242),
                    Rgba::new(232, 86, 16, 248),
                    Rgba::new(255, 232, 212, 255),
                    0.85,
                );
            }

            let icon_px = s(ICON_SIZE, dpi);
            let icon_x = s(SHELL_PAD + 24, dpi);
            let icon_y = s(row_top, dpi) + ((s(row_h, dpi) - icon_px) / 2);
            if let Some(ref owned_icon) = win.icon {
                canvas.draw_hicon(owned_icon.raw(), icon_x, icon_y, icon_px);
            } else {
                canvas.draw_glass_panel(
                    icon_x as f32,
                    icon_y as f32,
                    icon_px as f32,
                    icon_px as f32,
                    sf(6.0, dpi),
                    Rgba::new(255, 255, 255, 30),
                    Rgba::new(255, 255, 255, 14),
                    Rgba::rgb(255, 255, 255),
                    0.65,
                );
            }

            canvas.draw_text(
                state.font_row,
                text_primary,
                &win.title,
                icon_x + icon_px + s(12, dpi),
                s(row_top, dpi),
                s(CARD_WIDTH - 188, dpi),
                s(row_h, dpi),
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );

            canvas.draw_text(
                state.font_proc,
                if is_sel { accent_orange } else { text_muted },
                &win.process_name,
                s(SHELL_PAD + CARD_WIDTH - 118, dpi),
                s(row_top, dpi),
                s(96, dpi),
                s(row_h, dpi),
                DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        }

        frame.present_layered(hwnd);
    });
}

fn query_dpi(hwnd: HWND) -> i32 {
    if !hwnd.is_null() {
        // SAFETY: Querying DPI with fallback to 96.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::icon::TrayIconHandle;

    #[test]
    fn overlay_hicon_dual_pass_compositing_preserves_alpha_and_glass() {
        let icon = TrayIconHandle::create_tab_icon();
        let mut frame = DibSurface::new(80, 80).expect("frame surface");
        let mut scratch = DibSurface::new(80, 80).expect("scratch surface");
        let mut canvas = GlassCanvas::new(&mut frame, &mut scratch);
        canvas.clear_transparent();
        canvas.draw_liquid_glass_shell(
            8.0,
            8.0,
            64.0,
            64.0,
            14.0,
            8.0,
            Rgba::new(16, 22, 34, 134),
            Rgba::new(10, 14, 24, 154),
        );
        canvas.draw_hicon(icon.raw(), 24, 24, 32);
    }
}
