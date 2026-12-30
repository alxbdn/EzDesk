//! The side bumps: where you take a held window to the previous / next desktop.
//!
//! While a window is held, a drop of light sits against each side of its screen, half-way down,
//! glued to the edge: thickest in its middle, running out along the edge into long, thin points,
//! like water clinging to the side of a glass. Bring the window towards a side and that drop grows
//! longer and thicker, smoothly with the distance, from 200 px away, and a small tile slides out
//! beside it with the number of the desktop you'd land on ("+" past the last one: a new desktop).
//! Into the edge (about 20 px from it) and hold: the drop fills with white from its middle for
//! 0.75 s, then you slide to that desktop, window in hand, and it gives a little bounce. Windows'
//! Snap still works all along: let go against the edge before the 0.75 s and the window snaps
//! there. On desktop 1 there's no left drop.
//!
//! Drawn with Direct2D into two layered windows that clicks go through.

use crate::layered::{DrawCtx, Layered};
use crate::tile::NumberTile;
use crate::ui::{self, R};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;

const QMAX: f32 = 1.4; // closeness plus the bounce's swell
const REACH: f64 = 200.0; // from how far it starts to grow
const CONTACT: f64 = 20.0; // this close to the edge, the window is "in"
const RAISE_MS: u64 = 100; // back on top this often: Snap's preview comes up over everything
// The window round each drop, in pixels at 100 %: the drop, the tile beside it, their light.
const WIN_W: f64 = 64.0;
const WIN_H: f64 = 520.0;
const TILE: f32 = 26.0;
const HAZE: f32 = 9.0; // how far the haze reaches past the drop
const POINTS: f32 = 2.4; // how sharply the ends run out (higher: longer, thinner points)

/// Pure per-edge draw parameters computed by [`EdgeState`] and rendered by [`BumpSurface`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeDraw {
    pub side: i32,
    pub q: f32,
    pub swell: f32,
    pub charge: f32,
    pub label: Option<i32>,
    pub alpha: u8,
}

/// Pure proximity, availability, bounce, edge-contact, and label state for both screen edges.
pub struct EdgeState {
    s: f64,
    shown: bool,
    open_at: u64,
    squash: [f64; 2],
    avail: [f64; 2],
    new_spent: bool,
    work: RECT,
}

impl EdgeState {
    pub fn new(scale: f64) -> Self {
        EdgeState { s: scale, shown: false, open_at: 0, squash: [0.0; 2], avail: [0.0, 1.0], new_spent: false, work: RECT::default() }
    }

    pub fn is_open(&self) -> bool {
        self.shown
    }

    pub fn work(&self) -> RECT {
        self.work
    }

    pub fn open(&mut self, work: RECT, now: u64, first: bool) {
        self.work = work;
        self.squash = [0.0; 2];
        self.avail = [if first { 0.0 } else { 1.0 }, 1.0];
        self.new_spent = false;
        self.open_at = now;
        self.shown = true;
    }

    pub fn hide(&mut self) {
        self.shown = false;
    }

    /// This hold already made a new desktop: on the last desktop, the right drop tucks away.
    pub fn spend_new(&mut self) {
        self.new_spent = true;
    }

    pub fn bounce(&mut self, side: i32) {
        self.squash[if side < 0 { 0 } else { 1 }] = 1.0;
    }

