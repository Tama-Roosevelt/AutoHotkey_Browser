pub mod foreground;
pub mod hook;
pub mod input;
pub mod single_instance;
pub mod startup;
pub mod window_switcher;

pub fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(core::iter::once(0)).collect()
}
