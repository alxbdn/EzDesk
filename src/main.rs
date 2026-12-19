//! EzDesk: move windows between Windows' virtual desktops with the mouse, and see which desktop
//! you're on.
//!
//!   Hold a window        by its title bar for a moment: a glowing drop rises on each side of the
//!                        screen; bring the window into one and hold it there to slide to the
//!                        previous / next desktop with it (past the last: a new one)
//!   Scroll on taskbar    previous / next desktop
//!   Tray icon            the current desktop's number; click: Task View
//!
//! This file is the thin Win32 entry point and message-loop adapter: startup order, window
//! messages, and the [`WinHost`] implementation for [`controller::AppController`].

#![windows_subsystem = "windows"]

mod badge;
mod bumps;
mod coach;
mod controller;
mod desktops;
mod glow;
mod held;
mod hold;
mod hooks;
mod layered;
mod menu;
mod native;
mod system;
mod tray;
mod ui;
mod vda;
mod win;

use bumps::Bumps;
use controller::{AppController, Env, Host, Timer};
use desktops::{Adapter, BootResult};
use held::Dwm;
use hold::HoldSession;
use std::cell::RefCell;
use std::path::PathBuf;
use system::Settings;
use tray::Tray;
use win::{pcw, wide};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_LWIN, VK_RBUTTON, VK_TAB};
use windows::Win32::UI::WindowsAndMessaging::*;

const MSG_DESKTOP_CHANGED: u32 = 0x1400 + 30;
const WM_DROP: u32 = WM_APP + 10;

const T_TRAY: usize = 1;
const T_HOLD: usize = 2;
const T_BADGE: usize = 3;
const T_CHECK_TRAY: usize = 4;
const T_WELCOME: usize = 5;
const T_OFFER: usize = 6;
const T_WARM: usize = 7;
const T_COACH: usize = 10;

struct WinHost {
    hwnd: HWND,
    build: u32,
    tray: Tray,
    settings: Settings,
    badge: Option<badge::Badge>,
    badge_busy: bool,
    coach: Option<coach::Coach>,
}

impl WinHost {
    fn timer(&self, id: usize, ms: u32) {
        unsafe {
            SetTimer(self.hwnd, id, ms, None);
        }
    }

    fn stop(&self, id: usize) {
        unsafe {
            let _ = KillTimer(self.hwnd, id);
        }
    }

    fn icon_path(n: i32) -> PathBuf {
        win::exe_dir().join("icons").join(if (1..=9).contains(&n) { format!("{n}.ico") } else { "more.ico".into() })
    }

    fn badge_tick(&mut self) {
        let now = win::now();
        let Some(b) = self.badge.as_mut() else { return };
        let busy = b.busy(now);
        if let Some(icon) = b.frame(now) {
            self.tray.set_drawn(icon);
        }
        if busy && !self.badge_busy {
            self.timer(T_BADGE, badge::BUSY_MS);
        } else if !busy && self.badge_busy {
            self.stop(T_BADGE);
        }
        self.badge_busy = busy;
    }

    fn coach_tick(&mut self) {
        if !self.coach.as_mut().is_some_and(|c| c.tick()) {
            self.coach = None;
            self.stop(T_COACH);
        }
    }
}