    /// Advances both drops one frame and returns `(draws, contact)` where `contact` is -1, +1, or 0.
    pub fn step(&mut self, x: i32, now: u64, cur: i32, count: i32, fill: impl Fn(i32) -> f64) -> ([Option<EdgeDraw>; 2], i32) {
        if !self.shown {
            return ([None, None], 0);
        }
        let RECT { left: wl, right: wr, .. } = self.work;
        let mut draws = [None, None];
        let mut contact = 0;
        for (i, slot) in draws.iter_mut().enumerate() {
            let side = if i == 0 { -1 } else { 1 };
            let want = if side < 0 { (cur > 0) as i32 as f64 } else { !(self.new_spent && cur + 1 >= count) as i32 as f64 };
            self.avail[i] += (want - self.avail[i]) * 0.12; // desktop 1: the left one tucks away
            let dist = if side < 0 { (x - wl) as f64 } else { (wr - 1 - x) as f64 };
            let near = (1.0 - dist / (REACH * self.s)).clamp(0.0, 1.0);
            let p = 1.0 - (1.0 - near).powi(3);
            let grow = spring((now.saturating_sub(self.open_at) as f64 - 120.0 - i as f64 * 60.0) / 600.0) * self.avail[i];
            self.squash[i] *= 0.88;
            if self.avail[i] > 0.5 && dist >= -1.0 && dist <= CONTACT * self.s {
                contact = side;
            }
            let alpha = (255.0 * (0.5 + 0.5 * p) * (grow.max(0.0) * 1.5).min(1.0)).round();
            if alpha < 3.0 {
                continue;
            }
            let q = (p * grow.max(0.0)) as f32;
            let swell = (self.squash[i] * grow.max(0.0)) as f32;
            let label = if side > 0 && cur + 1 >= count { None } else { Some(cur + 1 + side) };
            *slot = Some(EdgeDraw { side, q, swell, charge: fill(side) as f32, label, alpha: alpha.min(255.0) as u8 });
        }
        (draws, contact)
    }
}

/// Narrow rendering seam for the two edge-drop layered windows.
pub trait BumpSurface {
    fn hwnds(&self) -> [isize; 2];
    fn warm(&mut self);
    fn hide_side(&mut self, i: usize);
    fn hide_all(&mut self);
    fn render(&mut self, i: usize, d: &EdgeDraw, work: RECT, now: u64);
}

pub struct Bumps {
    win: [Layered; 2], // [left, right]
    s: f64,
    w: usize,
    h: usize,
    tiles: [Option<NumberTile>; 2],
    warmed: bool,
}

fn spring(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (-6.0 * t).exp() * (9.0 * t).cos() // 0 → 1, overshooting a little
}

fn ease(k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// The drop at closeness qq (0 → QMAX), in pixels at 100 %: half its length along the edge, and
/// how thick it is in its middle.
fn drop_size(qq: f32) -> (f32, f32) {
    (90.0 + 110.0 * qq, 4.0 + 7.0 * qq)
}

/// How thick the drop is `d` from its middle, along the edge: `thick` there, running out to 0 at
/// ±half in concave points.
fn thickness(d: f32, half: f32, thick: f32) -> f32 {
    let u = (d.abs() / half).min(1.0);
    thick * (1.0 - u * u).powf(POINTS)
}

/// The drop's outline, glued to the edge: down the edge, back up along its thickness. `extra`
/// grows it all round (the haze), its points included.
fn outline(d2d: &ID2D1Factory, edge: f32, side: f32, yc: f32, half: f32, thick: f32, extra: f32) -> Option<ID2D1PathGeometry> {
    const N: usize = 64;
    let reach = half + extra;
    let pts: Vec<D2D_POINT_2F> = (0..=N)
        .map(|i| {
            let d = -reach + 2.0 * reach * i as f32 / N as f32;
            let t = thickness(d, half, thick);
            let x = edge - side * (t + extra * (0.35 + 0.65 * t / thick.max(1e-3)) * (1.0 - ((d.abs() - half).max(0.0) / extra.max(1e-3))));
            D2D_POINT_2F { x, y: yc + d }
        })
        .collect();
    unsafe {
        let g = d2d.CreatePathGeometry().ok()?;
        let sink = g.Open().ok()?;
        sink.BeginFigure(D2D_POINT_2F { x: edge, y: yc - reach }, D2D1_FIGURE_BEGIN_FILLED);
        sink.AddLines(&pts);
        sink.AddLine(D2D_POINT_2F { x: edge, y: yc + reach });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close().ok()?;
        Some(g)
    }
}

/// The charge's white along the edge, for charge 0 → 1: (position 0 → 1 from top to bottom,
/// opacity). Full in the middle part reached so far, fading softly over a third of the drop on
/// each side; it brightens as it spreads.
fn charge_stops(charge: f32) -> [(f32, f32); 7] {
    let peak = 0.5 + 0.4 * charge;
    let (hc, soft) = (charge, 0.35); // in halves of the drop
    let total = 2.0 * (hc + soft);
    let at = |y: f32| y / total; // from the top of the glow
    [
        (0.0, 0.0),
        (at(soft * 0.5), peak * 0.3),
        (at(soft), peak * 0.8),
        (0.5, peak),
        (1.0 - at(soft), peak * 0.8),
        (1.0 - at(soft * 0.5), peak * 0.3),
        (1.0, 0.0),
    ]
}

/// EzDesign brand-red gradient along the drop: deep red at the pointed ends brightening to
/// `--brand` `#E53935` through the middle.
fn drop_brush(rt: &ID2D1RenderTarget, yc: f32, half: f32) -> Option<ID2D1LinearGradientBrush> {
    let stops = [
        D2D1_GRADIENT_STOP { position: 0.0, color: ui::color(0xB71C1C) },
        D2D1_GRADIENT_STOP { position: 0.35, color: ui::color(ui::BRAND) },
        D2D1_GRADIENT_STOP { position: 0.65, color: ui::color(ui::BRAND) },
        D2D1_GRADIENT_STOP { position: 1.0, color: ui::color(0xB71C1C) },
    ];
    unsafe {
        let coll = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()?;
        let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: D2D_POINT_2F { x: 0.0, y: yc - half },
            endPoint: D2D_POINT_2F { x: 0.0, y: yc + half },
        };
        rt.CreateLinearGradientBrush(&line, None, &coll).ok()
    }
}

