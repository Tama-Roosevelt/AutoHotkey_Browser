use core::cell::RefCell;
use core::mem::zeroed;
use core::ptr::null_mut;
use std::path::PathBuf;

use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_RETURN};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, IsChild, TranslateMessage, MSG, WM_KEYDOWN,
};

use crate::config::{default_config_path, load_portable_settings, save_portable_settings, UiLang};
use crate::core::browser_filter::BrowserFilter;
use crate::core::state_machine::{
    AppSwitchAction, KeyEventKind, KeyboardStateMachine, PhysicalKey,
};
use crate::platform::foreground::ForegroundCache;
use crate::platform::hook::{ForegroundEventHook, KeyboardHook};
use crate::platform::input::{emergency_release_ctrl, execute_ops, set_ctrl_held_flag};
use crate::platform::single_instance::SingleInstanceGuard;
use crate::platform::window_switcher::{
    activate_window, current_foreground_hwnd, enumerate_app_windows, MruTracker, SwitchSession,
};
use crate::ui::tray::{self, TrayWindow};
use crate::ui::{main_window, switcher_overlay, tray_menu};

const MUTEX_NAME: &str = "AutoHotkey-Browser-UniqueMutex-99218";

struct RuntimeState {
    sm: KeyboardStateMachine,
    filter: BrowserFilter,
    lang: UiLang,
    foreground: ForegroundCache,
    mru: MruTracker,
    switch_session: SwitchSession,
    config_path: Option<PathBuf>,
}

thread_local! {
    static RUNTIME: RefCell<Option<RuntimeState>> = const { RefCell::new(None) };
}

pub fn run(cli_browsers: Option<&str>, start_minimized: bool) -> i32 {
    // Enable crisp Per-Monitor V2 DPI scaling before creating any Win32 window.
    // SAFETY: Standard Windows 10/11 DPI awareness configuration.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    std::panic::set_hook(Box::new(|_| {
        emergency_release_ctrl();
    }));

    let Ok(guard_opt) = SingleInstanceGuard::acquire(MUTEX_NAME) else {
        return 1;
    };
    let Some(_instance_guard) = guard_opt else {
        // If user relaunches the EXE manually, bring the existing app window to the front.
        if !start_minimized {
            tray::wake_existing_instance();
        }
        return 0;
    };

    let config_path = default_config_path();
    let loaded = load_portable_settings(cli_browsers, config_path.as_deref());
    let mut mru = MruTracker::default();
    mru.record(current_foreground_hwnd());

    RUNTIME.with(|slot| {
        *slot.borrow_mut() = Some(RuntimeState {
            sm: KeyboardStateMachine::new(true),
            filter: loaded.filter,
            lang: loaded.lang,
            foreground: ForegroundCache::new(),
            mru,
            switch_session: SwitchSession::default(),
            config_path,
        });
    });

    let _font_guard = crate::ui::font::BundledFontGuard::register();

    let Some(_keyboard_hook) = KeyboardHook::install() else {
        cleanup_runtime();
        return 1;
    };
    let _foreground_hook = ForegroundEventHook::install();

    let Some(tray_win) = TrayWindow::create() else {
        cleanup_runtime();
        return 1;
    };

    if !start_minimized {
        main_window::open_or_focus(tray_win.hwnd());
    }

    run_message_loop();

    prepare_shutdown();
    tray_menu::destroy();
    main_window::destroy();
    switcher_overlay::destroy();
    cleanup_runtime();
    0
}

