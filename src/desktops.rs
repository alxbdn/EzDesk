//! Everything EzDesk asks of Windows' virtual desktops, including adapter selection, child-process
//! probing, and shared animated slide shortcuts.
//!
//! Callers never call the DLL, `winvd`, or Windows' shortcuts themselves: they ask this module,
//! which picks the adapter that works on this Windows build. Desktops count from 0 here; the user
//! sees them from 1.

use crate::hold::Hwnd;
use crate::native::{self, NativeAdapter};
use crate::vda::VdaAdapter;
use crate::win;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::time::Duration;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_D, VK_LCONTROL, VK_LEFT, VK_LWIN, VK_RIGHT};

pub trait Adapter {
    /// The adapter crashed on this Windows build, or isn't there: everything is a no-op.
    fn broken(&self) -> bool;
    /// Pin, unpin: not in every build of the DLL.
    fn can_pin(&self) -> bool;
    /// -1 when Windows doesn't answer.
    fn count(&self) -> i32;
    fn current(&self) -> i32;
    /// None when it has no name of its own (or the build can't tell).
    fn name(&self, i: i32) -> Option<String>;
    fn move_window(&self, hwnd: Hwnd, i: i32);
    fn pin(&self, hwnd: Hwnd) -> bool;
    fn unpin(&self, hwnd: Hwnd);
    fn slide_left(&self) {
        win::press(&[VK_LCONTROL, VK_LWIN, VK_LEFT]);
    }
    fn slide_right(&self) {
        win::press(&[VK_LCONTROL, VK_LWIN, VK_RIGHT]);
    }
    /// Makes a desktop at the end and slides there.
    fn slide_new(&self) {
        win::press(&[VK_LCONTROL, VK_LWIN, VK_D]);
    }
    /// Straight to desktop i, no slide.
    fn go_to(&self, i: i32);
    /// Windows posts msg to hwnd on every switch.
    fn listen(&self, hwnd: Hwnd, msg: u32);
}

/// Either adapter, picked at start-up by Windows build.
impl Adapter for Box<dyn Adapter> {
    fn broken(&self) -> bool { (**self).broken() }
    fn can_pin(&self) -> bool { (**self).can_pin() }
    fn count(&self) -> i32 { (**self).count() }
    fn current(&self) -> i32 { (**self).current() }
    fn name(&self, i: i32) -> Option<String> { (**self).name(i) }
    fn move_window(&self, hwnd: Hwnd, i: i32) { (**self).move_window(hwnd, i) }
    fn pin(&self, hwnd: Hwnd) -> bool { (**self).pin(hwnd) }
    fn unpin(&self, hwnd: Hwnd) { (**self).unpin(hwnd) }
    fn slide_left(&self) { (**self).slide_left() }
    fn slide_right(&self) { (**self).slide_right() }
    fn slide_new(&self) { (**self).slide_new() }
    fn go_to(&self, i: i32) { (**self).go_to(i) }
    fn listen(&self, hwnd: Hwnd, msg: u32) { (**self).listen(hwnd, msg) }
}

pub struct Desktops<A: Adapter> {
    #[cfg(test)]
    pub(crate) a: A,
    #[cfg(not(test))]
    a: A,
}

impl<A: Adapter> Desktops<A> {
    pub fn new(adapter: A) -> Self {
        Desktops { a: adapter }
    }

    /// A window can be taken along a switch.
    pub fn can_carry(&self) -> bool {
        !self.a.broken() && self.a.can_pin()
    }

    pub fn broken(&self) -> bool {
        self.a.broken()
    }

    pub fn count(&self) -> i32 {
        self.a.count()
    }

    pub fn current(&self) -> i32 {
        self.a.current()
    }

    /// Its own name, if it has one.
    pub fn name(&self, i: i32) -> Option<String> {
        self.a.name(i).filter(|n| !n.is_empty())
    }

    pub fn listen(&self, hwnd: Hwnd, msg: u32) {
        self.a.listen(hwnd, msg)
    }

    /// On every desktop, so it comes along through a switch; true if it worked.
    pub fn pin(&self, hwnd: Hwnd) -> bool {
        self.can_carry() && self.a.pin(hwnd)
    }

