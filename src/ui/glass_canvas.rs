use core::mem::size_of;
use core::ptr::null_mut;

use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, DrawTextW, GetTextExtentPoint32W,
    SelectObject, SetBkMode, SetTextColor, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, HFONT, HGDIOBJ, TRANSPARENT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DrawIconEx, UpdateLayeredWindow, DI_NORMAL, HICON, ULW_ALPHA,
};

use crate::platform::to_wide_null;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let inv = 1.0 - t;
        Self {
            r: (self.r as f32 * inv + other.r as f32 * t + 0.5) as u8,
            g: (self.g as f32 * inv + other.g as f32 * t + 0.5) as u8,
            b: (self.b as f32 * inv + other.b as f32 * t + 0.5) as u8,
            a: (self.a as f32 * inv + other.a as f32 * t + 0.5) as u8,
        }
    }
}

/// Owned top-down 32-bit BGRA DIB section paired with a compatible memory DC.
pub struct DibSurface {
    hdc: HDC,
    hbmp: HBITMAP,
    old_bmp: HGDIOBJ,
    bits: *mut u32,
    width: i32,
    height: i32,
}

impl DibSurface {
    pub fn new(width: i32, height: i32) -> Option<Self> {
        let width = width.max(1);
        let height = height.max(1);

        // SAFETY: Passing null creates a memory DC compatible with the primary screen.
        let hdc = unsafe { CreateCompatibleDC(null_mut()) };
        if hdc.is_null() {
            return None;
        }

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [windows_sys::Win32::Graphics::Gdi::RGBQUAD {
                rgbBlue: 0,
                rgbGreen: 0,
                rgbRed: 0,
                rgbReserved: 0,
            }],
        };

        let mut bits_ptr: *mut core::ffi::c_void = null_mut();
        // SAFETY: `bmi` is fully initialized; `bits_ptr` receives the DIB pixel buffer address.
        let hbmp =
            unsafe { CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut bits_ptr, null_mut(), 0) };
        if hbmp.is_null() || bits_ptr.is_null() {
            // SAFETY: Cleaning up memory DC on allocation failure.
            unsafe {
                if !hbmp.is_null() {
                    DeleteObject(hbmp);
                }
                DeleteDC(hdc);
            }
            return None;
        }

        // SAFETY: Selecting our DIB bitmap into its memory DC; restored in `Drop`.
        let old_bmp = unsafe { SelectObject(hdc, hbmp) };

        Some(Self {
            hdc,
            hbmp,
            old_bmp,
            bits: bits_ptr.cast::<u32>(),
            width,
            height,
        })
    }

    pub fn width(&self) -> i32 {
        self.width
    }

    pub fn height(&self) -> i32 {
        self.height
    }

    pub fn hdc(&self) -> HDC {
        self.hdc
    }

    /// Atomically presents this premultiplied 32-bit BGRA surface to a `WS_EX_LAYERED` window
    /// with true per-pixel alpha transparency directly through Windows DWM.
    pub fn present_layered(&self, hwnd: HWND) {
        let sz = SIZE {
            cx: self.width,
            cy: self.height,
        };
        let pt_src = POINT { x: 0, y: 0 };
        let bf = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        // SAFETY: `self.hdc` holds a valid 32-bit premultiplied BGRA DIB; passing `null()` for
        // `pptdst` preserves the window's current screen position while updating pixels + alpha.
        unsafe {
            UpdateLayeredWindow(
                hwnd,
                null_mut(),
                core::ptr::null(),
                &sz,
                self.hdc,
                &pt_src,
                0,
                &bf,
                ULW_ALPHA,
            );
        }
    }

    fn pixels(&self) -> &[u32] {
        let len = (self.width as usize) * (self.height as usize);
        // SAFETY: `self.bits` points to `width * height` valid `u32` pixels owned by `self.hbmp`.
        unsafe { core::slice::from_raw_parts(self.bits, len) }
    }

    fn pixels_mut(&mut self) -> &mut [u32] {
        let len = (self.width as usize) * (self.height as usize);
        // SAFETY: Exclusive `&mut self` guarantees unique mutable access to DIB pixel buffer.
        unsafe { core::slice::from_raw_parts_mut(self.bits, len) }
    }
}

impl Drop for DibSurface {
    fn drop(&mut self) {
        // SAFETY: Restoring original bitmap before deleting owned DIB and memory DC.
        unsafe {
            if !self.hdc.is_null() {
                if !self.old_bmp.is_null() {
                    SelectObject(self.hdc, self.old_bmp);
                }
                if !self.hbmp.is_null() {
                    DeleteObject(self.hbmp);
                }
                DeleteDC(self.hdc);
            }
        }
    }
}

/// Premultiplied BGRA anti-aliased Liquid Glass renderer backed by two `DibSurface`s.
pub struct GlassCanvas<'a> {
    frame: &'a mut DibSurface,
    text_scratch: &'a mut DibSurface,
}

impl<'a> GlassCanvas<'a> {
    pub fn new(frame: &'a mut DibSurface, text_scratch: &'a mut DibSurface) -> Self {
        Self {
            frame,
            text_scratch,
        }
    }

    /// Clears the entire frame to pure transparent (`0x00000000`, alpha 0).
    pub fn clear_transparent(&mut self) {
        self.frame.pixels_mut().fill(0);
    }

