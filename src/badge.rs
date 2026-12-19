//! The tray number, drawn live: a dark tile filling the whole slot, the number in pure white
//! filling 80 % of its height. When the desktop changes the number rolls: up towards the next
//! desktop, down towards the previous one, under a soft flash of EzDesk's light on the tile's rim.
//!
//! [`BadgeState`] and [`unpremultiply`] are pure in-process logic tested headlessly; [`Badge`]
//! renders onto a shared [`layered::Surface`] and hands an `HICON` to the tray along with whether
//! animation frames should keep ticking.

use crate::layered::{DrawCtx, Surface};
use crate::{glow, ui};
use std::collections::HashMap;
use windows::core::{w, Interface};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{FALSE, TRUE};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, GetSystemMetrics, HICON, ICONINFO, SM_CXSMICON};

/// How long the number takes to roll, and the rim's flash.
pub const ROLL_MS: u64 = 380;
const FLASH_MS: u64 = 600;
/// Time between frames while the number rolls.
pub const BUSY_MS: u32 = 30;

const TILE: u32 = 0x09090B; // ui::BG
const INK: u32 = 0xFFFFFF; // pure white
const HEIGHT: f32 = 0.80; // of the tile, for the number's ink
const WIDTH: f32 = 0.88; // at most (two digits)

/// Where the roll is, 0 → 1, at `k` = elapsed / ROLL_MS (0 → 1).
fn roll_ease(k: f64) -> f64 {
    k.clamp(0.0, 1.0)
}

