//! Offscreen premultiplied Direct2D [`Surface`] (shared by [`Badge`](crate::badge::Badge),
//! [`Bumps`](crate::bumps::Bumps), and [`Coach`](crate::coach::Coach)) and click-through topmost
//! [`Layered`] windows owning render-target binding, resize, throttled raising, and `Drop` cleanup.

use crate::{ui, win};
use std::sync::Once;
use windows::core::Interface;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SetWindowPos, ShowWindow, UpdateLayeredWindow, HWND_TOPMOST,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, ULW_ALPHA, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const CLASS: &str = "EzDeskGlow";

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    DefWindowProcW(h, msg, wp, lp)
}

/// Shared Direct2D drawing resources passed to [`Surface::draw`] / [`Layered::draw`] callbacks.
pub struct DrawCtx<'a> {
    pub d2d: &'a ID2D1Factory,
    pub rt: &'a ID2D1DCRenderTarget,
    pub base: &'a ID2D1RenderTarget,
    pub stops: &'a ID2D1GradientStopCollection,
    pub round: Option<&'a ID2D1StrokeStyle>,
}

struct D2d {
    factory: ID2D1Factory,
    rt: ID2D1DCRenderTarget,
    base: ID2D1RenderTarget,
    stops: ID2D1GradientStopCollection,
    round: Option<ID2D1StrokeStyle>,
}

impl D2d {
    fn new() -> Option<Self> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok()?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let rt = factory.CreateDCRenderTarget(&props).ok()?;
            let base: ID2D1RenderTarget = rt.cast().ok()?;
            let stops = ui::glow_stops(&base)?;
            let round = ui::round_stroke(&factory);
            Some(D2d { factory, rt, base, stops, round })
        }
    }
}

fn make_dib(dc: HDC, w: usize, h: usize) -> Option<(HBITMAP, *mut u32)> {
    let bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            biHeight: -(h as i32), // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    let dib = unsafe { CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, None, 0) }.ok()?;
    unsafe {
        SelectObject(dc, dib);
    }
    Some((dib, bits as *mut u32))
}

/// Premultiplied 32-bit offscreen DIB paired with a lazily-initialized Direct2D render target.
pub struct Surface {
    dc: HDC,
    dib: HBITMAP,
    bits: *mut u32,
    w: usize,
    h: usize,
    d2d: Option<D2d>,
}

impl Surface {
    pub fn new(w: usize, h: usize) -> Self {
        let dc = unsafe { CreateCompatibleDC(None) };
        let (dib, bits) = make_dib(dc, w, h).unwrap_or((HBITMAP::default(), std::ptr::null_mut()));
        Surface { dc, dib, bits, w, h, d2d: None }
    }

    pub fn size(&self) -> (usize, usize) {
        (self.w, self.h)
    }

    /// Initializes Direct2D ahead of time so the first frame doesn't stall. Returns true if ready.
    pub fn warm(&mut self) -> bool {
        if self.d2d.is_none() {
            self.d2d = D2d::new();
        }
        self.d2d.is_some()
    }

    /// Reallocates only the backing DIB when dimensions change, keeping the Direct2D render target.
    pub fn resize(&mut self, w: usize, h: usize) {
        if (self.w, self.h) == (w, h) {
            return;
        }
        let old = self.dib;
        if let Some((dib, bits)) = make_dib(self.dc, w, h) {
            self.dib = dib;
            self.bits = bits;
            self.w = w;
            self.h = h;
            if !old.is_invalid() {
                unsafe {
                    let _ = DeleteObject(old);
                }
            }
        }
    }

    /// Binds the DIB, clears to transparent, runs `f`, and finishes the Direct2D frame.
    pub fn draw(&mut self, f: impl FnOnce(&DrawCtx<'_>)) -> bool {
        if !self.warm() || self.bits.is_null() {
            return false;
        }
        let Some(g) = self.d2d.as_ref() else { return false };
        let rect = RECT { left: 0, top: 0, right: self.w as i32, bottom: self.h as i32 };
        unsafe {
            if g.rt.BindDC(self.dc, &rect).is_err() {
                return false;
            }
            g.rt.BeginDraw();
            g.rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            g.rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            f(&DrawCtx { d2d: &g.factory, rt: &g.rt, base: &g.base, stops: &g.stops, round: g.round.as_ref() });
            g.rt.EndDraw(None, None).is_ok()
        }
    }

    pub fn pixels(&self) -> &[u32] {
        if self.bits.is_null() {
            return &[];
        }
        unsafe { std::slice::from_raw_parts(self.bits, self.w * self.h) }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            if !self.dc.is_invalid() {
                let _ = DeleteDC(self.dc);
            }
            if !self.dib.is_invalid() {
                let _ = DeleteObject(self.dib);
            }
        }
        self.dc = HDC::default();
        self.dib = HBITMAP::default();
        self.bits = std::ptr::null_mut();
    }
}

/// Click-through, non-activating topmost layered window backed by a Direct2D [`Surface`].
pub struct Layered {
    hwnd: HWND,
    surface: Surface,
    visible: bool,
    raised_at: u64,
}

impl Layered {
    pub fn new(w: usize, h: usize) -> Self {
        static REGISTER: Once = Once::new();
        let class = win::wide(CLASS);
        let hwnd = unsafe {
            let inst = GetModuleHandleW(None).unwrap_or_default();
            REGISTER.call_once(|| {
                let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.into(), lpszClassName: win::pcw(&class), ..Default::default() };
                RegisterClassW(&wc);
            });
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                win::pcw(&class),
                None,
                WS_POPUP,
                0,
                0,
                w as i32,
                h as i32,
                None,
                None,
                inst,
                None,
            )
            .unwrap_or_default()
        };
        Layered { hwnd, surface: Surface::new(w, h), visible: false, raised_at: 0 }
    }

    pub fn hwnd(&self) -> isize {
        self.hwnd.0 as isize
    }

    pub fn warm(&mut self) {
        self.surface.warm();
    }

    pub fn resize(&mut self, w: usize, h: usize) {
        self.surface.resize(w, h);
    }

    pub fn draw(&mut self, f: impl FnOnce(&DrawCtx<'_>)) -> bool {
        self.surface.draw(f)
    }

    /// Presents the surface at `(x, y)` with constant `alpha` and re-raises topmost every `raise_every_ms`.
    pub fn present(&mut self, x: i32, y: i32, alpha: u8, now: u64, raise_every_ms: u64) {
        let (w, h) = self.surface.size();
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: alpha, AlphaFormat: AC_SRC_ALPHA as u8 };
        unsafe {
            let _ = UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&POINT { x, y }),
                Some(&SIZE { cx: w as i32, cy: h as i32 }),
                self.surface.dc,
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
        }
        if !self.visible || now.saturating_sub(self.raised_at) > raise_every_ms {
            unsafe {
                let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
            self.visible = true;
            self.raised_at = now;
        }
    }

    pub fn hide(&mut self) {
        if !self.visible {
            return;
        }
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        self.visible = false;
    }

    #[cfg(test)]
    pub fn pixels(&self) -> &[u32] {
        self.surface.pixels()
    }
}

impl Drop for Layered {
    fn drop(&mut self) {
        if !self.hwnd.is_invalid() {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
            self.hwnd = HWND::default();
        }
        self.visible = false;
    }
}
