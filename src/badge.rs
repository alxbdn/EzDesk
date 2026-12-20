//! The tray number, drawn live in EzDesign style: a zinc tile matching the Windows taskbar theme
//! (dark or light), crisp white/black tabular digit, and a subtle `#E53935` brand accent bar
//! underneath. When the desktop changes the number slides sideways like Windows' own desktop
//! switch (in from the right when it grows) and the brand bar briefly widens.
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

const HEIGHT: f32 = 0.60; // of the icon
const WIDTH: f32 = 0.76; // at most (two digits), inside the tile's border
const GAP: f32 = 0.06; // between the number and the brand bar

/// Where the number and the brand bar sit on an `s`-pixel icon.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Layout {
    pub(crate) pad: f32,
    pub(crate) border: f32,
    pub(crate) num_bottom: f32,
    pub(crate) bar_y: f32,
    pub(crate) bar_h: f32,
}

impl Layout {
    pub(crate) fn new(s: f32) -> Self {
        let pad = (s * 0.04).max(0.5);
        let border = (s / 24.0).max(1.0);
        let bar_h = (s * 0.095).max(1.5);
        let bar_y = s - pad - border - bar_h * 1.15;
        // On a whole pixel, so the digits' flat bottoms stay crisp at 16 px.
        let num_bottom = (bar_y - (s * GAP).max(1.0)).round();
        Layout { pad, border, num_bottom, bar_y, bar_h }
    }
}

type Shape = (ID2D1PathGeometry, D2D_RECT_F, f32);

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

