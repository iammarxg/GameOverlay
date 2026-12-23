//! How the overlay and its settings window talk: window messages one way, a small piece of shared memory the other.
use super::wide;
use crate::live::Live;
use std::sync::atomic::{AtomicU32, Ordering};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_APP};

pub const CLASS: &str = "GameOverlay background";
/// Read the settings file again.
pub const RELOAD: u32 = WM_APP + 1;
pub const OPEN_SETTINGS: u32 = WM_APP + 2;
pub const QUIT: u32 = WM_APP + 3;
/// The settings window is open and would like live numbers for the next few seconds.
pub const LISTENING: u32 = WM_APP + 4;
pub const TRAY: u32 = WM_APP + 5;

pub fn background() -> Option<HWND> {
    let h = unsafe { FindWindowW(wide(CLASS).as_ptr(), std::ptr::null()) };
    (!h.is_null()).then_some(h)
}

/// False when the overlay isn't running.
pub fn tell(message: u32) -> bool {
    background().is_some_and(|h| unsafe { PostMessageW(h, message, 0, 0) != 0 })
}

const SIZE: usize = 64 * 1024;

/// Numbers for the settings window. A counter that is odd while writing keeps readers from seeing half of them.
pub struct Board {
    map: HANDLE,
    at: MEMORY_MAPPED_VIEW_ADDRESS,
}
unsafe impl Send for Board {}

impl Board {
    fn make(write: bool) -> Option<Board> {
        let name = wide(r"Local\GameOverlay live");
        unsafe {
            let map = if write {
                CreateFileMappingW(INVALID_HANDLE_VALUE, std::ptr::null(), PAGE_READWRITE, 0, SIZE as u32, name.as_ptr())
            } else {
                OpenFileMappingW(FILE_MAP_READ, 0, name.as_ptr())
            };
            if map.is_null() {
                return None;
            }
            let at = MapViewOfFile(map, if write { FILE_MAP_WRITE } else { FILE_MAP_READ }, 0, 0, SIZE);
            if at.Value.is_null() {
                CloseHandle(map);
                return None;
            }
            Some(Board { map, at })
        }
    }
    pub fn writer() -> Option<Board> {
        Self::make(true)
    }
    pub fn reader() -> Option<Board> {
        Self::make(false)
    }
    fn count(&self) -> &AtomicU32 {
        unsafe { &*self.at.Value.cast() }
    }

    pub fn write(&self, live: &Live) {
        let Ok(text) = serde_json::to_vec(live) else { return };
        if text.len() > SIZE - 8 {
            return;
        }
        let n = self.count().load(Ordering::Relaxed) & !1;
        self.count().store(n + 1, Ordering::SeqCst);
        unsafe {
            let base = self.at.Value.cast::<u8>();
            std::ptr::write_unaligned(base.add(4).cast(), text.len() as u32);
            std::ptr::copy_nonoverlapping(text.as_ptr(), base.add(8), text.len());
        }
        self.count().store(n + 2, Ordering::SeqCst);
    }

    /// Something new since `seen`, which is moved forward.
    pub fn read(&self, seen: &mut u32) -> Option<Live> {
        let n = self.count().load(Ordering::SeqCst);
        if n == 0 || n % 2 == 1 || n == *seen {
            return None;
        }
        let text = unsafe {
            let base = self.at.Value.cast::<u8>();
            let len = std::ptr::read_unaligned(base.add(4).cast::<u32>()) as usize;
            std::slice::from_raw_parts(base.add(8), len.min(SIZE - 8)).to_vec()
        };
        if self.count().load(Ordering::SeqCst) != n {
            return None;
        }
        *seen = n;
        serde_json::from_slice(&text).ok()
    }
}

impl Drop for Board {
    fn drop(&mut self) {
        unsafe {
            UnmapViewOfFile(self.at);
            CloseHandle(self.map);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_cross_over() {
        let w = Board::writer().unwrap();
        let r = Board::reader().unwrap();
        let mut seen = 0;
        let live = Live::sample(2.0, 3);
        w.write(&live);
        assert_eq!(r.read(&mut seen), Some(live));
        assert_eq!(r.read(&mut seen), None, "nothing new");
    }
}
