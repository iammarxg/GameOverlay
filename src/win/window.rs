//! The overlay's own window: see-through, always on top, and invisible to the mouse and keyboard.
use super::wide;
use crate::canvas::Rect;
use tiny_skia::Pixmap;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub struct Overlay {
    hwnd: HWND,
    dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    bits: *mut u8,
    size: (i32, i32),
    last: Vec<u8>,
    at: (i32, i32),
    visible: bool,
}

impl Overlay {
    pub fn new() -> Overlay {
        let class = wide("GameOverlay window");
        unsafe {
            let module = GetModuleHandleW(std::ptr::null());
            let c = WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: module, lpszClassName: class.as_ptr(), ..Default::default() };
            RegisterClassW(&c);
            let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
            let none = std::ptr::null_mut();
            let hwnd = CreateWindowExW(style, class.as_ptr(), wide(crate::NAME).as_ptr(), WS_POPUP, 0, 0, 1, 1, none, none, module, std::ptr::null());
            let dc = CreateCompatibleDC(none);
            Overlay { hwnd, dc, bitmap: none, before: none, bits: std::ptr::null_mut(), size: (0, 0), last: vec![], at: (0, 0), visible: false }
        }
    }

    /// Leaves the overlay out of screenshots and streams. Windows says whether that worked.
    pub fn hide_from_capture(&self, on: bool) -> bool {
        unsafe { SetWindowDisplayAffinity(self.hwnd, if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) != 0 }
    }

    fn resize(&mut self, w: i32, h: i32) -> bool {
        if self.size == (w, h) {
            return true;
        }
        let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
        // A negative height puts the first row at the top.
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        };
        unsafe {
            let mut bits = std::ptr::null_mut();
            let b = CreateDIBSection(self.dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            if b.is_null() || bits.is_null() {
                return false;
            }
            let old = SelectObject(self.dc, b);
            if self.bitmap.is_null() {
                self.before = old;
            } else {
                DeleteObject(self.bitmap);
            }
            (self.bitmap, self.bits, self.size) = (b, bits.cast(), (w, h));
        }
        self.last.clear();
        true
    }

    /// Puts a picture on the screen. Does nothing when it is there already.
    pub fn show(&mut self, p: &Pixmap, x: i32, y: i32) {
        let (w, h) = (p.width() as i32, p.height() as i32);
        let same = self.size == (w, h) && self.last == p.data();
        if self.visible && same && self.at == (x, y) {
            return;
        }
        if !same {
            if !self.resize(w, h) {
                return;
            }
            let out = unsafe { std::slice::from_raw_parts_mut(self.bits, (w * h * 4) as usize) };
            for (o, i) in out.as_chunks_mut::<4>().0.iter_mut().zip(p.data().as_chunks::<4>().0) {
                *o = [i[2], i[1], i[0], i[3]];
            }
            self.last.clear();
            self.last.extend_from_slice(p.data());
        }
        self.at = (x, y);
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let (to, size, from) = (POINT { x, y }, SIZE { cx: w, cy: h }, POINT { x: 0, y: 0 });
        unsafe {
            UpdateLayeredWindow(self.hwnd, std::ptr::null_mut(), &to, &size, self.dc, &from, 0, &blend, ULW_ALPHA);
            if !self.visible {
                ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
        }
        self.visible = true;
    }

    /// Goes back above a game that put itself on top.
    pub fn raise(&self) {
        if self.visible {
            unsafe { SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER) };
        }
    }

    pub fn hide(&mut self) {
        if self.visible {
            unsafe { ShowWindow(self.hwnd, SW_HIDE) };
            self.visible = false;
        }
    }
    pub fn visible(&self) -> bool {
        self.visible
    }
}

impl Default for Overlay {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
            if !self.bitmap.is_null() {
                SelectObject(self.dc, self.before);
                DeleteObject(self.bitmap);
            }
            DeleteDC(self.dc);
        }
    }
}

/// The program in front.
#[derive(Clone, Debug, PartialEq)]
pub struct Front {
    pub hwnd: isize,
    pub pid: u32,
    /// Inside of its window, in screen pixels.
    pub area: Rect,
    pub covers_screen: bool,
}

pub fn front() -> Option<Front> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return None;
    }
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    // Store apps sit inside a frame that belongs to another program.
    let mut class = [0u16; 64];
    unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), 64) };
    if super::from_wide(&class) == "ApplicationFrameWindow" {
        let mut inner = (pid, pid);
        unsafe { EnumChildWindows(hwnd, Some(other_program), (&raw mut inner) as isize) };
        pid = inner.1;
    }
    let (area, covers_screen) = area(hwnd)?;
    Some(Front { hwnd: hwnd as isize, pid, area, covers_screen })
}

unsafe extern "system" fn other_program(h: HWND, pids: LPARAM) -> i32 {
    let pids = unsafe { &mut *(pids as *mut (u32, u32)) };
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, &mut pid) };
    if pid != 0 && pid != pids.0 {
        pids.1 = pid;
        return 0;
    }
    1
}

fn area(hwnd: HWND) -> Option<(Rect, bool)> {
    unsafe {
        let (mut r, mut corner) = (RECT::default(), POINT::default());
        if IsIconic(hwnd) != 0 || GetClientRect(hwnd, &mut r) == 0 || ClientToScreen(hwnd, &mut corner) == 0 {
            return None;
        }
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut m);
        let s = m.rcMonitor;
        let covers = corner.x <= s.left && corner.y <= s.top && corner.x + r.right >= s.right && corner.y + r.bottom >= s.bottom;
        let area = Rect::new(corner.x as f32, corner.y as f32, r.right as f32, r.bottom as f32);
        (r.right > 0 && r.bottom > 0).then_some((area, covers))
    }
}

/// Refresh rate of the screen a window is on.
pub fn refresh_rate(hwnd: isize) -> f32 {
    unsafe {
        let mut m: MONITORINFOEXW = std::mem::zeroed();
        m.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        GetMonitorInfoW(MonitorFromWindow(hwnd as HWND, MONITOR_DEFAULTTONEAREST), (&raw mut m).cast());
        let mut d = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
        if EnumDisplaySettingsW(m.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut d) == 0 || d.dmDisplayFrequency < 2 {
            60.0
        } else {
            d.dmDisplayFrequency as f32
        }
    }
}
