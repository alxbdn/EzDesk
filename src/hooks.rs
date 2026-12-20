//! The mouse, system-wide: a low-level hook on its own thread (so the mouse never waits for the
//! app), and Windows' announcements of window drags. Both only post a message to the main window,
//! which does the work.
//!
//! Scrolling on the taskbar is taken (the taskbar never sees it) and becomes a desktop switch;
//! scrolling over the tray (volume, clock…) is left to Windows. A left-button press is only
//! reported: it always goes through untouched.

use crate::system::over_tray_area;
use crate::win;
use std::sync::atomic::{AtomicIsize, Ordering};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetAncestor, GetMessageW, PostMessageW, SetWindowsHookExW, TranslateMessage, WindowFromPoint,
    EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZESTART, GA_ROOT, HC_ACTION, MSG, MSLLHOOKSTRUCT, WH_MOUSE_LL, WINEVENT_OUTOFCONTEXT,
    WM_APP, WM_LBUTTONDOWN, WM_MOUSEWHEEL, WM_RBUTTONDOWN,
};

/// wParam: +1 = next desktop (wheel down), -1 = previous.
pub const WM_WHEEL: u32 = WM_APP + 2;
/// A button pressed at (wParam, lParam).
pub const WM_PRESS: u32 = WM_APP + 3;
/// A window drag started (wParam 1) or ended (0); lParam: the window.
pub const WM_MOVESIZE: u32 = WM_APP + 4;

static MAIN: AtomicIsize = AtomicIsize::new(0);
static SWAPPED: AtomicIsize = AtomicIsize::new(0);

fn post(msg: u32, w: usize, l: isize) {
    unsafe {
        let _ = PostMessageW(win::hwnd(MAIN.load(Ordering::Relaxed)), msg, WPARAM(w), LPARAM(l));
    }
}

/// Starts both. swapped: the mouse's buttons are swapped (its primary button is the right one).
pub fn start(main: HWND, swapped: bool) {
    MAIN.store(win::id(main), Ordering::Relaxed);
    SWAPPED.store(swapped as isize, Ordering::Relaxed);
    unsafe {
        SetWinEventHook(EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND, None, Some(on_move_size), 0, 0, WINEVENT_OUTOFCONTEXT);
    }
    std::thread::spawn(|| unsafe {
        let inst = GetModuleHandleW(None).unwrap_or_default();
        if SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), inst, 0).is_err() {
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
}

unsafe extern "system" fn on_move_size(_: HWINEVENTHOOK, event: u32, hwnd: HWND, id_object: i32, _: i32, _: u32, _: u32) {
    if id_object == 0 {
        // OBJID_WINDOW only
        post(WM_MOVESIZE, (event == EVENT_SYSTEM_MOVESIZESTART) as usize, win::id(hwnd));
    }
}

fn primary_down_msg(swapped: bool) -> u32 {
    if swapped { WM_RBUTTONDOWN } else { WM_LBUTTONDOWN }
}

/// Maps a signed wheel delta to the `WM_WHEEL` payload (`1` = next, `usize::MAX` = previous).
/// Zero-delta events return `None` so they pass through untouched.
pub(crate) fn wheel_step(delta: i16) -> Option<usize> {
    match delta.cmp(&0) {
        std::cmp::Ordering::Less => Some(1),
        std::cmp::Ordering::Greater => Some(usize::MAX),
        std::cmp::Ordering::Equal => None,
    }
}

/// True when the wheel at `pt` is ours: over a taskbar, but not its notification area. Runs on
/// every wheel event inside the low-level hook, so it must stay well under a millisecond.
pub(crate) fn over_taskbar_outside_tray(pt: POINT) -> bool {
    let root = unsafe { GetAncestor(WindowFromPoint(pt), GA_ROOT) };
    matches!(win::class_name(root).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") && !over_tray_area(root, pt.x, pt.y)
}

unsafe extern "system" fn on_mouse(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
        let primary = primary_down_msg(SWAPPED.load(Ordering::Relaxed) != 0);
        match wparam.0 as u32 {
            WM_MOUSEWHEEL => {
                if over_taskbar_outside_tray(info.pt) {
                    let delta = (info.mouseData >> 16) as i16;
                    if let Some(step) = wheel_step(delta) {
                        post(WM_WHEEL, step, 0);
                        return LRESULT(1); // taken: the taskbar doesn't scroll
                    }
                }
            }
            m if m == primary => post(WM_PRESS, info.pt.x as usize, info.pt.y as isize),
            _ => {}
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_step_maps_direction_and_ignores_zero() {
        assert_eq!(wheel_step(-120), Some(1));
        assert_eq!(wheel_step(120), Some(usize::MAX));
        assert_eq!(wheel_step(0), None);
    }

    /// Windows silently removes a low-level hook that keeps the mouse waiting, so the wheel
    /// test it runs on every event must stay fast, wherever the pointer is.
    #[test]
    fn wheel_check_in_the_hook_stays_under_a_millisecond() {
        use windows::Win32::Foundation::RECT;
        use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowRect};
        let mut points = vec![POINT { x: 0, y: 0 }, POINT { x: 400, y: 300 }, POINT { x: -5000, y: -5000 }];
        if let Ok(bar) = unsafe { FindWindowW(windows::core::w!("Shell_TrayWnd"), None) } {
            let mut r = RECT::default();
            if unsafe { GetWindowRect(bar, &mut r) }.is_ok() {
                points.push(POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 });
                points.push(POINT { x: r.right - 5, y: (r.top + r.bottom) / 2 });
            }
        }
        let mut times = Vec::new();
        for _ in 0..1000 {
            for &pt in &points {
                let t = std::time::Instant::now();
                std::hint::black_box(over_taskbar_outside_tray(pt));
                times.push(t.elapsed());
            }
        }
        times.sort();
        let p99 = times[times.len() * 99 / 100];
        assert!(p99 < std::time::Duration::from_millis(1), "p99 {p99:?} over {} wheel checks", times.len());
    }

    #[test]
    fn primary_button_respects_swapped_mouse() {
        assert_eq!(primary_down_msg(false), WM_LBUTTONDOWN);
        assert_eq!(primary_down_msg(true), WM_RBUTTONDOWN);
    }
}
