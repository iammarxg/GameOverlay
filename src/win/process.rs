//! Looks at other programs from outside, asking for as little access as possible.
use super::from_wide;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQuerySystemInformation(class: i32, buffer: *mut core::ffi::c_void, length: u32, needed: *mut u32) -> i32;
}

/// Full path of a running program. Works for programs run as administrator too.
pub fn path(pid: u32) -> Option<String> {
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if h.is_null() {
        return None;
    }
    let mut buf = [0u16; 1024];
    let mut n = buf.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut n) };
    unsafe { CloseHandle(h) };
    (ok != 0).then(|| from_wide(&buf[..n as usize]))
}

/// How long a program has been running.
pub fn age(pid: u32) -> Option<std::time::Duration> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
    use windows_sys::Win32::System::Threading::GetProcessTimes;
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if h.is_null() {
        return None;
    }
    let [mut started, mut ended, mut kernel, mut user, mut now] = [FILETIME::default(); 5];
    let ok = unsafe { GetProcessTimes(h, &mut started, &mut ended, &mut kernel, &mut user) };
    unsafe {
        CloseHandle(h);
        GetSystemTimeAsFileTime(&mut now);
    }
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    (ok != 0).then(|| std::time::Duration::from_nanos(ticks(now).saturating_sub(ticks(started)).saturating_mul(100)))
}

pub fn exe_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Waits on this to learn that a program closed.
pub struct Alive(HANDLE);
// A process handle can be used from any thread.
unsafe impl Send for Alive {}

impl Alive {
    pub fn new(pid: u32) -> Option<Alive> {
        const SYNCHRONIZE: u32 = 0x0010_0000;
        let h = unsafe { OpenProcess(SYNCHRONIZE, 0, pid) };
        (!h.is_null()).then_some(Alive(h))
    }
    pub fn running(&self) -> bool {
        use windows_sys::Win32::Foundation::WAIT_TIMEOUT;
        use windows_sys::Win32::System::Threading::WaitForSingleObject;
        unsafe { WaitForSingleObject(self.0, 0) == WAIT_TIMEOUT }
    }
}
impl Drop for Alive {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

/// A snapshot of every running program: names, and how long each of one program's threads has run.
#[derive(Default)]
pub struct Snapshot {
    buffer: Vec<u64>,
}

/// Only the parts used here, at the places Windows keeps them on 64-bit.
#[repr(C)]
struct ProcessEntry {
    next: u32,
    threads: u32,
    _a: [u8; 48],
    name_len: u16,
    name_max: u16,
    _b: u32,
    name: *const u16,
    _c: [u8; 8],
    pid: usize,
    _d: [u8; 168],
}
#[repr(C)]
struct ThreadEntry {
    kernel: i64,
    user: i64,
    _a: [u8; 24],
    _pid: usize,
    tid: usize,
    _b: [u8; 24],
}
const _: () = assert!(size_of::<ProcessEntry>() == 0x100 && size_of::<ThreadEntry>() == 0x50);

impl Snapshot {
    pub fn take(&mut self) -> bool {
        if self.buffer.is_empty() {
            self.buffer.resize(64 * 1024, 0);
        }
        for _ in 0..4 {
            let mut needed = 0;
            let r = unsafe { NtQuerySystemInformation(5, self.buffer.as_mut_ptr().cast(), (self.buffer.len() * 8) as u32, &mut needed) };
            if r == 0 {
                return true;
            }
            if r != 0xC000_0004u32 as i32 {
                return false;
            }
            self.buffer.resize(needed as usize / 8 + 8 * 1024, 0);
        }
        false
    }

    fn walk(&self, mut each: impl FnMut(&ProcessEntry, &[ThreadEntry]) -> bool) {
        let base = self.buffer.as_ptr().cast::<u8>();
        let mut at = 0usize;
        while at + size_of::<ProcessEntry>() <= self.buffer.len() * 8 {
            let p = unsafe { &*base.add(at).cast::<ProcessEntry>() };
            let threads = unsafe { std::slice::from_raw_parts(base.add(at + size_of::<ProcessEntry>()).cast(), p.threads as usize) };
            if !each(p, threads) || p.next == 0 {
                return;
            }
            at += p.next as usize;
        }
    }

    /// Id and running time of each thread, in units of 100 ns.
    pub fn threads(&self, pid: u32) -> Vec<(usize, i64)> {
        let mut out = vec![];
        self.walk(|p, t| {
            if p.pid == pid as usize {
                out.extend(t.iter().map(|t| (t.tid, t.kernel + t.user)));
                return false;
            }
            true
        });
        out
    }

    pub fn names(&self, mut each: impl FnMut(u32, &str)) {
        self.walk(|p, _| {
            if !p.name.is_null() && p.name_len > 0 {
                let s = unsafe { std::slice::from_raw_parts(p.name, p.name_len as usize / 2) };
                each(p.pid as u32, &String::from_utf16_lossy(s));
            }
            true
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_itself() {
        let me = std::process::id();
        let path = path(me).unwrap();
        assert!(path.to_lowercase().ends_with(".exe"));
        let mut s = Snapshot::default();
        assert!(s.take());
        let mut found = None;
        s.names(|pid, name| {
            if pid == me {
                found = Some(name.to_string());
            }
        });
        assert_eq!(found.as_deref(), Some(exe_name(&path)));
        assert!(!s.threads(me).is_empty());
        assert!(Alive::new(me).unwrap().running());
    }
}
