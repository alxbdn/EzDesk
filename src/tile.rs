//! The desktop number tile: a solid `#E53935` squircle with a bold white number, identical in the
//! tray ([`crate::badge`]) and beside the edge drops ([`crate::bumps`]). It does not follow the
//! Windows theme: red reads on both dark and light taskbars.

use crate::layered::DrawCtx;
use crate::ui::{self, R};
use std::collections::HashMap;
use windows::core::w;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::FALSE;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;

const POWER: f32 = 4.6; // superellipse exponent of the EzDesign red tile
const HEIGHT: f32 = 0.62; // of the tile
const WIDTH: f32 = 0.86; // at most (two digits)

/// Scale of a glyph box (`iw` x `ih`) on an `s`-pixel tile. The number is an even count of pixels
/// tall, so on an even tile it is centred with crisp flat tops and bottoms.
fn fit(iw: f32, ih: f32, s: f32) -> f32 {
    let full = (s * HEIGHT / 2.0).round() * 2.0;
    let widest = WIDTH * s / iw * ih;
    let height = if full <= widest { full } else { (widest / 2.0).floor() * 2.0 };
    height / ih
}

/// What a number reads as on the tile: 1 to 99, else "+".
fn label(n: i32) -> String {
    if (1..=99).contains(&n) {
        n.to_string()
    } else {
        "+".into()
    }
}

fn squircle(d2d: &ID2D1Factory, r: &R) -> Option<ID2D1PathGeometry> {
    const N: usize = 96;
    let (a, b) = (r.w / 2.0, r.h / 2.0);
    let at = |i: usize| {
        let (sin, cos) = (i as f32 / N as f32 * std::f32::consts::TAU).sin_cos();
        let bend = |v: f32| v.signum() * v.abs().powf(2.0 / POWER);
        D2D_POINT_2F { x: r.x + a + a * bend(cos), y: r.y + b + b * bend(sin) }
    };
    unsafe {
        let path = d2d.CreatePathGeometry().ok()?;
        let sink = path.Open().ok()?;
        sink.BeginFigure(at(0), D2D1_FIGURE_BEGIN_FILLED);
        sink.AddLines(&(1..N).map(at).collect::<Vec<_>>());
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close().ok()?;
        Some(path)
    }
}

#[derive(Clone)]
struct Shape {
    path: ID2D1PathGeometry,
    ink: D2D_RECT_F,
    centre: f32,
}

/// The x of the filled area's centre of mass. A "1" has a flag on the left: centring its ink box
/// pushes the stem right of the tile's centre, centring its mass does not.
fn ink_centre_x(path: &ID2D1PathGeometry, ink: &D2D_RECT_F) -> f32 {
    const N: usize = 48;
    let (w, h) = (ink.right - ink.left, ink.bottom - ink.top);
    let (mut sum, mut count) = (0.0f32, 0usize);
    for row in 0..N {
        for col in 0..N {
            let x = ink.left + w * (col as f32 + 0.5) / N as f32;
            let y = ink.top + h * (row as f32 + 0.5) / N as f32;
            let inside = unsafe { path.FillContainsPoint(D2D_POINT_2F { x, y }, None, 0.25) };
            if inside.is_ok_and(|b| b.as_bool()) {
                sum += x;
                count += 1;
            }
        }
    }
    if count == 0 { (ink.left + ink.right) / 2.0 } else { sum / count as f32 }
}

/// Draws the tile and its numbers. Direct2D shapes belong to the factory that made them: keep one
/// `NumberTile` for each [`crate::layered::Surface`].
pub struct NumberTile {
    face: IDWriteFontFace,
    shapes: HashMap<i32, Shape>,
}

impl NumberTile {
    pub fn new() -> Option<Self> {
        unsafe {
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok()?;
            let mut fonts = None;
            dw.GetSystemFontCollection(&mut fonts, FALSE).ok()?;
            let fonts = fonts?;
            let (mut index, mut found) = (0u32, FALSE);
            for name in [w!("Segoe UI Variable Display"), w!("Segoe UI")] {
                if fonts.FindFamilyName(name, &mut index, &mut found).is_ok() && found.as_bool() {
                    break;
                }
            }
            if !found.as_bool() {
                return None;
            }
            let font = fonts
                .GetFontFamily(index)
                .ok()?
                .GetFirstMatchingFont(DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL)
                .ok()?;
            Some(NumberTile { face: font.CreateFontFace().ok()?, shapes: HashMap::new() })
        }
    }

