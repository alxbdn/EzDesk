//! Application policy and lifecycle controller: desktop-connection backoff, Explorer restart
//! recovery, taskbar scroll stepping, onboarding/anti-nag notifications, and tray menu commands.
//!
//! All Win32/OS I/O sits behind the [`Host`] seam so every policy rule is tested headlessly with
//! [`FakeDesktops`](crate::desktops::fake::FakeDesktops) and an in-memory fake host.

use crate::coach::Spot;
use crate::desktops::{Adapter, Desktops};
use crate::hold::Hwnd;
use crate::menu::Entry;
use crate::system::TrayIconStatus;

// Tray menu command ids
pub const M_TASK_VIEW: usize = 1;
pub const M_HOLD: usize = 2;
pub const M_TRAY_ICON: usize = 3;
pub const M_TASKBAR: usize = 4;
pub const M_STARTUP: usize = 5;
pub const M_HELP: usize = 6;
pub const M_RESTART: usize = 7;
pub const M_EXIT: usize = 8;

pub const HELP_URL: &str = "https://github.com/alxbdn/ezdesk#readme";

/// `installer/EzDesk.iss` sets this to 1.
const SHOW_TRAY_ICON: &str = "ShowTrayIcon";
const SHOW_TRAY_ICON_TRIES: i32 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    Tray,
    Offer,
    Welcome,
    CheckTray,
    Warm,
    ShowTrayIcon,
}

#[derive(Debug, Clone, Copy)]
pub struct Env {
    pub build: u32,
    pub packaged: bool,
    pub admin: bool,
}

/// Narrow OS seam for application policies (settings, timers, tray UI, Settings guides, shell).
pub trait Host {
    fn now(&self) -> u64;
    fn setting_get(&self, key: &str, default: i32) -> i32;
    fn setting_set(&self, key: &str, value: i32);
    fn set_timer(&mut self, timer: Timer, ms: u32);
    fn stop_timer(&mut self, timer: Timer);
    fn set_tray_tip(&mut self, tip: &str);
    fn set_tray_number(&mut self, number: i32);
    fn tray_notify(&mut self, title: &str, text: &str);
    fn readd_tray(&mut self);
    fn taskbar_all_desktops(&self) -> bool;
    fn tray_icon_status(&self) -> TrayIconStatus;
    fn show_tray_icon(&mut self, key: &str);
    fn first_run(&mut self) -> bool;
    fn remove_startup_shortcuts(&mut self) -> bool;
    fn startup_on(&self) -> bool;
    fn set_startup(&mut self, on: bool);
    fn task_view_open(&self) -> bool;
    fn open_task_view(&mut self);
    fn open_url(&mut self, url: &str);
    fn start_coach(&mut self, spot: Spot) -> bool;
    fn restart(&mut self);
    fn exit(&mut self);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Note {
    ShowAllApps,
    ShowTrayIcon,
    TrayReminderIgnored,
}

pub struct AppController<A: Adapter> {
    desk: Desktops<A>,
    env: Env,
    main_hwnd: Hwnd,
    msg_desktop_changed: u32,
    hold_on: bool,
    tray_reminder: bool,
    shown: (i32, i32),
    connected: bool,
    failures: u32,
    warned: bool,
    last_step: u64,
    note: Option<(Note, Option<Note>)>,
}

impl<A: Adapter> AppController<A> {
    pub fn new(desk: Desktops<A>, env: Env, main_hwnd: Hwnd, msg_desktop_changed: u32, host: &impl Host) -> Self {
        AppController {
            desk,
            env,
            main_hwnd,
            msg_desktop_changed,
            hold_on: host.setting_get("HoldWindow", 1) == 1,
            tray_reminder: host.setting_get("TrayReminder", 1) == 1,
            shown: (-2, -2),
            connected: false,
            failures: 0,
            warned: false,
            last_step: 0,
            note: None,
        }
    }

    pub fn desk(&self) -> &Desktops<A> {
        &self.desk
    }