pub fn handle_keyboard_hook(key: PhysicalKey, kind: KeyEventKind, llkhf_altdown: bool) -> bool {
    let (outcome, ctrl_held) = RUNTIME.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(ref mut state) = *borrow else {
            return (
                crate::core::state_machine::HookOutcome::pass_through(),
                false,
            );
        };

        let needs_browser_check =
            matches!(key, PhysicalKey::Tab | PhysicalKey::Backtick) && state.sm.is_enabled();
        let is_browser = if needs_browser_check {
            state.foreground.is_target_browser(&state.filter)
        } else {
            false
        };

        let outcome = state.sm.on_key_event(key, kind, llkhf_altdown, is_browser);
        let ctrl_held = state.sm.is_ctrl_held_down();
        (outcome, ctrl_held)
    });

    // Update atomic flag and dispatch Win32 actions only after dropping the RefCell borrow.
    set_ctrl_held_flag(ctrl_held);
    if !outcome.ops.is_empty() {
        execute_ops(&outcome.ops);
    }
    execute_app_switch(outcome.app_switch);
    outcome.suppress
}

pub fn handle_foreground_changed() {
    let fg_hwnd = current_foreground_hwnd();
    let (ops, ctrl_held) = RUNTIME.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(ref mut state) = *borrow else {
            return (Vec::new(), false);
        };
        state.foreground.invalidate();
        state.mru.record(fg_hwnd);

        let is_browser = if state.sm.is_ctrl_held_down() {
            state.foreground.is_target_browser(&state.filter)
        } else {
            false
        };
        let ops = state.sm.on_focus_changed(is_browser);
        (ops, state.sm.is_ctrl_held_down())
    });

    set_ctrl_held_flag(ctrl_held);
    if !ops.is_empty() {
        execute_ops(&ops);
    }
}

pub fn handle_watchdog_tick() {
    let (ops, app_switch, ctrl_held) = RUNTIME.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(ref mut state) = *borrow else {
            return (Vec::new(), AppSwitchAction::None, false);
        };
        if !state.sm.is_ctrl_held_down() && !state.sm.is_app_switch_active() {
            return (Vec::new(), AppSwitchAction::None, false);
        }
        let is_browser = if state.sm.is_ctrl_held_down() {
            state.foreground.is_target_browser(&state.filter)
        } else {
            false
        };
        let (ops, action) = state.sm.on_watchdog(is_browser);
        (ops, action, state.sm.is_ctrl_held_down())
    });

    set_ctrl_held_flag(ctrl_held);
    if !ops.is_empty() {
        execute_ops(&ops);
    }
    execute_app_switch(app_switch);
}

pub fn is_enabled() -> bool {
    RUNTIME.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|s| s.sm.is_enabled())
            .unwrap_or(false)
    })
}

pub fn toggle_enabled() {
    let (ops, app_switch, ctrl_held) = RUNTIME.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(ref mut state) = *borrow else {
            return (Vec::new(), AppSwitchAction::None, false);
        };
        let next = !state.sm.is_enabled();
        let (ops, action) = state.sm.set_enabled(next);
        (ops, action, state.sm.is_ctrl_held_down())
    });

    set_ctrl_held_flag(ctrl_held);
    if !ops.is_empty() {
        execute_ops(&ops);
    }
    execute_app_switch(app_switch);
}

pub fn current_lang() -> UiLang {
    RUNTIME.with(|slot| slot.borrow().as_ref().map(|s| s.lang).unwrap_or(UiLang::Id))
}

pub fn set_lang(lang: UiLang) {
    RUNTIME.with(|slot| {
        if let Some(ref mut state) = *slot.borrow_mut() {
            state.lang = lang;
        }
    });
}

pub fn current_browser_filter() -> BrowserFilter {
    RUNTIME.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|s| s.filter.clone())
            .unwrap_or_default()
    })
}

pub fn apply_browser_filter(new_filter: BrowserFilter) {
    let (ops, ctrl_held, save_target, lang) = RUNTIME.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(ref mut state) = *borrow else {
            return (Vec::new(), false, None, UiLang::Id);
        };
        state.filter = new_filter.clone();
        state.foreground.invalidate();

        let is_browser = if state.sm.is_ctrl_held_down() {
            state.foreground.is_target_browser(&state.filter)
        } else {
            false
        };
        let ops = state.sm.on_focus_changed(is_browser);
        (
            ops,
            state.sm.is_ctrl_held_down(),
            state.config_path.clone(),
            state.lang,
        )
    });

    set_ctrl_held_flag(ctrl_held);
    if !ops.is_empty() {
        execute_ops(&ops);
    }
    if let Some(path) = save_target {
        let _ = save_portable_settings(&path, &new_filter, lang);
    }
}

