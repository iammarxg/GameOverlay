//! The icon next to the clock, and its menu.
use super::{ipc, wide};
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub struct Tray {
    data: NOTIFYICONDATAW,
    tip: String,
}

fn icon() -> HICON {
    let px = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64) as u32;
    let mut colour = crate::logo::rgba(px);
    colour.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
    let mask = vec![0u8; (px * px) as usize];
    unsafe {
        let c = CreateBitmap(px as i32, px as i32, 1, 32, colour.as_ptr().cast());
        let m = CreateBitmap(px as i32, px as i32, 1, 1, mask.as_ptr().cast());
        let i = CreateIconIndirect(&ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: m, hbmColor: c });
        DeleteObject(c);
        DeleteObject(m);
        i
    }
}

impl Tray {
    pub fn new(hwnd: HWND) -> Tray {
        let mut data = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: 1, ..Default::default() };
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        data.uCallbackMessage = ipc::TRAY;
        data.hIcon = icon();
        let mut t = Tray { data, tip: String::new() };
        t.write_tip(crate::NAME);
        t.add();
        t
    }
    /// Also needed again when Windows' taskbar restarts.
    pub fn add(&mut self) {
        unsafe {
            Shell_NotifyIconW(NIM_ADD, &self.data);
            self.data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            Shell_NotifyIconW(NIM_SETVERSION, &self.data);
        }
    }
    fn write_tip(&mut self, text: &str) {
        self.tip = text.into();
        self.data.szTip = [0; 128];
        for (o, c) in self.data.szTip.iter_mut().zip(text.encode_utf16().take(127)) {
            *o = c;
        }
    }
    pub fn tip(&mut self, text: &str) {
        if self.tip != text {
            self.write_tip(text);
            unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.data) };
        }
    }
    /// A short message from the corner of the screen.
    pub fn say(&mut self, title: &str, text: &str) {
        let mut d = self.data;
        d.uFlags = NIF_INFO;
        d.dwInfoFlags = NIIF_USER | NIIF_RESPECT_QUIET_TIME;
        for (o, c) in d.szInfoTitle.iter_mut().zip(title.encode_utf16().take(63).chain([0])) {
            *o = c;
        }
        for (o, c) in d.szInfo.iter_mut().zip(text.encode_utf16().take(255).chain([0])) {
            *o = c;
        }
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.data);
            DestroyIcon(self.data.hIcon);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    Toggle,
    ToggleGame,
    Layout(usize),
    Settings,
    Quit,
}

pub struct Menu<'a> {
    pub shown: bool,
    /// The game running now and whether the overlay shows in it.
    pub game: Option<(&'a str, bool)>,
    pub layouts: &'a [String],
    pub current: &'a str,
}

/// Shows the menu at the mouse and waits for a choice.
pub fn menu(hwnd: HWND, m: &Menu) -> Option<Choice> {
    const FIRST_LAYOUT: usize = 100;
    unsafe {
        let menu = CreatePopupMenu();
        let layouts = CreatePopupMenu();
        let add = |to: HMENU, flags: u32, id: usize, text: &str| AppendMenuW(to, flags, id, wide(&text.replace('&', "&&")).as_ptr());
        let tick = |on: bool| if on { MF_STRING | MF_CHECKED } else { MF_STRING };
        add(menu, MF_STRING, 4, "Open settings");
        SetMenuDefaultItem(menu, 4, 0);
        add(menu, MF_SEPARATOR, 0, "");
        add(menu, tick(m.shown), 1, "Show the overlay");
        if let Some((name, on)) = m.game {
            add(menu, tick(on), 2, &format!("Show it in {name}"));
        }
        for (i, l) in m.layouts.iter().enumerate() {
            add(layouts, tick(l == m.current), FIRST_LAYOUT + i, l);
        }
        add(menu, MF_POPUP, layouts as usize, "Layout");
        add(menu, MF_SEPARATOR, 0, "");
        add(menu, MF_STRING, 5, "Quit");

        let mut p = POINT::default();
        GetCursorPos(&mut p);
        // Without this the menu stays open when clicking elsewhere.
        SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_BOTTOMALIGN, p.x, p.y, 0, hwnd, std::ptr::null());
        DestroyMenu(menu);
        Some(match id as usize {
            1 => Choice::Toggle,
            2 => Choice::ToggleGame,
            4 => Choice::Settings,
            5 => Choice::Quit,
            n if n >= FIRST_LAYOUT => Choice::Layout(n - FIRST_LAYOUT),
            _ => return None,
        })
    }
}