    /// Renders a frameless floating Liquid Glass window shell with:
    /// - Smooth ambient drop shadow outside the rounded glass boundary
    /// - True translucent frosted glass tint (~50% alpha) with ultra-fine frost grain & top sheen
    /// - Thick 135° diagonal dual-corner crystal Fresnel rim + subtle inner light bevel
    #[allow(clippy::too_many_arguments)]
    pub fn draw_liquid_glass_shell(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        shadow_spread: f32,
        top_tint: Rgba,
        bot_tint: Rgba,
    ) {
        let fw = self.frame.width;
        let fh = self.frame.height;
        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let hx = w * 0.5;
        let hy = h * 0.5;
        let r = radius.min(hx).min(hy);
        let pixels = self.frame.pixels_mut();

        for py in 0..fh {
            let fy = py as f32 + 0.5;
            let ty = ((fy - y) / h.max(1.0)).clamp(0.0, 1.0);
            let ny = ((fy - cy) / hy.max(1.0)).clamp(-1.0, 1.0);
            let tint = top_tint.lerp(bot_tint, ty);
            let row = (py * fw) as usize;

            for px in 0..fw {
                let fx = px as f32 + 0.5;
                let idx = row + px as usize;
                let mut dst = pixels[idx];

                // 1. Soft floating ambient drop shadow outside the glass silhouette
                let d_sh = sd_rounded_box(fx - cx, fy - (cy + 2.5), hx, hy, r);
                if d_sh > -1.0 && d_sh < shadow_spread {
                    let t = (1.0 - (d_sh.max(0.0) / shadow_spread)).clamp(0.0, 1.0);
                    let sh_a = t * t * t * 0.42;
                    if sh_a > 0.002 {
                        dst = blend_premultiplied(dst, 2.0, 6.0, 14.0, sh_a);
                    }
                }

                // 2. Translucent frosted Liquid Glass body
                let d = sd_rounded_box(fx - cx, fy - cy, hx, hy, r);
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov <= 0.001 {
                    pixels[idx] = dst;
                    continue;
                }

                // Subtle deterministic frost micro-grain (+/- 3 luma) for genuine frosted glass tactility
                let hash = ((px as u32).wrapping_mul(374_761_393)
                    ^ (py as u32).wrapping_mul(668_265_263))
                .wrapping_mul(1_274_126_177);
                let grain = (((hash >> 24) & 7) as f32 - 3.5) * 0.75;

                let br = (tint.r as f32 + grain).clamp(0.0, 255.0);
                let bg = (tint.g as f32 + grain).clamp(0.0, 255.0);
                let bb = (tint.b as f32 + grain).clamp(0.0, 255.0);
                let ba = (tint.a as f32 / 255.0) * cov;
                dst = blend_premultiplied(dst, br, bg, bb, ba);

                // 3. Soft diagonal top-left optical crystal reflection wash across upper glass
                let nx = ((fx - cx) / hx.max(1.0)).clamp(-1.0, 1.0);
                let top_wash = (1.0 - ty).powf(2.4) * (0.55 - 0.35 * nx).clamp(0.15, 0.9);
                if top_wash > 0.01 {
                    dst = blend_premultiplied(dst, 232.0, 242.0, 255.0, top_wash * 0.11 * cov);
                }

                // 4. Soft inner glass refraction bevel (2.8px inside edge)
                if d < -0.6 && d > -3.6 {
                    let bevel = (1.0 - (-d - 0.6) / 3.0).clamp(0.0, 1.0);
                    let diag = (-nx - ny) * 0.5;
                    if diag > -0.2 {
                        let b_alpha = bevel * ((diag + 0.2) / 1.2).powi(2) * 0.16 * cov;
                        dst = blend_premultiplied(dst, 255.0, 255.0, 255.0, b_alpha);
                    }
                }

                // 5. Signature 135° diagonal dual-corner crystal Fresnel outer rim
                let inner_cov = (0.5 - (d + 1.4)).clamp(0.0, 1.0);
                let rim_cov = (cov - inner_cov).clamp(0.0, 1.0);
                if rim_cov > 0.001 {
                    let diag = (-nx - ny) * 0.5;
                    let spec = if diag >= 0.0 {
                        0.18 + 0.58 * diag.powf(1.3)
                    } else {
                        0.14 + 0.36 * (-diag).powf(1.45)
                    };
                    dst = blend_premultiplied(dst, 255.0, 255.0, 255.0, spec * rim_cov);
                }

                pixels[idx] = dst;
            }
        }
    }

    /// Sleek circular frosted glass window control button (`—` minimize or `×` close).
    pub fn draw_window_glyph_btn(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        is_close: bool,
        hovered: bool,
        pressed: bool,
    ) {
        let d = radius * 2.0;
        let (top_f, bot_f, rim_c, rim_int) = if is_close && (hovered || pressed) {
            (
                Rgba::new(255, 84, 84, if pressed { 205 } else { 172 }),
                Rgba::new(220, 46, 56, if pressed { 215 } else { 182 }),
                Rgba::new(255, 200, 200, 255),
                0.95,
            )
        } else if hovered || pressed {
            (
                Rgba::new(255, 255, 255, if pressed { 78 } else { 58 }),
                Rgba::new(255, 255, 255, if pressed { 44 } else { 28 }),
                Rgba::rgb(255, 255, 255),
                0.92,
            )
        } else {
            (
                Rgba::new(255, 255, 255, 28),
                Rgba::new(255, 255, 255, 12),
                Rgba::rgb(255, 255, 255),
                0.68,
            )
        };
        self.draw_glass_panel(
            cx - radius,
            cy - radius,
            d,
            d,
            radius,
            top_f,
            bot_f,
            rim_c,
            rim_int,
        );

        let glyph_c = if hovered || pressed {
            Rgba::rgb(255, 255, 255)
        } else {
            Rgba::new(236, 242, 252, 232)
        };
        let arm = radius * 0.36;
        let stroke = (radius * 0.11).max(1.0);
        if is_close {
            self.draw_aa_segment(cx - arm, cy - arm, cx + arm, cy + arm, stroke, glyph_c);
            self.draw_aa_segment(cx + arm, cy - arm, cx - arm, cy + arm, stroke, glyph_c);
        } else {
            self.draw_aa_segment(cx - arm, cy + 0.5, cx + arm, cy + 0.5, stroke, glyph_c);
        }
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: Rgba) {
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(self.frame.width);
        let y1 = (y + h).min(self.frame.height);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let sa = color.a as f32 / 255.0;
        let fw = self.frame.width;
        let pixels = self.frame.pixels_mut();
        for py in y0..y1 {
            let row = (py * fw) as usize;
            for px in x0..x1 {
                let idx = row + px as usize;
                pixels[idx] = blend_premultiplied(
                    pixels[idx],
                    color.r as f32,
                    color.g as f32,
                    color.b as f32,
                    sa,
                );
            }
        }
    }

