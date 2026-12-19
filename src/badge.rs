//! The tray number, drawn live in EzDesign style: a zinc tile matching the Windows taskbar theme
//! (dark or light), crisp white/black tabular digit, and a subtle `#E53935` brand accent bar
//! underneath. When the desktop changes the number rolls calmly (ease-out) and the brand bar
//! briefly widens.
//!
//! [`BadgeState`] and [`unpremultiply`] are pure in-process logic tested headlessly; [`Badge`]
//! renders onto a shared [`layered::Surface`] and hands an `HICON` to the tray along with whether
//! animation frames should keep ticking.

use crate::layered::{DrawCtx, Surface};
use crate::ui::Theme;
use crate::{system, ui};
use std::collections::HashMap;
use windows::core::{w, Interface};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{FALSE, TRUE};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, GetSystemMetrics, HICON, ICONINFO, SM_CXSMICON};

/// Calm ease-out roll duration and brand-bar accent pulse duration.
pub const ROLL_MS: u64 = 220;
const PULSE_MS: u64 = 320;
/// Time between frames while the number rolls.
pub const BUSY_MS: u32 = 30;

const HEIGHT: f32 = 0.56; // of the tile, leaving crisp room above the bottom brand bar
const WIDTH: f32 = 0.80; // at most (two digits)