fn charge_brush(rt: &ID2D1RenderTarget, yc: f32, half: f32, charge: f32) -> Option<ID2D1LinearGradientBrush> {
    let reach = half * (charge + 0.35);
    let stops: Vec<D2D1_GRADIENT_STOP> = charge_stops(charge)
        .iter()
        .map(|&(position, a)| D2D1_GRADIENT_STOP { position, color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a } })
        .collect();
    unsafe {
        let coll = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()?;
        let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: D2D_POINT_2F { x: 0.0, y: yc - reach }, endPoint: D2D_POINT_2F { x: 0.0, y: yc + reach } };
        rt.CreateLinearGradientBrush(&line, None, &coll).ok()
    }
}

/// How far the tile has come out: none until the window is half-way there, all of it by 85 %.
fn tile_in(q: f32) -> f32 {
    ease((q - 0.5) / 0.35)
}

/// An even count of pixels, so the number sits on whole pixels.
fn tile_size(s: f32) -> f32 {
    (TILE * s / 2.0).round() * 2.0
}

impl Bumps {
    pub fn new(scale: f64) -> Self {
        let (w, h) = ((WIN_W * scale).round() as usize, (WIN_H * scale).round() as usize);
        Bumps { win: [Layered::new(w, h), Layered::new(w, h)], s: scale, w, h, tiles: [None, None], warmed: false }
    }

    /// Sets up the drawing ahead of time, so the first frame is quick.
    pub fn warm(&mut self) {
        for w in &mut self.win {
            w.warm();
        }
        if !self.warmed {
            self.warmed = true;
            self.tiles = [NumberTile::new(), NumberTile::new()];
        }
    }