    /// Renders a translucent Liquid Glass panel featuring sheer frosted fill,
    /// subtle internal top light catch, and a 135° diagonal dual-corner specular Fresnel rim.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_glass_panel(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        top_fill: Rgba,
        bot_fill: Rgba,
        rim_tint: Rgba,
        rim_intensity: f32,
    ) {
        let fw = self.frame.width;
        let fh = self.frame.height;
        let x0 = (x.floor() as i32 - 1).max(0);
        let y0 = (y.floor() as i32 - 1).max(0);
        let x1 = ((x + w).ceil() as i32 + 2).min(fw);
        let y1 = ((y + h).ceil() as i32 + 2).min(fh);
        if x0 >= x1 || y0 >= y1 {
            return;
        }

        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let hx = w * 0.5;
        let hy = h * 0.5;
        let r = radius.min(hx).min(hy);
        let pixels = self.frame.pixels_mut();

        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            let ty = ((fy - y) / h.max(1.0)).clamp(0.0, 1.0);
            let ny = ((fy - cy) / hy.max(1.0)).clamp(-1.0, 1.0);
            let fill = top_fill.lerp(bot_fill, ty);
            let row = (py * fw) as usize;

            for px in x0..x1 {
                let fx = px as f32 + 0.5;
                let d = sd_rounded_box(fx - cx, fy - cy, hx, hy, r);
                let outer_cov = (0.5 - d).clamp(0.0, 1.0);
                if outer_cov <= 0.001 {
                    continue;
                }

                let idx = row + px as usize;
                let mut dst = pixels[idx];

                // 1. Sheer frosted glass body
                let fill_a = (fill.a as f32 / 255.0) * outer_cov;
                if fill_a > 0.001 {
                    dst = blend_premultiplied(
                        dst,
                        fill.r as f32,
                        fill.g as f32,
                        fill.b as f32,
                        fill_a,
                    );
                }

                // 2. Subtle top liquid sheen inside glass edge
                if ty < 0.32 && d < -0.5 {
                    let sheen = (1.0 - ty / 0.32).powi(2) * 0.075 * rim_intensity * outer_cov;
                    dst = blend_premultiplied(dst, 255.0, 255.0, 255.0, sheen);
                }

                // 3. Signature 135° diagonal dual-corner specular Fresnel rim
                let inner_cov = (0.5 - (d + 1.2)).clamp(0.0, 1.0);
                let rim_cov = (outer_cov - inner_cov).clamp(0.0, 1.0);
                if rim_cov > 0.001 && rim_intensity > 0.001 {
                    let nx = ((fx - cx) / hx.max(1.0)).clamp(-1.0, 1.0);
                    let diag = (-nx - ny) * 0.5; // +1 at top-left, -1 at bottom-right
                    let specular = if diag >= 0.0 {
                        0.12 + 0.56 * diag.powf(1.35)
                    } else {
                        0.10 + 0.34 * (-diag).powf(1.5)
                    };
                    let rim_a = (rim_tint.a as f32 / 255.0) * specular * rim_intensity * rim_cov;
                    dst = blend_premultiplied(
                        dst,
                        rim_tint.r as f32,
                        rim_tint.g as f32,
                        rim_tint.b as f32,
                        rim_a.clamp(0.0, 0.95),
                    );
                }

                pixels[idx] = dst;
            }
        }
    }

    /// Liquid Glass pill toggle switch:
    /// - ON track: vibrant translucent emerald green (`#34C759`) with depth & specular rim
    /// - OFF track: sheer frosted smoke glass revealing live backdrop blur
    /// - Elongated capsule pill thumb (`~1.44x` aspect) that stays crisp white at rest and
    ///   expands into a crystal-clear optical refracting glass droplet when pressed/dragged/sliding.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_liquid_toggle(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        progress: f32,
        hovered: bool,
        pressed: bool,
    ) {
        let p = progress.clamp(0.0, 1.0);
        let fw = self.frame.width;
        let fh = self.frame.height;
        let pad_out = 8;
        let x0 = (x.floor() as i32 - pad_out).max(0);
        let y0 = (y.floor() as i32 - pad_out).max(0);
        let x1 = ((x + w).ceil() as i32 + pad_out).min(fw);
        let y1 = ((y + h).ceil() as i32 + pad_out).min(fh);
        if x0 >= x1 || y0 >= y1 {
            return;
        }

        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let hx = w * 0.5;
        let hy = h * 0.5;
        let tr = hy;

        // Track colors: translucent smoke glass (OFF) -> emerald green #34C759 (ON)
        let off_top = if hovered {
            Rgba::new(148, 152, 166, 98)
        } else {
            Rgba::new(124, 128, 142, 82)
        };
        let off_bot = if hovered {
            Rgba::new(172, 178, 194, 72)
        } else {
            Rgba::new(148, 154, 168, 56)
        };
        let on_top = if hovered {
            Rgba::new(42, 206, 84, 232)
        } else {
            Rgba::new(36, 194, 76, 224)
        };
        let on_bot = if hovered {
            Rgba::new(72, 228, 110, 240)
        } else {
            Rgba::new(58, 214, 96, 234)
        };

        // Liquid lens morph factor: 0.0 at rest (crisp white pill), 1.0 when pressed/sliding (crystal-clear refracting droplet)
        let in_motion = (p * (1.0 - p) * 4.0).clamp(0.0, 1.0);
        let lens_factor = if pressed {
            1.0
        } else if in_motion > 0.04 {
            (in_motion * 0.92).clamp(0.0, 1.0)
        } else {
            0.0
        };

        let inset = 2.4;
        let base_thumb_h = h - inset * 2.0;
        let base_thumb_w = (base_thumb_h * 1.44).min(w * 0.60);
        // Expand pill slightly beyond track height when active as a liquid glass lens
        let thumb_h = base_thumb_h + lens_factor * 3.4;
        let thumb_w = base_thumb_w + lens_factor * 5.0;
        let thumb_hx = thumb_w * 0.5;
        let thumb_hy = thumb_h * 0.5;
        let thumb_r = thumb_hy;

        let min_cx = x + inset + base_thumb_w * 0.5;
        let max_cx = x + w - inset - base_thumb_w * 0.5;
        let thumb_cx = min_cx + (max_cx - min_cx) * p;
        let thumb_cy = cy;

        let pixels = self.frame.pixels_mut();

        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            let ty = ((fy - y) / h.max(1.0)).clamp(0.0, 1.0);
            let row = (py * fw) as usize;

            for px in x0..x1 {
                let fx = px as f32 + 0.5;
                let idx = row + px as usize;
                let mut dst = pixels[idx];

                let d_track = sd_rounded_box(fx - cx, fy - cy, hx, hy, tr);

                // 1. Subtle soft emerald glass halo when ON
                if p > 0.08 && d_track > -0.5 && d_track < 5.5 {
                    let glow = ((1.0 - d_track.max(0.0) / 5.5).powi(2)) * 0.14 * p;
                    dst = blend_premultiplied(dst, 52.0, 214.0, 96.0, glow);
                }

                // 2. Translucent Liquid Glass Track
                let track_cov = (0.5 - d_track).clamp(0.0, 1.0);
                if track_cov > 0.001 {
                    let top_c = off_top.lerp(on_top, p);
                    let bot_c = off_bot.lerp(on_bot, p);
                    let body = top_c.lerp(bot_c, ty);

                    dst = blend_premultiplied(
                        dst,
                        body.r as f32,
                        body.g as f32,
                        body.b as f32,
                        (body.a as f32 / 255.0) * track_cov,
                    );

                    // Top inner recessed shadow
                    if ty < 0.38 {
                        let depth_sh = (1.0 - ty / 0.38).powi(2) * (0.20 - 0.08 * p) * track_cov;
                        dst = blend_premultiplied(dst, 0.0, 0.0, 0.0, depth_sh);
                    }

                    // Lower internal caustic refraction glow
                    if ty > 0.58 {
                        let caustic = ((ty - 0.58) / 0.42).powi(2) * (0.12 + 0.12 * p) * track_cov;
                        dst = blend_premultiplied(dst, 220.0, 255.0, 232.0, caustic);
                    }

                    // 135° specular glass track rim
                    let inner_t = (0.5 - (d_track + 1.1)).clamp(0.0, 1.0);
                    let rim_cov = (track_cov - inner_t).clamp(0.0, 1.0);
                    if rim_cov > 0.001 {
                        let nx_t = ((fx - cx) / hx.max(1.0)).clamp(-1.0, 1.0);
                        let ny_t = ((fy - cy) / hy.max(1.0)).clamp(-1.0, 1.0);
                        let diag = (-nx_t - ny_t) * 0.5;
                        let spec = if diag >= 0.0 {
                            0.18 + 0.42 * diag
                        } else {
                            0.14 + 0.30 * (-diag)
                        };
                        dst = blend_premultiplied(dst, 255.0, 255.0, 255.0, spec * rim_cov);
                    }
                }

                // 3. Soft realistic elevation shadow beneath floating pill thumb
                let d_shadow = sd_rounded_box(
                    fx - thumb_cx,
                    fy - (thumb_cy + 1.8),
                    thumb_hx + 0.5,
                    thumb_hy + 0.5,
                    thumb_r + 0.5,
                );
                if d_shadow < 4.5 && d_shadow > -2.0 {
                    let sh = ((1.0 - (d_shadow + 1.0).max(0.0) / 5.5).powi(2)) * 0.28;
                    dst = blend_premultiplied(dst, 0.0, 4.0, 10.0, sh);
                }

                // 4. Elongated Liquid Glass Pill Thumb
                let d_thumb =
                    sd_rounded_box(fx - thumb_cx, fy - thumb_cy, thumb_hx, thumb_hy, thumb_r);
                let thumb_cov = (0.5 - d_thumb).clamp(0.0, 1.0);
                if thumb_cov > 0.001 {
                    let nx = ((fx - thumb_cx) / thumb_hx.max(1.0)).clamp(-1.0, 1.0);
                    let ny = ((fy - thumb_cy) / thumb_hy.max(1.0)).clamp(-1.0, 1.0);

                    // Resting: luminous white capsule (0.95); Pressed/sliding: crystal-clear optical glass (0.18)!
                    let core_alpha = (0.95 - 0.77 * lens_factor) * thumb_cov;
                    let top_white = Rgba::rgb(255, 255, 255);
                    let bot_pearl = Rgba::rgb(236, 240, 248);
                    let body_c = top_white.lerp(bot_pearl, (ny * 0.5 + 0.5).clamp(0.0, 1.0));
                    dst = blend_premultiplied(
                        dst,
                        body_c.r as f32,
                        body_c.g as f32,
                        body_c.b as f32,
                        core_alpha,
                    );

                    // When in crystal-clear lens mode, add crisp optical rim refraction & glossy crescent
                    let edge_band =
                        (1.0 - (-d_thumb / (2.4 + lens_factor * 1.4)).clamp(0.0, 1.0)) * thumb_cov;
                    if edge_band > 0.01 {
                        let diag = (-nx - ny) * 0.5;
                        let fresnel = if diag >= 0.0 {
                            0.45 + 0.52 * diag
                        } else {
                            0.28 + 0.44 * (-diag)
                        };
                        let rim_strength = (0.35 + 0.62 * lens_factor) * fresnel * edge_band;
                        dst = blend_premultiplied(
                            dst,
                            255.0,
                            255.0,
                            255.0,
                            rim_strength.clamp(0.0, 0.96),
                        );
                    }

                    // Upper curved glossy specular crescent highlight
                    let d_glint = sd_rounded_box(
                        fx - thumb_cx,
                        fy - (thumb_cy - thumb_hy * 0.36),
                        thumb_hx * 0.72,
                        thumb_hy * 0.24,
                        thumb_hy * 0.24,
                    );
                    let glint_cov =
                        (1.0 - (d_glint + 1.0).max(0.0) / 2.6).clamp(0.0, 1.0) * thumb_cov;
                    if glint_cov > 0.01 {
                        dst = blend_premultiplied(
                            dst,
                            255.0,
                            255.0,
                            255.0,
                            (0.45 + 0.35 * lens_factor) * glint_cov,
                        );
                    }

                    // Lower refractive chromatic bounce inside clear droplet
                    if lens_factor > 0.05 && ny > 0.25 {
                        let bounce = ((ny - 0.25) / 0.75).powi(2) * 0.32 * lens_factor * thumb_cov;
                        let br = 200.0 - 110.0 * p;
                        let bg = 230.0 + 25.0 * p;
                        let bb = 255.0 - 115.0 * p;
                        dst = blend_premultiplied(dst, br, bg, bb, bounce);
                    }
                }

                pixels[idx] = dst;
            }
        }
    }

    /// Anti-aliased frosted glass checkbox with luminous orange/green fill and smooth SDF checkmark.
    pub fn draw_glass_checkbox(&mut self, x: f32, y: f32, size: f32, checked: bool, hovered: bool) {
        if checked {
            self.draw_glass_panel(
                x,
                y,
                size,
                size,
                size * 0.32,
                Rgba::new(255, 134, 48, 232),
                Rgba::new(236, 92, 18, 238),
                Rgba::new(255, 240, 224, 255),
                0.85,
            );
            let ax = x + size * 0.25;
            let ay = y + size * 0.53;
            let bx = x + size * 0.43;
            let by = y + size * 0.72;
            let cx = x + size * 0.76;
            let cy = y + size * 0.31;
            let stroke = (size * 0.115).max(1.5);
            self.draw_aa_segment(ax, ay, bx, by, stroke, Rgba::rgb(255, 255, 255));
            self.draw_aa_segment(bx, by, cx, cy, stroke, Rgba::rgb(255, 255, 255));
        } else {
            self.draw_glass_panel(
                x,
                y,
                size,
                size,
                size * 0.32,
                Rgba::new(255, 255, 255, if hovered { 36 } else { 18 }),
                Rgba::new(255, 255, 255, 8),
                Rgba::rgb(255, 255, 255),
                if hovered { 0.78 } else { 0.48 },
            );
        }
    }

    pub fn draw_circle(&mut self, cx: f32, cy: f32, radius: f32, color: Rgba) {
        let fw = self.frame.width;
        let fh = self.frame.height;
        let x0 = ((cx - radius).floor() as i32 - 1).max(0);
        let y0 = ((cy - radius).floor() as i32 - 1).max(0);
        let x1 = ((cx + radius).ceil() as i32 + 2).min(fw);
        let y1 = ((cy + radius).ceil() as i32 + 2).min(fh);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let pixels = self.frame.pixels_mut();
        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            let row = (py * fw) as usize;
            for px in x0..x1 {
                let fx = px as f32 + 0.5;
                let d = (fx - cx).hypot(fy - cy) - radius;
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.001 {
                    let idx = row + px as usize;
                    pixels[idx] = blend_premultiplied(
                        pixels[idx],
                        color.r as f32,
                        color.g as f32,
                        color.b as f32,
                        (color.a as f32 / 255.0) * cov,
                    );
                }
            }
        }
    }

    /// Resolution-independent anti-aliased brand stacked-tab mark.
    pub fn draw_brand_icon(&mut self, x: f32, y: f32, size: f32) {
        self.draw_glass_panel(
            x + size * 0.04,
            y + size * 0.22,
            size * 0.62,
            size * 0.68,
            size * 0.17,
            Rgba::new(168, 188, 224, 155),
            Rgba::new(108, 128, 166, 135),
            Rgba::rgb(255, 255, 255),
            0.78,
        );
        self.draw_glass_panel(
            x + size * 0.28,
            y + size * 0.08,
            size * 0.68,
            size * 0.78,
            size * 0.19,
            Rgba::new(255, 138, 48, 242),
            Rgba::new(236, 86, 12, 246),
            Rgba::new(255, 240, 226, 255),
            0.92,
        );
        self.draw_glass_panel(
            x + size * 0.40,
            y + size * 0.21,
            size * 0.44,
            size * 0.11,
            size * 0.055,
            Rgba::new(255, 255, 255, 195),
            Rgba::new(255, 244, 232, 155),
            Rgba::rgb(255, 255, 255),
            0.0,
        );
    }

    /// Anti-aliased emerald glass shield + checkmark icon for open-source privacy bar.
    pub fn draw_shield_check_icon(&mut self, x: f32, y: f32, size: f32) {
        let fw = self.frame.width;
        let fh = self.frame.height;
        let x0 = (x.floor() as i32 - 1).max(0);
        let y0 = (y.floor() as i32 - 1).max(0);
        let x1 = ((x + size).ceil() as i32 + 2).min(fw);
        let y1 = ((y + size).ceil() as i32 + 2).min(fh);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let pixels = self.frame.pixels_mut();
        for py in y0..y1 {
            let v = ((py as f32 + 0.5) - y) / size.max(1.0);
            let row = (py * fw) as usize;
            for px in x0..x1 {
                let u = ((px as f32 + 0.5) - x) / size.max(1.0);
                let d = sd_shield(u - 0.5, v - 0.5) * size;
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov <= 0.001 {
                    continue;
                }
                let idx = row + px as usize;
                let mut dst = pixels[idx];
                let fill =
                    Rgba::new(52, 214, 108, 78).lerp(Rgba::new(28, 168, 82, 92), v.clamp(0.0, 1.0));
                dst = blend_premultiplied(
                    dst,
                    fill.r as f32,
                    fill.g as f32,
                    fill.b as f32,
                    (fill.a as f32 / 255.0) * cov,
                );
                let rim_cov = (cov - (0.5 - (d + 1.25)).clamp(0.0, 1.0)).clamp(0.0, 1.0);
                if rim_cov > 0.001 {
                    dst = blend_premultiplied(dst, 148.0, 250.0, 182.0, 0.85 * rim_cov);
                }
                pixels[idx] = dst;
            }
        }

        let ax = x + size * 0.31;
        let ay = y + size * 0.52;
        let bx = x + size * 0.45;
        let by = y + size * 0.66;
        let cx = x + size * 0.71;
        let cy = y + size * 0.37;
        self.draw_aa_segment(
            ax,
            ay,
            bx,
            by,
            (size * 0.085).max(1.2),
            Rgba::new(178, 255, 206, 255),
        );
        self.draw_aa_segment(
            bx,
            by,
            cx,
            cy,
            (size * 0.085).max(1.2),
            Rgba::new(178, 255, 206, 255),
        );
    }

    /// Resolution-independent anti-aliased GitHub Invertocat mark.
    pub fn draw_github_icon(&mut self, x: f32, y: f32, size: f32, color: Rgba) {
        let fw = self.frame.width;
        let fh = self.frame.height;
        let x0 = (x.floor() as i32 - 1).max(0);
        let y0 = (y.floor() as i32 - 1).max(0);
        let x1 = ((x + size).ceil() as i32 + 2).min(fw);
        let y1 = ((y + size).ceil() as i32 + 2).min(fh);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let pixels = self.frame.pixels_mut();
        for py in y0..y1 {
            let v = ((py as f32 + 0.5) - y) / size.max(1.0);
            let row = (py * fw) as usize;
            for px in x0..x1 {
                let u = ((px as f32 + 0.5) - x) / size.max(1.0);
                let d_circle = ((u - 0.5).hypot(v - 0.5) - 0.47) * size;
                let circle_cov = (0.5 - d_circle).clamp(0.0, 1.0);
                if circle_cov <= 0.001 {
                    continue;
                }

                let d_cat = sd_octocat(u, v) * size;
                let cat_cov = (0.5 - d_cat).clamp(0.0, 1.0);
                let final_cov = circle_cov * (1.0 - cat_cov);
                if final_cov > 0.001 {
                    let idx = row + px as usize;
                    pixels[idx] = blend_premultiplied(
                        pixels[idx],
                        color.r as f32,
                        color.g as f32,
                        color.b as f32,
                        (color.a as f32 / 255.0) * final_cov,
                    );
                }
            }
        }
    }

    /// Renders a segmented Liquid Glass language pill (`ID | EN`) with
    /// animated sliding frosted crystal selector (`progress = 0.0` for ID, `1.0` for EN).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_lang_toggle(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        progress: f32,
        hovered: bool,
        font: HFONT,
    ) {
        let p = progress.clamp(0.0, 1.0);
        // Outer glass capsule track
        self.draw_glass_panel(
            x,
            y,
            w,
            h,
            h * 0.5,
            Rgba::new(255, 255, 255, if hovered { 34 } else { 22 }),
            Rgba::new(255, 255, 255, if hovered { 16 } else { 9 }),
            Rgba::rgb(255, 255, 255),
            if hovered { 0.92 } else { 0.72 },
        );

        // Sliding crystal pill thumb across left ("ID") and right ("EN") halves
        let pad = 2.5;
        let thumb_w = (w - pad * 2.0) * 0.5;
        let thumb_h = h - pad * 2.0;
        let thumb_x = x + pad + p * thumb_w;
        let thumb_y = y + pad;
        self.draw_glass_panel(
            thumb_x,
            thumb_y,
            thumb_w,
            thumb_h,
            thumb_h * 0.5,
            Rgba::new(255, 134, 48, 224),
            Rgba::new(232, 86, 16, 236),
            Rgba::new(255, 240, 224, 255),
            0.94,
        );

        let half_w = (w * 0.5).round() as i32;
        let xi = x.round() as i32;
        let yi = y.round() as i32;
        let hi = h.round() as i32;
        let id_color = Rgba::new(220, 230, 244, 210).lerp(Rgba::rgb(255, 255, 255), 1.0 - p);
        let en_color = Rgba::new(220, 230, 244, 210).lerp(Rgba::rgb(255, 255, 255), p);
        let flags = windows_sys::Win32::Graphics::Gdi::DT_CENTER
            | windows_sys::Win32::Graphics::Gdi::DT_VCENTER
            | windows_sys::Win32::Graphics::Gdi::DT_SINGLELINE
            | windows_sys::Win32::Graphics::Gdi::DT_NOPREFIX;

        self.draw_text(font, id_color, "ID", xi, yi, half_w, hi, flags);
        self.draw_text(
            font,
            en_color,
            "EN",
            xi + half_w,
            yi,
            (w as i32) - half_w,
            hi,
            flags,
        );
    }

    /// Renders a Win32 `HICON` onto the premultiplied BGRA glass canvas with exact alpha
    /// recovery via dual-pass black/white compositing so any Windows icon blends cleanly.
    pub fn draw_hicon(&mut self, hicon: HICON, x: i32, y: i32, size: i32) {
        if hicon.is_null() || size <= 0 {
            return;
        }
        let sw = size.min(self.text_scratch.width);
        let sh = size.min(self.text_scratch.height);
        if sw <= 0 || sh <= 0 {
            return;
        }
        let scratch_w = self.text_scratch.width as usize;

        // Pass 1: Draw icon over pure black (0x00000000) -> recovers premultiplied RGB channels.
        {
            let sp = self.text_scratch.pixels_mut();
            for row_y in 0..sh as usize {
                let start = row_y * scratch_w;
                sp[start..start + sw as usize].fill(0x0000_0000);
            }
        }
        // SAFETY: Scratch DIB DC is valid; drawing icon at (0, 0) within scratch bounds.
        unsafe {
            DrawIconEx(
                self.text_scratch.hdc(),
                0,
                0,
                hicon,
                sw,
                sh,
                0,
                null_mut(),
                DI_NORMAL,
            );
        }
        let mut black_pass = vec![0u32; (sw as usize) * (sh as usize)];
        {
            let sp = self.text_scratch.pixels();
            for row_y in 0..sh as usize {
                let s_off = row_y * scratch_w;
                let d_off = row_y * (sw as usize);
                black_pass[d_off..d_off + sw as usize]
                    .copy_from_slice(&sp[s_off..s_off + sw as usize]);
            }
        }

        // Pass 2: Draw icon over pure white (0x00FFFFFF) -> difference yields exact per-pixel alpha.
        {
            let sp = self.text_scratch.pixels_mut();
            for row_y in 0..sh as usize {
                let start = row_y * scratch_w;
                sp[start..start + sw as usize].fill(0x00FF_FFFF);
            }
        }
        // SAFETY: Scratch DIB DC is valid; drawing icon at (0, 0) over white background.
        unsafe {
            DrawIconEx(
                self.text_scratch.hdc(),
                0,
                0,
                hicon,
                sw,
                sh,
                0,
                null_mut(),
                DI_NORMAL,
            );
        }

        let fw = self.frame.width;
        let fh = self.frame.height;
        let sp = self.text_scratch.pixels();
        let fp = self.frame.pixels_mut();

        for row_y in 0..sh {
            let fy = y + row_y;
            if fy < 0 || fy >= fh {
                continue;
            }
            let f_row = (fy * fw) as usize;
            let s_row = (row_y as usize) * scratch_w;
            let b_row = (row_y as usize) * (sw as usize);
            for col_x in 0..sw {
                let fx = x + col_x;
                if fx < 0 || fx >= fw {
                    continue;
                }
                let bp = black_pass[b_row + col_x as usize];
                let wp = sp[s_row + col_x as usize];

                let br = ((bp >> 16) & 0xFF) as f32;
                let bg = ((bp >> 8) & 0xFF) as f32;
                let bb = (bp & 0xFF) as f32;

                let wr = ((wp >> 16) & 0xFF) as f32;
                let wg = ((wp >> 8) & 0xFF) as f32;
                let wb = (wp & 0xFF) as f32;

                let diff = (((wr - br) + (wg - bg) + (wb - bb)) / 3.0).clamp(0.0, 255.0);
                let sa = (1.0 - diff / 255.0).clamp(0.0, 1.0);
                if sa <= 0.002 {
                    continue;
                }

                // Clamp premultiplied RGB strictly to `sa * 255` and composite over glass frame.
                let idx = f_row + fx as usize;
                let dst = fp[idx];
                let inv = 1.0 - sa;
                let da = ((dst >> 24) & 0xFF) as f32 / 255.0;
                let dr = ((dst >> 16) & 0xFF) as f32;
                let dg = ((dst >> 8) & 0xFF) as f32;
                let db = (dst & 0xFF) as f32;

                let out_a = (sa + da * inv).clamp(0.0, 1.0);
                let aa = (out_a * 255.0 + 0.5).clamp(0.0, 255.0) as u32;
                let max_c = aa as f32;
                let pr = br.min(sa * 255.0);
                let pg = bg.min(sa * 255.0);
                let pb = bb.min(sa * 255.0);
                let out_r = (pr + dr * inv + 0.5).clamp(0.0, max_c) as u32;
                let out_g = (pg + dg * inv + 0.5).clamp(0.0, max_c) as u32;
                let out_b = (pb + db * inv + 0.5).clamp(0.0, max_c) as u32;

                fp[idx] = (aa << 24) | (out_r << 16) | (out_g << 8) | out_b;
            }
        }
    }

    /// Renders 2x-supersampled ClearType text with 2x2 subpixel box-downsampling onto the
    /// premultiplied BGRA glass buffer, yielding print-smooth serifs even below 17ppem.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_text(
        &mut self,
        font: HFONT,
        color: Rgba,
        text: &str,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        flags: u32,
    ) {
        if text.is_empty() || w <= 0 || h <= 0 {
            return;
        }

        let sx = x.max(0);
        let sy = y.max(0);
        let max_dst_w = (self.text_scratch.width / 2).min(self.frame.width - sx);
        let max_dst_h = (self.text_scratch.height / 2).min(self.frame.height - sy);
        let dst_w = (x + w - sx).min(max_dst_w);
        let dst_h = (y + h - sy).min(max_dst_h);
        if dst_w <= 0 || dst_h <= 0 {
            return;
        }

        let draw_w = (w * 2).min(self.text_scratch.width);
        let draw_h = (h * 2).min(self.text_scratch.height);
        let scratch_w = self.text_scratch.width;
        {
            let sp = self.text_scratch.pixels_mut();
            for row_y in 0..draw_h {
                let start = (row_y * scratch_w) as usize;
                sp[start..start + draw_w as usize].fill(0);
            }
        }

        let wide = to_wide_null(text);
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: draw_w,
            bottom: draw_h,
        };
        // SAFETY: Drawing white text at 2x scale onto black scratch DIB for 2x2 box-downsampling.
        unsafe {
            let hdc = self.text_scratch.hdc();
            let old_font = SelectObject(hdc, font);
            SetBkMode(hdc, TRANSPARENT as i32);
            SetTextColor(hdc, 0x00FF_FFFF);
            DrawTextW(hdc, wide.as_ptr(), -1, &mut rc, flags);
            SelectObject(hdc, old_font);
        }

        let off_x = sx - x;
        let off_y = sy - y;
        let frame_w = self.frame.width;
        let frame_h = self.frame.height;
        let base_alpha = color.a as f32 / 255.0;
        let sp = self.text_scratch.pixels();
        let fp = self.frame.pixels_mut();
        let sw_usize = scratch_w as usize;

        // Subtle 1px dark readability shadow behind light text on transparent glass
        let draw_shadow = color.r > 180 && color.g > 180 && color.b > 180 && color.a > 200;
        let shadow_alpha = 0.36 * base_alpha;

        for ly in 0..dst_h {
            let fy = sy + ly;
            let sy2 = ((off_y + ly) * 2) as usize;
            if sy2 + 1 >= draw_h as usize {
                continue;
            }
            let r0 = sy2 * sw_usize;
            let r1 = (sy2 + 1) * sw_usize;
            let f_row = (fy * frame_w) as usize;
            let s_dst_y = fy + 1;
            let sf_row = (s_dst_y * frame_w) as usize;

            for lx in 0..dst_w {
                let sx2 = ((off_x + lx) * 2) as usize;
                if sx2 + 1 >= draw_w as usize {
                    continue;
                }
                let p00 = sp[r0 + sx2];
                let p01 = sp[r0 + sx2 + 1];
                let p10 = sp[r1 + sx2];
                let p11 = sp[r1 + sx2 + 1];
                if (p00 | p01 | p10 | p11) == 0 {
                    continue;
                }

                let sum = channel_sum(p00) + channel_sum(p01) + channel_sum(p10) + channel_sum(p11);
                let cov_norm = ((sum as f32 / 3060.0) * 1.08).clamp(0.0, 1.0);
                if cov_norm <= 0.002 {
                    continue;
                }

                let fx = (sx + lx) as usize;
                if draw_shadow && s_dst_y < frame_h {
                    let s_idx = sf_row + fx;
                    fp[s_idx] =
                        blend_premultiplied(fp[s_idx], 0.0, 0.0, 0.0, cov_norm * shadow_alpha);
                }

                let idx = f_row + fx;
                fp[idx] = blend_premultiplied(
                    fp[idx],
                    color.r as f32,
                    color.g as f32,
                    color.b as f32,
                    cov_norm * base_alpha,
                );
            }
        }
    }

    pub fn measure_text_width(&self, font: HFONT, text: &str) -> i32 {
        if text.is_empty() {
            return 0;
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut sz = SIZE { cx: 0, cy: 0 };
        // SAFETY: Measuring 2x UTF-16 text extent with valid font selected into scratch DC.
        unsafe {
            let hdc = self.text_scratch.hdc();
            let old_font = SelectObject(hdc, font);
            GetTextExtentPoint32W(hdc, wide.as_ptr(), wide.len() as i32, &mut sz);
            SelectObject(hdc, old_font);
        }
        (sz.cx + 1) / 2
    }

    fn draw_aa_segment(&mut self, ax: f32, ay: f32, bx: f32, by: f32, radius: f32, color: Rgba) {
        let fw = self.frame.width;
        let fh = self.frame.height;
        let x0 = (ax.min(bx) - radius - 1.5).floor().max(0.0) as i32;
        let y0 = (ay.min(by) - radius - 1.5).floor().max(0.0) as i32;
        let x1 = ((ax.max(bx) + radius + 2.0).ceil() as i32).min(fw);
        let y1 = ((ay.max(by) + radius + 2.0).ceil() as i32).min(fh);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let pixels = self.frame.pixels_mut();
        let sa_base = color.a as f32 / 255.0;
        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            let row = (py * fw) as usize;
            for px in x0..x1 {
                let fx = px as f32 + 0.5;
                let d = sd_segment(fx, fy, ax, ay, bx, by) - radius;
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.001 {
                    let idx = row + px as usize;
                    pixels[idx] = blend_premultiplied(
                        pixels[idx],
                        color.r as f32,
                        color.g as f32,
                        color.b as f32,
                        sa_base * cov,
                    );
                }
            }
        }
    }
}

