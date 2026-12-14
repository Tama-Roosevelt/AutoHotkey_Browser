use core::mem::{size_of, zeroed};
use core::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    VK_CONTROL, VK_LSHIFT, VK_MENU, VK_NEXT, VK_PRIOR, VK_RSHIFT,
};

use crate::core::state_machine::SyntheticOp;

/// Magic signature stamped on `dwExtraInfo` so the hook ignores our own injected keys.
pub const INJECTED_SIGNATURE: usize = 0x4148_4252;
const VK_MENU_MASK_KEY: u16 = 0xE8;

static CTRL_HELD_ATOMIC: AtomicBool = AtomicBool::new(false);

pub fn set_ctrl_held_flag(held: bool) {
    CTRL_HELD_ATOMIC.store(held, Ordering::SeqCst);
}

pub fn execute_ops(ops: &[SyntheticOp]) {
    if ops.is_empty() {
        return;
    }

    let mut inputs = Vec::with_capacity(ops.len() * 2);
    for &op in ops {
        match op {
            SyntheticOp::ReleaseAlt => {
                inputs.push(keyboard_input(VK_MENU, true, false));
            }
            SyntheticOp::TapMenuMaskKey => {
                inputs.push(keyboard_input(VK_MENU_MASK_KEY, false, false));
                inputs.push(keyboard_input(VK_MENU_MASK_KEY, true, false));
            }
            SyntheticOp::HoldCtrl => {
                inputs.push(keyboard_input(VK_CONTROL, false, false));
            }
            SyntheticOp::ReleaseCtrl => {
                inputs.push(keyboard_input(VK_CONTROL, true, false));
            }
            SyntheticOp::TapNextTab => {
                inputs.push(keyboard_input(VK_NEXT, false, true));
                inputs.push(keyboard_input(VK_NEXT, true, true));
            }
            SyntheticOp::TapPrevTab => {
                inputs.push(keyboard_input(VK_PRIOR, false, true));
                inputs.push(keyboard_input(VK_PRIOR, true, true));
            }
            SyntheticOp::ReleaseLeftShift => {
                inputs.push(keyboard_input(VK_LSHIFT, true, false));
            }
            SyntheticOp::PressLeftShift => {
                inputs.push(keyboard_input(VK_LSHIFT, false, false));
            }
            SyntheticOp::ReleaseRightShift => {
                inputs.push(keyboard_input(VK_RSHIFT, true, false));
            }
            SyntheticOp::PressRightShift => {
                inputs.push(keyboard_input(VK_RSHIFT, false, false));
            }
        }
    }

    // SAFETY: `inputs` is a contiguous slice of valid `INPUT` structs with exact element count and size.
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            size_of::<INPUT>() as i32,
        );
    }
}

pub fn emergency_release_ctrl() {
    if CTRL_HELD_ATOMIC.swap(false, Ordering::SeqCst) {
        execute_ops(&[SyntheticOp::ReleaseCtrl, SyntheticOp::TapMenuMaskKey]);
    }
}

fn keyboard_input(vk: u16, key_up: bool, extended: bool) -> INPUT {
    // SAFETY: `INPUT` is a C POD union struct; zero-initialization leaves unused union fields valid.
    let mut ki: KEYBDINPUT = unsafe { zeroed() };
    ki.wVk = vk;
    let mut flags = 0;
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if key_up {
        flags |= KEYEVENTF_KEYUP;
    }
    ki.dwFlags = flags;
    ki.dwExtraInfo = INJECTED_SIGNATURE;

    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki },
    }
}