impl Host for WinHost {
    fn now(&self) -> u64 {
        win::now()
    }
    fn setting_get(&self, key: &str, default: i32) -> i32 {
        self.settings.get(key, default)
    }
    fn setting_set(&self, key: &str, value: i32) {
        self.settings.set(key, value);
    }
    fn set_timer(&mut self, timer: Timer, ms: u32) {
        let id = match timer {
            Timer::Tray => T_TRAY,
            Timer::Offer => T_OFFER,
        };
        self.timer(id, ms);
    }
    fn stop_timer(&mut self, timer: Timer) {
        let id = match timer {
            Timer::Tray => T_TRAY,
            Timer::Offer => T_OFFER,
        };
        self.stop(id);
    }
    fn set_tray_tip(&mut self, tip: &str) {
        self.tray.set_tip(tip);
    }
    fn set_tray_number(&mut self, number: i32) {
        match self.badge.as_mut() {
            Some(b) => {
                b.set(number, win::now());
                self.badge_tick();
            }
            None => self.tray.set_icon(&Self::icon_path(number)),
        }
    }
    fn tray_notify(&mut self, title: &str, text: &str) {
        self.tray.notify(title, text);
    }
    fn readd_tray(&mut self) {
        self.tray.add();
    }
    fn taskbar_all_desktops(&self) -> bool {
        system::taskbar_all_desktops()
    }
    fn tray_icon_shown(&self) -> Option<bool> {
        system::tray_icon_shown(self.hwnd, tray::ID, self.build)
    }
    fn tray_icon_key(&self) -> Option<String> {
        system::tray_icon_key(tray::ID)
    }
    fn startup_on(&self) -> bool {
        system::startup_on()
    }
    fn set_startup(&mut self, on: bool) {
        system::set_startup(on);
    }
    fn task_view_open(&self) -> bool {
        win::task_view_open()
    }
    fn open_task_view(&mut self) {
        win::press(&[VK_LWIN, VK_TAB]);
    }
    fn open_url(&mut self, url: &str) {
        system::open(url);
    }
    fn open_tray_icon_settings(&mut self) {
        system::open_tray_icon_settings(self.build);
    }
    fn start_coach(&mut self, spot: coach::Spot) -> bool {
        self.coach = coach::Coach::new(spot, win::scale() as f32);
        if self.coach.is_some() {
            self.timer(T_COACH, 16);
        }
        self.coach.is_some()
    }
    fn restart(&mut self) {
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).spawn();
        }
    }
    fn exit(&mut self) {
        unsafe {
            let _ = PostMessageW(self.hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

struct App {
    ctrl: AppController<Box<dyn Adapter>>,
    host: WinHost,
    hold: HoldSession<Dwm, Bumps>,
    menu: Option<menu::Menu>,
    swapped: bool,
    taskbar_created: u32,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

impl App {
    fn press(&mut self, x: i32, y: i32) {
        if !self.ctrl.hold_enabled() || !self.ctrl.desk().can_carry() || self.hold.active() {
            return;
        }
        let root = unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) };
        if root.is_invalid() || !win::is_real_window(root) || hit_test(root, x, y) != 2 {
            return;
        }
        if self.hold.press(win::id(root), x, y, win::now()) {
            self.host.timer(T_HOLD, 15);
        }
    }

    fn move_size(&mut self, start: bool, h: isize) {
        if start {
            let w = win::hwnd(h);
            let (x, y) = win::cursor();
            if !self.ctrl.hold_enabled() || !self.ctrl.desk().can_carry() || !matches!(hit_test(w, x, y), 1 | 2) {
                return;
            }
            self.hold.drag_start(h, x, y, win::now(), self.ctrl.desk());
            self.host.timer(T_HOLD, 15);
        } else if let Some((hwnd, carried)) = self.hold.drag_end(h) {
            unsafe {
                let _ = PostMessageW(self.host.hwnd, WM_DROP, WPARAM(carried as usize), LPARAM(hwnd));
            }
        }
    }

    fn hold_tick(&mut self) {
        let (x, _) = win::cursor();
        let button = if self.swapped { VK_RBUTTON } else { VK_LBUTTON };
        let down = unsafe { GetAsyncKeyState(button.0 as i32) } < 0;
        if !self.hold.tick(x, win::now(), down, win::work_area_at, self.ctrl.desk()) {
            self.host.stop(T_HOLD);
        }
    }

    fn drop_window(&mut self, h: isize, carried: bool) {
        self.ctrl.desk().drop_here(h, carried);
        if carried {
            unsafe {
                let _ = SetForegroundWindow(win::hwnd(h));
            }
        }
    }

    fn shut_down(&mut self) {
        self.hold.shut_down(self.ctrl.desk());
        if let Some(m) = self.menu.as_ref() {
            m.close();
        }
        self.host.tray.remove();
    }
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

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            let id = wp.0;
            with(|a| match id {
                T_TRAY => a.ctrl.update_tray(&mut a.host),
                T_HOLD => a.hold_tick(),
                T_BADGE => a.host.badge_tick(),
                T_OFFER => {
                    a.host.stop(T_OFFER);
                    a.ctrl.offer_taskbar_all_desktops(&mut a.host);
                }
                T_CHECK_TRAY => {
                    a.host.stop(T_CHECK_TRAY);
                    a.ctrl.check_tray_icon(&mut a.host);
                }
                T_WELCOME => {
                    a.host.stop(T_WELCOME);
                    a.ctrl.welcome(&mut a.host);
                }
                T_WARM => {
                    a.host.stop(T_WARM);
                    a.hold.warm();
                }
                T_COACH => a.host.coach_tick(),
                _ => {}
            });
            LRESULT(0)
        }
        tray::WM_TRAY => {
            match lp.0 as u32 & 0xFFFF {
                WM_LBUTTONUP => win::press(&[VK_LWIN, VK_TAB]),
                WM_CONTEXTMENU => {
                    with(|a| {
                        let entries = a.ctrl.menu_entries(&a.host);
                        let (x, y) = win::cursor();
                        if let Some(m) = a.menu.as_ref() {
                            m.open(entries, x, y);
                        }
                    });
                }
                tray::BALLOON_CLICK => {
                    with(|a| a.ctrl.note_done(true, &mut a.host));
                }
                tray::BALLOON_GONE => {
                    with(|a| a.ctrl.note_done(false, &mut a.host));
                }
                _ => {}
            }
            LRESULT(0)
        }
        hooks::WM_WHEEL => {
            let delta = wp.0 as isize as i32;
            with(|a| a.ctrl.step(delta, &a.host));
            LRESULT(0)
        }
        hooks::WM_PRESS => {
            let (x, y) = (wp.0 as isize as i32, lp.0 as i32);
            with(|a| a.press(x, y));
            LRESULT(0)
        }
        hooks::WM_MOVESIZE => {
            let (start, target) = (wp.0 == 1, lp.0);
            with(|a| a.move_size(start, target));
            LRESULT(0)
        }
        WM_DROP => {
            let (carried, target) = (wp.0 != 0, lp.0);
            with(|a| a.drop_window(target, carried));
            LRESULT(0)
        }
        menu::WM_MENU_SELECT => {
            with(|a| a.ctrl.command(wp.0, &mut a.host));
            LRESULT(0)
        }
        MSG_DESKTOP_CHANGED => {
            with(|a| a.ctrl.update_tray(&mut a.host));
            LRESULT(0)
        }
        WM_CLOSE => {
            with(|a| a.shut_down());
            let _ = DestroyWindow(h);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => {
            if msg != 0 && with(|a| a.taskbar_created == msg) == Some(true) {
                with(|a| a.ctrl.taskbar_recreated(&mut a.host));
                return LRESULT(0);
            }
            DefWindowProcW(h, msg, wp, lp)
        }
    }
}

const MAIN_CLASS: &str = "EzDeskMain";

/// Another EzDesk is running: it's closed, this one takes over (a double-click restarts it).
fn close_other_instance() {
    let class = wide(MAIN_CLASS);
    unsafe {
        if let Ok(other) = FindWindowW(pcw(&class), windows::core::PCWSTR::null()) {
            let _ = PostMessageW(other, WM_CLOSE, WPARAM(0), LPARAM(0));
            for _ in 0..60 {
                if !IsWindow(other).as_bool() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
    }
}

fn main() {
    let build = system::windows_build();
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--probe") {
        let what = args.get(i + 1).map_or("dll", |s| s.as_str());
        std::process::exit(desktops::probe(build, what));
    }
    let started_at_login = std::env::args().any(|a| a == "--startup");
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    close_other_instance();

    let class = wide(MAIN_CLASS);
    let title = wide("EzDesk");
    let hwnd = unsafe {
        let inst = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst.into(), lpszClassName: pcw(&class), ..Default::default() };
        RegisterClassW(&wc);
        match CreateWindowExW(WS_EX_TOOLWINDOW, pcw(&class), pcw(&title), WS_POPUP, 0, 0, 0, 0, None, None, inst, None) {
            Ok(h) => h,
            Err(e) => {
                win::log(&format!("can't create the main window: {e}"));
                return;
            }
        }
    };
    win::log(&format!("started (Windows build {build})"));
    let tc = wide("TaskbarCreated");
    let taskbar_created = unsafe { RegisterWindowMessageW(pcw(&tc)) };
    // In admin mode, Explorer (not elevated) must still be able to reach us.
    for m in [tray::WM_TRAY, taskbar_created, MSG_DESKTOP_CHANGED] {
        unsafe {
            let _ = ChangeWindowMessageFilterEx(hwnd, m, MSGFLT_ALLOW, None);
        }
    }

    // Our icon right away, before probing virtual-desktop adapters or installing hooks.
    let mut tray = Tray::new(hwnd);
    tray.set_tip("EzDesk (starting…)");
    tray.set_icon(&WinHost::icon_path(1));
    tray.add();
    win::log("tray icon added");

    let desk = match desktops::bootstrap(build) {
        BootResult::Ready { desktops, label, warning } => {
            if let Some(msg) = warning {
                tray.notify("EzDesk", &msg);
            }
            win::log(label);
            desktops
        }
        BootResult::Fatal(why) => {
            let (t, c) = (wide(&why), wide("EzDesk"));
            unsafe {
                MessageBoxW(None, pcw(&t), pcw(&c), MB_ICONERROR);
            }
            tray.remove();
            return;
        }
    };

    let packaged = system::is_packaged();
    let admin = system::is_admin();
    if !packaged && !admin && (system::remove_startup_shortcuts() || system::startup_on()) {
        system::set_startup(true);
    }

    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    let scale = win::scale();
    let host = WinHost { hwnd, build, tray, settings: Settings::new(), badge: badge::Badge::new(), badge_busy: false, coach: None };
    let ctrl = AppController::new(desk, Env { build, packaged, admin }, win::id(hwnd), MSG_DESKTOP_CHANGED, &host);
    let app = App {
        ctrl,
        host,
        hold: HoldSession::new(Dwm::new(build >= 22000), Bumps::new(scale), scale),
        menu: menu::Menu::new(hwnd, scale as f32),
        swapped,
        taskbar_created,
    };

    if !started_at_login && system::first_run() {
        app.host.timer(T_WELCOME, 3000);
    } else {
        app.host.timer(T_CHECK_TRAY, 8000);
    }
    app.host.timer(T_TRAY, 100);
    app.host.timer(T_WARM, 5000);
    APP.with(|a| *a.borrow_mut() = Some(app));
    hooks::start(hwnd, swapped);
    win::log("ready");

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
