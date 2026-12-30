//! The tray number, drawn live: the red [`NumberTile`] with the current desktop's number in white.
//! When the desktop changes the number slides sideways like Windows' own desktop switch (in from
//! the right when it grows).
//!
//! [`BadgeState`] and [`unpremultiply`] are pure in-process logic tested headlessly; [`Badge`]
//! renders onto a shared [`layered::Surface`](crate::layered::Surface) and hands an `HICON` to the
//! tray along with whether animation frames should keep ticking.

use crate::layered::{DrawCtx, Surface};
use crate::tile::NumberTile;
use crate::ui;
use windows::Win32::Foundation::TRUE;
use windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_ALIASED;
use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, GetSystemMetrics, HICON, ICONINFO, SM_CXSMICON};

/// Calm ease-out roll duration.
pub const ROLL_MS: u64 = 220;
/// Time between frames while the number rolls.
pub const BUSY_MS: u32 = 30;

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
        if self.roll.is_some_and(|r| now.saturating_sub(r.at) >= ROLL_MS) {
            self.roll = None;
        }
        let roll = self.roll.map(|r| (r.from, r.dir, roll_ease(now.saturating_sub(r.at) as f64 / ROLL_MS as f64) as f32));
        Some(BadgeFrame { num: self.num, roll, keep_ticking: roll.is_some() })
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
    tile: NumberTile,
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
        Some(Badge { size, surface, tile: NumberTile::new()?, state: BadgeState::default() })
    }

    /// The number to show. A change from one number to another rolls calmly (up when it grows).
    pub fn set(&mut self, num: i32, now: u64) {
        self.state.set(num, now);
    }

    /// Advances animation state and renders this moment's icon alongside whether frames should
    /// keep ticking at [`BUSY_MS`].
    pub fn step(&mut self, now: u64) -> (Option<HICON>, bool) {
        let Some(frame) = self.state.step(now) else { return (None, false) };
        let (size, s) = (self.size, self.size as f32);
        let r = ui::R { x: 0.0, y: 0.0, w: s, h: s };
        let tile = &mut self.tile;
        let ok = self.surface.draw(|g: &DrawCtx<'_>| {
            NumberTile::background(g, &r, 1.0);
            let Some((from, dir, k)) = frame.roll else {
                tile.number(g, &r, frame.num, 0.0, 1.0);
                return;
            };
            let (old_dx, new_dx) = slide_offsets(dir, k, s);
            let clip = ui::R { x: 1.0, w: s - 2.0, ..r };
            unsafe { g.rt.PushAxisAlignedClip(&clip.d2d(), D2D1_ANTIALIAS_MODE_ALIASED) };
            tile.number(g, &r, from, old_dx, 1.0);
            tile.number(g, &r, frame.num, new_dx, 1.0);
            unsafe { g.rt.PopAxisAlignedClip() };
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
    use crate::tile::tests::see;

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
    fn state_does_not_roll_on_first_number_then_rolls_and_expires() {
        let mut s = BadgeState::default();
        assert_eq!(s.step(0), None, "no desktop set yet");

        // Initial desktop number does not trigger a roll
        s.set(1, 100);
        let f0 = s.step(100).unwrap();
        assert_eq!(f0.num, 1);
        assert_eq!(f0.roll, None);
        assert!(!f0.keep_ticking);

        // Same number again is a no-op
        s.set(1, 150);
        assert!(!s.step(150).unwrap().keep_ticking);

        // Switching 1 -> 2 starts an upward roll
        s.set(2, 200);
        let mid = s.step(200 + ROLL_MS / 2).unwrap();
        assert_eq!(mid.num, 2);
        assert!(matches!(mid.roll, Some((1, 1, k)) if k > 0.5 && k < 1.0));
        assert!(mid.keep_ticking);

        // Just before ROLL_MS the slide still ticks, at ROLL_MS the last frame settles in place
        assert!(s.step(200 + ROLL_MS - 1).unwrap().keep_ticking);
        let done = s.step(200 + ROLL_MS).unwrap();
        assert_eq!(done.roll, None);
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

    /// The tile on real renders: what the user sees in the tray.
    #[test]
    fn rendered_number_is_white_centred_and_big_on_a_red_squircle() {
        for size in [16u32, 20, 24, 32] {
            let mut b = Badge::sized(size).expect("Direct2D and DirectWrite are available");
            let n = size as usize;
            for num in [1, 2, 3, 4, 7, 8, 10, 12, 28, 99, 100] {
                b.state = BadgeState::default();
                b.set(num, 0);
                let _ = b.step(0);
                let px = b.surface.pixels();
                for (x, y) in [(n / 2, 0), (n / 2, n - 1), (0, n / 2), (n - 1, n / 2)] {
                    assert!(px[y * n + x] >> 24 >= 0xF0, "{size}px #{num}: solid up to the edge at {x},{y}");
                }
                for (x, y) in [(0, 0), (n - 1, 0), (0, n - 1), (n - 1, n - 1)] {
                    assert!(px[y * n + x] >> 24 < 0x80, "{size}px #{num}: round corner at {x},{y}");
                }
                assert_eq!(px[n + n / 2], 0xFF00_0000 | ui::BRAND, "{size}px #{num}: brand red above the number");
                let seen = see(px, n, 0, 0, n);
                let off = (seen.centre_x - size as f32 / 2.0).abs();
                if (10..=99).contains(&num) {
                    assert!(seen.left_gap.abs_diff(seen.right_gap) <= 1, "{size}px #{num}: two digits, equal margins, {seen:?}");
                } else {
                    assert!(off <= 0.75, "{size}px #{num}: {seen:?}");
                }
                assert_eq!(seen.top, n - 1 - seen.bottom, "{size}px #{num}: centred top to bottom, {seen:?}");
                assert!((seen.bottom + 1 - seen.top) * 2 >= n, "{size}px #{num}: too small, {seen:?}");
                assert!(seen.left_gap >= 1 && seen.right_gap >= 1, "{size}px #{num}: touches the edge, {seen:?}");
            }
        }
    }

    #[test]
    fn half_way_through_a_slide_both_numbers_stay_inside_the_tile() {
        let mut b = Badge::sized(24).expect("Direct2D and DirectWrite are available");
        b.set(1, 0);
        b.set(2, 0);
        let _ = b.step(ROLL_MS / 8);
        let px = b.surface.pixels();
        for y in 0..24 {
            for x in [0, 23] {
                assert!(px[y * 24 + x] & 0xFF <= ui::BRAND & 0xFF, "white spills over the edge at {x},{y}");
            }
        }
        assert!(see(px, 24, 0, 0, 24).white > 0.02);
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
            for (name, from, to, at) in [("1", 1, 1, 0), ("4", 4, 4, 0), ("12", 12, 12, 0), ("28", 28, 28, 0), ("plus", 100, 100, 0), ("roll", 1, 2, ROLL_MS / 2)] {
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
