//! Deterministic randomized fuzzing and stress harness over every pure EzDesk engine.
//!
//! - Fast smoke pass runs on every `cargo test` (`stress_fuzz_smoke`).
//! - Full benchmark & fuzz run executes in CI and release reports via:
//!   `cargo test --release --locked -- --ignored stress_fuzz --nocapture`
//!   Optional env vars: `EZDESK_FUZZ_ITERS` (default 100_000), `EZDESK_FUZZ_SEED`, `EZDESK_STRESS_OUT`.

use crate::badge::{unpremultiply, BadgeState};
use crate::bumps::{BumpSurface, EdgeDraw};
use crate::coach::{CoachCore, Found, SettingsUi, Spot};
use crate::controller::{AppController, Env, Host, Timer, M_EXIT, M_HELP, M_HOLD, M_RESTART, M_STARTUP, M_TASKBAR, M_TASK_VIEW, M_TRAY_ICON};
use crate::desktops::{fake::FakeDesktops, Desktops};
use crate::hold::{HoldSession, Hwnd, WinOps};
use crate::hooks::wheel_step;
use crate::menu::{Action, Entry, Interaction};
use crate::system::{parse_known_folder, TrayIconStatus};
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;
use windows::Win32::Foundation::RECT;

/// Fast reproducible xorshift64* PRNG (zero external dependencies).
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed })
    }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_1DD1)
    }
    fn range(&mut self, n: u64) -> u64 {
        if n == 0 { 0 } else { self.next_u64() % n }
    }
    fn next_bool(&mut self) -> bool {
        (self.next_u64() & 1) != 0
    }
}

struct FuzzOps {
    press_hit: Option<Hwnd>,
    drag_ok: bool,
}
impl WinOps for FuzzOps {
    fn qualify_press(&self, _: i32, _: i32) -> Option<Hwnd> { self.press_hit }
    fn qualify_drag(&self, _: Hwnd, _: i32, _: i32) -> bool { self.drag_ok }
    fn work_area(&self, _: i32, _: i32) -> RECT { RECT { left: 0, top: 0, right: 1920, bottom: 1080 } }
    fn focus(&self, _: Hwnd) {}
}

#[derive(Default)]
struct NoopSurface;
impl BumpSurface for NoopSurface {
    fn hwnds(&self) -> [isize; 2] { [901, 902] }
    fn warm(&mut self) {}
    fn hide_side(&mut self, _: usize) {}
    fn hide_all(&mut self) {}
    fn render(&mut self, _: usize, _: &EdgeDraw, _: RECT, _: u64) {}
}

struct FuzzHost {
    now: u64,
    settings: RefCell<HashMap<String, i32>>,
    taskbar_all: bool,
    tray_shown: Option<bool>,
    startup: bool,
    task_view: bool,
    coach_ok: bool,
}
impl FuzzHost {
    fn new() -> Self {
        FuzzHost {
            now: 1000,
            settings: RefCell::new(HashMap::new()),
            taskbar_all: false,
            tray_shown: Some(false),
            startup: false,
            task_view: false,
            coach_ok: true,
        }
    }
}
impl Host for FuzzHost {
    fn now(&self) -> u64 { self.now }
    fn setting_get(&self, k: &str, d: i32) -> i32 { *self.settings.borrow().get(k).unwrap_or(&d) }
    fn setting_set(&self, k: &str, v: i32) { self.settings.borrow_mut().insert(k.into(), v); }
    fn set_timer(&mut self, _: Timer, _: u32) {}
    fn stop_timer(&mut self, _: Timer) {}
    fn set_tray_tip(&mut self, _: &str) {}
    fn set_tray_number(&mut self, _: i32) {}
    fn tray_notify(&mut self, _: &str, _: &str) {}
    fn readd_tray(&mut self) {}
    fn taskbar_all_desktops(&self) -> bool { self.taskbar_all }
    fn tray_icon_status(&self) -> TrayIconStatus { TrayIconStatus { shown: self.tray_shown, key: Some("k".into()) } }
    fn show_tray_icon(&mut self, _: &str) { self.tray_shown = Some(true); }
    fn first_run(&mut self) -> bool { false }
    fn remove_startup_shortcuts(&mut self) -> bool { false }
    fn startup_on(&self) -> bool { self.startup }
    fn set_startup(&mut self, on: bool) { self.startup = on; }
    fn task_view_open(&self) -> bool { self.task_view }
    fn open_task_view(&mut self) {}
    fn open_url(&mut self, _: &str) {}
    fn start_coach(&mut self, _: Spot) -> bool { self.coach_ok }
    fn restart(&mut self) {}
    fn exit(&mut self) {}
}

