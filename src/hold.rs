//! The hold gesture: what holding a window means, from the press to the drop.
//!
//! It's told what happens (a title bar pressed, Windows starting or ending a drag, and every frame:
//! the time, the mouse button, the side bump the cursor is in) and answers with what to do, as a
//! list of intents. It never reads the mouse, a window or the clock itself, and does nothing on
//! screen, so a test can play a whole gesture with made-up times.
//!
//! Phases: idle → pressed (button down on a title bar, Windows hasn't seen it move) → dragging
//! (Windows is moving it) → idle. A drag can also start without a press (the press wasn't seen).

use crate::bumps::{BumpSurface, EdgeState};
use crate::desktops::{Adapter, Desktops};
use crate::held::{HeldWindow, WinOps};
use windows::Win32::Foundation::RECT;

/// Held this long, moving or not: the side bumps come up.
pub const OPEN_MS: u64 = 300;
/// In a side bump this long: switch (macOS's workspaces-edge-delay).
pub const EDGE_MS: u64 = 750;

pub type Hwnd = isize;

#[derive(Debug, Clone, PartialEq)]
pub enum Intent {
    /// Held long enough: bring up the bumps on the screen at (x, y), the window lit.
    Open { hwnd: Hwnd, x: i32, y: i32 },
    /// A drag started: pin it, so it comes along through a switch.
    Carry(Hwnd),
    /// Let go without ever moving: the bumps go.
    Close,
    /// Held in a side bump: one desktop that way (past the last: a new one).
    Step(i32),
    /// The drag ended: the window goes back on the desktop you're on.
    Drop { hwnd: Hwnd, carried: bool },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Phase {
    Idle,
    Pressed,
    Dragging,
}

/// One frame, as the app sees it.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    pub now: u64,
    /// The left button is down.
    pub down: bool,
    /// The bumps are on screen.
    pub open: bool,
    /// The side bump the cursor is in: -1, +1, or 0.
    pub edge: i32,
}

#[derive(Debug)]
pub struct HoldGesture {
    pub phase: Phase,
    pub hwnd: Hwnd,
    x: i32,
    y: i32,
    since: u64,
    carried: bool,
    edge_side: i32,
    edge_since: u64,
}

impl Default for HoldGesture {
    fn default() -> Self {
        Self::new()
    }
}

impl HoldGesture {
    pub fn new() -> Self {
        HoldGesture { phase: Phase::Idle, hwnd: 0, x: 0, y: 0, since: 0, carried: false, edge_side: 0, edge_since: 0 }
    }

    fn clear(&mut self) {
        *self = Self::new();
    }

    /// The window being dragged by Windows right now, or 0.
    pub fn dragging(&self) -> Hwnd {
        if self.phase == Phase::Dragging { self.hwnd } else { 0 }
    }

    /// A title bar pressed.
    pub fn press(&mut self, hwnd: Hwnd, x: i32, y: i32, now: u64) -> Vec<Intent> {
        if self.phase != Phase::Idle {
            return vec![];
        }
        self.clear();
        self.phase = Phase::Pressed;
        self.hwnd = hwnd;
        self.x = x;
        self.y = y;
        self.since = now;
        vec![]
    }

    /// Windows started moving a window (it only says so once the mouse has moved a few pixels).
    pub fn drag_start(&mut self, hwnd: Hwnd, x: i32, y: i32, now: u64) -> Vec<Intent> {
        if self.phase == Phase::Dragging {
            return vec![];
        }
        if !(self.phase == Phase::Pressed && hwnd == self.hwnd) {
            // a press already counts from when it was picked up
            self.x = x;
            self.y = y;
            self.since = now;
        }
        self.phase = Phase::Dragging;
        self.hwnd = hwnd;
        self.carried = true;
        self.edge_side = 0;
        self.edge_since = 0;
        vec![Intent::Carry(hwnd)]
    }

    /// Windows says the drag of hwnd ended: the mouse was released.
    pub fn drag_end(&mut self, hwnd: Hwnd) -> Vec<Intent> {
        if self.phase != Phase::Dragging || hwnd != self.hwnd {
            return vec![];
        }
        let out = vec![Intent::Drop { hwnd, carried: self.carried }];
        self.clear();
        out
    }