    /// One drop into its window. q: closeness 0 → 1; swell: the bounce; charge: the white, 0 → 1;
    /// label: the desktop that way (None: "+").
    fn draw(&mut self, i: usize, side: i32, q: f32, swell: f32, charge: f32, label: Option<i32>) {
        if !self.warmed {
            self.warm();
        }
        let (s, w, h) = (self.s as f32, self.w as f32, self.h as f32);
        let (edge, sd, yc) = (if side > 0 { w } else { 0.0 }, side as f32, h / 2.0);
        let qq = (q + 0.5 * swell).clamp(0.0, QMAX);
        let (half, thick) = drop_size(qq);
        let (half, thick) = (half * s, thick * s);
        let tile = &mut self.tiles[i];
        self.win[i].draw(|g: &DrawCtx<'_>| unsafe {
            let rt = g.rt;
            let base = g.base;
            // The drop: EzDesign red (#E53935) with soft blurry haze (4 passes, no continuous animation)
            if let Some(red) = drop_brush(base, yc, half) {
                for j in (0..=3).rev() {
                    let f = 1.0 - j as f32 / 4.0;
                    red.SetOpacity(if j == 0 { 1.0 } else { 0.24 * f * f });
                    if let Some(shape) = outline(g.d2d, edge, sd, yc, half, thick, j as f32 / 3.0 * HAZE * s) {
                        rt.FillGeometry(&shape, &red, None);
                    }
                }
            }
            // The charge: soft blurry white spreading from the middle out, eating the red drop
            if charge > 0.0 {
                if let Some(white) = charge_brush(base, yc, half, charge.min(1.0)) {
                    for j in (0..=2).rev() {
                        let f = 1.0 - j as f32 / 3.0;
                        white.SetOpacity(if j == 0 { 1.0 } else { 0.30 * f * f });
                        if let Some(shape) = outline(g.d2d, edge, sd, yc, half, thick, j as f32 / 2.0 * HAZE * s) {
                            rt.FillGeometry(&shape, &white, None);
                        }
                    }
                }
            }
            // The tile with the desktop you'd land on, the same as in the tray
            let k = tile_in(q);
            if let (true, Some(tile)) = (k > 0.0, tile.as_mut()) {
                let cs = tile_size(s);
                let cx = edge - sd * (thick + 14.0 * s + cs / 2.0 - (1.0 - k) * 10.0 * s);
                let r = R { x: cx - cs / 2.0, y: yc - cs / 2.0, w: cs, h: cs };
                NumberTile::background(g, &r, k);
                tile.number(g, &r, label.unwrap_or(0), 0.0, k);
            }
        });
    }
}

