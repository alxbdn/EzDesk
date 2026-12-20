//! The hold-and-carry session: what holding a window means, from title-bar qualification through
//! edge-drop proximity, desktop switching, and carried-drop focus.
//!
//! All state transitions sit inside [`HoldSession`] behind narrow [`WinOps`] and [`BumpSurface`]
//! seams so the entire carry lifecycle is tested headlessly through one interface.

use crate::bumps::{BumpSurface, EdgeState};
use crate::desktops::{Adapter, Desktops};
use crate::win;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    GetAncestor, SendMessageTimeoutW, SetForegroundWindow, WindowFromPoint, GA_ROOT, SMTO_ABORTIFHUNG, SMTO_BLOCK, WM_NCHITTEST,
};

/// Held this long, moving or not: the side bumps come up.
pub const OPEN_MS: u64 = 300;
/// In a side bump this long: switch (macOS's workspaces-edge-delay).
pub const EDGE_MS: u64 = 750;

pub type Hwnd = isize;

/// Narrow Win32 window seam for [`HoldSession`] (title-bar hit-testing, work area, drop focus).
pub trait WinOps {
    /// Returns the real top-level window if `(x, y)` hits its title bar (`HTCAPTION`).
    fn qualify_press(&self, x: i32, y: i32) -> Option<Hwnd>;
    /// True if `(x, y)` on `hwnd` is a title-bar or client-area drag (not a border resize).
    fn qualify_drag(&self, hwnd: Hwnd, x: i32, y: i32) -> bool;
    /// Work area of the monitor containing `(x, y)`.
    fn work_area(&self, x: i32, y: i32) -> RECT;
    /// Brings a dropped window back to the foreground.
    fn focus(&self, hwnd: Hwnd);
}

/// WM_NCHITTEST at (x, y): 2 = title bar (HTCAPTION), 1 = client area. 0 if it doesn't answer.
fn hit_test(h: HWND, x: i32, y: i32) -> usize {
    let mut r = 0usize;
    let l = ((y as u32 & 0xFFFF) << 16) | (x as u32 & 0xFFFF);
    unsafe {
        SendMessageTimeoutW(h, WM_NCHITTEST, WPARAM(0), LPARAM(l as i32 as isize), SMTO_ABORTIFHUNG | SMTO_BLOCK, 200, Some(&mut r));
    }
    r
}

/// Production Win32 implementation of [`WinOps`].
pub struct Win32Ops;