    pub fn hold_enabled(&self) -> bool {
        self.hold_on
    }

    /// Runs post-boot startup policy: migrates legacy Startup shortcuts in simple mode and
    /// schedules the initial welcome/tray-check, tray-sync, and warm-up timers.
    pub fn start(&mut self, started_at_login: bool, host: &mut impl Host) {
        if !self.env.packaged && !self.env.admin && (host.remove_startup_shortcuts() || host.startup_on()) {
            host.set_startup(true);
        }
        if !started_at_login && host.first_run() {
            host.set_timer(Timer::Welcome, 3000);
        } else {
            host.set_timer(Timer::CheckTray, 8000);
        }
        host.set_timer(Timer::Tray, 100);
        host.set_timer(Timer::Warm, 5000);
        if host.setting_get(SHOW_TRAY_ICON, 0) > 0 {
            host.set_timer(Timer::ShowTrayIcon, 500);
        }
    }

    /// The installer asked for the number near the clock. Windows 11 gives the icon its key a
    /// moment after the icon first shows, so this tries again until the key is there.
    pub fn show_tray_icon(&mut self, host: &mut impl Host) {
        let tries = host.setting_get(SHOW_TRAY_ICON, 0);
        let key = host.tray_icon_status().key;
        if let Some(key) = &key {
            host.show_tray_icon(key);
        }
        if key.is_some() || tries == 0 || tries >= SHOW_TRAY_ICON_TRIES {
            host.setting_set(SHOW_TRAY_ICON, 0);
            host.stop_timer(Timer::ShowTrayIcon);
        } else {
            host.setting_set(SHOW_TRAY_ICON, tries + 1);
        }
    }

    pub fn tray_click(&mut self, host: &mut impl Host) {
        host.open_task_view();
    }

    fn notify(&mut self, host: &mut impl Host, title: &str, text: &str, action: Note, ignored: Option<Note>) {
        self.note = Some((action, ignored));
        host.tray_notify(title, text);
    }

    /// Connects to virtual desktops with exponential backoff (2 s … 10 s), updates the tray
    /// number and tooltip, and schedules the one-time taskbar offer after a real switch.
    pub fn update_tray(&mut self, host: &mut impl Host) {
        if self.desk.broken() {
            host.stop_timer(Timer::Tray);
            host.set_tray_tip(&format!("EzDesk: not compatible with this Windows (build {})", self.env.build));
            return;
        }
        let (i, c) = (self.desk.current(), self.desk.count());
        if i < 0 || c <= 0 {
            self.failures += 1;
            host.set_tray_tip("EzDesk: waiting for Windows virtual desktops…");
            host.set_timer(Timer::Tray, (1000 * 2u32.pow(self.failures.min(4))).min(10_000));
            if self.failures == 6 && !self.warned {
                self.warned = true;
                host.tray_notify(
                    "EzDesk",
                    &format!("Can't reach Windows' virtual desktops (Windows build {}).\nTry Restart from this icon's menu.", self.env.build),
                );
            }
            return;
        }
        if !self.connected {
            self.connected = true;
            self.failures = 0;
            self.desk.listen(self.main_hwnd, self.msg_desktop_changed);
            host.set_timer(Timer::Tray, 1000);
        }
        if (i, c) == self.shown {
            return;
        }
        let switched = self.shown.0 >= 0 && i != self.shown.0;
        self.shown = (i, c);
        host.set_tray_number(i + 1);
        if switched {
            host.set_timer(Timer::Offer, 1500);
        }
        let tip = match self.desk.name(i) {
            Some(n) => format!("Desktop {} of {c} — {n}", i + 1),
            None => format!("Desktop {} of {c}", i + 1),
        };
        host.set_tray_tip(&tip);
    }

    /// Explorer restarted: re-register the tray icon and force a fresh tray update.
    pub fn taskbar_recreated(&mut self, host: &mut impl Host) {
        host.readd_tray();
        self.shown = (-2, -2);
        self.update_tray(host);
    }