impl BumpSurface for Bumps {
    fn hwnds(&self) -> [isize; 2] {
        [self.win[0].hwnd(), self.win[1].hwnd()]
    }
    fn warm(&mut self) {
        Bumps::warm(self);
    }
    fn hide_side(&mut self, i: usize) {
        self.win[i].hide();
    }
    fn hide_all(&mut self) {
        for w in &mut self.win {
            w.hide();
        }
    }
    fn render(&mut self, i: usize, d: &EdgeDraw, work: RECT, now: u64) {
        self.draw(i, d.side, d.q, d.swell, d.charge, d.label);
        let yc = (work.top + work.bottom) as f64 / 2.0;
        let (w, h) = (self.w as i32, self.h as i32);
        let x = if d.side < 0 { work.left } else { work.right - w };
        let y = (yc - h as f64 / 2.0).round() as i32;
        self.win[i].present(x, y, d.alpha, now, RAISE_MS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drop_and_its_tile_fit_their_window() {
        let (half, thick) = drop_size(QMAX);
        assert!((2.0 * (half + HAZE)) as f64 <= WIN_H);
        // the drop + space + tile + its aura, from the edge
        assert!((thick + 14.0 + TILE + 6.0) as f64 <= WIN_W);
        assert!((thick + HAZE) as f64 <= WIN_W);
    }

    /// The tile beside the drop is the tray's tile: same shape, same proportions of the number.
    #[test]
    fn the_edge_tile_shows_the_same_number_as_the_tray() {
        use crate::layered::Surface;
        use crate::tile::tests::see;
        for scale in [1.0f64, 1.5, 2.0] {
            let size = tile_size(scale as f32) as usize;
            let r = R { x: 0.0, y: 0.0, w: size as f32, h: size as f32 };
            for label in [Some(3), Some(12), None] {
                let mut tray = Surface::new(size, size);
                let mut number = NumberTile::new().expect("DirectWrite is available");
                assert!(tray.draw(|g| {
                    NumberTile::background(g, &r, 1.0);
                    number.number(g, &r, label.unwrap_or(0), 0.0, 1.0);
                }));
                let want = see(tray.pixels(), size, 0, 0, size);
                for (i, side) in [(0, -1), (1, 1)] {
                    let mut b = Bumps::new(scale);
                    b.draw(i, side, 1.0, 0.0, 0.0, label);
                    let s = scale as f32;
                    let from_edge = drop_size(1.0).1 * s + 14.0 * s;
                    let x = if side < 0 { from_edge } else { b.w as f32 - from_edge - size as f32 };
                    let got = see(b.win[i].pixels(), b.w, x.round() as usize, b.h / 2 - size / 2, size);
                    let at = format!("{scale}x {label:?} side {side}: tray {want:?}, edge {got:?}");
                    assert_eq!((got.top, got.bottom), (want.top, want.bottom), "{at}");
                    assert!((got.centre_x - want.centre_x).abs() <= 0.6, "{at}");
                    assert!((got.white - want.white).abs() <= 0.01, "{at}");
                }
            }
        }
    }

    #[test]
    fn the_drop_is_thickest_in_its_middle_and_runs_out_to_points() {
        let (half, thick) = drop_size(1.0);
        assert_eq!(thickness(0.0, half, thick), thick);
        assert_eq!(thickness(half, half, thick), 0.0);
        assert_eq!(thickness(-half, half, thick), 0.0);
        let along: Vec<f32> = (0..=20).map(|i| thickness(half * i as f32 / 20.0, half, thick)).collect();
        assert!(along.windows(2).all(|p| p[1] <= p[0]), "thinner and thinner out to the end");
        assert!(thickness(0.8 * half, half, thick) < 0.1 * thick, "long, thin points");
    }

    #[test]
    fn the_charge_glows_softly_from_the_middle() {
        for charge in [0.05, 0.5, 1.0] {
            let st = charge_stops(charge);
            assert!(st.windows(2).all(|p| p[1].0 >= p[0].0), "stops in order");
            assert_eq!((st[0].1, st[6].1), (0.0, 0.0), "no hard edge: it fades to nothing");
            assert!(st.iter().all(|&(_, a)| a <= st[3].1), "brightest in the middle");
        }
        assert!(charge_stops(1.0)[3].1 > charge_stops(0.1)[3].1, "brighter as it spreads");
    }

    #[test]
    fn it_grows_but_not_too_far() {
        assert_eq!(drop_size(0.0).0, 90.0);
        assert_eq!(drop_size(1.0).0, 200.0);
    }

    #[test]
    fn the_tile_comes_out_from_half_way() {
        assert_eq!(tile_in(0.4), 0.0);
        assert_eq!(tile_in(0.9), 1.0);
        assert!(tile_in(0.65) > 0.0 && tile_in(0.65) < 1.0);
    }

    #[test]
    fn right_drop_tucks_away_on_the_last_desktop_once_this_hold_made_a_new_one() {
        let work = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };
        let mut e = EdgeState::new(1.0);
        e.open(work, 0, false);
        let settle = |e: &mut EdgeState, cur: i32, count: i32| {
            let mut last = ([None, None], 0);
            for t in (0..3000).step_by(15) {
                last = e.step(1919, t, cur, count, |_| 0.0);
            }
            last
        };
        let (_, contact) = settle(&mut e, 2, 3);
        assert_eq!(contact, 1, "last desktop: the right drop offers a new one");
        e.spend_new();
        let (draws, contact) = settle(&mut e, 2, 3);
        assert_eq!(contact, 0, "no second new desktop in the same hold");
        assert!(draws[1].is_none(), "the right drop is gone");
        let (_, contact) = settle(&mut e, 1, 3);
        assert_eq!(contact, 1, "an existing desktop to the right still counts");
        e.open(work, 0, false);
        let (_, contact) = settle(&mut e, 2, 3);
        assert_eq!(contact, 1, "a new hold can make a new desktop again");
    }

    #[test]
    fn edge_state_hides_left_on_first_desktop_and_labels_plus_past_last() {
        let work = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let mut st = EdgeState::new(1.0);
        st.open(work, 0, true);
        let (draws, contact) = st.step(5, 500, 0, 2, |_| 0.0);
        assert!(draws[0].is_none(), "no left drop on desktop 1");
        assert_eq!(contact, 0, "left edge does not trigger contact on desktop 1");
        assert_eq!(draws[1].unwrap().label, Some(2));

        let (draws, contact) = st.step(1915, 600, 1, 2, |_| 0.5);
        assert_eq!(contact, 1, "inside right edge triggers contact");
        assert_eq!(draws[1].unwrap().label, None, "past last desktop shows +");
        assert_eq!(draws[1].unwrap().charge, 0.5);
    }

    #[test]
    fn edge_state_bounce_swells_and_decays() {
        let work = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let mut st = EdgeState::new(1.0);
        st.open(work, 0, false);
        st.bounce(1);
        let (d1, _) = st.step(1915, 500, 1, 3, |_| 0.0);
        let (d2, _) = st.step(1915, 516, 1, 3, |_| 0.0);
        assert!(d1[1].unwrap().swell > d2[1].unwrap().swell && d2[1].unwrap().swell > 0.0);
    }
}

#[cfg(test)]
mod look {
    use super::*;

