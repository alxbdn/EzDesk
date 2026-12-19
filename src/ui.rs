//! EzDesign visual tokens and Direct2D helpers shared across the badge, tray menu, edge bar,
//! and Settings coach: neutral zinc greys in both Light and Dark themes plus the rare `#E53935`
//! brand red reserved for the active desktop/switch accent.

use windows::core::w;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dwm::*;

// ---- Brand & status tokens (EzDesign) ----
pub const BRAND: u32 = 0xE53935; // --brand / --selection
pub const ON_BRAND: u32 = 0xFFFFFF; // --on-brand
pub const SUCCESS: u32 = 0x16A34A; // --success

/// Semantic EzDesign palette for either Light or Dark mode.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    pub bg: u32,
    pub popover: u32,
    pub border: u32,
    pub input: u32,
    pub accent: u32,
    pub fg: u32,
    pub disabled: u32,
    pub success_text: u32,
    pub destructive: u32,
    pub destructive_muted_alpha: f32,
}

impl Theme {
    pub const fn dark() -> Self {
        Theme {
            bg: 0x09090B,
            popover: 0x18181B,
            border: 0x27272A,
            input: 0x3F3F46,
            accent: 0x27272A,
            fg: 0xFAFAFA,
            disabled: 0x52525B,
            success_text: 0x4ADE80,
            destructive: 0xF87171,
            destructive_muted_alpha: 0.12,
        }
    }

    pub const fn light() -> Self {
        Theme {
            bg: 0xFFFFFF,
            popover: 0xFFFFFF,
            border: 0xE4E4E7,
            input: 0xD4D4D8,
            accent: 0xF4F4F5,
            fg: 0x09090B,
            disabled: 0xA1A1AA,
            success_text: 0x16A34A,
            destructive: 0xDC2626,
            destructive_muted_alpha: 0.10,
        }
    }

    pub const fn for_light(light: bool) -> Self {
        if light { Self::light() } else { Self::dark() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl R {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h }
    }
    pub fn grow(&self, e: f32) -> R {
        R { x: self.x - e, y: self.y - e, w: self.w + 2.0 * e, h: self.h + 2.0 * e }
    }
}

pub fn color(rgb: u32) -> D2D1_COLOR_F {
    color_a(rgb, 1.0)
}

pub fn color_a(rgb: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: ((rgb >> 16) & 0xFF) as f32 / 255.0, g: ((rgb >> 8) & 0xFF) as f32 / 255.0, b: (rgb & 0xFF) as f32 / 255.0, a }
}

/// Linearly blends two 0xRRGGBB colours at `t` in `0.0..=1.0`.
pub fn blend(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |sh: u32| {
        let ca = ((a >> sh) & 0xFF) as f32;
        let cb = ((b >> sh) & 0xFF) as f32;
        ((ca + (cb - ca) * t).round().clamp(0.0, 255.0) as u32) << sh
    };
    mix(16) | mix(8) | mix(0)
}

pub fn rounded(r: &R, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius }
}

/// A text style: Segoe UI Variable (Windows 11's), else Segoe UI; one line, centred vertically,
/// "…" when it doesn't fit.
pub fn text_format(dw: &IDWriteFactory, size: f32, weight: DWRITE_FONT_WEIGHT) -> Option<IDWriteTextFormat> {
    unsafe {
        let f = dw
            .CreateTextFormat(w!("Segoe UI Variable Text"), None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("en-us"))
            .or_else(|_| dw.CreateTextFormat(w!("Segoe UI"), None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("en-us")))
            .ok()?;
        let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
        if let Ok(sign) = dw.CreateEllipsisTrimmingSign(&f) {
            let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 };
            let _ = f.SetTrimming(&trim, &sign);
        }
        Some(f)
    }
}

/// Draws one line of text in `r`.
pub fn text(rt: &ID2D1RenderTarget, s: &str, f: &IDWriteTextFormat, r: &R, brush: &ID2D1SolidColorBrush) {
    let t: Vec<u16> = s.encode_utf16().collect();
    unsafe {
        rt.DrawText(&t, f, &r.d2d(), brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
    }
}

/// Windows 11: rounded corners, shadow, and a hairline border matching the active theme.
pub fn style_window(hwnd: HWND, border_rgb: u32) {
    unsafe {
        let pref = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &pref as *const _ as *const _, 4);
        let border: u32 = ((border_rgb & 0xFF) << 16) | (border_rgb & 0xFF00) | ((border_rgb >> 16) & 0xFF); // COLORREF (BGR)
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &border as *const _ as *const _, 4);
    }
}