struct FuzzCoachUi {
    alive: bool,
    front: bool,
    done: bool,
    found: Found,
    closed: bool,
}
impl SettingsUi for FuzzCoachUi {
    fn window_alive(&self) -> bool { self.alive }
    fn window_in_front(&self) -> bool { self.front }
    fn option_done(&self, _: &Spot) -> bool { self.done }
    fn locate(&mut self, _: &Spot) -> Found { self.found }
    fn collapse_opened(&mut self) {}
    fn expand_next(&mut self, _: usize) {}
    fn target_row(&self, _: f32) -> Option<RECT> { Some(RECT { left: 100, top: 100, right: 500, bottom: 150 }) }
    fn draw(&mut self, _: RECT, _: f32, _: bool, _: u64) {}
    fn hide_overlay(&mut self) {}
    fn close_overlay(&mut self) { self.closed = true; }
}

struct SuiteReport {
    name: &'static str,
    ops: u64,
    invariant: &'static str,
    ok: bool,
}

fn fuzz_known_folder(rng: &mut Rng, iters: u64) -> SuiteReport {
    let alphabet = ['{', '}', '-', '0', '9', 'A', 'f', '\\', 'é', '中', '🦀', '\0', ' '];
    for _ in 0..iters {
        let len = rng.range(64) as usize;
        let mut s = String::with_capacity(len * 4);
        for _ in 0..len {
            s.push(alphabet[rng.range(alphabet.len() as u64) as usize]);
        }
        if let Some((guid, rest)) = parse_known_folder(&s) {
            assert_eq!(guid.len(), 38);
            assert!(guid.starts_with('{') && guid.ends_with('}'));
            assert_eq!(guid.len() + rest.len(), s.len());
        }
    }
    SuiteReport { name: "parse_known_folder (UTF-8 fuzz)", ops: iters, invariant: "Never panics on arbitrary UTF-8 boundaries; exact 38-byte GUID split", ok: true }
}

fn fuzz_wheel_exhaustive() -> SuiteReport {
    let mut ops = 0u64;
    for d in i16::MIN..=i16::MAX {
        ops += 1;
        let res = wheel_step(d);
        match d.cmp(&0) {
            std::cmp::Ordering::Equal => assert_eq!(res, None),
            std::cmp::Ordering::Greater => assert_eq!(res, Some(-1isize as usize)),
            std::cmp::Ordering::Less => assert_eq!(res, Some(1usize)),
        }
    }
    SuiteReport { name: "wheel_step (exhaustive i16)", ops, invariant: "All 65,536 i16 deltas map accurately; 0 always ignored", ok: true }
}

fn stress_hold_session(rng: &mut Rng, iters: u64) -> (SuiteReport, Vec<u64>, u64) {
    let desk = Desktops::new(FakeDesktops::new(4, 1));
    let mut session = HoldSession::new(FuzzOps { press_hit: Some(77), drag_ok: true }, NoopSurface, 1.25);
    let mut now = 0u64;
    let mut tick_samples_ns = Vec::with_capacity(2048);
    let mut leaked_pins = 0u64;
    let sample_every = (iters / 2000).max(1);

    for step in 0..iters {
        now += 1 + rng.range(40);
        match rng.range(10) {
            0 => {
                let x = rng.range(1920) as i32;
                let y = rng.range(1080) as i32;
                session.press(true, x, y, now, &desk);
            }
            1 => {
                let h = 1 + rng.range(4) as isize;
                session.drag_start(true, h, rng.range(1920) as i32, rng.range(1080) as i32, now, &desk);
            }
            2 => {
                let h = 1 + rng.range(4) as isize;
                if let Some((dropped, carried)) = session.drag_end(h) {
                    session.finish_drop(dropped, carried, &desk);
                }
            }
            3 if step % 200 == 0 => {
                session.shut_down(&desk);
                // Every non-bump window must be unpinned after shut_down
                let pinned = desk.a.pinned.borrow();
                for &hwnd in pinned.keys() {
                    if hwnd != 901 && hwnd != 902 {
                        leaked_pins += 1;
                    }
                }
                // Cap desktop count so the fake doesn't grow unboundedly
                if *desk.a.n.borrow() > 20 {
                    *desk.a.n.borrow_mut() = 4;
                    *desk.a.cur.borrow_mut() = 1;
                }
            }
            _ => {
                let x = match rng.range(4) {
                    0 => rng.range(25) as i32,
                    1 => 1919 - rng.range(25) as i32,
                    _ => rng.range(1920) as i32,
                };
                let down = rng.range(5) != 0;
                if step % sample_every == 0 {
                    let t0 = Instant::now();
                    session.tick(x, now, down, &desk);
                    tick_samples_ns.push(t0.elapsed().as_nanos() as u64);
                } else {
                    session.tick(x, now, down, &desk);
                }
            }
        }
    }
    session.shut_down(&desk);
    for &hwnd in desk.a.pinned.borrow().keys() {
        if hwnd != 901 && hwnd != 902 {
            leaked_pins += 1;
        }
    }
    assert_eq!(leaked_pins, 0, "HoldSession leaked pinned windows");
    (
        SuiteReport { name: "HoldSession + EdgeState", ops: iters, invariant: "Zero panics, zero leaked window pins after drop/shutdown", ok: leaked_pins == 0 },
        tick_samples_ns,
        leaked_pins,
    )
}