    /// Every frame.
    pub fn tick(&mut self, f: Frame) -> Vec<Intent> {
        match self.phase {
            Phase::Idle => return vec![],
            Phase::Pressed if !f.down => {
                self.clear(); // let go without ever moving
                return vec![Intent::Close];
            }
            Phase::Dragging if !f.down => return vec![], // released: Windows' end of the drag is on its way
            _ => {}
        }
        let mut out = vec![];
        if !f.open && f.now.saturating_sub(self.since) >= OPEN_MS {
            out.push(Intent::Open { hwnd: self.hwnd, x: self.x, y: self.y });
        }
        if self.phase != Phase::Dragging || !f.open {
            return out;
        }
        // In a side bump: the cursor has to stay there the whole time, leaving starts the count again.
        if f.edge != self.edge_side {
            self.edge_side = f.edge;
            self.edge_since = f.now;
        }
        if f.edge != 0 && f.now.saturating_sub(self.edge_since) >= EDGE_MS {
            out.push(Intent::Step(f.edge));
            self.edge_since = f.now; // still held there: the next one 0.75 s later
        }
        out
    }

    /// How full of light the bump on that side is (0-1): how long the cursor has been in it.
    pub fn edge_fill(&self, side: i32, now: u64) -> f64 {
        if self.phase != Phase::Dragging || side != self.edge_side || side == 0 {
            return 0.0;
        }
        (now.saturating_sub(self.edge_since) as f64 / EDGE_MS as f64).min(1.0)
    }
}

/// Deep hold-and-carry session: owns gesture timing, held-window border lighting (restored on
/// release and Drop), and edge-drop proximity/contact/rendering behind narrow seams.
pub struct HoldSession<O: WinOps, B: BumpSurface> {
    gesture: HoldGesture,
    held: HeldWindow<O>,
    edge: EdgeState,
    surface: B,
    pinned: bool,
}

impl<O: WinOps, B: BumpSurface> HoldSession<O, B> {
    pub fn new(ops: O, surface: B, scale: f64) -> Self {
        HoldSession {
            gesture: HoldGesture::new(),
            held: HeldWindow::new(ops),
            edge: EdgeState::new(scale),
            surface,
            pinned: false,
        }
    }

    pub fn active(&self) -> bool {
        self.gesture.phase != Phase::Idle
    }

    pub fn warm(&mut self) {
        self.surface.warm();
    }

    pub fn press(&mut self, hwnd: Hwnd, x: i32, y: i32, now: u64) -> bool {
        if self.active() {
            return false;
        }
        let _ = self.gesture.press(hwnd, x, y, now);
        self.active()
    }

    pub fn drag_start<A: Adapter>(&mut self, hwnd: Hwnd, x: i32, y: i32, now: u64, desk: &Desktops<A>) {
        for it in self.gesture.drag_start(hwnd, x, y, now) {
            if let Intent::Carry(h) = it {
                // Pin at drag start, not at the switch: pinning right before a slide makes the
                // window leave with the old desktop and pop back.
                desk.pin(h);
            }
        }
    }

    /// Ends a window drag; returns `Some((hwnd, carried))` when the caller should complete the
    /// drop after leaving the WinEvent callback.
    pub fn drag_end(&mut self, hwnd: Hwnd) -> Option<(Hwnd, bool)> {
        let mut dropped = None;
        for it in self.gesture.drag_end(hwnd) {
            if let Intent::Drop { hwnd, carried } = it {
                self.hide_bumps();
                self.held.release();
                dropped = Some((hwnd, carried));
            }
        }
        dropped
    }