/// Shared rounded stroke style (round caps + round joins), cached once per D2D factory.
pub fn round_stroke(d2d: &ID2D1Factory) -> Option<ID2D1StrokeStyle> {
    let props = D2D1_STROKE_STYLE_PROPERTIES {
        startCap: D2D1_CAP_STYLE_ROUND,
        endCap: D2D1_CAP_STYLE_ROUND,
        lineJoin: D2D1_LINE_JOIN_ROUND,
        ..Default::default()
    };
    unsafe { d2d.CreateStrokeStyle(&props, None).ok() }
}

/// Draws a crisp Lucide-style check mark centred on `(cx, cy)`.
pub fn check_mark(rt: &ID2D1RenderTarget, round: Option<&ID2D1StrokeStyle>, cx: f32, cy: f32, size: f32, stroke: f32, brush: &ID2D1SolidColorBrush) {
    let k = size / 10.0;
    let p = |dx: f32, dy: f32| D2D_POINT_2F { x: cx + dx * k, y: cy + dy * k };
    unsafe {
        rt.DrawLine(p(-4.5, 0.3), p(-1.4, 3.4), brush, stroke, round);
        rt.DrawLine(p(-1.4, 3.4), p(4.6, -3.6), brush, stroke, round);
    }
}

/// EzDesign 2 px selection frame (`--brand`) with one calm soft halo ring (Settings coach).
pub fn brand_frame(rt: &ID2D1RenderTarget, r: &R, radius: f32, s: f32) {
    unsafe {
        if let Ok(halo) = rt.CreateSolidColorBrush(&color_a(BRAND, 0.16), None) {
            rt.DrawRoundedRectangle(&rounded(&r.grow(2.5 * s), radius + 2.5 * s), &halo, 4.5 * s, None);
        }
        if let Ok(line) = rt.CreateSolidColorBrush(&color(BRAND), None) {
            rt.DrawRoundedRectangle(&rounded(r, radius), &line, 2.0 * s, None);
        }
    }
}

/// EzDesign `--success` confirmation circle with an `--on-brand` check mark (Settings coach).
pub fn success_badge(rt: &ID2D1RenderTarget, round: Option<&ID2D1StrokeStyle>, cx: f32, cy: f32, radius: f32, s: f32) {
    let circle = D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: radius, radiusY: radius };
    unsafe {
        if let Ok(fill) = rt.CreateSolidColorBrush(&color(SUCCESS), None) {
            rt.FillEllipse(&circle, &fill);
        }
        if let Ok(ink) = rt.CreateSolidColorBrush(&color(ON_BRAND), None) {
            check_mark(rt, round, cx, cy, radius * 1.05, 1.9 * s, &ink);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_tokens_match_ez_design() {
        let dark = Theme::for_light(false);
        let light = Theme::for_light(true);
        assert_eq!((dark.bg, dark.popover, dark.border, dark.fg), (0x09090B, 0x18181B, 0x27272A, 0xFAFAFA));
        assert_eq!((light.bg, light.popover, light.border, light.fg), (0xFFFFFF, 0xFFFFFF, 0xE4E4E7, 0x09090B));
        assert_eq!(BRAND, 0xE53935);
        assert_eq!(SUCCESS, 0x16A34A);
    }

    #[test]
    fn colours_rects_and_blend() {
        let c = color(BRAND);
        assert!((c.r - 0xE5 as f32 / 255.0).abs() < 1e-6);
        assert_eq!(blend(0x000000, 0xFFFFFF, 0.0), 0x000000);
        assert_eq!(blend(0x000000, 0xFFFFFF, 1.0), 0xFFFFFF);
        assert_eq!(blend(0x000000, 0xFFFFFF, 0.5), 0x808080);
        let r = R { x: 10.0, y: 10.0, w: 20.0, h: 10.0 };
        assert!(r.contains(10.0, 19.9) && !r.contains(30.0, 15.0));
        assert_eq!(r.grow(2.0), R { x: 8.0, y: 8.0, w: 24.0, h: 14.0 });
    }
}
