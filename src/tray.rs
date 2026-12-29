//! The tray icon: the current desktop's number (drawn live by `badge`, the exe's own logo until
//! then), its tooltip, and notifications that do something when clicked.

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HINSTANCE, HWND};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_NOSOUND, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NIM_SETVERSION, NOTIFYICONDATAW, NOTIFYICON_VERSION_4, NOTIFY_ICON_DATA_FLAGS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, GetSystemMetrics, LoadIconW, LoadImageW, HICON, IDI_APPLICATION, IMAGE_ICON,
    LR_DEFAULTCOLOR, SM_CXSMICON, WM_APP,
};

/// Resource id of the app icon that `.github/scripts/build.rs` embeds in EzDesk.exe.
const APP_ICON_ID: usize = 1;

/// Windows tells the main window about clicks on the icon with this message.
pub const WM_TRAY: u32 = WM_APP + 1;
pub const ID: u32 = 1;
/// lParam's low word of WM_TRAY when a notification was clicked / closed or gone without a click.
pub const BALLOON_CLICK: u32 = 0x405;
pub const BALLOON_GONE: u32 = 0x404;

pub struct Tray {
    hwnd: HWND,
    icon: HICON,
    own_icon: bool,
    tip: String,
}

fn tip_flags(flags: NOTIFY_ICON_DATA_FLAGS) -> NOTIFY_ICON_DATA_FLAGS {
    if flags & NIF_TIP == NIF_TIP { flags | NIF_SHOWTIP } else { flags }
}

fn copy(dst: &mut [u16], s: &str) {
    let room = dst.len() - 1;
    for (d, c) in dst.iter_mut().zip(s.encode_utf16().take(room).chain(Some(0))) {
        *d = c;
    }
}

/// The exe's embedded logo at the tray's icon size, or None in a build without resources.
fn app_icon() -> Option<HICON> {
    let sz = unsafe { GetSystemMetrics(SM_CXSMICON) };
    let module = unsafe { GetModuleHandleW(None) }.ok()?;
    let id = PCWSTR(APP_ICON_ID as *const u16);
    unsafe { LoadImageW(HINSTANCE(module.0), id, IMAGE_ICON, sz, sz, LR_DEFAULTCOLOR) }.ok().map(|h| HICON(h.0))
}

impl Tray {
    /// Starts with the exe's logo; `badge` replaces it with the desktop number.
    pub fn new(hwnd: HWND) -> Self {
        let (icon, own_icon) = match app_icon() {
            Some(h) => (h, true),
            None => (unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap_or_default(), false),
        };
        Tray { hwnd, icon, own_icon, tip: String::new() }
    }

    fn data(&self, flags: NOTIFY_ICON_DATA_FLAGS) -> NOTIFYICONDATAW {
        let mut d = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: ID,
            uFlags: tip_flags(flags),
            uCallbackMessage: WM_TRAY,
            hIcon: self.icon,
            ..Default::default()
        };
        copy(&mut d.szTip, &self.tip);
        d
    }

    /// Puts it in the tray (again after Explorer restarts), speaking version 4: the callback's
    /// lParam has the event in its low word.
    pub fn add(&self) {
        let d = self.data(NIF_MESSAGE | NIF_ICON | NIF_TIP);
        unsafe {
            if !Shell_NotifyIconW(NIM_MODIFY, &d).as_bool() {
                let _ = Shell_NotifyIconW(NIM_ADD, &d);
            }
            let mut v = self.data(NIF_MESSAGE);
            v.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &v);
        }
    }

    pub fn remove(&self) {
        let d = self.data(NIF_MESSAGE);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &d);
        }
    }

    fn show(&mut self, icon: HICON, own: bool) {
        if self.own_icon {
            unsafe {
                let _ = DestroyIcon(self.icon);
            }
        }
        self.icon = icon;
        self.own_icon = own;
        let d = self.data(NIF_ICON);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
        }
    }

    /// A drawn icon: the tray owns it, and destroys it when the next one comes.
    pub fn set_drawn(&mut self, h: HICON) {
        self.show(h, true);
    }

    pub fn set_tip(&mut self, tip: &str) {
        if tip == self.tip {
            return;
        }
        self.tip = tip.to_string();
        let d = self.data(NIF_TIP);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
        }
    }

    /// A notification. Plain words: people read a toast in two seconds.
    pub fn notify(&self, title: &str, text: &str) {
        let mut d = self.data(NIF_INFO);
        copy(&mut d.szInfo, text);
        copy(&mut d.szInfoTitle, title);
        d.dwInfoFlags = NIIF_NOSOUND;
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tooltip_uses_standard_showtip_without_popup_hover() {
        assert_eq!(tip_flags(NIF_TIP), NIF_TIP | NIF_SHOWTIP);
        assert_eq!(tip_flags(NIF_MESSAGE | NIF_ICON | NIF_TIP), NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP);
        assert_eq!(tip_flags(NIF_ICON), NIF_ICON);
    }

    /// The exe's icon also shows in Explorer, Start and on desktop shortcuts, up to 256 px.
    #[test]
    fn app_icon_has_every_size_windows_asks_for() {
        let ico = include_bytes!("../brand/ezdesk.ico");
        assert_eq!(&ico[..4], &[0, 0, 1, 0], "ICO header");
        let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
        let sizes: Vec<u32> = (0..count).map(|i| match ico[6 + 16 * i] { 0 => 256, w => w as u32 }).collect();
        for want in [16, 20, 24, 32, 48, 256] {
            assert!(sizes.contains(&want), "brand/ezdesk.ico has {sizes:?}, missing {want} px");
        }
    }

    #[test]
    fn brand_images_have_the_size_their_name_promises() {
        for (png, want) in [(&include_bytes!("../brand/ezdesk-128.png")[..], 128), (&include_bytes!("../brand/ezdesk-1080.png")[..], 1080)] {
            let side = |at: usize| u32::from_be_bytes([png[at], png[at + 1], png[at + 2], png[at + 3]]);
            assert_eq!((side(16), side(20)), (want, want));
        }
    }

    #[test]
    fn startup_icon_is_the_icon_build_rs_embeds() {
        let build_rs = include_str!("../.github/scripts/build.rs");
        assert!(build_rs.contains(&format!("{APP_ICON_ID} ICON \"{{icon}}\"")), "build.rs must embed the app icon as resource {APP_ICON_ID}");
    }
}
