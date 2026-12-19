//! EzDesk's tray icon menu: flat EzDesign zinc popover supporting both Windows Light and Dark
//! themes, green `--success-text` check marks for verified Windows settings, `--destructive`
//! styling for Exit, and zero idle timers.
//! Keyboard: ↑ ↓ to move, Enter/Space to choose, Esc to close; clicking anywhere else closes it.
//!
//! `Menu` owns its Win32 window, window procedure, and Direct2D rendering. Callers only open or
//! close it and receive [`WM_MENU_SELECT`] with the chosen item id in `wParam`.

use crate::system;
use crate::ui::{self, color, color_a, rounded, Theme, R};
use crate::win::{self, pcw, wide};
use std::cell::RefCell;
use std::sync::Once;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Posted to the menu's owner window when an item is chosen (`wParam` = item id).
pub const WM_MENU_SELECT: u32 = WM_APP + 13;

const WM_MOUSELEAVE_: u32 = 0x02A3;
const WM_CLOSE_MENU: u32 = WM_APP + 12;
const CLASS: &str = "EzDeskMenu";

#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    /// `ok`: a Windows setting configured as recommended (green check). `destructive`: Exit-style action.
    Item { id: usize, label: String, checked: bool, enabled: bool, bold: bool, ok: bool, destructive: bool },
    Sep,
}

impl Entry {
    pub fn item(id: usize, label: &str) -> Entry {
        Entry::Item { id, label: label.to_string(), checked: false, enabled: true, bold: false, ok: false, destructive: false }
    }
    pub fn checked(self, on: bool) -> Entry {
        match self {
            Entry::Item { id, label, enabled, bold, ok, destructive, .. } => {
                Entry::Item { id, label, checked: on, enabled, bold, ok, destructive }
            }
            e => e,
        }
    }
    pub fn enabled(self, on: bool) -> Entry {
        match self {
            Entry::Item { id, label, checked, bold, ok, destructive, .. } => {
                Entry::Item { id, label, checked, enabled: on, bold, ok, destructive }
            }
            e => e,
        }
    }
    /// The default action (what a click on the icon does): in semibold, as Windows shows it.
    pub fn bold(self) -> Entry {
        match self {
            Entry::Item { id, label, checked, enabled, ok, destructive, .. } => {
                Entry::Item { id, label, checked, enabled, bold: true, ok, destructive }
            }
            e => e,
        }
    }
    /// One of Windows' settings: when it's set the right way, shown with a green `--success-text` check.
    pub fn ok(self, on: bool) -> Entry {
        match self {
            Entry::Item { id, label, checked, enabled, bold, destructive, .. } => {
                Entry::Item { id, label, checked, enabled, bold, ok: on, destructive }
            }
            e => e,
        }
    }
    /// Destructive action (e.g. Exit): drawn in `--destructive` with `--destructive-muted` hover.
    pub fn destructive(self, on: bool) -> Entry {
        match self {
            Entry::Item { id, label, checked, enabled, bold, ok, .. } => {
                Entry::Item { id, label, checked, enabled, bold, ok, destructive: on }
            }
            e => e,
        }
    }
    fn usable(&self) -> bool {
        matches!(self, Entry::Item { enabled: true, .. })
    }
}

// ---------------------------------------------------------------------
//  Pure layout & interaction state machine
// ---------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Default)]
struct Layout {
    w: f32,
    h: f32,
    rows: Vec<R>,
}

fn layout(entries: &[Entry], label_w: &[f32], s: f32) -> Layout {
    let (pad, item_h, sep_h, check, right) = (4.0 * s, 32.0 * s, 9.0 * s, 32.0 * s, 24.0 * s);
    let widest = label_w.iter().copied().fold(0.0, f32::max);
    let w = (check + widest + right + 2.0 * pad).max(200.0 * s).ceil();
    let mut y = pad;
    let rows = entries
        .iter()
        .map(|e| {
            let h = if matches!(e, Entry::Sep) { sep_h } else { item_h };
            let r = R { x: pad, y, w: w - 2.0 * pad, h };
            y += h;
            r
        })
        .collect();
    Layout { w, h: (y + pad).ceil(), rows }
}