    /// A window let go after it was carried: it stays on the desktop you're on. Moved there first,
    /// then unpinned, so it never vanishes in between.
    pub fn drop_here(&self, hwnd: Hwnd, carried: bool) {
        if !carried {
            return;
        }
        let cur = self.current();
        if cur >= 0 {
            self.a.move_window(hwnd, cur);
        }
        self.a.unpin(hwnd);
    }

    /// Straight to desktop i, if there's one.
    pub fn go_to(&self, i: i32) {
        if i >= 0 && i < self.count() {
            self.a.go_to(i);
        }
    }

    /// One desktop left (side -1) or right (+1), with Windows' own slide. or_new: past the last
    /// one, make a new one and go there. Returns true if it switched.
    pub fn slide(&self, side: i32, or_new: bool) -> bool {
        let (cur, count) = (self.current(), self.count());
        if cur < 0 || count <= 0 {
            return false;
        }
        let i = cur + side;
        if i >= 0 && i < count {
            if side < 0 { self.a.slide_left() } else { self.a.slide_right() }
            return true;
        }
        if or_new && side > 0 {
            self.a.slide_new();
            return true;
        }
        false
    }
}

// ---------------------------------------------------------------------
//  Bootstrap & child-process probing
// ---------------------------------------------------------------------

pub enum BootResult {
    Ready { desktops: Desktops<Box<dyn Adapter>>, label: &'static str, warning: Option<String> },
    Fatal(String),
}

trait Loader {
    fn probe(&self, what: &str) -> bool;
    fn native(&self) -> Box<dyn Adapter>;
    fn load_dll(&self, build: u32) -> Result<Box<dyn Adapter>, String>;
    fn broken(&self) -> Box<dyn Adapter>;
}

struct SystemLoader;

impl Loader for SystemLoader {
    fn probe(&self, what: &str) -> bool {
        probe_ok(what)
    }
    fn native(&self) -> Box<dyn Adapter> {
        Box::new(NativeAdapter::new())
    }
    fn load_dll(&self, build: u32) -> Result<Box<dyn Adapter>, String> {
        VdaAdapter::load(build).map(|a| Box::new(a) as Box<dyn Adapter>)
    }
    fn broken(&self) -> Box<dyn Adapter> {
        Box::new(VdaAdapter::broken())
    }
}

/// Runs in the child process (`--probe native` or `--probe dll`). Exit code 0 = safe to use.
pub fn probe(build: u32, what: &str) -> i32 {
    if what == "native" {
        return if NativeAdapter::new().count() > 0 { 0 } else { 3 };
    }
    match VdaAdapter::load(build) {
        Ok(a) => {
            let _ = (a.count(), a.current());
            0
        }
        Err(_) => 2,
    }
}

fn probe_ok(what: &str) -> bool {
    let Ok(exe) = std::env::current_exe() else { return true };
    let Ok(mut child) = Command::new(exe).args(["--probe", what]).creation_flags(0x0800_0000).spawn() else { return true }; // CREATE_NO_WINDOW
    for _ in 0..100 {
        if let Ok(Some(status)) = child.try_wait() {
            return status.code() == Some(0);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill(); // hung for 5 s: Windows isn't ready, not a crash; the DLL is tried anyway
    what == "dll"
}

/// Picks the best adapter for this Windows build: native `winvd` on 24H2+, else the DLL, falling
/// back cleanly to a no-op adapter with a user warning if the DLL crashes during probing.
fn select(build: u32, loader: &dyn Loader) -> BootResult {
    if build >= native::MIN_BUILD && loader.probe("native") {
        return BootResult::Ready { desktops: Desktops::new(loader.native()), label: "desktops: compiled in (winvd)", warning: None };
    }
    match loader.load_dll(build) {
        Ok(a) if loader.probe("dll") => BootResult::Ready { desktops: Desktops::new(a), label: "desktops: DLL", warning: None },
        Ok(_) => BootResult::Ready {
            desktops: Desktops::new(loader.broken()),
            label: "desktops: DLL",
            warning: Some(format!(
                "The virtual-desktop library doesn't work on this Windows version (build {build}).\nMoving windows between desktops is off. See Help in this icon's menu."
            )),
        },
        Err(_) if build >= native::MIN_BUILD => {
            BootResult::Ready { desktops: Desktops::new(loader.native()), label: "desktops: compiled in (winvd)", warning: None }
        }
        Err(why) => BootResult::Fatal(why),
    }
}

pub fn bootstrap(build: u32) -> BootResult {
    select(build, &SystemLoader)
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// Desktops in memory; every call written to `log`, so a test can check what was done, and in
    /// what order. Switches happen at once.
    pub struct FakeDesktops {
        pub n: RefCell<i32>,
        pub cur: RefCell<i32>,
        pub pinned: RefCell<HashMap<Hwnd, bool>>,
        pub names: HashMap<i32, String>,
        pub log: RefCell<Vec<String>>,
        pub can_pin: bool,
    }

    impl FakeDesktops {
        pub fn new(n: i32, cur: i32) -> Self {
            FakeDesktops {
                n: RefCell::new(n),
                cur: RefCell::new(cur),
                pinned: RefCell::new(HashMap::new()),
                names: HashMap::new(),
                log: RefCell::new(vec![]),
                can_pin: true,
            }
        }
        pub fn says(&self) -> String {
            self.log.borrow().join(", ")
        }
    }

    impl Adapter for FakeDesktops {
        fn broken(&self) -> bool { false }
        fn can_pin(&self) -> bool { self.can_pin }
        fn count(&self) -> i32 { *self.n.borrow() }
        fn current(&self) -> i32 { *self.cur.borrow() }
        fn name(&self, i: i32) -> Option<String> { self.names.get(&i).cloned() }
        fn move_window(&self, hwnd: Hwnd, i: i32) { self.log.borrow_mut().push(format!("move {hwnd} {i}")) }
        fn pin(&self, hwnd: Hwnd) -> bool {
            self.log.borrow_mut().push(format!("pin {hwnd}"));
            self.pinned.borrow_mut().insert(hwnd, true);
            true
        }
        fn unpin(&self, hwnd: Hwnd) {
            self.log.borrow_mut().push(format!("unpin {hwnd}"));
            self.pinned.borrow_mut().remove(&hwnd);
        }
        fn slide_left(&self) { self.log.borrow_mut().push("left".into()); *self.cur.borrow_mut() -= 1 }
        fn slide_right(&self) { self.log.borrow_mut().push("right".into()); *self.cur.borrow_mut() += 1 }
        fn slide_new(&self) {
            self.log.borrow_mut().push("new".into());
            *self.n.borrow_mut() += 1;
            *self.cur.borrow_mut() = *self.n.borrow() - 1;
        }
        fn go_to(&self, i: i32) {
            self.log.borrow_mut().push(format!("goto {i}"));
            *self.cur.borrow_mut() = i;
        }
        fn listen(&self, _: Hwnd, _: u32) {}
    }
}

#[cfg(test)]
mod tests {
    use super::fake::FakeDesktops;
    use super::*;

    #[test]
    fn drop_moves_first_then_unpins() {
        let d = Desktops::new(FakeDesktops::new(3, 1));
        d.drop_here(5, true);
        assert_eq!(d.a.says(), "move 5 1, unpin 5");
    }

    #[test]
    fn drop_not_carried_does_nothing() {
        let d = Desktops::new(FakeDesktops::new(3, 1));
        d.drop_here(5, false);
        assert_eq!(d.a.says(), "");
    }

    #[test]
    fn slide_stays_inside_and_makes_a_new_one_only_when_asked() {
        let d = Desktops::new(FakeDesktops::new(3, 0));
        assert!(!d.slide(-1, false), "left of desktop 1");
        *d.a.cur.borrow_mut() = 2;
        assert!(!d.slide(1, false), "right of the last");
        assert!(d.slide(1, true));
        assert_eq!((d.count(), d.current()), (4, 3));
        assert_eq!(d.a.says(), "new");
        assert!(d.slide(-1, false));
        assert_eq!(d.current(), 2);
    }

    #[test]
    fn go_to_only_existing_desktops() {
        let d = Desktops::new(FakeDesktops::new(3, 0));
        d.go_to(2);
        d.go_to(3);
        d.go_to(-1);
        assert_eq!(d.a.says(), "goto 2");
    }

    #[test]
    fn names() {
        let mut f = FakeDesktops::new(3, 0);
        f.names.insert(1, "Mail".into());
        f.names.insert(2, String::new());
        let d = Desktops::new(f);
        assert_eq!(d.name(1).as_deref(), Some("Mail"));
        assert_eq!(d.name(2), None, "an empty name is no name");
        assert_eq!(d.name(0), None);
    }

    #[test]
    fn no_pin_no_carry() {
        let mut f = FakeDesktops::new(3, 0);
        f.can_pin = false;
        let d = Desktops::new(f);
        assert!(!d.can_carry());
        assert!(!d.pin(5));
        assert_eq!(d.a.says(), "");
    }

    struct FakeLoader {
        native_ok: bool,
        dll_ok: bool,
        dll_present: bool,
    }

    struct BrokenFake;
    impl Adapter for BrokenFake {
        fn broken(&self) -> bool { true }
        fn can_pin(&self) -> bool { false }
        fn count(&self) -> i32 { -1 }
        fn current(&self) -> i32 { -1 }
        fn name(&self, _: i32) -> Option<String> { None }
        fn move_window(&self, _: Hwnd, _: i32) {}
        fn pin(&self, _: Hwnd) -> bool { false }
        fn unpin(&self, _: Hwnd) {}
        fn slide_left(&self) {}
        fn slide_right(&self) {}
        fn slide_new(&self) {}
        fn go_to(&self, _: i32) {}
        fn listen(&self, _: Hwnd, _: u32) {}
    }

    impl Loader for FakeLoader {
        fn probe(&self, what: &str) -> bool {
            if what == "native" { self.native_ok } else { self.dll_ok }
        }
        fn native(&self) -> Box<dyn Adapter> { Box::new(FakeDesktops::new(2, 0)) }
        fn load_dll(&self, _: u32) -> Result<Box<dyn Adapter>, String> {
            if self.dll_present { Ok(Box::new(FakeDesktops::new(3, 0))) } else { Err("missing dll".into()) }
        }
        fn broken(&self) -> Box<dyn Adapter> { Box::new(BrokenFake) }
    }

    #[test]
    fn bootstrap_picks_native_on_24h2_when_probe_passes() {
        let loader = FakeLoader { native_ok: true, dll_ok: true, dll_present: true };
        match select(native::MIN_BUILD, &loader) {
            BootResult::Ready { desktops, label, warning } => {
                assert_eq!(label, "desktops: compiled in (winvd)");
                assert_eq!(desktops.count(), 2);
                assert!(warning.is_none());
            }
            BootResult::Fatal(e) => panic!("unexpected fatal: {e}"),
        }
    }

    #[test]
    fn bootstrap_uses_dll_on_older_windows_and_warns_when_dll_crashes() {
        let ok_loader = FakeLoader { native_ok: true, dll_ok: true, dll_present: true };
        match select(22631, &ok_loader) {
            BootResult::Ready { desktops, label, warning } => {
                assert_eq!(label, "desktops: DLL");
                assert_eq!(desktops.count(), 3);
                assert!(warning.is_none());
            }
            BootResult::Fatal(e) => panic!("unexpected fatal: {e}"),
        }
        let crash_loader = FakeLoader { native_ok: false, dll_ok: false, dll_present: true };
        match select(22631, &crash_loader) {
            BootResult::Ready { desktops, warning, .. } => {
                assert!(desktops.broken());
                assert!(warning.is_some_and(|w| w.contains("22631")));
            }
            BootResult::Fatal(e) => panic!("unexpected fatal: {e}"),
        }
    }

    #[test]
    fn bootstrap_falls_back_to_native_on_24h2_without_dll_and_fails_on_win10_without_dll() {
        let no_dll_24h2 = FakeLoader { native_ok: false, dll_ok: false, dll_present: false };
        match select(native::MIN_BUILD, &no_dll_24h2) {
            BootResult::Ready { desktops, label, warning } => {
                assert_eq!(label, "desktops: compiled in (winvd)");
                assert!(!desktops.broken());
                assert!(warning.is_none());
            }
            BootResult::Fatal(e) => panic!("unexpected fatal: {e}"),
        }
        let no_dll_win10 = FakeLoader { native_ok: false, dll_ok: false, dll_present: false };
        match select(19045, &no_dll_win10) {
            BootResult::Fatal(e) => assert_eq!(e, "missing dll"),
            BootResult::Ready { .. } => panic!("expected fatal when DLL is missing on Win10"),
        }
    }
}