fn stress_controller(rng: &mut Rng, iters: u64) -> SuiteReport {
    let mut host = FuzzHost::new();
    let mut ctrl = AppController::new(Desktops::new(FakeDesktops::new(3, 0)), Env { build: 26100, packaged: false, admin: false }, 1, 99, &host);
    ctrl.start(false, &mut host);
    let cmds = [M_TASK_VIEW, M_HOLD, M_TRAY_ICON, M_TASKBAR, M_STARTUP, M_HELP, M_RESTART, M_EXIT, 999];
    for _ in 0..iters {
        host.now += rng.range(400);
        match rng.range(9) {
            0 => ctrl.update_tray(&mut host),
            1 => ctrl.step(if rng.next_bool() { 1 } else { -1 }, &host),
            2 => ctrl.taskbar_recreated(&mut host),
            3 => ctrl.offer_taskbar_all_desktops(&mut host),
            4 => ctrl.check_tray_icon(&mut host),
            5 => ctrl.welcome(&mut host),
            6 => ctrl.note_done(rng.next_bool(), &mut host),
            7 => ctrl.command(cmds[rng.range(cmds.len() as u64) as usize], &mut host),
            _ => {
                let _ = ctrl.menu_entries(&host);
            }
        }
        assert!(host.setting_get("TrayIgnored", 0) <= 3, "anti-nag cap must never exceed 3");
    }
    SuiteReport { name: "AppController policy", ops: iters, invariant: "Anti-nag cap <= 3, debounce & menu commands never panic", ok: true }
}

fn fuzz_badge_and_pixels(rng: &mut Rng, iters: u64) -> SuiteReport {
    let mut st = BadgeState::default();
    let mut now = 0u64;
    let mut buf = [0u32; 8];
    for i in 0..iters {
        now += rng.range(120);
        if i % 4 == 0 {
            st.set((rng.range(120) as i32) - 5, now);
        }
        if let Some(f) = st.step(now) {
            assert_eq!(f.keep_ticking, f.roll.is_some());
            if let Some((_, _, k)) = f.roll {
                assert!((0.0..=1.0).contains(&k));
            }
        }
        for slot in &mut buf {
            let a = rng.range(256) as u32;
            let r = rng.range((a + 1) as u64) as u32;
            let g = rng.range((a + 1) as u64) as u32;
            let b = rng.range((a + 1) as u64) as u32;
            *slot = (a << 24) | (r << 16) | (g << 8) | b;
        }
        let out = unpremultiply(&buf);
        for (&src, &dst) in buf.iter().zip(&out) {
            assert_eq!(src >> 24, dst >> 24, "alpha preserved");
        }
    }
    SuiteReport { name: "BadgeState + unpremultiply", ops: iters, invariant: "Roll/pulse clamped in [0,1]; alpha always preserved", ok: true }
}

fn fuzz_menu_and_coach(rng: &mut Rng, iters: u64) -> SuiteReport {
    let entries = vec![
        Entry::item(1, "Task View").bold(),
        Entry::Sep,
        Entry::item(2, "Hold").checked(true),
        Entry::item(3, "Disabled").enabled(false),
        Entry::Sep,
        Entry::item(8, "Exit").destructive(true),
    ];
    let widths = vec![80.0, 0.0, 60.0, 70.0, 0.0, 40.0];
    let mut m = Interaction::default();
    m.open(entries.clone(), &widths, 1.0);
    let keys = [0x26u16, 0x28, 0x0D, 0x20, 0x1B, 0x41];
    for _ in 0..iters / 2 {
        match rng.range(4) {
            0 => {
                m.mouse_move(rng.range(240) as f32 - 10.0, rng.range(220) as f32 - 10.0);
            }
            1 => {
                m.mouse_leave();
            }
            2 => {
                if let Action::Close | Action::Select(_) = m.key(keys[rng.range(keys.len() as u64) as usize]) {
                    m.open(entries.clone(), &widths, 1.0);
                }
            }
            _ => {
                if m.click(rng.range(220) as f32, rng.range(200) as f32).is_some() {
                    m.open(entries.clone(), &widths, 1.0);
                }
            }
        }
        if let Some(h) = m.hover {
            assert!(matches!(entries[h], Entry::Item { enabled: true, .. }), "hover landed on separator or disabled item");
        }
    }

    let coach_runs = (iters / 200).max(5);
    for _ in 0..coach_runs {
        let ui = FuzzCoachUi {
            alive: rng.range(10) != 0,
            front: rng.next_bool(),
            done: rng.range(6) == 0,
            found: match rng.range(3) { 0 => Found::NotSettings, 1 => Found::Missing, _ => Found::Visible },
            closed: false,
        };
        let mut core = CoachCore::new(Spot::TaskbarFilter, 1.0, 0, ui);
        let mut t = 0u64;
        let mut ticks = 0;
        while core.tick(t) {
            t += 16 + rng.range(400);
            ticks += 1;
            assert!(ticks < 20_000, "CoachCore must always terminate within LIFE_MS");
        }
    }
    SuiteReport { name: "Menu + CoachCore", ops: iters, invariant: "Hover never targets disabled/separator; CoachCore always terminates", ok: true }
}