/// What a number reads as on the tile: 1 to 99, else "+".
fn label(n: i32) -> String {
    if (1..=99).contains(&n) {
        n.to_string()
    } else {
        "+".into()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Roll {
    from: i32,
    dir: i32,
    at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct BadgeFrame {
    num: i32,
    roll: Option<(i32, i32, f32)>, // (from, dir, eased progress 0..=1)
    flash: Option<(u32, f32)>,     // (rgb, opacity)
    keep_ticking: bool,
}

#[derive(Default)]
struct BadgeState {
    num: i32,
    roll: Option<Roll>,
}

impl BadgeState {
    fn set(&mut self, num: i32, now: u64) {
        if num == self.num {
            return;
        }
        if self.num > 0 {
            self.roll = Some(Roll { from: self.num, dir: if num > self.num { 1 } else { -1 }, at: now });
        }
        self.num = num;
    }

    fn step(&mut self, now: u64) -> Option<BadgeFrame> {
        if self.num == 0 {
            return None;
        }
        let duration = FLASH_MS.max(ROLL_MS);
        if self.roll.as_ref().is_some_and(|r| now.saturating_sub(r.at) >= duration) {
            self.roll = None;
        }
        let roll = self.roll.and_then(|r| {
            let t = now.saturating_sub(r.at);
            (t < ROLL_MS).then(|| (r.from, r.dir, roll_ease(t as f64 / ROLL_MS as f64) as f32))
        });
        let flash = self.roll.and_then(|r| {
            let t = now.saturating_sub(r.at);
            (t < FLASH_MS).then(|| {
                let k = 0.6 * (std::f64::consts::PI * t as f64 / FLASH_MS as f64).sin();
                (glow::color_at(k * 1.2, 6.0, 0.0), k as f32)
            })
        });
        let keep_ticking = self.roll.as_ref().is_some_and(|r| now.saturating_sub(r.at) < duration);
        Some(BadgeFrame { num: self.num, roll, flash, keep_ticking })
    }
}

/// Converts premultiplied 32-bit BGRA pixels to straight alpha for `CreateIconIndirect`.
fn unpremultiply(px: &[u32]) -> Vec<u32> {
    px.iter()
        .map(|&p| {
            let a = p >> 24;
            if a == 0 || a == 255 {
                return p;
            }
            let un = |sh: u32| ((((p >> sh) & 0xFF) * 255 + a / 2) / a).min(255) << sh;
            (a << 24) | un(16) | un(8) | un(0)
        })
        .collect()
}

pub struct Badge {
    size: u32,
    surface: Surface,
    face: IDWriteFontFace,
    shapes: HashMap<i32, (ID2D1PathGeometry, D2D_RECT_F)>,
    state: BadgeState,
}

impl Badge {
    pub fn new() -> Option<Self> {
        Self::sized(unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16) as u32)
    }

    fn sized(size: u32) -> Option<Self> {
        let mut surface = Surface::new(size as usize, size as usize);
        if !surface.warm() {
            return None;
        }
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
            let font = fonts.GetFontFamily(index).ok()?.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL).ok()?;
            let face = font.CreateFontFace().ok()?;
            Some(Badge { size, surface, face, shapes: HashMap::new(), state: BadgeState::default() })
        }
    }

    /// The number to show. A change from one number to another rolls (up when it grows).
    pub fn set(&mut self, num: i32, now: u64) {
        self.state.set(num, now);
    }

    /// The number's outline, at 100 DIPs, and the box of its ink. Made once per number.
    fn shape(face: &IDWriteFontFace, d2d: &ID2D1Factory, shapes: &mut HashMap<i32, (ID2D1PathGeometry, D2D_RECT_F)>, n: i32) -> Option<(ID2D1PathGeometry, D2D_RECT_F)> {
        if let Some(s) = shapes.get(&n) {
            return Some(s.clone());
        }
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
            shapes.insert(n, (path.clone(), ink));
            Some((path, ink))
        }
    }

    /// Advances animation state and renders this moment's icon alongside whether frames should
    /// keep ticking at [`BUSY_MS`].
    pub fn step(&mut self, now: u64) -> (Option<HICON>, bool) {
        let Some(frame) = self.state.step(now) else { return (None, false) };
        let (size, s) = (self.size, self.size as f32);
        let tile = ui::R { x: 0.0, y: 0.0, w: s, h: s };
        let face = &self.face;
        let shapes = &mut self.shapes;
        let ok = self.surface.draw(|g: &DrawCtx<'_>| unsafe {
            let draw_num = |n: i32, dy: f32, brush: &ID2D1Brush, shapes: &mut HashMap<i32, (ID2D1PathGeometry, D2D_RECT_F)>| {
                let Some((path, ink)) = Self::shape(face, g.d2d, shapes, n) else { return };
                let (iw, ih) = ((ink.right - ink.left).max(0.1), (ink.bottom - ink.top).max(0.1));
                let k = (HEIGHT * s / ih).min(WIDTH * s / iw);
                let (cx, cy) = ((ink.left + ink.right) / 2.0, (ink.top + ink.bottom) / 2.0);
                let m = Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: s / 2.0 - k * cx, M32: s / 2.0 + dy - k * cy };
                if let Ok(geo) = g.d2d.CreateTransformedGeometry(&path, &m) {
                    g.rt.FillGeometry(&geo, brush, None);
                }
            };
            if let Ok(bg) = g.rt.CreateSolidColorBrush(&ui::color(TILE), None) {
                g.rt.FillRoundedRectangle(&ui::rounded(&tile, s * 0.24), &bg);
            }
            if let Some(ink) = g.rt.CreateSolidColorBrush(&ui::color(INK), None).ok().and_then(|b| b.cast::<ID2D1Brush>().ok()) {
                match frame.roll {
                    Some((from, dir, k)) => {
                        let d = dir as f32;
                        g.rt.PushAxisAlignedClip(&tile.d2d(), D2D1_ANTIALIAS_MODE_ALIASED);
                        draw_num(from, -d * s * k, &ink, shapes);
                        draw_num(frame.num, d * s * (1.0 - k), &ink, shapes);
                        g.rt.PopAxisAlignedClip();
                    }
                    None => draw_num(frame.num, 0.0, &ink, shapes),
                }
            }
            if let Some((rgb, opacity)) = frame.flash {
                if let Ok(rim) = g.rt.CreateSolidColorBrush(&ui::color(rgb), None) {
                    rim.SetOpacity(opacity);
                    let w = (s / 9.0).max(1.5);
                    let r = ui::R { x: w / 2.0, y: w / 2.0, w: s - w, h: s - w };
                    g.rt.DrawRoundedRectangle(&ui::rounded(&r, s * 0.24 - w / 2.0), &rim, w, None);
                }
            }
        });
        if !ok {
            return (None, frame.keep_ticking);
        }
        let straight = unpremultiply(self.surface.pixels());
        let icon = unsafe {
            let color = CreateBitmap(size as i32, size as i32, 1, 32, Some(straight.as_ptr() as *const _));
            let mask = CreateBitmap(size as i32, size as i32, 1, 1, None);
            let ii = ICONINFO { fIcon: TRUE, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
            let icon = CreateIconIndirect(&ii).ok();
            let _ = DeleteObject(mask);
            let _ = DeleteObject(color);
            icon
        };
        (icon, frame.keep_ticking)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(label(1), "1");
        assert_eq!(label(12), "12");
        assert_eq!(label(0), "+");
        assert_eq!(label(100), "+");
    }

    #[test]
    fn the_roll_starts_and_ends_in_place() {
        assert!(roll_ease(0.0).abs() < 1e-9);
        assert!((roll_ease(1.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn state_does_not_roll_on_first_number_then_rolls_flashes_and_expires() {
        let mut st = BadgeState::default();
        assert!(st.step(0).is_none(), "unset badge draws nothing");

        st.set(1, 100);
        let f = st.step(100).unwrap();
        assert_eq!(f.num, 1);
        assert!(f.roll.is_none() && f.flash.is_none() && !f.keep_ticking);

        // Moving up: dir = +1, rolling + flashing
        st.set(3, 1000);
        let mid = st.step(1190).unwrap();
        assert_eq!(mid.num, 3);
        let (from, dir, k) = mid.roll.unwrap();
        assert_eq!((from, dir), (1, 1));
        assert!((k - 0.5).abs() < 1e-5);
        assert!(mid.flash.is_some() && mid.keep_ticking);

        // Past ROLL_MS (380) but before FLASH_MS (600): roll done, rim still flashes
        let tail = st.step(1450).unwrap();
        assert!(tail.roll.is_none() && tail.flash.is_some() && tail.keep_ticking);

        // Rapid switch down mid-flash: restarts with dir = -1
        st.set(2, 1500);
        let down = st.step(1500).unwrap();
        assert_eq!(down.roll, Some((3, -1, 0.0)));
        assert!(down.keep_ticking);

        // After FLASH_MS: settles and stops ticking
        let done = st.step(2100).unwrap();
        assert!(done.roll.is_none() && done.flash.is_none() && !done.keep_ticking);
    }

    #[test]
    fn unpremultiply_preserves_transparent_opaque_and_recovers_semi_transparent() {
        let px = [0x0000_0000, 0xFF12_3456, 0x8040_2010];
        let out = unpremultiply(&px);
        assert_eq!(out[0], 0x0000_0000);
        assert_eq!(out[1], 0xFF12_3456);
        assert_eq!(out[2] >> 24, 0x80);
        // 0x40 / (128/255) ~= 128 (0x80)
        assert!((((out[2] >> 16) & 0xFF) as i32 - 0x80).abs() <= 1);
        assert!((((out[2] >> 8) & 0xFF) as i32 - 0x40).abs() <= 1);
    }

    /// Writes a few frames as .bmp files into EZDESK_RENDER_DIR, to look at them.
    #[test]
    #[ignore]
    fn render_samples() {
        let Ok(dir) = std::env::var("EZDESK_RENDER_DIR") else { return };
        for size in [24u32, 96] {
            let mut b = Badge::sized(size).expect("badge");
            b.set(2, 0);
            for (name, at) in [("calm", 0u64), ("calm2", 1300)] {
                let _ = b.step(at);
                save(&b, &format!("{dir}/{size}-{name}.bmp"));
            }
            b.set(3, 10_000);
            for t in [60u64, 150, 250] {
                let _ = b.step(10_000 + t);
                save(&b, &format!("{dir}/{size}-roll{t}.bmp"));
            }
            b.set(12, 20_000);
            let _ = b.step(21_000);
            save(&b, &format!("{dir}/{size}-twelve.bmp"));
        }
    }

    /// The bitmap as it was drawn (premultiplied), over the dark taskbar.
    fn save(b: &Badge, path: &str) {
        let n = b.size as usize;
        let px = b.surface.pixels();
        let mut out = Vec::new();
        let row = n * 3 + (4 - n * 3 % 4) % 4;
        let len = 54 + row * n;
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&(len as u32).to_le_bytes());
        out.extend_from_slice(&[0, 0, 0, 0, 54, 0, 0, 0, 40, 0, 0, 0]);
        out.extend_from_slice(&(n as i32).to_le_bytes());
        out.extend_from_slice(&(n as i32).to_le_bytes());
        out.extend_from_slice(&[1, 0, 24, 0, 0, 0, 0, 0]);
        out.extend_from_slice(&((row * n) as u32).to_le_bytes());
        out.extend_from_slice(&[0; 16]);
        for y in (0..n).rev() {
            for x in 0..n {
                let p = px[y * n + x];
                let a = p >> 24;
                let bg = 0x1Cu32;
                let c = |s: u32| (((p >> s) & 0xFF) + bg * (255 - a) / 255).min(255) as u8;
                out.extend_from_slice(&[c(0), c(8), c(16)]);
            }
            out.extend(std::iter::repeat_n(0u8, row - n * 3));
        }
        std::fs::write(path, out).unwrap();
    }
}
