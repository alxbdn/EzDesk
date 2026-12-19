//! A guide in Windows' Settings: when EzDesk opens a Settings page for one of Windows' own options,
//! it finds that option, opens its section if it's folded, scrolls to it, and lights it up with
//! EzDesk's flowing light. As soon as the option is set the right way, a check appears beside it
//! in the same light, and it all fades.
//!
//! The lifecycle state machine ([`CoachCore`]) sits behind the [`SettingsUi`] seam so every stage
//! (find, expand/collapse walk, focus hide, completion fade, timeout) is tested headlessly with a
//! fake Settings adapter, while [`WinSettingsUi`] handles COM UI Automation, registry, and Direct2D.

use crate::layered::Layered;
use crate::ui::{self, R};
use crate::win;
use windows::core::Interface;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::System::Com::{CoCreateInstance, CoIncrementMTAUsage, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Accessibility::*;

/// The option to light up.
#[derive(Debug, Clone, PartialEq)]
pub enum Spot {
    /// Multitasking › Desktops › "On the taskbar, show all the open windows".
    TaskbarFilter,
    /// Taskbar › Other system tray icons › EzDesk's own switch; its key under NotifyIconSettings.
    TrayIcon(String),
}

impl Spot {
    /// Its UI Automation id in Settings.
    pub fn id(&self) -> String {
        match self {
            Spot::TaskbarFilter => "SystemSettings_VirtualDesktops_TaskbarFilter_ComboBox".into(),
            Spot::TrayIcon(key) => format!("SystemSettings_DesktopTaskbar_SystemTrayAppListItem{key}_ToggleSwitch"),
        }
    }
}

/// How much is left of the light, `ms` after the option was set: all of it for a moment, then fading.
pub fn fade(ms: u64) -> f32 {
    const HOLD: u64 = 1400;
    const OUT: u64 = 600;
    if ms <= HOLD {
        1.0
    } else {
        (1.0 - (ms - HOLD) as f32 / OUT as f32).max(0.0)
    }
}

const GIVE_UP_MS: u64 = 8000; // Settings never showed the option
const LIFE_MS: u64 = 90_000; // lit for at most this long
const POLL_MS: u64 = 250; // asking Settings takes a few ms: 4 times a second

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Found {
    NotSettings,
    Missing,
    Visible,
}

trait SettingsUi {
    fn window_alive(&self) -> bool;
    fn window_in_front(&self) -> bool;
    fn option_done(&self, spot: &Spot) -> bool;
    fn locate(&mut self, spot: &Spot) -> Found;
    fn collapse_opened(&mut self);
    fn expand_next(&mut self, index: usize);
    fn target_row(&self, scale: f32) -> Option<RECT>;
    fn draw(&mut self, row: RECT, alpha: f32, check: bool, now: u64);
    fn hide_overlay(&mut self);
    fn close_overlay(&mut self);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Find { i: usize },
    Lit,
    Set { at: u64 },
}

struct CoachCore<U: SettingsUi> {
    spot: Spot,
    stage: Stage,
    started: u64,
    asked: u64,
    row: Option<RECT>,
    s: f32,
    ui: U,
}

impl<U: SettingsUi> CoachCore<U> {
    fn new(spot: Spot, s: f32, now: u64, ui: U) -> Self {
        CoachCore { spot, stage: Stage::Find { i: 0 }, started: now, asked: 0, row: None, s, ui }
    }

    /// Advances the guide one frame. Returns `false` once it's over (overlay closed).
    fn tick(&mut self, now: u64) -> bool {
        let age = now.saturating_sub(self.started);
        if age > LIFE_MS || !self.ui.window_alive() {
            return self.end();
        }
        let ask = self.asked == 0 || now.saturating_sub(self.asked) >= POLL_MS;
        match self.stage {
            Stage::Find { i } => {
                if age > GIVE_UP_MS {
                    return self.end();
                }
                if ask {
                    self.asked = now;
                    match self.ui.locate(&self.spot) {
                        Found::NotSettings => {}
                        Found::Visible => {
                            self.stage = if self.ui.option_done(&self.spot) { Stage::Set { at: now } } else { Stage::Lit };
                            self.row = self.ui.target_row(self.s);
                        }
                        Found::Missing => {
                            self.ui.collapse_opened();
                            self.ui.expand_next(i);
                            self.stage = Stage::Find { i: i + 1 };
                        }
                    }
                }
            }
            Stage::Lit => {
                if ask {
                    self.asked = now;
                    self.row = self.ui.target_row(self.s);
                    if self.ui.option_done(&self.spot) {
                        self.stage = Stage::Set { at: now };
                    }
                }
            }
            Stage::Set { at } => {
                if fade(now.saturating_sub(at)) <= 0.0 {
                    return self.end();
                }
                if ask {
                    self.asked = now;
                    self.row = self.ui.target_row(self.s);
                }
            }
        }
        if let Some(row) = self.row.filter(|_| self.ui.window_in_front()) {
            let (alpha, check) = match self.stage {
                Stage::Set { at } => (fade(now.saturating_sub(at)), true),
                _ => (1.0, false),
            };
            self.ui.draw(row, alpha, check, now);
        } else {
            self.ui.hide_overlay();
        }
        true
    }

    fn end(&mut self) -> bool {
        self.ui.close_overlay();
        false
    }
}

// ---------------------------------------------------------------------
//  Production adapter: COM UI Automation + Registry + Direct2D overlay
// ---------------------------------------------------------------------

struct WinSettingsUi {
    auto: IUIAutomation,
    walker: IUIAutomationTreeWalker,
    cache: IUIAutomationCacheRequest,
    all: IUIAutomationCondition,
    frame: Option<(HWND, IUIAutomationElement)>,
    target: Option<IUIAutomationElement>,
    opened: Option<IUIAutomationElement>,
    s: f32,
    d2d: ID2D1Factory,
    rt: Option<ID2D1DCRenderTarget>,
    stops: Option<ID2D1GradientStopCollection>,
    win: Option<Layered>,
}

impl WinSettingsUi {
    fn new(s: f32) -> Option<Self> {
        unsafe {
            let _ = CoIncrementMTAUsage();
            let auto: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
            let cache = auto.CreateCacheRequest().ok()?;
            cache.AddProperty(UIA_AutomationIdPropertyId).ok()?;
            cache.AddProperty(UIA_ClassNamePropertyId).ok()?;
            Some(WinSettingsUi {
                walker: auto.ControlViewWalker().ok()?,
                all: auto.CreateTrueCondition().ok()?,
                cache,
                auto,
                frame: None,
                target: None,
                opened: None,
                s,
                d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok()?,
                rt: None,
                stops: None,
                win: None,
            })
        }
    }

    fn settings_frame(&self) -> Option<(HWND, IUIAutomationElement)> {
        let h = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
        if win::class_name(h) != "ApplicationFrameWindow" {
            return None;
        }
        let e = unsafe { self.auto.ElementFromHandle(h) }.ok()?;
        Some((h, e))
    }

    fn elements(&self, root: &IUIAutomationElement) -> Vec<(IUIAutomationElement, String, String)> {
        let mut out = vec![];
        unsafe {
            let Ok(arr) = root.FindAllBuildCache(TreeScope_Descendants, &self.all, &self.cache) else { return out };
            for i in 0..arr.Length().unwrap_or(0) {
                if let Ok(e) = arr.GetElement(i) {
                    let id = e.CachedAutomationId().map(|b| b.to_string()).unwrap_or_default();
                    let class = e.CachedClassName().map(|b| b.to_string()).unwrap_or_default();
                    out.push((e, id, class));
                }
            }
        }
        out
    }
}

impl SettingsUi for WinSettingsUi {
    fn window_alive(&self) -> bool {
        match &self.frame {
            Some((h, _)) => unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindow(*h) }.as_bool(),
            None => true,
        }
    }

    fn window_in_front(&self) -> bool {
        self.frame.as_ref().is_some_and(|(h, _)| unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() } == *h)
    }

    fn option_done(&self, spot: &Spot) -> bool {
        match spot {
            Spot::TaskbarFilter => crate::system::taskbar_all_desktops(),
            Spot::TrayIcon(key) => crate::system::tray_key_promoted(key),
        }
    }

    fn locate(&mut self, spot: &Spot) -> Found {
        if self.frame.is_none() {
            self.frame = self.settings_frame();
        }
        let Some((_, root)) = self.frame.clone() else { return Found::NotSettings };
        let els = self.elements(&root);
        if !els.iter().any(|(_, id, _)| id.starts_with("SystemSettings_")) {
            self.frame = None; // not Settings, or not loaded yet
            return Found::NotSettings;
        }
        let want = spot.id();
        if let Some((t, _, _)) = els.iter().find(|(_, id, _)| *id == want) {
            unsafe {
                if let Ok(sc) = t.GetCurrentPatternAs::<IUIAutomationScrollItemPattern>(UIA_ScrollItemPatternId) {
                    let _ = sc.ScrollIntoView();
                }
            }
            self.target = Some(t.clone());
            return Found::Visible;
        }
        Found::Missing
    }

    fn collapse_opened(&mut self) {
        if let Some(prev) = self.opened.take() {
            unsafe {
                if let Ok(ec) = prev.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId) {
                    let _ = ec.Collapse();
                }
            }
        }
    }

    fn expand_next(&mut self, index: usize) {
        let Some((_, root)) = self.frame.clone() else { return };
        let els = self.elements(&root);
        unsafe {
            let folded: Vec<&IUIAutomationElement> = els
                .iter()
                .filter(|(_, _, class)| class == "ExpanderToggleButton")
                .map(|(e, _, _)| e)
                .filter(|e| {
                    e.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId)
                        .and_then(|ec| ec.CurrentExpandCollapseState())
                        .map(|st| st == ExpandCollapseState_Collapsed)
                        .unwrap_or(false)
                })
                .collect();
            if let Some(e) = folded.get(index) {
                if let Ok(ec) = e.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId) {
                    let _ = ec.Expand();
                    self.opened = Some((*e).clone());
                }
            }
        }
    }

    fn target_row(&self, scale: f32) -> Option<RECT> {
        let t = self.target.as_ref()?;
        unsafe {
            let r = t.CurrentBoundingRectangle().ok()?;
            if r.right <= r.left {
                return None; // scrolled away, or Settings minimized
            }
            let mut left = r.left;
            let mut e = self.walker.GetParentElement(t).ok();
            for _ in 0..3 {
                let Some(p) = e else { break };
                if let Ok(pr) = p.CurrentBoundingRectangle() {
                    if pr.left < r.left && pr.right >= r.right && (pr.right - pr.left) as f32 > (r.right - r.left) as f32 * 1.5 {
                        left = pr.left;
                        break;
                    }
                }
                e = self.walker.GetParentElement(&p).ok();
            }
            let pad = (10.0 * scale) as i32;
            Some(RECT { left: left + pad / 2, top: r.top - pad, right: r.right + pad, bottom: r.bottom + pad })
        }
    }

    fn draw(&mut self, row: RECT, alpha: f32, check: bool, now: u64) {
        let s = self.s;
        let m = (28.0 * s) as i32; // room for the glow and the badge
        let (w, h) = ((row.right - row.left + 2 * m) as usize, (row.bottom - row.top + 2 * m) as usize);
        if self.win.as_ref().map(|l| (l.w, l.h)) != Some((w, h)) {
            if let Some(old) = self.win.as_mut() {
                old.destroy();
            }
            self.win = Some(Layered::new(w, h));
            self.rt = None;
        }
        let win = self.win.as_mut().unwrap();
        if self.rt.is_none() {
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            self.rt = unsafe { self.d2d.CreateDCRenderTarget(&props) }.ok();
            self.stops = self.rt.as_ref().and_then(|rt| rt.cast::<ID2D1RenderTarget>().ok()).and_then(|rt| ui::glow_stops(&rt));
        }
        let Some(rt) = self.rt.clone() else { return };
        let inner = R { x: m as f32, y: m as f32, w: (row.right - row.left) as f32, h: (row.bottom - row.top) as f32 };
        unsafe {
            if rt.BindDC(win.dc(), &RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 }).is_err() {
                return;
            }
            rt.BeginDraw();
            rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            if let (Some(st), Ok(base)) = (&self.stops, rt.cast::<ID2D1RenderTarget>()) {
                ui::aura(&base, st, &inner, 8.0 * s, 10, s);
                if check {
                    ui::glow_check(&base, st, inner.x + inner.w + 4.0 * s, inner.y + inner.h / 2.0, 18.0 * s, s);
                }
            }
            let _ = rt.EndDraw(None, None);
        }
        win.put(row.left - m, row.top - m, (255.0 * alpha) as u8);
        if !win.visible || now.saturating_sub(win.raised_at) > 500 {
            win.raise(now); // over Settings
        }
    }

    fn hide_overlay(&mut self) {
        if let Some(w) = self.win.as_mut() {
            if w.visible {
                w.hide();
            }
        }
    }

    fn close_overlay(&mut self) {
        if let Some(w) = self.win.as_mut() {
            w.destroy();
        }
        self.win = None;
    }
}

