//! Everything that talks to Windows.
// Windows' handles look like pointers, but only Windows ever follows them.
#![allow(clippy::not_unsafe_ptr_arg_deref)]
pub mod access;
pub mod background;
pub mod deep;
pub mod events;
pub mod frames;
pub mod games;
pub mod gpu;
pub mod ipc;
pub mod keys;
pub mod markers;
pub mod pdh;
pub mod process;
pub mod sensors;
pub mod textures;
pub mod tray;
pub mod window;

/// Text for Windows calls.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn from_wide(s: &[u16]) -> String {
    let end = s.iter().position(|c| *c == 0).unwrap_or(s.len());
    String::from_utf16_lossy(&s[..end])
}

/// Finds a function in a library that may not be there. `F` must be the function's real type.
///
/// # Safety
/// `F` has to match the function called `name`.
pub unsafe fn function<F: Copy>(library: windows_sys::Win32::Foundation::HMODULE, name: &std::ffi::CStr) -> Option<F> {
    const { assert!(size_of::<F>() == size_of::<usize>()) };
    let f = unsafe { windows_sys::Win32::System::LibraryLoader::GetProcAddress(library, name.as_ptr().cast()) }?;
    Some(unsafe { std::mem::transmute_copy(&f) })
}

/// Loads a library from the Windows folder only, so a planted file next to the app is never picked up.
pub fn system_library(name: &str) -> Option<windows_sys::Win32::Foundation::HMODULE> {
    use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    let h = unsafe { LoadLibraryExW(wide(name).as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    (!h.is_null()).then_some(h)
}

/// Names of the files a program has loaded, in lower case. Empty when Windows won't say.
pub fn modules(pid: u32) -> Vec<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
    let mut out = vec![];
    unsafe {
        let s = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid);
        if s == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut m = MODULEENTRY32W { dwSize: size_of::<MODULEENTRY32W>() as u32, ..Default::default() };
        let mut more = Module32FirstW(s, &mut m) != 0;
        while more {
            out.push(from_wide(&m.szModule).to_lowercase());
            more = Module32NextW(s, &mut m) != 0;
        }
        CloseHandle(s);
    }
    out
}

/// For problems that would otherwise go unseen, as this program has no console.
pub fn say_error(text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_SETFOREGROUND, MessageBoxW};
    unsafe { MessageBoxW(std::ptr::null_mut(), wide(text).as_ptr(), wide(crate::NAME).as_ptr(), MB_ICONWARNING | MB_SETFOREGROUND) };
}

/// Lets the game go first: this thread waits when the processor is busy, and runs on the efficient cores where there
/// are any.
pub fn work_quietly() {
    use windows_sys::Win32::System::Threading::*;
    let p = THREAD_POWER_THROTTLING_STATE {
        Version: THREAD_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: THREAD_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: THREAD_POWER_THROTTLING_EXECUTION_SPEED,
    };
    unsafe {
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        SetThreadInformation(GetCurrentThread(), ThreadPowerThrottling, (&raw const p).cast(), size_of_val(&p) as u32);
    }
}

/// Turns starting with Windows on or off, for this user only.
pub fn startup(on: bool) {
    use windows_sys::Win32::System::Registry::*;
    let run = r"Software\Microsoft\Windows\CurrentVersion\Run";
    let Ok(exe) = std::env::current_exe() else { return };
    let want = format!("\"{}\" --background", exe.display());
    let have = games::registry_text(HKEY_CURRENT_USER, run, crate::NAME);
    unsafe {
        if on && have.as_deref() != Some(&want) {
            let v = wide(&want);
            RegSetKeyValueW(HKEY_CURRENT_USER, wide(run).as_ptr(), wide(crate::NAME).as_ptr(), REG_SZ, v.as_ptr().cast(), (v.len() * 2) as u32);
        } else if !on && have.is_some() {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(run).as_ptr(), wide(crate::NAME).as_ptr());
        }
    }
}

/// Brings a program's window to the front.
pub fn bring_forward(pid: u32) {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe extern "system" fn each(h: HWND, pid: LPARAM) -> i32 {
        unsafe {
            let mut of = 0;
            GetWindowThreadProcessId(h, &mut of);
            if of as isize == pid && IsWindowVisible(h) != 0 && GetWindow(h, GW_OWNER).is_null() {
                if IsIconic(h) != 0 {
                    ShowWindow(h, SW_RESTORE);
                }
                SetForegroundWindow(h);
                return 0;
            }
        }
        1
    }
    unsafe { EnumWindows(Some(each), pid as isize) };
}