fn hit(l: &Layout, entries: &[Entry], x: f32, y: f32) -> Option<usize> {
    l.rows.iter().position(|r| r.contains(x, y)).filter(|&i| entries[i].usable())
}

fn next(entries: &[Entry], from: Option<usize>, dir: i32) -> Option<usize> {
    let n = entries.len() as i32;
    let mut i = from.map_or(if dir > 0 { -1 } else { n }, |f| f as i32);
    for _ in 0..n {
        i = (i + dir).rem_euclid(n);
        if entries[i as usize].usable() {
            return Some(i as usize);
        }
    }
    None
}

fn place(w: i32, h: i32, x: i32, y: i32, work: RECT) -> (i32, i32) {
    let px = if x + w <= work.right { x } else { x - w };
    let py = if y + h <= work.bottom { y } else { y - h };
    (px.max(work.left).min((work.right - w).max(work.left)), py.max(work.top).min((work.bottom - h).max(work.top)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    None,
    Redraw,
    Close,
    Select(usize),
}

#[derive(Default)]
pub(crate) struct Interaction {
    entries: Vec<Entry>,
    layout: Layout,
    pub(crate) hover: Option<usize>,
    shown: bool,
}

impl Interaction {
    pub(crate) fn open(&mut self, entries: Vec<Entry>, widths: &[f32], s: f32) {
        self.layout = layout(&entries, widths, s);
        self.entries = entries;
        self.hover = None;
        self.shown = true;
    }

    pub(crate) fn close(&mut self) -> bool {
        if !self.shown {
            return false;
        }
        self.shown = false;
        self.hover = None;
        true
    }

    pub(crate) fn mouse_move(&mut self, x: f32, y: f32) -> bool {
        let h = hit(&self.layout, &self.entries, x, y);
        if h != self.hover {
            self.hover = h;
            true
        } else {
            false
        }
    }

    pub(crate) fn mouse_leave(&mut self) -> bool {
        if self.hover.is_some() {
            self.hover = None;
            true
        } else {
            false
        }
    }

    pub(crate) fn click(&mut self, x: f32, y: f32) -> Option<usize> {
        let i = hit(&self.layout, &self.entries, x, y)?;
        let id = self.id_of(i)?;
        self.close();
        Some(id)
    }

    pub(crate) fn key(&mut self, vk: u16) -> Action {
        match vk {
            0x1B => {
                self.close();
                Action::Close
            }
            0x26 | 0x28 => {
                let dir = if vk == 0x28 { 1 } else { -1 };
                let n = next(&self.entries, self.hover, dir);
                if n != self.hover {
                    self.hover = n;
                    Action::Redraw
                } else {
                    Action::None
                }
            }
            0x0D | 0x20 => {
                if let Some(id) = self.hover.and_then(|i| self.id_of(i)) {
                    self.close();
                    Action::Select(id)
                } else {
                    Action::None
                }
            }
            _ => Action::None,
        }
    }

    fn id_of(&self, i: usize) -> Option<usize> {
        match self.entries.get(i) {
            Some(Entry::Item { id, enabled: true, .. }) => Some(*id),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------
//  The self-contained Win32 window
// ---------------------------------------------------------------------

struct Inner {
    hwnd: HWND,
    owner: HWND,
    s: f32,
    theme: Theme,
    d2d: ID2D1Factory,
    dw: IDWriteFactory,
    rt: Option<ID2D1HwndRenderTarget>,
    round: Option<ID2D1StrokeStyle>,
    text: IDWriteTextFormat,
    text_bold: IDWriteTextFormat,
    state: Interaction,
}

thread_local! {
    static MENU: RefCell<Option<Inner>> = const { RefCell::new(None) };
}

fn with_inner<R>(f: impl FnOnce(&mut Inner) -> R) -> Option<R> {
    MENU.with(|m| m.try_borrow_mut().ok().and_then(|mut m| m.as_mut().map(f)))
}

impl Inner {
    fn width_of(&self, s: &str, bold: bool) -> f32 {
        let t: Vec<u16> = s.encode_utf16().collect();
        let f = if bold { &self.text_bold } else { &self.text };
        unsafe {
            self.dw.CreateTextLayout(&t, f, 10_000.0, 100.0).ok().and_then(|l| {
                let mut m = DWRITE_TEXT_METRICS::default();
                l.GetMetrics(&mut m).ok().map(|_| m.widthIncludingTrailingWhitespace)
            })
        }
        .unwrap_or(s.len() as f32 * 7.0 * self.s)
    }

    fn open(&mut self, entries: Vec<Entry>, x: i32, y: i32) {
        self.theme = Theme::for_light(system::light_apps_theme());
        ui::style_window(self.hwnd, self.theme.border);
        let widths: Vec<f32> = entries
            .iter()
            .map(|e| match e {
                Entry::Item { label, bold, .. } => self.width_of(label, *bold),
                Entry::Sep => 0.0,
            })
            .collect();
        self.state.open(entries, &widths, self.s);
        let (w, h) = (self.state.layout.w as i32, self.state.layout.h as i32);
        let (px, py) = place(w, h, x, y, win::work_area_at(x, y));
        unsafe {
            let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, px, py, w, h, SWP_SHOWWINDOW);
            let _ = SetForegroundWindow(self.hwnd); // keys come here; clicking elsewhere deactivates it, and it closes
        }
        self.ensure_target(w as u32, h as u32);
        self.redraw();
    }

    fn hide_window(&self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    fn close(&mut self) {
        if self.state.close() {
            self.hide_window();
        }
    }

    fn notify_select(&self, id: usize) {
        self.hide_window();
        unsafe {
            let _ = PostMessageW(self.owner, WM_MENU_SELECT, WPARAM(id), LPARAM(0));
        }
    }

    fn redraw(&self) {
        unsafe {
            let _ = InvalidateRect(self.hwnd, None, false);
        }
    }

    fn ensure_target(&mut self, w: u32, h: u32) {
        let size = D2D_SIZE_U { width: w, height: h };
        if let Some(rt) = &self.rt {
            unsafe {
                let _ = rt.Resize(&size);
            }
            return;
        }
        let props = D2D1_RENDER_TARGET_PROPERTIES { dpiX: 96.0, dpiY: 96.0, ..Default::default() }; // pixels
        let hp = D2D1_HWND_RENDER_TARGET_PROPERTIES { hwnd: self.hwnd, pixelSize: size, presentOptions: D2D1_PRESENT_OPTIONS_NONE };
        self.rt = unsafe { self.d2d.CreateHwndRenderTarget(&props, &hp) }.ok();
    }

    fn paint(&mut self) {
        let Some(rt) = self.rt.clone() else { return };
        let (s, t) = (self.s, self.theme);
        unsafe {
            rt.BeginDraw();
            rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            rt.Clear(Some(&color(t.popover)));
            let brush = |c: D2D1_COLOR_F| rt.CreateSolidColorBrush(&c, None).ok();
            if let (Some(fg), Some(dis), Some(hov), Some(line), Some(ok_b), Some(dest), Some(dest_hov)) = (
                brush(color(t.fg)),
                brush(color(t.disabled)),
                brush(color(t.accent)),
                brush(color(t.border)),
                brush(color(t.success_text)),
                brush(color(t.destructive)),
                brush(color_a(t.destructive, t.destructive_muted_alpha)),
            ) {
                for (i, (e, r)) in self.state.entries.iter().zip(&self.state.layout.rows).enumerate() {
                    match e {
                        Entry::Sep => {
                            let y = (r.y + r.h / 2.0).round() + 0.5;
                            rt.DrawLine(D2D_POINT_2F { x: 0.0, y }, D2D_POINT_2F { x: self.state.layout.w, y }, &line, 1.0, None);
                        }
                        Entry::Item { label, checked, enabled, bold, ok, destructive, .. } => {
                            if self.state.hover == Some(i) {
                                rt.FillRoundedRectangle(&rounded(r, 4.0 * s), if *destructive { &dest_hov } else { &hov });
                            }
                            let pen = if !*enabled {
                                &dis
                            } else if *destructive {
                                &dest
                            } else {
                                &fg
                            };
                            if *ok {
                                ui::check_mark(&rt, self.round.as_ref(), r.x + 16.0 * s, r.y + r.h / 2.0, 10.0 * s, 1.8 * s, &ok_b);
                            } else if *checked {
                                ui::check_mark(&rt, self.round.as_ref(), r.x + 16.0 * s, r.y + r.h / 2.0, 10.0 * s, 1.6 * s, pen);
                            }
                            let tr = R { x: r.x + 32.0 * s - 4.0 * s, w: r.w - 32.0 * s, ..*r };
                            ui::text(&rt, label, if *bold { &self.text_bold } else { &self.text }, &tr, pen);
                        }
                    }
                }
            }
            if rt.EndDraw(None, None).is_err() {
                self.rt = None; // device lost: made again next time
            }
        }
    }
}

unsafe extern "system" fn menu_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let at = || ((lp.0 & 0xFFFF) as i16 as f32, ((lp.0 >> 16) & 0xFFFF) as i16 as f32);
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            BeginPaint(h, &mut ps);
            with_inner(|m| m.paint());
            let _ = EndPaint(h, &ps);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEMOVE => {
            let (x, y) = at();
            with_inner(|m| {
                if m.state.mouse_move(x, y) {
                    m.redraw();
                }
            });
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: h,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut tme);
            LRESULT(0)
        }
        WM_MOUSELEAVE_ => {
            with_inner(|m| {
                if m.state.mouse_leave() {
                    m.redraw();
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP | WM_RBUTTONUP => {
            let (x, y) = at();
            with_inner(|m| {
                if let Some(id) = m.state.click(x, y) {
                    m.notify_select(id);
                }
            });
            LRESULT(0)
        }
        WM_KEYDOWN => {
            with_inner(|m| match m.state.key(wp.0 as u16) {
                Action::None => {}
                Action::Redraw => m.redraw(),
                Action::Close => m.hide_window(),
                Action::Select(id) => m.notify_select(id),
            });
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if wp.0 & 0xFFFF == 0 {
                let _ = PostMessageW(h, WM_CLOSE_MENU, WPARAM(0), LPARAM(0)); // out of the activation first
            }
            LRESULT(0)
        }
        WM_CLOSE_MENU => {
            with_inner(|m| m.close());
            LRESULT(0)
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

pub struct Menu {
    hwnd: HWND,
}

impl Menu {
    /// Creates the menu's hidden popup window; selections are posted to `owner` via [`WM_MENU_SELECT`].
    pub fn new(owner: HWND, s: f32) -> Option<Self> {
        static REGISTER: Once = Once::new();
        let class = wide(CLASS);
        unsafe {
            let inst = GetModuleHandleW(None).unwrap_or_default();
            REGISTER.call_once(|| {
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(menu_proc),
                    hInstance: inst.into(),
                    lpszClassName: pcw(&class),
                    hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                    ..Default::default()
                };
                RegisterClassW(&wc);
            });
            let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, pcw(&class), None, WS_POPUP, 0, 0, 0, 0, None, None, inst, None).ok()?;
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok()?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok()?;
            let text = ui::text_format(&dw, 13.0 * s, DWRITE_FONT_WEIGHT_NORMAL)?;
            let text_bold = ui::text_format(&dw, 13.0 * s, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
            let round = ui::round_stroke(&d2d);
            let theme = Theme::for_light(system::light_apps_theme());
            ui::style_window(hwnd, theme.border);
            MENU.with(|m| {
                *m.borrow_mut() = Some(Inner { hwnd, owner, s, theme, d2d, dw, rt: None, round, text, text_bold, state: Interaction::default() });
            });
            Some(Menu { hwnd })
        }
    }

    pub fn open(&self, entries: Vec<Entry>, x: i32, y: i32) {
        with_inner(|m| m.open(entries, x, y));
    }

    pub fn close(&self) {
        with_inner(|m| m.close());
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        MENU.with(|m| {
            *m.borrow_mut() = None;
        });
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tray() -> Vec<Entry> {
        vec![
            Entry::item(1, "Task View").bold(),
            Entry::Sep,
            Entry::item(2, "Hold a window").checked(true),
            Entry::item(5, "Starts with Windows (admin mode)").checked(true).enabled(false),
            Entry::Sep,
            Entry::item(8, "Exit"),
        ]
    }

    #[test]
    fn rows_stack_and_the_widest_label_fits() {
        let e = tray();
        let l = layout(&e, &[60.0, 0.0, 300.0, 250.0, 0.0, 30.0], 1.0);
        assert_eq!(l.rows.len(), 6);
        assert!(l.rows[1].h < l.rows[0].h, "a separator is thinner");
        assert_eq!(l.rows[2].y, l.rows[1].y + l.rows[1].h);
        assert!(l.w >= 300.0 + 32.0, "room for the check column and the widest label");
        assert!(l.h > l.rows[5].y + l.rows[5].h);
    }

    #[test]
    fn only_usable_items_are_hit_and_reached_by_keys() {
        let e = tray();
        let l = layout(&e, &[60.0; 6], 1.0);
        let mid = |r: &R| (r.x + 5.0, r.y + r.h / 2.0);
        let (x, y) = mid(&l.rows[0]);
        assert_eq!(hit(&l, &e, x, y), Some(0));
        let (x, y) = mid(&l.rows[1]);
        assert_eq!(hit(&l, &e, x, y), None, "separator");
        let (x, y) = mid(&l.rows[3]);
        assert_eq!(hit(&l, &e, x, y), None, "greyed");
        assert_eq!(next(&e, None, 1), Some(0));
        assert_eq!(next(&e, Some(2), 1), Some(5), "skips the greyed one and the separator");
        assert_eq!(next(&e, Some(5), 1), Some(0), "goes round");
        assert_eq!(next(&e, None, -1), Some(5));
    }

    #[test]
    fn opens_down_right_else_flips_to_stay_on_screen() {
        let work = RECT { left: 0, top: 48, right: 1920, bottom: 1080 };
        assert_eq!(place(240, 300, 1000, 60, work), (1000, 60), "taskbar at the top: below the cursor");
        assert_eq!(place(240, 300, 1900, 1000, work), (1660, 700), "bottom right: up and left");
    }

    #[test]
    fn full_menu_interaction_via_mouse_and_keyboard() {
        let mut m = Interaction::default();
        m.open(tray(), &[60.0; 6], 1.0);
        assert!(m.shown);

        // Hover over separator does nothing; hover over item 2 selects hover index 2
        let sep = m.layout.rows[1];
        assert!(!m.mouse_move(sep.x + 5.0, sep.y + sep.h / 2.0));
        let item2 = m.layout.rows[2];
        assert!(m.mouse_move(item2.x + 5.0, item2.y + item2.h / 2.0));
        assert_eq!(m.hover, Some(2));
        assert!(m.mouse_leave());
        assert_eq!(m.hover, None);

        // Arrow down to 0, then down to 2, then Enter picks id 2 and closes
        assert_eq!(m.key(0x28), Action::Redraw);
        assert_eq!(m.key(0x28), Action::Redraw);
        assert_eq!(m.key(0x0D), Action::Select(2));
        assert!(!m.shown);

        // Re-open, click disabled item does nothing, Esc closes
        m.open(tray(), &[60.0; 6], 1.0);
        let disabled = m.layout.rows[3];
        assert_eq!(m.click(disabled.x + 5.0, disabled.y + disabled.h / 2.0), None);
        assert!(m.shown);
        assert_eq!(m.key(0x1B), Action::Close);
        assert!(!m.shown);
    }
}