    /// Taskbar scroll: 250 ms debounce; uses direct `go_to` when Task View is open so Task View
    /// stays open instead of flashing closed and back.
    pub fn step(&mut self, delta: i32, host: &impl Host) {
        let now = host.now();
        if now.saturating_sub(self.last_step) < 250 {
            return;
        }
        self.last_step = now;
        if host.task_view_open() {
            self.desk.go_to(self.desk.current() + delta);
        } else {
            self.desk.slide(delta, false);
        }
    }

    /// First switch while the taskbar filters by current desktop: offer once to show all apps.
    pub fn offer_taskbar_all_desktops(&mut self, host: &mut impl Host) {
        host.stop_timer(Timer::Offer);
        if host.taskbar_all_desktops() || host.setting_get("TaskbarOffered", 0) != 0 {
            return;
        }
        host.setting_set("TaskbarOffered", 1);
        self.notify(
            host,
            "See all your apps on the taskbar",
            "Apps open on your other desktops don't show on the taskbar. Click here to see them all, wherever you are.",
            Note::ShowAllApps,
            None,
        );
    }

    /// Remind the user if the desktop number is hidden under ^, stopping after 3 ignored notices.
    pub fn check_tray_icon(&mut self, host: &mut impl Host) {
        host.stop_timer(Timer::CheckTray);
        if !self.tray_reminder || host.setting_get("TrayIgnored", 0) >= 3 {
            return;
        }
        if host.tray_icon_status().shown != Some(false) {
            return;
        }
        self.notify(
            host,
            "Show EzDesk next to the clock",
            "Your desktop number is hidden under ^ next to the clock. Click here to keep it in view.",
            Note::ShowTrayIcon,
            Some(Note::TrayReminderIgnored),
        );
    }

    pub fn welcome(&mut self, host: &mut impl Host) {
        host.stop_timer(Timer::Welcome);
        let shown = host.tray_icon_status().shown;
        if shown == Some(false) {
            return self.check_tray_icon(host);
        }
        let mut tip = String::from("Hold a window by its title bar, then bring it to a side of the screen to take it to another desktop.");
        tip += "\nScroll on the taskbar to go from one desktop to the next.";
        if shown.is_none() {
            tip += "\nDon't see the number next to the clock? Click ^ and drag it out.";
        }
        host.tray_notify("EzDesk is ready", &tip);
    }

    pub fn note_done(&mut self, clicked: bool, host: &mut impl Host) {
        let Some((action, ignored)) = self.note.take() else { return };
        match if clicked { Some(action) } else { ignored } {
            Some(Note::ShowAllApps) => self.open_taskbar_settings(host),
            Some(Note::ShowTrayIcon) => {
                host.setting_set("TrayIgnored", 0);
                self.open_tray_icon_settings(host);
            }
            Some(Note::TrayReminderIgnored) => {
                let n = host.setting_get("TrayIgnored", 0);
                host.setting_set("TrayIgnored", n + 1);
            }
            None => {}
        }
    }

    pub fn open_taskbar_settings(&mut self, host: &mut impl Host) {
        host.open_url("ms-settings:multitasking");
        let lit = self.env.build >= 22000 && host.start_coach(Spot::TaskbarFilter);
        if !lit {
            host.tray_notify("One switch to change", "Under Desktops, set \"On the taskbar, show all the open windows\" to \"On all desktops\".");
        }
    }

    pub fn open_tray_icon_settings(&mut self, host: &mut impl Host) {
        host.open_url(if self.env.build >= 22000 {
            "ms-settings:taskbar"
        } else {
            "shell:::{05d7b0f4-2121-4eff-bf6b-ed3f69b894d9}"
        });
        let lit = self.env.build >= 22000 && host.tray_icon_status().key.is_some_and(|key| host.start_coach(Spot::TrayIcon(key)));
        if !lit {
            let text = if self.env.build >= 22000 {
                "Open Other system tray icons in the window that just opened, and turn on EzDesk."
            } else {
                "Turn on EzDesk in the window that just opened."
            };
            host.tray_notify("One switch to turn on", text);
        }
    }