/// Calm cubic ease-out: 0 → 1 at `k` = elapsed / ROLL_MS.
fn roll_ease(k: f64) -> f64 {
    let k = k.clamp(0.0, 1.0);
    1.0 - (1.0 - k).powi(3)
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
pub(crate) struct BadgeFrame {
    pub(crate) num: i32,
    pub(crate) roll: Option<(i32, i32, f32)>, // (from, dir, eased progress 0..=1)
    pub(crate) bar_pulse: f32,                // 0..=1 brief expansion of the #E53935 underline
    pub(crate) keep_ticking: bool,
}

#[derive(Default)]
pub(crate) struct BadgeState {
    num: i32,
    roll: Option<Roll>,
}

impl BadgeState {
    pub(crate) fn set(&mut self, num: i32, now: u64) {
        if num == self.num {
            return;
        }
        if self.num > 0 {
            self.roll = Some(Roll { from: self.num, dir: if num > self.num { 1 } else { -1 }, at: now });
        }
        self.num = num;
    }

    pub(crate) fn step(&mut self, now: u64) -> Option<BadgeFrame> {
        if self.num == 0 {
            return None;
        }
        let duration = PULSE_MS.max(ROLL_MS);
        if self.roll.as_ref().is_some_and(|r| now.saturating_sub(r.at) >= duration) {
            self.roll = None;
        }
        let roll = self.roll.and_then(|r| {
            let t = now.saturating_sub(r.at);
            (t < ROLL_MS).then(|| (r.from, r.dir, roll_ease(t as f64 / ROLL_MS as f64) as f32))
        });
        let bar_pulse = self.roll.map_or(0.0, |r| {
            let t = now.saturating_sub(r.at);
            if t < PULSE_MS {
                (std::f64::consts::PI * t as f64 / PULSE_MS as f64).sin() as f32
            } else {
                0.0
            }
        });
        let keep_ticking = self.roll.as_ref().is_some_and(|r| now.saturating_sub(r.at) < duration);
        Some(BadgeFrame { num: self.num, roll, bar_pulse, keep_ticking })
    }
}

/// Converts premultiplied 32-bit BGRA pixels to straight alpha for `CreateIconIndirect`.
pub(crate) fn unpremultiply(px: &[u32]) -> Vec<u32> {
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
            let font = fonts
                .GetFontFamily(index)
                .ok()?
                .GetFirstMatchingFont(DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL)
                .ok()?;
            let face = font.CreateFontFace().ok()?;
            Some(Badge { size, surface, face, shapes: HashMap::new(), state: BadgeState::default() })
        }
    }

    /// The number to show. A change from one number to another rolls calmly (up when it grows).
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
        let theme = Theme::for_light(system::light_system_theme());
        let (size, s) = (self.size, self.size as f32);
        let pad = (s * 0.04).max(0.5);
        let tile = ui::R { x: pad, y: pad, w: s - 2.0 * pad, h: s - 2.0 * pad };
        let rad = (s * 0.22).max(2.0);
        let cy_num = s * 0.43; // slightly above centre to leave clean breathing room for the brand underline
        let face = &self.face;
        let shapes = &mut self.shapes;
        let ok = self.surface.draw(|g: &DrawCtx<'_>| unsafe {
            let draw_num = |n: i32, dy: f32, brush: &ID2D1Brush, shapes: &mut HashMap<i32, (ID2D1PathGeometry, D2D_RECT_F)>| {
                let Some((path, ink)) = Self::shape(face, g.d2d, shapes, n) else { return };
                let (iw, ih) = ((ink.right - ink.left).max(0.1), (ink.bottom - ink.top).max(0.1));
                let k = (HEIGHT * s / ih).min(WIDTH * s / iw);
                let (cx, cy) = ((ink.left + ink.right) / 2.0, (ink.top + ink.bottom) / 2.0);
                let m = Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: s / 2.0 - k * cx, M32: cy_num + dy - k * cy };
                if let Ok(geo) = g.d2d.CreateTransformedGeometry(&path, &m) {
                    g.rt.FillGeometry(&geo, brush, None);
                }
            };
            if let Ok(bg) = g.rt.CreateSolidColorBrush(&ui::color(theme.popover), None) {
                g.rt.FillRoundedRectangle(&ui::rounded(&tile, rad), &bg);
            }
            let bw = (s / 24.0).max(1.0);
            if let Ok(bd) = g.rt.CreateSolidColorBrush(&ui::color(theme.input), None) {
                let br = ui::R { x: tile.x + bw / 2.0, y: tile.y + bw / 2.0, w: tile.w - bw, h: tile.h - bw };
                g.rt.DrawRoundedRectangle(&ui::rounded(&br, (rad - bw / 2.0).max(1.0)), &bd, bw, None);
            }
            if let Some(ink) = g.rt.CreateSolidColorBrush(&ui::color(theme.fg), None).ok().and_then(|b| b.cast::<ID2D1Brush>().ok()) {
                match frame.roll {
                    Some((from, dir, k)) => {
                        let d = dir as f32;
                        let clip = ui::R { x: tile.x, y: tile.y, w: tile.w, h: s * 0.78 - tile.y };
                        g.rt.PushAxisAlignedClip(&clip.d2d(), D2D1_ANTIALIAS_MODE_ALIASED);
                        draw_num(from, -d * s * 0.75 * k, &ink, shapes);
                        draw_num(frame.num, d * s * 0.75 * (1.0 - k), &ink, shapes);
                        g.rt.PopAxisAlignedClip();
                    }
                    None => draw_num(frame.num, 0.0, &ink, shapes),
                }
            }
            // EzDesign brand accent bar at the bottom of the tile
            if let Ok(brand) = g.rt.CreateSolidColorBrush(&ui::color(ui::BRAND), None) {
                let bar_w = s * (0.42 + 0.24 * frame.bar_pulse);
                let bar_h = (s * 0.095).max(1.5);
                let bar_y = s - pad - bw - bar_h * 1.15;
                let bar = ui::R { x: (s - bar_w) / 2.0, y: bar_y, w: bar_w, h: bar_h };
                g.rt.FillRoundedRectangle(&ui::rounded(&bar, bar_h / 2.0), &brand);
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
        assert!(roll_ease(0.5) > 0.5, "ease-out accelerates early then settles");
    }

    #[test]
    fn state_does_not_roll_on_first_number_then_rolls_pulses_and_expires() {
        let mut s = BadgeState::default();
        assert_eq!(s.step(0), None, "no desktop set yet");

        // Initial desktop number does not trigger a roll or bar pulse
        s.set(1, 100);
        let f0 = s.step(100).unwrap();
        assert_eq!(f0.num, 1);
        assert_eq!(f0.roll, None);
        assert_eq!(f0.bar_pulse, 0.0);
        assert!(!f0.keep_ticking);

        // Same number again is a no-op
        s.set(1, 150);
        assert!(!s.step(150).unwrap().keep_ticking);

        // Switching 1 -> 2 starts an upward roll and brand-bar pulse
        s.set(2, 200);
        let mid = s.step(200 + ROLL_MS / 2).unwrap();
        assert_eq!(mid.num, 2);
        assert!(matches!(mid.roll, Some((1, 1, k)) if k > 0.5 && k < 1.0));
        assert!(mid.bar_pulse > 0.5);
        assert!(mid.keep_ticking);

        // After ROLL_MS but before PULSE_MS: roll finished, bar pulse still easing out
        let tail = s.step(200 + ROLL_MS + 30).unwrap();
        assert_eq!(tail.roll, None);
        assert!(tail.bar_pulse > 0.0);
        assert!(tail.keep_ticking);

        // After PULSE_MS: animation settles completely
        let done = s.step(200 + PULSE_MS).unwrap();
        assert_eq!(done.roll, None);
        assert_eq!(done.bar_pulse, 0.0);
        assert!(!done.keep_ticking);

        // Switching down 2 -> 1 rolls in direction -1
        s.set(1, 2000);
        let down = s.step(2050).unwrap();
        assert!(matches!(down.roll, Some((2, -1, _))));
    }

    #[test]
    fn unpremultiply_preserves_transparent_opaque_and_recovers_semi_transparent() {
        let px = [0x0000_0000, 0xFF11_2233, 0x8040_2010];
        let out = unpremultiply(&px);
        assert_eq!(out[0], 0x0000_0000);
        assert_eq!(out[1], 0xFF11_2233);
        // 0x40 * 255 / 0x80 ≈ 0x80, 0x20 -> 0x40, 0x10 -> 0x20
        assert_eq!(out[2] >> 24, 0x80);
        assert!(((out[2] >> 16) & 0xFF).abs_diff(0x80) <= 1);
        assert!(((out[2] >> 8) & 0xFF).abs_diff(0x40) <= 1);
        assert!((out[2] & 0xFF).abs_diff(0x20) <= 1);
    }

    /// Renders sample badges as BMPs under %TEMP%\ezdesk-badge for visual inspection.
    #[test]
    #[ignore]
    fn render_samples() {
        let Some(mut b) = Badge::sized(32) else { return };
        let dir = std::env::temp_dir().join("ezdesk-badge");
        let _ = std::fs::create_dir_all(&dir);
        for (name, from, to, at) in [("still-1", 1, 1, 0), ("still-12", 12, 12, 0), ("roll-mid", 1, 2, ROLL_MS / 2)] {
            b.set(from, 0);
            b.set(to, 0);
            let _ = b.step(at);
            write_bmp(&dir.join(format!("{name}.bmp")), b.size as usize, b.size as usize, b.surface.pixels());
        }
    }

    fn write_bmp(path: &std::path::Path, w: usize, h: usize, px: &[u32]) {
        let mut out = Vec::with_capacity(54 + w * h * 4);
        let sz = (54 + w * h * 4) as u32;
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&sz.to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&54u32.to_le_bytes());
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&(w as i32).to_le_bytes());
        out.extend_from_slice(&(-(h as i32)).to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&[0; 24]);
        for &p in px {
            let (a, r, g, b) = ((p >> 24) & 0xFF, (p >> 16) & 0xFF, (p >> 8) & 0xFF, p & 0xFF);
            let bg = 24u32;
            let mix = |c: u32| (c + bg * (255 - a) / 255).min(255) as u8;
            out.extend_from_slice(&[mix(b), mix(g), mix(r), 255]);
        }
        let _ = std::fs::write(path, out);
    }
}
