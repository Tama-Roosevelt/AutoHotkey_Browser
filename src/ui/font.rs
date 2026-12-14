use core::ptr::null;

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Graphics::Gdi::{
    AddFontMemResourceEx, CreateFontW, RemoveFontMemResourceEx, CLEARTYPE_NATURAL_QUALITY,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, FF_ROMAN, HFONT, OUT_DEFAULT_PRECIS,
};

use crate::platform::to_wide_null;

pub const FAMILY_NAME: &str = "Times New Roman";

const TIMES_REGULAR: &[u8] = include_bytes!("../../assets/Times New Roman/times.ttf");
const TIMES_BOLD: &[u8] = include_bytes!("../../assets/Times New Roman/timesbd.ttf");
const TIMES_ITALIC: &[u8] = include_bytes!("../../assets/Times New Roman/timesi.ttf");
const TIMES_BOLD_ITALIC: &[u8] = include_bytes!("../../assets/Times New Roman/timesbi.ttf");

/// Registers bundled Times New Roman font faces privately in process memory (`AddFontMemResourceEx`)
/// without writing to `%WINDIR%\Fonts` or touching Windows Registry, and unregisters on drop.
pub struct BundledFontGuard {
    handles: Vec<HANDLE>,
}

impl BundledFontGuard {
    pub fn register() -> Self {
        let mut handles = Vec::with_capacity(4);
        for bytes in [TIMES_REGULAR, TIMES_BOLD, TIMES_ITALIC, TIMES_BOLD_ITALIC] {
            let mut count = 0u32;
            // SAFETY: Static `'static` TTF byte slices remain valid for the process lifetime;
            // `count` points to valid stack `u32`, and non-null returned handles are released in `Drop`.
            let handle = unsafe {
                AddFontMemResourceEx(
                    bytes.as_ptr().cast(),
                    bytes.len() as u32,
                    null(),
                    &raw mut count,
                )
            };
            if !handle.is_null() {
                handles.push(handle);
            }
        }
        Self { handles }
    }
}

impl Drop for BundledFontGuard {
    fn drop(&mut self) {
        for handle in self.handles.drain(..) {
            // SAFETY: Each handle was obtained from `AddFontMemResourceEx` and removed once.
            unsafe { RemoveFontMemResourceEx(handle) };
        }
    }
}

/// Creates a 2x-supersampled ClearType Natural Times New Roman `HFONT` for `GlassCanvas`.
/// Rendering at 2x bypasses TrueType `gasp` anti-aliasing cutoffs at <=17ppem and yields
/// print-smooth serif curves after 2x2 subpixel box-downsampling.
pub fn create_antialiased(height: i32, weight: i32) -> HFONT {
    let face = to_wide_null(FAMILY_NAME);
    // SAFETY: Caller owns the returned `HFONT` and frees it via `DeleteObject`.
    unsafe {
        CreateFontW(
            -(height.max(1) * 2),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_NATURAL_QUALITY,
            (DEFAULT_PITCH | FF_ROMAN) as u32,
            face.as_ptr(),
        )
    }
}