fn sd_rounded_box(px: f32, py: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = px.abs() - hx + r;
    let qy = py.abs() - hy + r;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

fn sd_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let denom = (bax * bax + bay * bay).max(1e-6);
    let h = ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0);
    (pax - bax * h).hypot(pay - bay * h)
}

fn sd_shield(px: f32, py: f32) -> f32 {
    let ax = px.abs();
    let top_d = -0.40 - py + ax * 0.14;
    let side_curve = if py < 0.05 {
        ax - 0.37
    } else {
        let t = ((py - 0.05) / 0.42).clamp(0.0, 1.25);
        let half_w = 0.37 * (1.0 - t * t).max(0.0);
        ax - half_w
    };
    let bot_d = py - 0.45;
    top_d.max(side_curve).max(bot_d)
}

fn sd_octocat(u: f32, v: f32) -> f32 {
    let head_x = (u - 0.50) / 0.27;
    let head_y = (v - 0.45) / 0.215;
    let d_head = (head_x.hypot(head_y) - 1.0) * 0.215;

    let d_ear_l = sd_segment(u, v, 0.31, 0.34, 0.28, 0.22) - 0.045;
    let d_ear_r = sd_segment(u, v, 0.69, 0.34, 0.72, 0.22) - 0.045;

    let d_body = sd_rounded_box(u - 0.50, v - 0.84, 0.145, 0.24, 0.085);

    let d_tail_1 = sd_segment(u, v, 0.37, 0.80, 0.27, 0.79) - 0.036;
    let d_tail_2 = sd_segment(u, v, 0.27, 0.79, 0.21, 0.71) - 0.030;
    let d_tail_3 = sd_segment(u, v, 0.21, 0.71, 0.17, 0.69) - 0.022;

    let ears = d_ear_l.min(d_ear_r);
    let tail = d_tail_1.min(d_tail_2).min(d_tail_3);
    smooth_min(d_head.min(ears), d_body, 0.04).min(tail)
}