    /// Writes the right drop at a few moments as one .bmp into EZDESK_RENDER_DIR, to look at it.
    #[test]
    #[ignore]
    fn render_samples() {
        let Ok(dir) = std::env::var("EZDESK_RENDER_DIR") else { return };
        let mut b = Bumps::new(1.5);
        b.warm();
        let states: [(f32, f32, Option<i32>); 5] = [(0.0, 0.0, Some(2)), (0.45, 0.0, Some(2)), (0.8, 0.0, Some(2)), (1.0, 0.25, Some(2)), (1.0, 0.75, Some(2))];
        let (w, h) = (b.w, b.h);
        let mut sheet = vec![0u32; w * states.len() * h];
        for (k, (q, charge, label)) in states.iter().enumerate() {
            b.draw(1, 1, *q, 0.0, *charge, *label);
            let px = b.win[1].pixels();
            for y in 0..h {
                for x in 0..w {
                    sheet[y * w * states.len() + k * w + x] = px[y * w + x];
                }
            }
        }
        let (sw, sh) = (w * states.len(), h);
        let row = sw * 3 + (4 - sw * 3 % 4) % 4;
        let mut out = Vec::new();
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&((54 + row * sh) as u32).to_le_bytes());
        out.extend_from_slice(&[0, 0, 0, 0, 54, 0, 0, 0, 40, 0, 0, 0]);
        out.extend_from_slice(&(sw as i32).to_le_bytes());
        out.extend_from_slice(&(sh as i32).to_le_bytes());
        out.extend_from_slice(&[1, 0, 24, 0, 0, 0, 0, 0]);
        out.extend_from_slice(&((row * sh) as u32).to_le_bytes());
        out.extend_from_slice(&[0; 16]);
        for y in (0..sh).rev() {
            for x in 0..sw {
                let p = sheet[y * sw + x];
                let a = p >> 24;
                let bg = 0x22u32; // a dark wallpaper
                let c = |s: u32| (((p >> s) & 0xFF) + bg * (255 - a) / 255).min(255) as u8;
                out.extend_from_slice(&[c(0), c(8), c(16)]);
            }
            out.extend(std::iter::repeat_n(0u8, row - sw * 3));
        }
        std::fs::write(format!("{dir}/rail.bmp"), out).unwrap();
    }
}