pub struct Coach(CoachCore<WinSettingsUi>);

impl Coach {
    pub fn new(spot: Spot, s: f32) -> Option<Self> {
        let ui = WinSettingsUi::new(s)?;
        Some(Coach(CoachCore::new(spot, s, win::now(), ui)))
    }

    /// Every 16 ms. False once it's over (the light is gone).
    pub fn tick(&mut self) -> bool {
        self.0.tick(win::now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeUi {
        alive: bool,
        in_front: bool,
        done: bool,
        found_at_expander: Option<usize>,
        loaded: bool,
        expanded: Vec<usize>,
        collapsed: usize,
        draws: Vec<(f32, bool)>,
        hides: usize,
        closed: bool,
    }

    impl FakeUi {
        fn new() -> Self {
            FakeUi {
                alive: true,
                in_front: true,
                done: false,
                found_at_expander: None,
                loaded: true,
                expanded: vec![],
                collapsed: 0,
                draws: vec![],
                hides: 0,
                closed: false,
            }
        }
    }

    impl SettingsUi for FakeUi {
        fn window_alive(&self) -> bool { self.alive }
        fn window_in_front(&self) -> bool { self.in_front }
        fn option_done(&self, _: &Spot) -> bool { self.done }
        fn locate(&mut self, _: &Spot) -> Found {
            if !self.loaded {
                return Found::NotSettings;
            }
            match self.found_at_expander {
                None => Found::Missing,
                Some(idx) if self.expanded.last() == Some(&idx) || idx == usize::MAX => Found::Visible,
                Some(_) => Found::Missing,
            }
        }
        fn collapse_opened(&mut self) {
            if !self.expanded.is_empty() {
                self.collapsed += 1;
            }
        }
        fn expand_next(&mut self, index: usize) {
            self.expanded.push(index);
        }
        fn target_row(&self, _: f32) -> Option<RECT> {
            Some(RECT { left: 100, top: 200, right: 500, bottom: 260 })
        }
        fn draw(&mut self, _: RECT, alpha: f32, check: bool, _: u64) {
            self.draws.push((alpha, check));
        }
        fn hide_overlay(&mut self) { self.hides += 1; }
        fn close_overlay(&mut self) { self.closed = true; }
    }

    #[test]
    fn ids_settings_shows() {
        assert_eq!(Spot::TaskbarFilter.id(), "SystemSettings_VirtualDesktops_TaskbarFilter_ComboBox");
        assert_eq!(Spot::TrayIcon("3666125188473074216".into()).id(), "SystemSettings_DesktopTaskbar_SystemTrayAppListItem3666125188473074216_ToggleSwitch");
    }

    #[test]
    fn the_check_holds_then_fades() {
        assert_eq!(fade(0), 1.0);
        assert_eq!(fade(1400), 1.0);
        assert!((fade(1700) - 0.5).abs() < 1e-6);
        assert_eq!(fade(2000), 0.0);
        assert_eq!(fade(9999), 0.0);
    }

    #[test]
    fn walks_expanders_lights_target_then_fades_when_done() {
        let mut ui = FakeUi::new();
        ui.loaded = false;
        ui.found_at_expander = Some(1);
        let mut c = CoachCore::new(Spot::TaskbarFilter, 1.0, 1000, ui);

        assert!(c.tick(1016)); // not loaded yet
        assert!(c.ui.expanded.is_empty());

        c.ui.loaded = true;
        assert!(c.tick(1300)); // tries expander 0
        assert_eq!(c.ui.expanded, vec![0]);

        assert!(c.tick(1600)); // collapses 0, opens 1
        assert_eq!(c.ui.collapsed, 1);
        assert_eq!(c.ui.expanded, vec![0, 1]);

        assert!(c.tick(1900)); // finds target -> Stage::Lit
        assert_eq!(c.stage, Stage::Lit);
        assert_eq!(c.ui.draws.last(), Some(&(1.0, false)));

        // Focus lost hides overlay without ending the guide
        c.ui.in_front = false;
        assert!(c.tick(2000));
        assert!(c.ui.hides >= 1 && !c.ui.closed);

        // Focus returns & user toggles setting -> Stage::Set, draws check, fades out after 2000 ms
        c.ui.in_front = true;
        c.ui.done = true;
        assert!(c.tick(2200));
        assert_eq!(c.stage, Stage::Set { at: 2200 });
        assert_eq!(c.ui.draws.last(), Some(&(1.0, true)));

        assert!(c.tick(3900)); // 1700 ms in -> 0.5 fade
        assert!((c.ui.draws.last().unwrap().0 - 0.5).abs() < 1e-5);
        assert!(!c.tick(4200)); // 2000 ms in -> done & closed
        assert!(c.ui.closed);
    }

    #[test]
    fn short_circuits_to_set_when_already_enabled_and_gives_up_on_timeout_or_close() {
        let mut ui = FakeUi::new();
        ui.found_at_expander = Some(usize::MAX);
        ui.done = true;
        let mut c = CoachCore::new(Spot::TaskbarFilter, 1.0, 0, ui);
        assert!(c.tick(16));
        assert_eq!(c.stage, Stage::Set { at: 16 });
        c.ui.alive = false;
        assert!(!c.tick(32));
        assert!(c.ui.closed);

        let mut never = CoachCore::new(Spot::TaskbarFilter, 1.0, 0, FakeUi::new());
        assert!(!never.tick(GIVE_UP_MS + 1));
        assert!(never.ui.closed);
    }
}