/// Horizontal offsets of the old and new number `k` (eased 0..=1) into a change on an
/// `s`-pixel icon. Like Windows' own desktop slide: going to a higher desktop (`dir` = 1), the
/// new number comes in from the right and the old one leaves to the left.
pub(crate) fn slide_offsets(dir: i32, k: f32, s: f32) -> (f32, f32) {
    let travel = s * 0.85 * dir.signum() as f32;
    (-travel * k, travel * (1.0 - k))
}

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
    shapes: HashMap<i32, Shape>,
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

    /// The number's outline at 100 DIPs, the box of its ink, and the x of its visual centre. Made once per number.
    fn shape(face: &IDWriteFontFace, d2d: &ID2D1Factory, shapes: &mut HashMap<i32, Shape>, n: i32) -> Option<Shape> {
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
            let centre = ink_centre_x(&path, &ink);
            shapes.insert(n, (path.clone(), ink, centre));
            Some((path, ink, centre))
        }
    }

    /// Advances animation state and renders this moment's icon alongside whether frames should
    /// keep ticking at [`BUSY_MS`].
    pub fn step(&mut self, now: u64) -> (Option<HICON>, bool) {
        let Some(frame) = self.state.step(now) else { return (None, false) };
        let theme = Theme::for_light(system::light_system_theme());
        let (size, s) = (self.size, self.size as f32);
        let lay = Layout::new(s);
        let pad = lay.pad;
        let tile = ui::R { x: pad, y: pad, w: s - 2.0 * pad, h: s - 2.0 * pad };
        let rad = (s * 0.22).max(2.0);
        let face = &self.face;
        let shapes = &mut self.shapes;
        let ok = self.surface.draw(|g: &DrawCtx<'_>| unsafe {
            let draw_num = |n: i32, dx: f32, brush: &ID2D1Brush, shapes: &mut HashMap<i32, Shape>| {
                let Some((path, ink, centre)) = Self::shape(face, g.d2d, shapes, n) else { return };
                let (iw, ih) = ((ink.right - ink.left).max(0.1), (ink.bottom - ink.top).max(0.1));
                let k = (HEIGHT * s / ih).min(WIDTH * s / iw);
                let m = Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: s / 2.0 + dx - k * centre, M32: lay.num_bottom - k * ink.bottom };
                if let Ok(geo) = g.d2d.CreateTransformedGeometry(&path, &m) {
                    g.rt.FillGeometry(&geo, brush, None);
                }
            };
            if let Ok(bg) = g.rt.CreateSolidColorBrush(&ui::color(theme.popover), None) {
                g.rt.FillRoundedRectangle(&ui::rounded(&tile, rad), &bg);
            }
            let bw = lay.border;
            if let Ok(bd) = g.rt.CreateSolidColorBrush(&ui::color(theme.input), None) {
                let br = ui::R { x: tile.x + bw / 2.0, y: tile.y + bw / 2.0, w: tile.w - bw, h: tile.h - bw };
                g.rt.DrawRoundedRectangle(&ui::rounded(&br, (rad - bw / 2.0).max(1.0)), &bd, bw, None);
            }
            if let Some(ink) = g.rt.CreateSolidColorBrush(&ui::color(theme.fg), None).ok().and_then(|b| b.cast::<ID2D1Brush>().ok()) {
                match frame.roll {
                    Some((from, dir, k)) => {
                        let (old_dx, new_dx) = slide_offsets(dir, k, s);
                        let clip = ui::R { x: tile.x + bw, y: tile.y + bw, w: tile.w - 2.0 * bw, h: lay.bar_y - tile.y - bw };
                        g.rt.PushAxisAlignedClip(&clip.d2d(), D2D1_ANTIALIAS_MODE_ALIASED);
                        draw_num(from, old_dx, &ink, shapes);
                        draw_num(frame.num, new_dx, &ink, shapes);
                        g.rt.PopAxisAlignedClip();
                    }
                    None => draw_num(frame.num, 0.0, &ink, shapes),
                }
            }
            // EzDesign brand accent bar at the bottom of the tile
            if let Ok(brand) = g.rt.CreateSolidColorBrush(&ui::color(ui::BRAND), None) {
                let bar_w = s * (0.42 + 0.24 * frame.bar_pulse);
                let bar_h = lay.bar_h;
                let bar = ui::R { x: (s - bar_w) / 2.0, y: lay.bar_y, w: bar_w, h: bar_h };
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
    fn number_is_big_sits_close_to_the_bar_and_stays_inside_the_tile() {
        for size in [16.0f32, 20.0, 24.0, 32.0, 48.0] {
            let l = Layout::new(size);
            let gap = l.bar_y - l.num_bottom;
            assert!(gap > 0.0 && gap <= (size * 0.08).max(1.5), "{size}px: gap {gap} to the brand bar");
            assert_eq!(l.num_bottom, l.num_bottom.round(), "{size}px: digits' bottom on a whole pixel");
            let top = l.num_bottom - HEIGHT * size;
            assert!(top >= l.pad + l.border, "{size}px: number top {top} under the tile border");
            assert!(l.bar_y + l.bar_h <= size - l.pad - l.border, "{size}px: bar inside the tile");
            let centre = (top + l.num_bottom) / 2.0;
            assert!((centre - size / 2.0).abs() <= size * 0.08, "{size}px: number centred, {centre} vs {}", size / 2.0);
        }
    }

    #[test]
    fn numbers_slide_sideways_like_windows_desktops() {
        let s = 20.0;
        let (old, new) = slide_offsets(1, 0.0, s);
        assert_eq!(old, 0.0);
        assert!(new > s * 0.8, "next desktop: new number starts off the right edge");
        let (old, new) = slide_offsets(1, 1.0, s);
        assert!(old < -s * 0.8, "next desktop: old number leaves to the left");
        assert_eq!(new, 0.0);
        let (old, new) = slide_offsets(-1, 0.5, s);
        assert!(old > 0.0 && new < 0.0, "previous desktop: the slide goes the other way");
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

    /// Ink weight (0..=1) of each pixel inside the tile, and the rows the red bar covers.
    fn measure(b: &Badge) -> (Vec<f32>, Option<(usize, usize)>) {
        let theme = Theme::for_light(system::light_system_theme());
        let rgb = |c: u32| [((c >> 16) & 0xFF) as f32, ((c >> 8) & 0xFF) as f32, (c & 0xFF) as f32];
        let (fg, bg) = (rgb(theme.fg), rgb(theme.popover));
        let span: f32 = fg.iter().zip(bg).map(|(f, b)| (f - b).abs()).sum();
        let n = b.size as usize;
        let mut ink = vec![0.0; n * n];
        let mut bar: Option<(usize, usize)> = None;
        for (i, &px) in b.surface.pixels().iter().enumerate() {
            let c = rgb(px);
            if px >> 24 == 0xFF && c[0] > c[1] + 80.0 {
                let row = i / n;
                bar = Some(bar.map_or((row, row), |(a, z)| (a.min(row), z.max(row))));
                continue;
            }
            let towards_fg: f32 = c.iter().zip(bg).map(|(c, b)| (c - b).abs()).sum::<f32>() / span;
            ink[i] = towards_fg.clamp(0.0, 1.0);
        }
        (ink, bar)
    }

    /// The layout checks of `Layout`, on real renders: what the user sees in the tray.
    #[test]
    fn rendered_number_is_centred_big_and_close_to_the_bar() {
        for size in [16u32, 20, 24, 32] {
            let mut b = Badge::sized(size).expect("Direct2D and DirectWrite are available");
            let n = size as usize;
            let lay = Layout::new(size as f32);
            let inner = (lay.pad + lay.border).ceil() as usize;
            for num in [1, 2, 4, 7, 12] {
                b.state = BadgeState::default();
                b.set(num, 0);
                let _ = b.step(0);
                let (ink, bar) = measure(&b);
                let (bar_top, _) = bar.unwrap_or_else(|| panic!("{size}px #{num}: no red bar"));
                let (mut mass, mut sum_x) = (0.0f32, 0.0f32);
                let (mut top, mut bottom) = (n, 0);
                for y in inner..n - inner {
                    for x in inner..n - inner {
                        let w = ink[y * n + x];
                        if w > 0.5 {
                            top = top.min(y);
                            bottom = bottom.max(y);
                        }
                        if w > 0.25 {
                            mass += w;
                            sum_x += w * (x as f32 + 0.5);
                        }
                    }
                }
                let cx = sum_x / mass;
                assert!((cx - size as f32 / 2.0).abs() <= 0.75, "{size}px #{num}: ink centre x {cx:.2}, tile centre {}", size / 2);
                let height = (bottom + 1 - top) as f32;
                assert!(height >= size as f32 * 0.5, "{size}px #{num}: number only {height}px tall");
                let gap = bar_top as i32 - bottom as i32 - 1;
                assert!((0..=(size as i32 / 8).max(2)).contains(&gap), "{size}px #{num}: {gap}px between number and bar");
            }
        }
    }

    /// Every frame hands the tray a new HICON. One that is never destroyed is a GDI leak that
    /// takes the tray down after days of desktop switching.
    #[test]
    fn a_hundred_desktop_switches_leak_no_gdi_or_user_objects() {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::System::Threading::{GetCurrentProcess, GetGuiResources, GR_GDIOBJECTS, GR_USEROBJECTS};
        let mut b = Badge::sized(20).expect("Direct2D and DirectWrite are available");
        let mut tray = crate::tray::Tray::new(HWND::default());
        let switch = |b: &mut Badge, tray: &mut crate::tray::Tray, i: u64| {
            let at = i * 1000;
            b.set((i % 9) as i32 + 1, at);
            let mut t = at;
            loop {
                let (icon, more) = b.step(t);
                if let Some(icon) = icon {
                    tray.set_drawn(icon);
                }
                if !more {
                    break;
                }
                t += BUSY_MS as u64;
            }
        };
        for i in 0..20 {
            switch(&mut b, &mut tray, i);
        }
        let count = || unsafe { (GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS), GetGuiResources(GetCurrentProcess(), GR_USEROBJECTS)) };
        let (gdi, user) = count();
        for i in 20..120 {
            switch(&mut b, &mut tray, i);
        }
        let (gdi_after, user_after) = count();
        assert!(gdi_after <= gdi + 4, "GDI objects {gdi} -> {gdi_after}");
        assert!(user_after <= user + 4, "USER objects {user} -> {user_after}");
    }

    /// Renders sample badges as BMPs under %TEMP%\ezdesk-badge for visual inspection.
    #[test]
    #[ignore]
    fn render_samples() {
        let dir = std::env::temp_dir().join("ezdesk-badge");
        let _ = std::fs::create_dir_all(&dir);
        for size in [16, 20, 24, 32] {
            let Some(mut b) = Badge::sized(size) else { return };
            for (name, from, to, at) in [("1", 1, 1, 0), ("4", 4, 4, 0), ("12", 12, 12, 0), ("roll", 1, 2, ROLL_MS / 2)] {
                b.state = BadgeState::default();
                b.set(from, 0);
                b.set(to, 0);
                let _ = b.step(at);
                write_bmp(&dir.join(format!("{size}-{name}.bmp")), b.size as usize, b.size as usize, b.surface.pixels());
            }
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