impl WinOps for Win32Ops {
    fn qualify_press(&self, x: i32, y: i32) -> Option<Hwnd> {
        let root = unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) };
        if root.is_invalid() || !win::is_real_window(root) || hit_test(root, x, y) != 2 {
            return None;
        }
        Some(win::id(root))
    }
    fn qualify_drag(&self, hwnd: Hwnd, x: i32, y: i32) -> bool {
        matches!(hit_test(win::hwnd(hwnd), x, y), 1 | 2)
    }
    fn work_area(&self, x: i32, y: i32) -> RECT {
        win::work_area_at(x, y)
    }
    fn focus(&self, hwnd: Hwnd) {
        unsafe {
            let _ = SetForegroundWindow(win::hwnd(hwnd));
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    Pressed,
    Dragging,
}

/// Deep hold-and-carry session: owns window qualification, gesture timing, and edge-drop
/// proximity, contact, rendering, and desktop switching.
pub struct HoldSession<O: WinOps, B: BumpSurface> {
    phase: Phase,
    hwnd: Hwnd,
    x: i32,
    y: i32,
    since: u64,
    carried: bool,
    edge_side: i32,
    edge_since: u64,
    /// A new desktop was already made during this hold: one per gesture, however long it lasts.
    made_new: bool,
    ops: O,
    edge: EdgeState,
    surface: B,
    pinned: bool,
}

impl<O: WinOps, B: BumpSurface> HoldSession<O, B> {
    pub fn new(ops: O, surface: B, scale: f64) -> Self {
        HoldSession {
            phase: Phase::Idle,
            hwnd: 0,
            x: 0,
            y: 0,
            since: 0,
            carried: false,
            edge_side: 0,
            edge_since: 0,
            made_new: false,
            ops,
            edge: EdgeState::new(scale),
            surface,
            pinned: false,
        }
    }

    pub fn active(&self) -> bool {
        self.phase != Phase::Idle
    }

    pub fn warm(&mut self) {
        self.surface.warm();
    }

    fn reset_gesture(&mut self) {
        self.phase = Phase::Idle;
        self.hwnd = 0;
        self.x = 0;
        self.y = 0;
        self.since = 0;
        self.carried = false;
        self.edge_side = 0;
        self.edge_since = 0;
        self.made_new = false;
    }

    fn edge_fill(&self, side: i32, now: u64) -> f64 {
        if self.phase != Phase::Dragging || side != self.edge_side || side == 0 {
            return 0.0;
        }
        (now.saturating_sub(self.edge_since) as f64 / EDGE_MS as f64).min(1.0)
    }

    /// Primary button press at `(x, y)`: starts a hold if enabled, carryable, and on a title bar.
    pub fn press<A: Adapter>(&mut self, enabled: bool, x: i32, y: i32, now: u64, desk: &Desktops<A>) -> bool {
        if !enabled || !desk.can_carry() || self.active() {
            return false;
        }
        let Some(hwnd) = self.ops.qualify_press(x, y) else { return false };
        self.reset_gesture();
        self.phase = Phase::Pressed;
        self.hwnd = hwnd;
        self.x = x;
        self.y = y;
        self.since = now;
        true
    }

    /// Windows announced a move/size drag start: pins the window if it's a title/client drag.
    pub fn drag_start<A: Adapter>(&mut self, enabled: bool, hwnd: Hwnd, x: i32, y: i32, now: u64, desk: &Desktops<A>) -> bool {
        if !enabled || !desk.can_carry() || self.phase == Phase::Dragging || !self.ops.qualify_drag(hwnd, x, y) {
            return false;
        }
        if !(self.phase == Phase::Pressed && hwnd == self.hwnd) {
            // A press already counts from when it was picked up.
            self.x = x;
            self.y = y;
            self.since = now;
        }
        self.phase = Phase::Dragging;
        self.hwnd = hwnd;
        self.carried = true;
        self.edge_side = 0;
        self.edge_since = 0;
        // Pin at drag start, not at the switch: pinning right before a slide makes the window
        // leave with the old desktop and pop back.
        desk.pin(hwnd);
        true
    }

    /// Ends a window drag; returns `Some((hwnd, carried))` when the caller should complete the
    /// drop after leaving the WinEvent callback via [`finish_drop`](Self::finish_drop).
    pub fn drag_end(&mut self, hwnd: Hwnd) -> Option<(Hwnd, bool)> {
        if self.phase != Phase::Dragging || hwnd != self.hwnd {
            return None;
        }
        let carried = self.carried;
        self.reset_gesture();
        self.hide_bumps();
        Some((hwnd, carried))
    }

    /// Finishes a deferred drop on the active desktop and focuses a carried window.
    pub fn finish_drop<A: Adapter>(&self, hwnd: Hwnd, carried: bool, desk: &Desktops<A>) {
        desk.drop_here(hwnd, carried);
        if carried {
            self.ops.focus(hwnd);
        }
    }

    /// Every 15 ms while active: draws the edge drops first, pins them once, then advances
    /// gesture timing so a desktop switch never happens mid-frame.
    pub fn tick<A: Adapter>(&mut self, x: i32, now: u64, down: bool, desk: &Desktops<A>) -> bool {
        if !self.active() {
            return false;
        }
        let edge_contact = if self.edge.is_open() {
            let (cur, count) = (desk.current(), desk.count());
            let (fill_l, fill_r) = (self.edge_fill(-1, now), self.edge_fill(1, now));
            let (draws, contact) = self.edge.step(x, now, cur, count, |side| if side < 0 { fill_l } else { fill_r });
            let work = self.edge.work();
            for (i, d) in draws.iter().enumerate() {
                match d {
                    Some(draw) => self.surface.render(i, draw, work, now),
                    None => self.surface.hide_side(i),
                }
            }
            if !self.pinned {
                self.pinned = self.surface.hwnds().iter().all(|&h| desk.pin(h));
            }
            contact
        } else {
            0
        };

        match self.phase {
            Phase::Idle => return false,
            Phase::Pressed if !down => {
                self.reset_gesture();
                self.hide_bumps();
                return false;
            }
            Phase::Dragging if !down => return true, // released: Windows' drag-end callback is on its way
            _ => {}
        }

        if !self.edge.is_open() && now.saturating_sub(self.since) >= OPEN_MS {
            let work = self.ops.work_area(self.x, self.y);
            self.edge.open(work, now, desk.current() == 0);
        }

        if self.phase == Phase::Dragging && self.edge.is_open() {
            if edge_contact != self.edge_side {
                self.edge_side = edge_contact;
                self.edge_since = now;
            }
            if edge_contact != 0 && now.saturating_sub(self.edge_since) >= EDGE_MS {
                let past_last = edge_contact > 0 && desk.current() + 1 >= desk.count();
                if desk.slide(edge_contact, !self.made_new) {
                    self.edge.bounce(edge_contact);
                    if past_last {
                        self.made_new = true;
                        self.edge.spend_new();
                    }
                }
                self.edge_since = now; // still held there: next switch 0.75 s later
            }
        }
        self.active()
    }

    /// Never leave a window pinned to every desktop behind us.
    pub fn shut_down<A: Adapter>(&mut self, desk: &Desktops<A>) {
        if self.phase == Phase::Dragging && self.hwnd != 0 {
            desk.drop_here(self.hwnd, true);
        }
        self.reset_gesture();
        self.hide_bumps();
    }

    fn hide_bumps(&mut self) {
        self.edge.hide();
        self.surface.hide_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bumps::EdgeDraw;
    use crate::desktops::fake::FakeDesktops;
    use std::cell::RefCell;
    use std::rc::Rc;

    const WORK: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };

    type FocusLog = Rc<RefCell<Vec<Hwnd>>>;

    struct FakeOps {
        press_hit: Option<Hwnd>,
        drag_ok: bool,
        focused: FocusLog,
    }

    impl FakeOps {
        fn new(press_hit: Option<Hwnd>, drag_ok: bool) -> (Self, FocusLog) {
            let focused = Rc::new(RefCell::new(vec![]));
            (FakeOps { press_hit, drag_ok, focused: focused.clone() }, focused)
        }
    }

    impl WinOps for FakeOps {
        fn qualify_press(&self, _: i32, _: i32) -> Option<Hwnd> { self.press_hit }
        fn qualify_drag(&self, _: Hwnd, _: i32, _: i32) -> bool { self.drag_ok }
        fn work_area(&self, _: i32, _: i32) -> RECT { WORK }
        fn focus(&self, hwnd: Hwnd) { self.focused.borrow_mut().push(hwnd); }
    }

    #[derive(Default)]
    struct FakeSurface {
        renders: usize,
        hidden: usize,
        last_right: Option<EdgeDraw>,
    }

    impl BumpSurface for FakeSurface {
        fn hwnds(&self) -> [isize; 2] { [91, 92] }
        fn warm(&mut self) {}
        fn hide_side(&mut self, _: usize) {}
        fn hide_all(&mut self) { self.hidden += 1; }
        fn render(&mut self, i: usize, d: &EdgeDraw, _: RECT, _: u64) {
            self.renders += 1;
            if i == 1 {
                self.last_right = Some(*d);
            }
        }
    }

    #[test]
    fn quick_click_and_unqualified_press_or_resize_do_nothing() {
        let desk = Desktops::new(FakeDesktops::new(2, 0));
        let (ops, _) = FakeOps::new(None, false);
        let mut s = HoldSession::new(ops, FakeSurface::default(), 1.0);
        assert!(!s.press(true, 100, 100, 0, &desk), "not a title bar");
        assert!(!s.drag_start(true, 7, 100, 100, 0, &desk), "border resize rejected");

        let (ops, _) = FakeOps::new(Some(7), true);
        let mut s = HoldSession::new(ops, FakeSurface::default(), 1.0);
        assert!(!s.press(false, 100, 100, 0, &desk), "disabled");
        assert!(s.press(true, 100, 100, 0, &desk));
        assert!(s.tick(100, 100, true, &desk));
        assert!(!s.edge.is_open());
        assert!(!s.tick(100, 150, false, &desk));
        assert!(!s.active());
    }

    #[test]
    fn held_still_opens_at_300ms_and_never_steps_in_edge() {
        let desk = Desktops::new(FakeDesktops::new(2, 0));
        let (ops, _) = FakeOps::new(Some(7), true);
        let mut s = HoldSession::new(ops, FakeSurface::default(), 1.0);
        assert!(s.press(true, 500, 50, 0, &desk));
        assert!(!s.press(true, 500, 50, 50, &desk), "second press ignored while active");
        s.tick(500, 299, true, &desk);
        assert!(!s.edge.is_open());
        s.tick(500, 300, true, &desk);
        assert!(s.edge.is_open());
        // Sitting in the right edge without dragging never triggers a desktop switch
        s.tick(1915, 500, true, &desk);
        s.tick(1915, 2000, true, &desk);
        assert_eq!(desk.current(), 0);
        assert_eq!(s.edge_fill(1, 2000), 0.0);
    }

    #[test]
    fn drag_alone_counts_from_start_and_ignores_other_window_end() {
        let desk = Desktops::new(FakeDesktops::new(2, 0));
        let (ops, _) = FakeOps::new(None, true);
        let mut s = HoldSession::new(ops, FakeSurface::default(), 1.0);
        assert!(s.drag_start(true, 7, 500, 50, 1000, &desk));
        s.tick(500, 1299, true, &desk);
        assert!(!s.edge.is_open());
        s.tick(500, 1300, true, &desk);
        assert!(s.edge.is_open());
        assert_eq!(s.drag_end(8), None, "other window's drag end ignored");
        assert!(s.tick(500, 1400, false, &desk), "released mid-drag waits for drag_end");
        assert_eq!(s.drag_end(7), Some((7, true)));
    }

    #[test]
    fn end_to_end_press_drag_step_leaving_restarts_and_drop_focuses() {
        let desk = Desktops::new(FakeDesktops::new(3, 1));
        let (ops, focused) = FakeOps::new(Some(7), true);
        let mut s = HoldSession::new(ops, FakeSurface::default(), 1.0);

        assert!(s.press(true, 500, 50, 0, &desk));
        assert!(s.drag_start(true, 7, 510, 50, 100, &desk)); // keeps press clock at t=0
        s.tick(510, 300, true, &desk);
        assert!(s.edge.is_open());

        // Enter right edge at t=500 -> pins bumps once
        s.tick(1915, 500, true, &desk);
        assert!(s.pinned);
        assert_eq!(s.surface.renders, 2);
        assert_eq!(s.surface.last_right.unwrap().label, Some(3));
        assert!((s.edge_fill(1, 875) - 0.5).abs() < 0.01);

        // Leave right edge at t=1100 and re-enter at t=1200 -> timer restarts
        s.tick(1000, 1100, true, &desk);
        s.tick(1915, 1200, true, &desk);
        s.tick(1915, 1949, true, &desk);
        assert_eq!(desk.current(), 1, "not yet 750 ms since re-entry");

        // At t=1950 (750 ms) -> slides right to desktop 2; at t=2700 -> makes desktop 4
        s.tick(1915, 1950, true, &desk);
        assert_eq!(desk.current(), 2);
        s.tick(1915, 2700, true, &desk);
        assert_eq!((desk.count(), desk.current()), (4, 3));

        // Still held at the edge of the new last desktop: no second new desktop
        for t in [3450, 4200, 4950] {
            s.tick(1915, t, true, &desk);
        }
        assert_eq!((desk.count(), desk.current()), (4, 3), "one new desktop per hold");

        // End drag & finish_drop -> bumps hidden, window moved+unpinned+focused
        let (hwnd, carried) = s.drag_end(7).expect("dropped");
        assert!(!s.active());
        assert_eq!(s.surface.hidden, 1);
        s.finish_drop(hwnd, carried, &desk);
        assert_eq!(*focused.borrow(), vec![7]);
        assert_eq!(desk.a.says(), "pin 7, pin 91, pin 92, right, new, move 7 3, unpin 7");
    }

    #[test]
    fn shut_down_unpins_dragged_window() {
        let desk = Desktops::new(FakeDesktops::new(2, 1));
        let (ops, _) = FakeOps::new(None, true);
        let mut s = HoldSession::new(ops, FakeSurface::default(), 1.0);
        s.drag_start(true, 42, 0, 0, 0, &desk);
        s.tick(500, 300, true, &desk);
        s.tick(500, 500, true, &desk);
        s.shut_down(&desk);
        assert!(!s.active());
        assert_eq!(desk.a.says(), "pin 42, pin 91, pin 92, move 42 1, unpin 42");
    }
}
