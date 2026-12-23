//! Windows lets two kinds of accounts read frames: administrators, and members of the built-in "Performance Log Users"
//! group. Joining that group takes one approval, and then the app never needs to run as administrator.
use super::{from_wide, wide};
use windows_sys::Win32::Foundation::{CloseHandle, HLOCAL, LocalFree};
use windows_sys::Win32::NetworkManagement::NetManagement::*;
use windows_sys::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSidToSidW};
use windows_sys::Win32::Security::*;

const GROUP: &str = "S-1-5-32-559";
const ADMINISTRATORS: &str = "S-1-5-32-544";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Ready,
    /// Already allowed, but Windows only notices at the next sign-in.
    SignInAgain,
    Missing,
}

struct Sid(PSID);
impl Sid {
    fn parse(text: &str) -> Option<Sid> {
        let mut s = std::ptr::null_mut();
        (unsafe { ConvertStringSidToSidW(wide(text).as_ptr(), &mut s) } != 0).then_some(Sid(s))
    }
}
impl Drop for Sid {
    fn drop(&mut self) {
        unsafe { LocalFree(self.0 as HLOCAL) };
    }
}

fn token_has(sid: &str) -> bool {
    let Some(s) = Sid::parse(sid) else { return false };
    let mut is = 0;
    unsafe { CheckTokenMembership(std::ptr::null_mut(), s.0, &mut is) != 0 && is != 0 }
}

pub fn frames() -> Access {
    if token_has(GROUP) || token_has(ADMINISTRATORS) {
        Access::Ready
    } else if my_sid().is_some_and(|me| members().contains(&me)) {
        Access::SignInAgain
    } else {
        Access::Missing
    }
}

fn my_sid() -> Option<String> {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let mut buf = [0u64; 32];
        let mut n = 0;
        let ok = GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), size_of_val(&buf) as u32, &mut n);
        CloseHandle(token);
        (ok != 0).then(|| text(buf.as_ptr().cast::<TOKEN_USER>().read().User.Sid)).flatten()
    }
}

unsafe fn text(sid: PSID) -> Option<String> {
    let mut s = std::ptr::null_mut();
    unsafe {
        if ConvertSidToStringSidW(sid, &mut s) == 0 {
            return None;
        }
        let n = (0..).take_while(|n| *s.add(*n) != 0).count();
        let t = String::from_utf16_lossy(std::slice::from_raw_parts(s, n));
        LocalFree(s as HLOCAL);
        Some(t)
    }
}

/// The group's name differs with Windows' language, so it is looked up.
fn group_name() -> Option<Vec<u16>> {
    let s = Sid::parse(GROUP)?;
    let (mut name, mut domain) = ([0u16; 256], [0u16; 256]);
    let (mut a, mut b, mut kind) = (256, 256, 0);
    let ok = unsafe { LookupAccountSidW(std::ptr::null(), s.0, name.as_mut_ptr(), &mut a, domain.as_mut_ptr(), &mut b, &mut kind) };
    (ok != 0).then(|| wide(&from_wide(&name)))
}

fn members() -> Vec<String> {
    let Some(group) = group_name() else { return vec![] };
    let mut out = vec![];
    unsafe {
        let (mut buf, mut read, mut total) = (std::ptr::null_mut(), 0, 0);
        let r = NetLocalGroupGetMembers(std::ptr::null(), group.as_ptr(), 0, &mut buf, u32::MAX, &mut read, &mut total, std::ptr::null_mut());
        if r == 0 && !buf.is_null() {
            for m in std::slice::from_raw_parts(buf.cast::<LOCALGROUP_MEMBERS_INFO_0>(), read as usize) {
                out.extend(text(m.lgrmi0_sid));
            }
        }
        if !buf.is_null() {
            NetApiBufferFree(buf.cast());
        }
    }
    out
}

/// Opens Windows' approval prompt. The answer is known a little later, from [`frames`].
pub fn ask() -> bool {
    my_sid().is_some_and(|me| as_administrator(&format!("--allow-frames {me}")))
}

/// Starts this program once more with administrator rights, after Windows asked.
pub fn as_administrator(arguments: &str) -> bool {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;
    let Ok(exe) = std::env::current_exe() else { return false };
    let args = wide(arguments);
    let r = unsafe {
        ShellExecuteW(std::ptr::null_mut(), wide("runas").as_ptr(), wide(&exe.to_string_lossy()).as_ptr(), args.as_ptr(), std::ptr::null(), SW_HIDE)
    };
    r as isize > 32
}

/// Runs as administrator, for one moment: adds one account to the group and does nothing else.
pub fn grant(sid: &str) -> Result<(), String> {
    let s = Sid::parse(sid).ok_or("That isn't an account.")?;
    let group = group_name().ok_or("This Windows has no group for reading performance data.")?;
    let m = LOCALGROUP_MEMBERS_INFO_0 { lgrmi0_sid: s.0 };
    const ALREADY_IN: u32 = 1378;
    match unsafe { NetLocalGroupAddMembers(std::ptr::null(), group.as_ptr(), 0, (&raw const m).cast(), 1) } {
        0 | ALREADY_IN => Ok(()),
        e => Err(format!("Windows refused (error {e}).")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_its_own_account_and_the_group() {
        assert!(my_sid().unwrap().starts_with("S-1-"));
        assert!(group_name().is_some());
        assert!(!token_has("S-1-5-32-546"), "nobody tests as a guest");
        // Whatever the answer is on this PC, asking must not fail.
        let _ = frames();
    }
}