    /// The number's outline at 100 DIPs, the box of its ink, and the x of its visual centre. Made once per number.
    fn shape(&mut self, d2d: &ID2D1Factory, n: i32) -> Option<Shape> {
        if let Some(s) = self.shapes.get(&n) {
            return Some(s.clone());
        }
        let face = &self.face;
        let cps: Vec<u32> = label(n).chars().map(|c| c as u32).collect();
        let mut glyphs = vec![0u16; cps.len()];
        unsafe {
            face.GetGlyphIndices(cps.as_ptr(), cps.len() as u32, glyphs.as_mut_ptr()).ok()?;
            let mut fm = DWRITE_FONT_METRICS::default();
            face.GetMetrics(&mut fm);
            let mut gm = vec![DWRITE_GLYPH_METRICS::default(); glyphs.len()];
            face.GetDesignGlyphMetrics(glyphs.as_ptr(), glyphs.len() as u32, gm.as_mut_ptr(), FALSE).ok()?;
            let em = 100.0f32;
            let advances: Vec<f32> = gm.iter().map(|g| g.advanceWidth as f32 * em / fm.designUnitsPerEm.max(1) as f32).collect();
            let path = d2d.CreatePathGeometry().ok()?;
            let sink = path.Open().ok()?;
            face.GetGlyphRunOutline(em, glyphs.as_ptr(), Some(advances.as_ptr()), None, glyphs.len() as u32, FALSE, FALSE, &sink).ok()?;
            sink.Close().ok()?;
            let ink = path.GetBounds(None).ok()?;
            let centre = if cps.len() > 1 { (ink.left + ink.right) / 2.0 } else { ink_centre_x(&path, &ink) };
            let shape = Shape { path, ink, centre };
            self.shapes.insert(n, shape.clone());
            Some(shape)
        }
    }

    pub fn background(g: &DrawCtx<'_>, r: &R, alpha: f32) {
        unsafe {
            if let (Some(shape), Ok(red)) = (squircle(g.d2d, r), g.rt.CreateSolidColorBrush(&ui::color_a(ui::BRAND, alpha), None)) {
                g.rt.FillGeometry(&shape, &red, None);
            }
        }
    }

    /// `n` in white on the tile `r`, moved sideways by `dx`. Any `n` out of 1 to 99 shows "+".
    pub fn number(&mut self, g: &DrawCtx<'_>, r: &R, n: i32, dx: f32, alpha: f32) {
        let Some(Shape { path, ink, centre }) = self.shape(g.d2d, n) else { return };
        let k = fit((ink.right - ink.left).max(0.1), (ink.bottom - ink.top).max(0.1), r.h);
        let m = Matrix3x2 {
            M11: k,
            M12: 0.0,
            M21: 0.0,
            M22: k,
            M31: r.x + r.w / 2.0 + dx - k * centre,
            M32: r.y + r.h / 2.0 - k * (ink.top + ink.bottom) / 2.0,
        };
        unsafe {
            if let (Ok(shape), Ok(white)) =
                (g.d2d.CreateTransformedGeometry(&path, &m), g.rt.CreateSolidColorBrush(&ui::color_a(ui::ON_BRAND, alpha), None))
            {
                g.rt.FillGeometry(&shape, &white, None);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// What the user sees of one tile, measured on rendered pixels. `x0`, `y0`: its top-left pixel.
    #[derive(Debug)]
    pub(crate) struct Seen {
        pub(crate) top: usize,
        pub(crate) bottom: usize,
        pub(crate) centre_x: f32,
        pub(crate) left_gap: usize,
        pub(crate) right_gap: usize,
        pub(crate) white: f32,
    }

    /// Measures the white number on the `size`-pixel tile at (`x0`, `y0`) in a `w`-pixel-wide image.
    pub(crate) fn see(px: &[u32], w: usize, x0: usize, y0: usize, size: usize) -> Seen {
        let whiteness = |x: usize, y: usize| {
            let p = px[(y0 + y) * w + x0 + x];
            let blue = (p & 0xFF) as f32;
            let base = (ui::BRAND & 0xFF) as f32;
            if p >> 24 < 0xF0 { 0.0 } else { ((blue - base) / (255.0 - base)).clamp(0.0, 1.0) }
        };
        let (mut top, mut bottom, mut left, mut right) = (size, 0, size, 0);
        let (mut mass, mut sum_x) = (0.0f32, 0.0f32);
        for y in 0..size {
            for x in 0..size {
                let v = whiteness(x, y);
                mass += v;
                sum_x += v * (x as f32 + 0.5);
                if v > 0.5 {
                    (top, bottom) = (top.min(y), bottom.max(y));
                    (left, right) = (left.min(x), right.max(x));
                }
            }
        }
        assert!(mass > 0.0, "no white number on the {size}px tile");
        Seen { top, bottom, centre_x: sum_x / mass, left_gap: left, right_gap: size - 1 - right, white: mass / (size * size) as f32 }
    }

    #[test]
    fn labels() {
        assert_eq!(label(1), "1");
        assert_eq!(label(12), "12");
        assert_eq!(label(0), "+");
        assert_eq!(label(100), "+");
    }

    #[test]
    fn number_is_big_and_on_whole_pixels() {
        for size in [16.0f32, 20.0, 24.0, 26.0, 32.0, 48.0] {
            for (iw, ih) in [(30.0, 70.0), (50.0, 70.0), (110.0, 70.0), (60.0, 60.0)] {
                let k = fit(iw, ih, size);
                let height = k * ih;
                assert!((height % 2.0).abs() < 1e-3 || (height % 2.0 - 2.0).abs() < 1e-3, "{size}px: {height}px tall is not even");
                assert!(k * iw <= size * WIDTH + 1e-3, "{size}px: {}px wide", k * iw);
                assert!(height >= size * 0.4 && height <= size * 0.68, "{size}px: {height}px tall");
            }
            assert!(fit(50.0, 70.0, size) * 70.0 >= size * 0.57, "{size}px: one digit fills the tile");
        }
    }
}