pub fn prepare_shutdown() {
    let (ops, app_switch) = RUNTIME.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(ref mut state) = *borrow else {
            return (Vec::new(), AppSwitchAction::None);
        };
        state.sm.force_release()
    });

    set_ctrl_held_flag(false);
    if !ops.is_empty() {
        execute_ops(&ops);
    }
    execute_app_switch(app_switch);
}

fn execute_app_switch(action: AppSwitchAction) {
    match action {
        AppSwitchAction::None => {}
        AppSwitchAction::Step { reverse } => {
            let existing = RUNTIME.with(|slot| {
                let mut borrow = slot.borrow_mut();
                let state = borrow.as_mut()?;
                if state.switch_session.is_active() {
                    state.switch_session.step(reverse);
                    Some((
                        state.switch_session.windows().to_vec(),
                        state.switch_session.selected_index(),
                    ))
                } else {
                    None
                }
            });

            if let Some((windows, selected)) = existing {
                switcher_overlay::update_and_show(&windows, selected);
                return;
            }

            let mru_snapshot = RUNTIME.with(|slot| {
                slot.borrow()
                    .as_ref()
                    .map(|s| s.mru.snapshot())
                    .unwrap_or_default()
            });

            let windows = enumerate_app_windows(&mru_snapshot);
            let started = RUNTIME.with(|slot| {
                let mut borrow = slot.borrow_mut();
                let state = borrow.as_mut()?;
                if state.switch_session.begin(windows, reverse) {
                    Some((
                        state.switch_session.windows().to_vec(),
                        state.switch_session.selected_index(),
                    ))
                } else {
                    None
                }
            });

            if let Some((list, selected)) = started {
                switcher_overlay::update_and_show(&list, selected);
            } else {
                switcher_overlay::hide();
            }
        }
        AppSwitchAction::Commit => {
            let target = RUNTIME.with(|slot| {
                let mut borrow = slot.borrow_mut();
                let state = borrow.as_mut()?;
                let hwnd = state.switch_session.selected_hwnd();
                state.switch_session.clear();
                hwnd
            });
            switcher_overlay::hide();
            if let Some(hwnd) = target {
                activate_window(hwnd);
            }
        }
        AppSwitchAction::Cancel => {
            RUNTIME.with(|slot| {
                if let Some(ref mut state) = *slot.borrow_mut() {
                    state.switch_session.clear();
                }
            });
            switcher_overlay::hide();
        }
    }
}

fn cleanup_runtime() {
    RUNTIME.with(|slot| {
        *slot.borrow_mut() = None;
    });
}

fn run_message_loop() {
    // SAFETY: `MSG` is a C POD struct; zero-initialization is valid.
    let mut msg: MSG = unsafe { zeroed() };
    loop {
        // SAFETY: `GetMessageW` blocks until a message or `WM_QUIT` arrives.
        let status = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
        if status <= 0 {
            break;
        }

        if msg.message == WM_KEYDOWN {
            let main_hwnd = main_window::active_window_hwnd();
            if !main_hwnd.is_null() {
                // SAFETY: Checking whether the keydown targets the main window or its child EDIT.
                let targets_main =
                    msg.hwnd == main_hwnd || unsafe { IsChild(main_hwnd, msg.hwnd) } != 0;
                if targets_main {
                    let vk = msg.wParam as u16;
                    if vk == VK_ESCAPE {
                        main_window::hide();
                        continue;
                    } else if vk == VK_RETURN {
                        main_window::trigger_save();
                        continue;
                    }
                }
            }
        }

        // SAFETY: Standard Win32 message translation and dispatch.
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