    pub fn menu_entries(&self, host: &impl Host) -> Vec<Entry> {
        let icon_shown = host.tray_icon_status().shown == Some(true);
        let mut e = vec![
            Entry::item(M_TASK_VIEW, "Task View").bold(),
            Entry::Sep,
            Entry::item(M_HOLD, "Hold a window to move it between desktops").checked(self.hold_on),
            Entry::Sep,
            Entry::item(M_TRAY_ICON, "Show this icon on the taskbar…").ok(icon_shown),
            Entry::item(M_TASKBAR, "Taskbar: show apps from all desktops…").ok(host.taskbar_all_desktops()),
        ];
        e.push(Entry::Sep);
        e.push(if self.env.packaged {
            Entry::item(M_STARTUP, "Start with Windows…")
        } else if self.env.admin {
            Entry::item(M_STARTUP, "Starts with Windows (admin mode)").checked(true).enabled(false)
        } else {
            Entry::item(M_STARTUP, "Start with Windows").checked(host.startup_on())
        });
        e.extend([Entry::item(M_HELP, "Help"), Entry::Sep, Entry::item(M_RESTART, "Restart"), Entry::item(M_EXIT, "Exit").destructive(true)]);
        e
    }

    pub fn command(&mut self, id: usize, host: &mut impl Host) {
        match id {
            M_TASK_VIEW => host.open_task_view(),
            M_HOLD => {
                self.hold_on = !self.hold_on;
                host.setting_set("HoldWindow", self.hold_on as i32);
            }
            M_TRAY_ICON => self.open_tray_icon_settings(host),
            M_TASKBAR => self.open_taskbar_settings(host),
            M_STARTUP if self.env.packaged => host.open_url("ms-settings:startupapps"),
            M_STARTUP if !self.env.admin => host.set_startup(!host.startup_on()),
            M_HELP => host.open_url(HELP_URL),
            M_RESTART => host.restart(),
            M_EXIT => host.exit(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktops::fake::FakeDesktops;
    use std::cell::RefCell;
    use std::collections::HashMap;

    struct FakeHost {
        now: u64,
        settings: RefCell<HashMap<String, i32>>,
        timers: Vec<(Timer, Option<u32>)>,
        tips: Vec<String>,
        numbers: Vec<i32>,
        notifies: Vec<(String, String)>,
        readds: usize,
        taskbar_all: bool,
        tray_shown: Option<bool>,
        tray_key: Option<String>,
        shown_keys: Vec<String>,
        first_run: bool,
        had_shortcuts: bool,
        startup: bool,
        set_startup_calls: Vec<bool>,
        task_view_open: bool,
        opened_task_view: usize,
        urls: Vec<String>,
        coach_ok: bool,
        coaches: Vec<Spot>,
        restarts: usize,
        exits: usize,
    }

    impl FakeHost {
        fn new() -> Self {
            FakeHost {
                now: 1000,
                settings: RefCell::new(HashMap::new()),
                timers: vec![],
                tips: vec![],
                numbers: vec![],
                notifies: vec![],
                readds: 0,
                taskbar_all: false,
                tray_shown: Some(true),
                tray_key: Some("k1".into()),
                shown_keys: vec![],
                first_run: false,
                had_shortcuts: false,
                startup: false,
                set_startup_calls: vec![],
                task_view_open: false,
                opened_task_view: 0,
                urls: vec![],
                coach_ok: true,
                coaches: vec![],
                restarts: 0,
                exits: 0,
            }
        }
    }

    impl Host for FakeHost {
        fn now(&self) -> u64 { self.now }
        fn setting_get(&self, key: &str, default: i32) -> i32 { *self.settings.borrow().get(key).unwrap_or(&default) }
        fn setting_set(&self, key: &str, value: i32) { self.settings.borrow_mut().insert(key.into(), value); }
        fn set_timer(&mut self, timer: Timer, ms: u32) { self.timers.push((timer, Some(ms))); }
        fn stop_timer(&mut self, timer: Timer) { self.timers.push((timer, None)); }
        fn set_tray_tip(&mut self, tip: &str) { self.tips.push(tip.into()); }
        fn set_tray_number(&mut self, number: i32) { self.numbers.push(number); }
        fn tray_notify(&mut self, title: &str, text: &str) { self.notifies.push((title.into(), text.into())); }
        fn readd_tray(&mut self) { self.readds += 1; }
        fn taskbar_all_desktops(&self) -> bool { self.taskbar_all }
        fn tray_icon_status(&self) -> TrayIconStatus {
            TrayIconStatus { shown: self.tray_shown, key: self.tray_key.clone() }
        }
        fn show_tray_icon(&mut self, key: &str) { self.shown_keys.push(key.into()); }
        fn first_run(&mut self) -> bool {
            let v = self.first_run;
            self.first_run = false;
            v
        }
        fn remove_startup_shortcuts(&mut self) -> bool {
            let v = self.had_shortcuts;
            self.had_shortcuts = false;
            v
        }
        fn startup_on(&self) -> bool { self.startup }
        fn set_startup(&mut self, on: bool) {
            self.startup = on;
            self.set_startup_calls.push(on);
        }
        fn task_view_open(&self) -> bool { self.task_view_open }
        fn open_task_view(&mut self) { self.opened_task_view += 1; }
        fn open_url(&mut self, url: &str) { self.urls.push(url.into()); }
        fn start_coach(&mut self, spot: Spot) -> bool {
            self.coaches.push(spot);
            self.coach_ok
        }
        fn restart(&mut self) { self.restarts += 1; }
        fn exit(&mut self) { self.exits += 1; }
    }

    fn env(build: u32, packaged: bool, admin: bool) -> Env {
        Env { build, packaged, admin }
    }

    #[test]
    fn backoff_warns_once_at_six_failures_then_recovers_and_schedules_offer_on_switch() {
        let mut h = FakeHost::new();
        let mut f = FakeDesktops::new(0, -1);
        f.names.insert(1, "Work".into());
        let mut c = AppController::new(Desktops::new(f), env(26100, false, false), 1, 99, &h);

        for _ in 0..7 {
            c.update_tray(&mut h);
        }
        assert_eq!(h.timers, vec![
            (Timer::Tray, Some(2000)),
            (Timer::Tray, Some(4000)),
            (Timer::Tray, Some(8000)),
            (Timer::Tray, Some(10_000)),
            (Timer::Tray, Some(10_000)),
            (Timer::Tray, Some(10_000)),
            (Timer::Tray, Some(10_000)),
        ]);
        assert_eq!(h.notifies.len(), 1, "warns once at 6th failure");

        // Virtual desktops appear: first read updates tray without scheduling T_OFFER
        *c.desk.a.n.borrow_mut() = 3;
        *c.desk.a.cur.borrow_mut() = 0;
        h.timers.clear();
        c.update_tray(&mut h);
        assert_eq!(h.numbers, vec![1]);
        assert_eq!(h.tips.last().unwrap(), "Desktop 1 of 3");
        assert_eq!(h.timers, vec![(Timer::Tray, Some(1000))]);

        // Real desktop switch schedules T_OFFER and uses custom name
        *c.desk.a.cur.borrow_mut() = 1;
        h.timers.clear();
        c.update_tray(&mut h);
        assert_eq!(h.numbers, vec![1, 2]);
        assert_eq!(h.tips.last().unwrap(), "Desktop 2 of 3 — Work");
        assert_eq!(h.timers, vec![(Timer::Offer, Some(1500))]);

        // Explorer restart re-adds icon and redraws current desktop
        c.taskbar_recreated(&mut h);
        assert_eq!(h.readds, 1);
        assert_eq!(h.numbers, vec![1, 2, 2]);
    }

    #[test]
    fn step_debounces_and_uses_go_to_while_task_view_is_open() {
        let mut h = FakeHost::new();
        let mut c = AppController::new(Desktops::new(FakeDesktops::new(3, 0)), env(26100, false, false), 1, 99, &h);

        c.step(1, &h);
        h.now += 100; // within 250 ms debounce: ignored
        c.step(1, &h);
        assert_eq!(c.desk.a.says(), "right");

        h.now += 300;
        h.task_view_open = true;
        c.step(1, &h);
        assert_eq!(c.desk.a.says(), "right, goto 2", "keeps Task View open");
    }

    #[test]
    fn tray_reminder_stops_after_three_ignores_and_resets_on_click() {
        let mut h = FakeHost::new();
        h.tray_shown = Some(false);
        let mut c = AppController::new(Desktops::new(FakeDesktops::new(2, 0)), env(26100, false, false), 1, 99, &h);

        // Welcome diverts to hidden-icon reminder
        c.welcome(&mut h);
        assert_eq!(h.notifies.len(), 1);
        c.note_done(false, &mut h);
        assert_eq!(h.setting_get("TrayIgnored", 0), 1);

        c.check_tray_icon(&mut h);
        c.note_done(false, &mut h);
        c.check_tray_icon(&mut h);
        c.note_done(false, &mut h);
        assert_eq!(h.setting_get("TrayIgnored", 0), 3);

        // 4th time: silent
        let before = h.notifies.len();
        c.check_tray_icon(&mut h);
        assert_eq!(h.notifies.len(), before);

        // Reset and click opens Settings + Coach
        h.setting_set("TrayIgnored", 1);
        c.check_tray_icon(&mut h);
        c.note_done(true, &mut h);
        assert_eq!(h.setting_get("TrayIgnored", 0), 0);
        assert_eq!(h.urls, vec!["ms-settings:taskbar"]);
        assert_eq!(h.coaches, vec![Spot::TrayIcon("k1".into())]);
    }

    #[test]
    fn taskbar_offer_fires_once_and_falls_back_to_toast_without_coach() {
        let mut h = FakeHost::new();
        h.coach_ok = false;
        let mut c = AppController::new(Desktops::new(FakeDesktops::new(2, 0)), env(26100, false, false), 1, 99, &h);

        c.offer_taskbar_all_desktops(&mut h);
        assert_eq!(h.notifies.len(), 1);
        c.offer_taskbar_all_desktops(&mut h);
        assert_eq!(h.notifies.len(), 1, "offered once ever");

        c.note_done(true, &mut h);
        assert_eq!(h.urls, vec!["ms-settings:multitasking"]);
        assert_eq!(h.notifies.len(), 2, "fallback toast when coach unavailable");
    }

    #[test]
    fn menu_and_commands_respect_install_mode() {
        let mut h = FakeHost::new();
        let mut simple = AppController::new(Desktops::new(FakeDesktops::new(2, 0)), env(26100, false, false), 1, 99, &h);
        simple.command(M_HOLD, &mut h);
        assert!(!simple.hold_enabled());
        assert_eq!(h.setting_get("HoldWindow", 1), 0);
        simple.command(M_STARTUP, &mut h);
        assert!(h.startup);
        simple.command(M_TASK_VIEW, &mut h);
        simple.command(M_HELP, &mut h);
        simple.command(M_RESTART, &mut h);
        simple.command(M_EXIT, &mut h);
        assert_eq!((h.opened_task_view, h.restarts, h.exits), (1, 1, 1));
        assert_eq!(h.urls, vec![HELP_URL]);

        let packaged = AppController::new(Desktops::new(FakeDesktops::new(2, 0)), env(26100, true, false), 1, 99, &h);
        assert!(packaged.menu_entries(&h).iter().any(|e| matches!(e, Entry::Item { id: M_STARTUP, label, .. } if label == "Start with Windows…")));

        let admin = AppController::new(Desktops::new(FakeDesktops::new(2, 0)), env(26100, false, true), 1, 99, &h);
        assert!(admin.menu_entries(&h).iter().any(|e| matches!(e, Entry::Item { id: M_STARTUP, enabled: false, checked: true, .. })));
    }

    #[test]
    fn start_migrates_legacy_shortcuts_and_schedules_initial_timers() {
        let mut h = FakeHost::new();
        h.first_run = true;
        h.had_shortcuts = true;
        let mut c = AppController::new(Desktops::new(FakeDesktops::new(2, 0)), env(26100, false, false), 1, 99, &h);
        c.start(false, &mut h);
        assert_eq!(h.set_startup_calls, vec![true], "migrates removed shortcut to Run key");
        assert_eq!(h.timers, vec![
            (Timer::Welcome, Some(3000)),
            (Timer::Tray, Some(100)),
            (Timer::Warm, Some(5000)),
        ]);

        // At login: skip welcome even on first_run; packaged/admin skips shortcut migration
        let mut h2 = FakeHost::new();
        h2.first_run = true;
        h2.had_shortcuts = true;
        let mut packaged = AppController::new(Desktops::new(FakeDesktops::new(2, 0)), env(26100, true, false), 1, 99, &h2);
        packaged.start(true, &mut h2);
        assert!(h2.set_startup_calls.is_empty());
        assert_eq!(h2.timers, vec![
            (Timer::CheckTray, Some(8000)),
            (Timer::Tray, Some(100)),
            (Timer::Warm, Some(5000)),
        ]);
    }

    #[test]
    fn installer_request_shows_the_tray_icon_once_windows_knows_it() {
        let mut h = FakeHost::new();
        let mut c = AppController::new(Desktops::new(FakeDesktops::new(2, 0)), env(26100, false, false), 1, 99, &h);
        c.start(false, &mut h);
        assert!(!h.timers.iter().any(|t| t.0 == Timer::ShowTrayIcon), "nothing asked: the icon stays as the user set it");

        h.setting_set(SHOW_TRAY_ICON, 1);
        h.tray_key = None;
        c.start(false, &mut h);
        assert_eq!(h.timers.last(), Some(&(Timer::ShowTrayIcon, Some(500))));
        c.show_tray_icon(&mut h);
        assert!(h.shown_keys.is_empty());
        assert_ne!(h.setting_get(SHOW_TRAY_ICON, 0), 0, "not known yet: tries again");

        h.tray_key = Some("k9".into());
        c.show_tray_icon(&mut h);
        assert_eq!(h.shown_keys, vec!["k9"]);
        assert_eq!(h.setting_get(SHOW_TRAY_ICON, 0), 0, "done: the next start leaves the icon alone");
        assert_eq!(h.timers.last(), Some(&(Timer::ShowTrayIcon, None)));
    }

    #[test]
    fn installer_request_gives_up_when_windows_never_lists_the_icon() {
        let mut h = FakeHost::new();
        h.tray_key = None;
        h.setting_set(SHOW_TRAY_ICON, 1);
        let mut c = AppController::new(Desktops::new(FakeDesktops::new(2, 0)), env(19045, false, false), 1, 99, &h);
        for _ in 0..SHOW_TRAY_ICON_TRIES {
            c.show_tray_icon(&mut h);
        }
        assert_eq!(h.setting_get(SHOW_TRAY_ICON, 0), 0);
        assert_eq!(h.timers.last(), Some(&(Timer::ShowTrayIcon, None)));
    }

    #[test]
    fn tray_click_and_win10_tray_settings_url() {
        let mut h = FakeHost::new();
        let mut c = AppController::new(Desktops::new(FakeDesktops::new(2, 0)), env(19045, false, false), 1, 99, &h);
        c.tray_click(&mut h);
        assert_eq!(h.opened_task_view, 1);

        c.open_tray_icon_settings(&mut h);
        assert_eq!(h.urls, vec!["shell:::{05d7b0f4-2121-4eff-bf6b-ed3f69b894d9}"]);
        assert!(h.coaches.is_empty(), "coach only runs on Windows 11");
        assert_eq!(h.notifies.len(), 1);
    }
}