#[inline]
fn channel_sum(px: u32) -> u32 {
    ((px >> 16) & 0xFF) + ((px >> 8) & 0xFF) + (px & 0xFF)
}

fn smooth_min(a: f32, b: f32, k: f32) -> f32 {
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b * (1.0 - h) + a * h - k * h * (1.0 - h)
}

#[cfg(test)]
#[inline]
fn pack_premultiplied(r: f32, g: f32, b: f32, a: f32) -> u32 {
    let a = a.clamp(0.0, 1.0);
    let aa = (a * 255.0 + 0.5).clamp(0.0, 255.0) as u32;
    let pr = (r * a + 0.5).clamp(0.0, aa as f32) as u32;
    let pg = (g * a + 0.5).clamp(0.0, aa as f32) as u32;
    let pb = (b * a + 0.5).clamp(0.0, aa as f32) as u32;
    (aa << 24) | (pr << 16) | (pg << 8) | pb
}

/// Porter-Duff source-over compositing where `dst` is premultiplied BGRA (`0xAARRGGBB`)
/// and source is straight RGB (`0..255`) with alpha `sa` (`0.0..=1.0`).
#[inline]
fn blend_premultiplied(dst: u32, sr: f32, sg: f32, sb: f32, sa: f32) -> u32 {
    let sa = sa.clamp(0.0, 1.0);
    if sa <= 0.0005 {
        return dst;
    }
    let inv = 1.0 - sa;
    let da = ((dst >> 24) & 0xFF) as f32 / 255.0;
    let dr = ((dst >> 16) & 0xFF) as f32;
    let dg = ((dst >> 8) & 0xFF) as f32;
    let db = (dst & 0xFF) as f32;

    let out_a = (sa + da * inv).clamp(0.0, 1.0);
    let aa = (out_a * 255.0 + 0.5).clamp(0.0, 255.0) as u32;
    let max_c = aa as f32;
    let out_r = (sr * sa + dr * inv + 0.5).clamp(0.0, max_c) as u32;
    let out_g = (sg * sa + dg * inv + 0.5).clamp(0.0, max_c) as u32;
    let out_b = (sb * sa + db * inv + 0.5).clamp(0.0, max_c) as u32;

    (aa << 24) | (out_r << 16) | (out_g << 8) | out_b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn premultiplied_blend_never_exceeds_alpha_channel() {
        let base = pack_premultiplied(18.0, 22.0, 32.0, 0.12);
        let blended = blend_premultiplied(base, 52.0, 199.0, 89.0, 0.85);
        let a = (blended >> 24) & 0xFF;
        let r = (blended >> 16) & 0xFF;
        let g = (blended >> 8) & 0xFF;
        let b = blended & 0xFF;
        assert!(r <= a && g <= a && b <= a);
        assert!(a >= ((base >> 24) & 0xFF));
    }

    #[test]
    fn zero_alpha_backdrop_packs_to_transparent_zero() {
        assert_eq!(pack_premultiplied(20.0, 24.0, 34.0, 0.0), 0);
    }

    #[test]
    fn rounded_box_sdf_is_negative_inside_and_positive_outside() {
        assert!(sd_rounded_box(0.0, 0.0, 20.0, 10.0, 6.0) < 0.0);
        assert!(sd_rounded_box(25.0, 0.0, 20.0, 10.0, 6.0) > 0.0);
        assert!(sd_rounded_box(19.5, 9.5, 20.0, 10.0, 6.0) > 0.0);
    }

    #[test]
    fn rgba_lerp_interpolates_endpoints_accurately() {
        let a = Rgba::new(20, 40, 60, 100);
        let b = Rgba::new(220, 140, 160, 200);
        assert_eq!(a.lerp(b, 0.0), a);
        assert_eq!(a.lerp(b, 1.0), b);
        assert_eq!(a.lerp(b, 0.5), Rgba::new(120, 90, 110, 150));
    }
}