    /// Every 15 ms while active: draws the edge drops first, pins them once, updates the held
    /// window's border, then advances the gesture so a desktop switch never happens mid-frame.
    pub fn tick<A: Adapter>(&mut self, x: i32, now: u64, down: bool, work_area: impl FnOnce(i32, i32) -> RECT, desk: &Desktops<A>) -> bool {
        if !self.active() {
            return false;
        }
        let edge_contact = if self.edge.is_open() {
            let (cur, count) = (desk.current(), desk.count());
            let gesture = &self.gesture;
            let (draws, contact) = self.edge.step(x, now, cur, count, |side| gesture.edge_fill(side, now));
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
        self.held.frame(now);
        let intents = self.gesture.tick(Frame { now, down, open: self.edge.is_open(), edge: edge_contact });
        let mut work_area = Some(work_area);
        for it in intents {
            match it {
                Intent::Open { hwnd, x, y } => {
                    let work = work_area.take().map(|f| f(x, y)).unwrap_or_default();
                    self.edge.open(work, now, desk.current() == 0);
                    self.held.grab(hwnd, now);
                }
                Intent::Carry(h) => {
                    desk.pin(h);
                }
                Intent::Close => {
                    self.hide_bumps();
                    self.held.release();
                }
                Intent::Step(side) => {
                    if desk.slide(side, true) {
                        self.edge.bounce(side);
                    }
                }
                Intent::Drop { .. } => {}
            }
        }
        self.active()
    }

    /// Never leave a window pinned to every desktop, or lit, behind us.
    pub fn shut_down<A: Adapter>(&mut self, desk: &Desktops<A>) {
        let h = self.gesture.dragging();
        if h != 0 {
            desk.drop_here(h, true);
        }
        self.gesture.clear();
        self.held.release();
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

    fn f(now: u64, down: bool, open: bool, edge: i32) -> Frame {
        Frame { now, down, open, edge }
    }

    #[test]
    fn quick_click_does_nothing() {
        let mut h = HoldGesture::new();
        assert!(h.press(1, 0, 0, 0).is_empty());
        assert!(h.tick(f(100, true, false, 0)).is_empty());
        assert_eq!(h.tick(f(150, false, false, 0)), vec![Intent::Close]);
        assert_eq!(h.phase, Phase::Idle);
    }

    #[test]
    fn held_still_opens_at_300_ms_where_pressed() {
        let mut h = HoldGesture::new();
        h.press(1, 500, 700, 0);
        assert!(h.tick(f(299, true, false, 0)).is_empty());
        assert_eq!(h.tick(f(300, true, false, 0)), vec![Intent::Open { hwnd: 1, x: 500, y: 700 }]);
        assert!(h.tick(f(320, true, true, 0)).is_empty(), "once open, no more");
    }

    #[test]
    fn press_then_drag_keeps_its_clock_and_carries() {
        let mut h = HoldGesture::new();
        h.press(7, 0, 0, 0);
        assert_eq!(h.drag_start(7, 30, 0, 200), vec![Intent::Carry(7)]);
        assert_eq!(h.tick(f(300, true, false, 0)), vec![Intent::Open { hwnd: 7, x: 0, y: 0 }]);
        assert_eq!(h.dragging(), 7);
    }

    #[test]
    fn drag_alone_counts_from_its_start() {
        let mut h = HoldGesture::new();
        h.drag_start(7, 0, 0, 1000);
        assert!(h.tick(f(1299, true, false, 0)).is_empty());
        assert_eq!(h.tick(f(1300, true, false, 0)).len(), 1);
    }

    #[test]
    fn drop_is_carried_and_only_ours() {
        let mut h = HoldGesture::new();
        h.drag_start(7, 0, 0, 0);
        assert!(h.drag_end(8).is_empty(), "another window's drag");
        assert_eq!(h.drag_end(7), vec![Intent::Drop { hwnd: 7, carried: true }]);
        assert_eq!(h.phase, Phase::Idle);
    }

    #[test]
    fn edge_steps_every_750_ms_and_restarts_on_leaving() {
        let mut h = HoldGesture::new();
        h.drag_start(7, 0, 0, 0);
        h.tick(f(1000, true, true, 1));
        assert!((h.edge_fill(1, 1375) - 0.5).abs() < 1e-9);
        assert_eq!(h.edge_fill(-1, 1375), 0.0);
        assert!(h.tick(f(1749, true, true, 1)).is_empty());
        assert_eq!(h.tick(f(1750, true, true, 1)), vec![Intent::Step(1)]);
        assert_eq!(h.tick(f(2500, true, true, 1)), vec![Intent::Step(1)]);
        h.tick(f(2600, true, true, 0));
        h.tick(f(2700, true, true, -1));
        assert!(h.tick(f(3449, true, true, -1)).is_empty());
        assert_eq!(h.tick(f(3450, true, true, -1)), vec![Intent::Step(-1)]);
    }

    #[test]
    fn only_a_dragged_window_steps() {
        let mut h = HoldGesture::new();
        h.press(1, 0, 0, 0);
        h.tick(f(400, true, true, 1));
        assert!(h.tick(f(2000, true, true, 1)).is_empty());
        assert_eq!(h.edge_fill(1, 2000), 0.0);
    }

    #[test]
    fn released_mid_drag_waits_for_windows() {
        let mut h = HoldGesture::new();
        h.drag_start(7, 0, 0, 0);
        assert!(h.tick(f(2000, false, true, 0)).is_empty());
        assert_eq!(h.phase, Phase::Dragging);
    }

    #[test]
    fn a_second_press_is_ignored() {
        let mut h = HoldGesture::new();
        h.press(1, 0, 0, 0);
        h.press(2, 0, 0, 50);
        assert_eq!(h.hwnd, 1);
    }

    #[test]
    fn session_end_to_end_pins_once_steps_bounces_and_restores_on_drop() {
        use crate::bumps::EdgeDraw;
        use crate::desktops::fake::FakeDesktops;
        use std::cell::RefCell;

        use std::rc::Rc;

        type BorderLog = Rc<RefCell<Vec<(Hwnd, Option<u32>)>>>;
        struct FakeOps {
            borders: BorderLog,
        }
        impl WinOps for FakeOps {
            fn can_border(&self) -> bool { true }
            fn pos(&self, _: Hwnd) -> Option<(i32, i32, i32, i32)> { Some((100, 100, 800, 600)) }
            fn border(&self, hwnd: Hwnd, rgb: Option<u32>) { self.borders.borrow_mut().push((hwnd, rgb)); }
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

        let borders = Rc::new(RefCell::new(vec![]));
        let work = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let desk = Desktops::new(FakeDesktops::new(2, 0));
        let mut s = HoldSession::new(FakeOps { borders: borders.clone() }, FakeSurface::default(), 1.0);

        assert!(s.press(7, 500, 50, 0));
        s.drag_start(7, 510, 50, 100, &desk);
        assert!(s.tick(510, 300, true, |_, _| work, &desk));
        assert!(s.edge.is_open());

        // Enter right edge at t=500 -> bumps pinned once, render happens; still at t=700 -> border lights
        s.tick(1915, 500, true, |_, _| work, &desk);
        assert!(s.pinned);
        assert_eq!(s.surface.renders, 1);
        assert_eq!(s.surface.last_right.unwrap().label, Some(2));
        s.tick(1915, 700, true, |_, _| work, &desk);
        assert!(matches!(borders.borrow().last(), Some(&(7, Some(_)))));

        // Still in right edge at t=1250 (750 ms later) -> slides right to desktop 1 & bounces
        s.tick(1915, 1250, true, |_, _| work, &desk);
        assert_eq!(desk.current(), 1);
        assert_eq!(desk.a.says(), "pin 7, pin 91, pin 92, right");

        // End drag -> returns deferred drop, hides bumps, restores default border
        assert_eq!(s.drag_end(7), Some((7, true)));
        assert!(!s.active());
        assert_eq!(s.surface.hidden, 1);
        assert_eq!(borders.borrow().last(), Some(&(7, None)));
    }

    #[test]
    fn session_shut_down_unpins_dragged_window() {
        use crate::desktops::fake::FakeDesktops;
        struct NoopOps;
        impl WinOps for NoopOps {
            fn can_border(&self) -> bool { false }
            fn pos(&self, _: Hwnd) -> Option<(i32, i32, i32, i32)> { None }
            fn border(&self, _: Hwnd, _: Option<u32>) {}
        }
        struct NoopSurface;
        impl BumpSurface for NoopSurface {
            fn hwnds(&self) -> [isize; 2] { [1, 2] }
            fn warm(&mut self) {}
            fn hide_side(&mut self, _: usize) {}
            fn hide_all(&mut self) {}
            fn render(&mut self, _: usize, _: &crate::bumps::EdgeDraw, _: RECT, _: u64) {}
        }
        let desk = Desktops::new(FakeDesktops::new(2, 1));
        let mut s = HoldSession::new(NoopOps, NoopSurface, 1.0);
        s.drag_start(42, 0, 0, 0, &desk);
        s.shut_down(&desk);
        assert!(!s.active());
        assert_eq!(desk.a.says(), "pin 42, move 42 1, unpin 42");
    }
}