fn run_all(iters: u64, seed: u64, write_out: Option<&str>) {
    let mut rng = Rng::new(seed);
    let t0 = Instant::now();
    let s1 = fuzz_known_folder(&mut rng, iters / 5);
    let s2 = fuzz_wheel_exhaustive();
    let (s3, mut ticks_ns, leaked_pins) = stress_hold_session(&mut rng, iters / 3);
    let s4 = stress_controller(&mut rng, iters / 4);
    let s5 = fuzz_badge_and_pixels(&mut rng, iters / 5);
    let s6 = fuzz_menu_and_coach(&mut rng, iters / 5);
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let suites = [s1, s2, s3, s4, s5, s6];
    let total_ops: u64 = suites.iter().map(|s| s.ops).sum();
    let ops_per_sec = total_ops as f64 / (elapsed_ms / 1000.0).max(1e-6);
    ticks_ns.sort_unstable();
    let tick_p95_us = if ticks_ns.is_empty() {
        0.0
    } else {
        ticks_ns[(ticks_ns.len() * 95 / 100).min(ticks_ns.len() - 1)] as f64 / 1000.0
    };

    // Generous regression guard: even on loaded CI runners, p95 tick must stay well under 500 us
    assert!(tick_p95_us <= 500.0, "HoldSession tick p95 too slow: {tick_p95_us:.2} us");
    println!("stress_fuzz: {total_ops} ops in {elapsed_ms:.1} ms ({ops_per_sec:.0} ops/s), tick p95 = {tick_p95_us:.2} us, leaked_pins = {leaked_pins}");

    if let Some(path) = write_out {
        let suites_json: Vec<String> = suites
            .iter()
            .map(|s| format!(r#"{{"name":"{}","ops":{},"invariant":"{}","ok":{}}}"#, s.name, s.ops, s.invariant, s.ok))
            .collect();
        let json = format!(
            concat!(
                "{{\n",
                "  \"results\": {{\n",
                "    \"seed\": {},\n",
                "    \"total_ops\": {},\n",
                "    \"elapsed_ms\": {:.2},\n",
                "    \"ops_per_sec\": {:.0},\n",
                "    \"tick_p95_us\": {:.3},\n",
                "    \"panics\": 0,\n",
                "    \"leaked_pins\": {}\n",
                "  }},\n",
                "  \"thresholds\": {{\n",
                "    \"tick_p95_us\": 500,\n",
                "    \"panics\": 0,\n",
                "    \"leaked_pins\": 0\n",
                "  }},\n",
                "  \"suites\": [{}]\n",
                "}}\n"
            ),
            seed,
            total_ops,
            elapsed_ms,
            ops_per_sec,
            tick_p95_us,
            leaked_pins,
            suites_json.join(",")
        );
        std::fs::write(path, json).expect("write stress results JSON");
    }
}

/// Fast smoke check run on every `cargo test`.
#[test]
fn stress_fuzz_smoke() {
    run_all(2_000, 0xE2DE_5B01, None);
}

/// Full stress & fuzz suite for CI Security workflow and Release reports.
#[test]
#[ignore]
fn stress_fuzz() {
    let iters = std::env::var("EZDESK_FUZZ_ITERS").ok().and_then(|v| v.parse().ok()).unwrap_or(100_000);
    let seed = std::env::var("EZDESK_FUZZ_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(0xE2DE_5B20_2601);
    let out = std::env::var("EZDESK_STRESS_OUT").ok();
    run_all(iters, seed, out.as_deref());
}
