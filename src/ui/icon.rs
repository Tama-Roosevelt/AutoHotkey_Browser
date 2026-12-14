use core::mem::size_of;
use core::ptr::{null, null_mut};

use windows_sys::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HBITMAP, RGBQUAD,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, DestroyIcon, LoadIconW, HICON, ICONINFO, IDI_APPLICATION,
};

pub struct TrayIconHandle {
    hicon: HICON,
    owned: bool,
}

impl TrayIconHandle {
    pub fn create_tab_icon() -> Self {
        if let Some(hicon) = build_programmatic_icon() {
            Self { hicon, owned: true }
        } else {
            // SAFETY: Loading the standard application icon as a safe fallback.
            let hicon = unsafe { LoadIconW(null_mut(), IDI_APPLICATION) };
            Self {
                hicon,
                owned: false,
            }
        }
    }

    pub fn raw(&self) -> HICON {
        self.hicon
    }
}

impl Drop for TrayIconHandle {
    fn drop(&mut self) {
        if self.owned && !self.hicon.is_null() {
            // SAFETY: `self.hicon` was created via `CreateIconIndirect` and is destroyed once.
            unsafe { DestroyIcon(self.hicon) };
        }
    }
}

fn build_programmatic_icon() -> Option<HICON> {
    const SIZE: usize = 32;
    const SAMPLES: usize = 4;
    let mut pixels = vec![[0u8; 4]; SIZE * SIZE];

    // 4x4 supersampled SDF rendering produces smooth rounded edges at 32x32 in Windows 11 tray.
    for py in 0..SIZE {
        for px in 0..SIZE {
            let mut sum_r = 0.0f32;
            let mut sum_g = 0.0f32;
            let mut sum_b = 0.0f32;
            let mut sum_a = 0.0f32;

            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let x = px as f32 + (sx as f32 + 0.5) / SAMPLES as f32;
                    let y = py as f32 + (sy as f32 + 0.5) / SAMPLES as f32;
                    let [r, g, b, a] = sample_tray_icon(x, y);
                    // Premultiplied alpha accumulation for clean edge anti-aliasing.
                    sum_r += r * a;
                    sum_g += g * a;
                    sum_b += b * a;
                    sum_a += a;
                }
            }

            let inv = 1.0 / (SAMPLES * SAMPLES) as f32;
            let a = (sum_a * inv).clamp(0.0, 1.0);
            if a > 0.001 {
                let r = (sum_r * inv / a).clamp(0.0, 1.0);
                let g = (sum_g * inv / a).clamp(0.0, 1.0);
                let b = (sum_b * inv / a).clamp(0.0, 1.0);
                pixels[py * SIZE + px] = [
                    (b * 255.0) as u8,
                    (g * 255.0) as u8,
                    (r * 255.0) as u8,
                    (a * 255.0) as u8,
                ];
            }
        }
    }

    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIZE as i32,
            biHeight: -(SIZE as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        bmiColors: [RGBQUAD {
            rgbBlue: 0,
            rgbGreen: 0,
            rgbRed: 0,
            rgbReserved: 0,
        }],
    };

    let mut bits_ptr: *mut core::ffi::c_void = null_mut();
    // SAFETY: `bmi` is initialized and `bits_ptr` receives the DIB memory owned by `hbm_color`.
    let hbm_color: HBITMAP = unsafe {
        CreateDIBSection(
            null_mut(),
            &bmi,
            DIB_RGB_COLORS,
            &mut bits_ptr,
            null_mut(),
            0,
        )
    };
    if hbm_color.is_null() || bits_ptr.is_null() {
        if !hbm_color.is_null() {
            // SAFETY: Cleaning up failed DIB handle.
            unsafe { DeleteObject(hbm_color) };
        }
        return None;
    }

    // SAFETY: `bits_ptr` points to `32 * 32 * 4` writable bytes allocated by `CreateDIBSection`.
    unsafe {
        core::ptr::copy_nonoverlapping(
            pixels.as_ptr().cast::<u8>(),
            bits_ptr.cast::<u8>(),
            pixels.len() * 4,
        );
    }

    // SAFETY: Creating a 1bpp monochrome mask bitmap for `CreateIconIndirect`.
    let hbm_mask: HBITMAP = unsafe { CreateBitmap(SIZE as i32, SIZE as i32, 1, 1, null()) };
    if hbm_mask.is_null() {
        // SAFETY: Freeing `hbm_color` before returning early.
        unsafe { DeleteObject(hbm_color) };
        return None;
    }

    let icon_info = ICONINFO {
        fIcon: 1,
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: hbm_mask,
        hbmColor: hbm_color,
    };

    // SAFETY: `CreateIconIndirect` copies bitmap contents into the returned `HICON`.
    let hicon = unsafe { CreateIconIndirect(&icon_info) };

    // SAFETY: Temporary bitmaps are no longer needed once `CreateIconIndirect` returns.
    unsafe {
        DeleteObject(hbm_mask);
        DeleteObject(hbm_color);
    }

    if hicon.is_null() {
        None
    } else {
        Some(hicon)
    }
}

fn sample_tray_icon(x: f32, y: f32) -> [f32; 4] {
    // Active front tab card (rounded orange) with a subtle vertical brand shade.
    let front_dist = sd_rounded_box(x - 19.5, y - 15.0, 9.5, 11.0, 4.8);
    if front_dist <= 0.0 {
        // Minimalist white tab-strip indicator pill inside the active card.
        let pill_dist = sd_rounded_box(x - 19.5, y - 9.8, 5.2, 1.35, 1.35);
        if pill_dist <= 0.0 {
            return [0.98, 0.99, 1.0, 0.96];
        }
        let t = ((y - 4.0) / 22.0).clamp(0.0, 1.0);
        let r = 1.0;
        let g = 0.49 - 0.14 * t;
        let b = 0.14 - 0.10 * t;
        return [r, g, b, 1.0];
    }

    // Clean transparent cutout gap separating front active tab from back tab.
    let cutout_dist = sd_rounded_box(x - 19.5, y - 15.0, 11.3, 12.8, 6.0);
    if cutout_dist <= 0.0 {
        return [0.0, 0.0, 0.0, 0.0];
    }

    // Inactive back tab card (cool slate-blue).
    let back_dist = sd_rounded_box(x - 11.5, y - 18.0, 9.0, 9.5, 4.5);
    if back_dist <= 0.0 {
        return [0.42, 0.54, 0.72, 0.92];
    }

    [0.0, 0.0, 0.0, 0.0]
}

fn sd_rounded_box(px: f32, py: f32, bx: f32, by: f32, radius: f32) -> f32 {
    let qx = px.abs() - bx + radius;
    let qy = py.abs() - by + radius;
    let out_len = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let in_dist = qx.max(qy).min(0.0);
    out_len + in_dist - radius
}
