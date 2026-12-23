//! The readings only a driver can reach: the processor's temperature, and the hotspot of RTX 50 cards.
//!
//! They go through PawnIO, a signed driver that runs small signed modules, each able to do only what it was written
//! for. FanControl and LibreHardwareMonitor use it too. Opening it takes administrator rights, so a small Windows
//! service does the reading. It runs only while a game is being watched, takes no input besides "read now", and puts
//! three numbers where the overlay can see them.
use super::wide;
use crate::live::Pc;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::Services::*;
use windows_sys::Win32::System::Threading::*;

const SERVICE: &str = "MisfireSensors";
const FOLDER: &str = "Misfire sensors";
/// What the service and its folder were called before the app had its name.
const BEFORE: (&str, &str) = ("GameOverlaySensors", "GameOverlay sensors");
const BOARD: &str = r"Global\Misfire sensors";
const WANTED: &str = r"Global\Misfire sensors wanted";
/// Changes whenever the numbers on the board do, so an old service isn't misread.
const VERSION: u32 = 1;
/// Nobody asked for this long, so the service ends itself.
const PATIENCE: u32 = 15_000;

const SETUP: &[u8] = include_bytes!("../../third_party/pawnio/PawnIO_setup-2.2.0.exe");
const AMD: &[u8] = include_bytes!("../../third_party/pawnio/AMDFamily17.bin");
const INTEL: &[u8] = include_bytes!("../../third_party/pawnio/IntelMSR.bin");
const NVIDIA: &[u8] = include_bytes!("../../third_party/pawnio/Nvidia.bin");

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

// ---- The driver ----

/// One module loaded into PawnIO.
struct Module(Handle);

impl Module {
    fn load(module: &[u8]) -> Option<Module> {
        let m = Module(Handle(open_driver().ok()?));
        m.send(0x821, module, &mut []).map(|_| m)
    }

    fn send(&self, function: u32, input: &[u8], output: &mut [u64]) -> Option<usize> {
        const DEVICE: u32 = 41394;
        let mut got = 0;
        let ok = unsafe {
            windows_sys::Win32::System::IO::DeviceIoControl(
                self.0.0,
                DEVICE << 16 | function << 2,
                input.as_ptr().cast(),
                input.len() as u32,
                output.as_mut_ptr().cast(),
                size_of_val(output) as u32,
                &mut got,
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then_some(got as usize / 8)
    }

    fn call<const N: usize>(&self, name: &str, input: &[u64]) -> Option<[u64; N]> {
        let mut b = vec![0u8; 32];
        b[..name.len()].copy_from_slice(name.as_bytes());
        b.extend(input.iter().flat_map(|v| v.to_le_bytes()));
        let mut out = [0; N];
        (self.send(0x841, &b, &mut out)? == N).then_some(out)
    }
}

fn open_driver() -> Result<HANDLE, u32> {
    use windows_sys::Win32::Storage::FileSystem::*;
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    let none = std::ptr::null_mut();
    let path = wide(r"\\?\GLOBALROOT\Device\PawnIO");
    unsafe {
        let h = CreateFileW(path.as_ptr(), GENERIC_READ | GENERIC_WRITE, share, std::ptr::null(), OPEN_EXISTING, 0, none);
        if h == INVALID_HANDLE_VALUE { Err(GetLastError()) } else { Ok(h) }
    }
}

/// True also when it is there but we may not open it.
fn driver_there() -> bool {
    match open_driver() {
        Ok(h) => {
            drop(Handle(h));
            true
        }
        Err(e) => e == ERROR_ACCESS_DENIED,
    }
}

// ---- What the numbers mean ----

/// Ryzen's control temperature. Some early models add a fixed amount to make fans spin up sooner.
fn ryzen(register: u64, name: &str) -> Option<f32> {
    let r = register as u32;
    let mut t = (r >> 21) as f32 * 0.125;
    // Two ways of saying that the scale starts at -49.
    if r & (1 << 19) != 0 || r & (3 << 16) == 3 << 16 {
        t -= 49.0;
    }
    let extra = [("1600X", 20.0), ("1700X", 20.0), ("1800X", 20.0), ("2700X", 10.0), ("Threadripper 19", 27.0), ("Threadripper 29", 27.0)];
    t -= extra.iter().find(|(n, _)| name.contains(n)).map_or(0.0, |e| e.1);
    Some(t).filter(|t| (1.0..150.0).contains(t))
}

/// Intel counts down from the highest temperature the processor allows.
fn intel(status: u64, target: u64) -> Option<f32> {
    let (valid, below, most) = (status >> 31 & 1 == 1, status >> 16 & 0x7F, target >> 16 & 0xFF);
    (valid && most > below).then(|| (most - below) as f32).filter(|t| (1.0..150.0).contains(t))
}

/// The hottest spot on a GeForce RTX 50.
fn hotspot(raw: u64) -> Option<f32> {
    (raw >> 30 & 1 == 1).then_some((raw & 0xFFFF) as f32 / 256.0).filter(|t| (1.0..200.0).contains(t))
}

struct Reader {
    ryzen: Option<Module>,
    intel: Option<(Module, u64)>,
    nvidia: Option<(Module, u64)>,
    name: String,
    /// Every monitoring program takes turns with this one register.
    turn: Handle,
}

impl Reader {
    fn open() -> Reader {
        let intel = Module::load(INTEL).and_then(|m| {
            let target = m.call::<1>("ioctl_read_msr", &[0x1A2])?[0];
            Some((m, target))
        });
        // Graphics cards sit on their own bus. Asking about an empty one does nothing.
        let nvidia = Module::load(NVIDIA).and_then(|m| {
            let bus = (1..64).find(|b| m.call::<6>("ioctl_read_thermal_registers", &[*b, 0, 0]).is_some())?;
            Some((m, bus))
        });
        let turn = Handle(unsafe { CreateMutexW(std::ptr::null(), 0, wide(r"Global\Access_PCI").as_ptr()) });
        Reader { ryzen: Module::load(AMD), intel, nvidia, name: super::sensors::cpu_name().unwrap_or_default(), turn }
    }

    /// Processor temperature and graphics hotspot.
    fn read(&self) -> [Option<f32>; 2] {
        let cpu = if let Some(m) = &self.ryzen {
            // Someone else is using the register; the next reading is only a second away.
            let mine = unsafe { WaitForSingleObject(self.turn.0, 20) };
            if mine == WAIT_OBJECT_0 || mine == WAIT_ABANDONED {
                let v = m.call::<1>("ioctl_read_smn", &[0x0005_9800]);
                unsafe { ReleaseMutex(self.turn.0) };
                v.and_then(|v| ryzen(v[0], &self.name))
            } else {
                None
            }
        } else {
            self.intel.as_ref().and_then(|(m, target)| intel(m.call::<1>("ioctl_read_msr", &[0x1B1])?[0], *target))
        };
        let gpu = self.nvidia.as_ref().and_then(|(m, bus)| hotspot(m.call::<6>("ioctl_read_thermal_registers", &[*bus, 0, 0])?[0]));
        [cpu, gpu]
    }
}

// ---- Where the service leaves its numbers ----

/// Version, a counter that goes up with every reading, processor temperature, graphics hotspot.
struct Board {
    _map: Handle,
    at: MEMORY_MAPPED_VIEW_ADDRESS,
}
unsafe impl Send for Board {}

impl Board {
    fn view(map: HANDLE, access: FILE_MAP) -> Option<Board> {
        if map.is_null() {
            return None;
        }
        let map = Handle(map);
        let at = unsafe { MapViewOfFile(map.0, access, 0, 0, 16) };
        (!at.Value.is_null()).then_some(Board { _map: map, at })
    }
    fn cells(&self) -> &[AtomicU32; 4] {
        unsafe { &*self.at.Value.cast() }
    }
    fn write(&self, v: [Option<f32>; 2]) {
        let c = self.cells();
        for (c, v) in c[2..].iter().zip(v) {
            c.store(v.unwrap_or(f32::NAN).to_bits(), Ordering::Relaxed);
        }
        c[0].store(VERSION, Ordering::Relaxed);
        c[1].fetch_add(1, Ordering::Release);
    }
    fn read(&self) -> Option<(u32, [Option<f32>; 2])> {
        let c = self.cells();
        let n = c[1].load(Ordering::Acquire);
        let get = |i: usize| Some(f32::from_bits(c[i].load(Ordering::Relaxed))).filter(|v| (1.0..200.0).contains(v));
        (n > 0 && c[0].load(Ordering::Relaxed) == VERSION).then(|| (n, [get(2), get(3)]))
    }
}
impl Drop for Board {
    fn drop(&mut self) {
        unsafe { UnmapViewOfFile(self.at) };
    }
}

/// Permissions in Windows' own notation, kept for as long as the object using them needs.
struct Rules(SECURITY_ATTRIBUTES);
impl Rules {
    fn new(text: &str) -> Option<Rules> {
        let mut d = std::ptr::null_mut();
        let ok = unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(wide(text).as_ptr(), SDDL_REVISION_1, &mut d, std::ptr::null_mut()) };
        let size = size_of::<SECURITY_ATTRIBUTES>() as u32;
        (ok != 0).then_some(Rules(SECURITY_ATTRIBUTES { nLength: size, lpSecurityDescriptor: d, bInheritHandle: 0 }))
    }
}
impl Drop for Rules {
    fn drop(&mut self) {
        unsafe { LocalFree(self.0.lpSecurityDescriptor) };
    }
}

// ---- The service ----

/// Runs when Windows starts the service, never otherwise.
pub fn serve() -> Result<(), String> {
    let mut name = wide(SERVICE);
    let table = [SERVICE_TABLE_ENTRYW { lpServiceName: name.as_mut_ptr(), lpServiceProc: Some(service_main) }, SERVICE_TABLE_ENTRYW::default()];
    if unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) } == 0 { Err("Only Windows can start this part.".into()) } else { Ok(()) }
}

/// The event that ends the service, as a number so the handler can reach it.
static STOP: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

unsafe extern "system" fn on_control(control: u32, _: u32, _: *mut core::ffi::c_void, _: *mut core::ffi::c_void) -> u32 {
    match control {
        SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN => {
            unsafe { SetEvent(STOP.load(Ordering::Acquire) as HANDLE) };
            NO_ERROR
        }
        SERVICE_CONTROL_INTERROGATE => NO_ERROR,
        _ => ERROR_CALL_NOT_IMPLEMENTED,
    }
}

unsafe extern "system" fn service_main(_: u32, _: *mut windows_sys::core::PWSTR) {
    unsafe {
        let stop = Handle(CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()));
        STOP.store(stop.0 as isize, Ordering::Release);
        let status = RegisterServiceCtrlHandlerExW(wide(SERVICE).as_ptr(), Some(on_control), std::ptr::null());
        let say = |state, accepts| {
            let s =
                SERVICE_STATUS { dwServiceType: SERVICE_WIN32_OWN_PROCESS, dwCurrentState: state, dwControlsAccepted: accepts, ..Default::default() };
            SetServiceStatus(status, &s);
        };
        say(SERVICE_RUNNING, SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN);
        serve_readings(&stop);
        say(SERVICE_STOPPED, 0);
    }
}

fn serve_readings(stop: &Handle) -> Option<()> {
    // Only Windows and administrators may change these. People signed in may look, and may say that they want a reading.
    let board = Rules::new("D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GR;;;IU)")?;
    let wanted = Rules::new("D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;0x00100002;;;IU)")?;
    let board = Board::view(
        unsafe { CreateFileMappingW(INVALID_HANDLE_VALUE, &board.0, PAGE_READWRITE, 0, 16, wide(BOARD).as_ptr()) },
        FILE_MAP_WRITE | FILE_MAP_READ,
    )?;
    let wanted = Handle(unsafe { CreateEventW(&wanted.0, 0, 1, wide(WANTED).as_ptr()) });
    super::work_quietly();
    let reader = Reader::open();
    let both = [stop.0, wanted.0];
    while unsafe { WaitForMultipleObjects(2, both.as_ptr(), 0, PATIENCE) } == WAIT_OBJECT_0 + 1 {
        board.write(reader.read());
        // However often someone asks, this is the fastest it goes.
        if unsafe { WaitForSingleObject(stop.0, 200) } == WAIT_OBJECT_0 {
            break;
        }
    }
    Some(())
}

// ---- The overlay's side ----

/// Gets the service going when it is needed and reads what it left.
#[derive(Default)]
pub struct Client {
    open: Option<(Board, Handle)>,
    tried: Option<Instant>,
    seen: u32,
    quiet: u32,
}

impl Client {
    pub fn read(&mut self, p: &mut Pc) {
        if self.open.is_none() {
            if self.tried.is_some_and(|t| t.elapsed() < Duration::from_secs(10)) {
                return;
            }
            self.tried = Some(Instant::now());
            self.open = Self::connect();
            if self.open.is_none() {
                start();
                return;
            }
        }
        let Some((board, wanted)) = &self.open else { return };
        let now = board.read();
        unsafe { SetEvent(wanted.0) };
        let Some((n, [cpu, gpu])) = now else { return };
        // The numbers stop moving when the service ends. Better none than old ones.
        self.quiet = if n == self.seen { self.quiet + 1 } else { 0 };
        self.seen = n;
        if self.quiet > 3 {
            (self.open, self.tried, self.quiet) = (None, None, 0);
            return;
        }
        p.cpu_temp = cpu.or(p.cpu_temp);
        p.gpu_hotspot = gpu.or(p.gpu_hotspot);
    }

    fn connect() -> Option<(Board, Handle)> {
        unsafe {
            let board = Board::view(OpenFileMappingW(FILE_MAP_READ, 0, wide(BOARD).as_ptr()), FILE_MAP_READ)?;
            let e = OpenEventW(EVENT_MODIFY_STATE, 0, wide(WANTED).as_ptr());
            (!e.is_null()).then_some((board, Handle(e)))
        }
    }
}

struct Manager(SC_HANDLE);
impl Manager {
    fn open(access: u32) -> Option<Manager> {
        let h = unsafe { OpenSCManagerW(std::ptr::null(), std::ptr::null(), access) };
        (!h.is_null()).then_some(Manager(h))
    }
    fn service(&self, access: u32) -> Option<Manager> {
        self.named(SERVICE, access)
    }
    fn named(&self, name: &str, access: u32) -> Option<Manager> {
        let h = unsafe { OpenServiceW(self.0, wide(name).as_ptr(), access) };
        (!h.is_null()).then_some(Manager(h))
    }
}
impl Drop for Manager {
    fn drop(&mut self) {
        unsafe { CloseServiceHandle(self.0) };
    }
}

pub fn installed() -> bool {
    Manager::open(SC_MANAGER_CONNECT).and_then(|m| m.service(SERVICE_QUERY_STATUS)).is_some()
}

fn start() {
    if let Some(s) = Manager::open(SC_MANAGER_CONNECT).and_then(|m| m.service(SERVICE_START)) {
        unsafe { StartServiceW(s.0, 0, std::ptr::null()) };
    }
}

// ---- Turning it on and off, as administrator ----

/// A folder only administrators can change, so nothing else on the PC can swap the program the service runs.
fn folder(name: &str) -> Option<PathBuf> {
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_ProgramFiles, SHGetKnownFolderPath};
    unsafe {
        let mut p = std::ptr::null_mut();
        if SHGetKnownFolderPath(&FOLDERID_ProgramFiles, 0, std::ptr::null_mut(), &mut p) != 0 {
            return None;
        }
        let n = (0..).take_while(|n| *p.add(*n) != 0).count();
        let path = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
        CoTaskMemFree(p.cast());
        Some(Path::new(&path).join(name))
    }
}

/// Removes a service together with its program.
fn take_away(m: &Manager, service: &str, dir: &str) -> Result<(), String> {
    const DELETE: u32 = 0x0001_0000;
    if let Some(s) = m.named(service, SERVICE_STOP | SERVICE_QUERY_STATUS | DELETE) {
        stop_and_wait(&s);
        if unsafe { DeleteService(s.0) } == 0 {
            return Err(format!("Windows didn't remove the service (error {}).", unsafe { GetLastError() }));
        }
    }
    if let Some(d) = folder(dir) {
        let _ = std::fs::remove_file(d.join("sensors.exe"));
        // Only goes away when nothing else is in it.
        let _ = std::fs::remove_dir(d);
    }
    Ok(())
}

fn stop_and_wait(s: &Manager) {
    let mut st = SERVICE_STATUS::default();
    unsafe { ControlService(s.0, SERVICE_CONTROL_STOP, &mut st) };
    for _ in 0..50 {
        if unsafe { QueryServiceStatus(s.0, &mut st) } == 0 || st.dwCurrentState == SERVICE_STOPPED {
            // The program file is let go of a moment after the service says it ended.
            std::thread::sleep(Duration::from_millis(200));
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub fn turn_on() -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let last = |what: &str| format!("{what} (error {}).", unsafe { GetLastError() });
    let m = Manager::open(SC_MANAGER_CREATE_SERVICE | SC_MANAGER_CONNECT).ok_or("This needs administrator rights.")?;
    let all = SERVICE_START | SERVICE_STOP | SERVICE_QUERY_STATUS | SERVICE_CHANGE_CONFIG | windows_sys::Win32::Storage::FileSystem::WRITE_DAC;
    let old = m.service(all);
    if let Some(s) = &old {
        stop_and_wait(s);
    }
    let _ = take_away(&m, BEFORE.0, BEFORE.1);
    let dir = folder(FOLDER).ok_or("Windows didn't say where programs go.")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let exe = dir.join("sensors.exe");
    std::env::current_exe().and_then(|me| std::fs::copy(me, &exe)).map_err(|e| format!("The sensor part couldn't be copied: {e}"))?;

    if !driver_there() {
        let setup = dir.join("PawnIO_setup.exe");
        std::fs::write(&setup, SETUP).map_err(|e| e.to_string())?;
        let done = std::process::Command::new(&setup).args(["-install", "-silent"]).creation_flags(0x0800_0000).status();
        let _ = std::fs::remove_file(&setup);
        let code = done.map_err(|e| e.to_string())?.code().unwrap_or(-1);
        if code == ERROR_SUCCESS_REBOOT_REQUIRED as i32 {
            return Err("The PawnIO driver is installed. Restart Windows once, then turn this on again.".into());
        }
        if code != 0 || !driver_there() {
            return Err(format!("The PawnIO driver couldn't be installed (code {code})."));
        }
    }

    let command = wide(&format!("\"{}\" --sensors", exe.display()));
    let (none, title) = (std::ptr::null(), wide(FOLDER));
    let s = match old {
        Some(s) => {
            let same = SERVICE_NO_CHANGE;
            let none_out = std::ptr::null_mut();
            if unsafe { ChangeServiceConfigW(s.0, same, same, same, command.as_ptr(), none, none_out, none, none, none, title.as_ptr()) } == 0 {
                return Err(last("Windows didn't change the service"));
            }
            s
        }
        None => {
            let (kind, when, trouble) = (SERVICE_WIN32_OWN_PROCESS, SERVICE_DEMAND_START, SERVICE_ERROR_IGNORE);
            let name = wide(SERVICE);
            let none_out = std::ptr::null_mut();
            let h = unsafe {
                CreateServiceW(m.0, name.as_ptr(), title.as_ptr(), all, kind, when, trouble, command.as_ptr(), none, none_out, none, none, none)
            };
            if h.is_null() {
                return Err(last("Windows didn't add the service"));
            }
            Manager(h)
        }
    };
    unsafe {
        let mut about = wide("Reads the processor's temperature and the graphics card's hotspot for Misfire while a game runs.");
        let d = SERVICE_DESCRIPTIONW { lpDescription: about.as_mut_ptr() };
        ChangeServiceConfig2W(s.0, SERVICE_CONFIG_DESCRIPTION, (&raw const d).cast());
        // Of everything the system account may do, this is all it keeps.
        let mut keep: Vec<u16> = "SeCreateGlobalPrivilege\0SeChangeNotifyPrivilege\0\0".encode_utf16().collect();
        let k = SERVICE_REQUIRED_PRIVILEGES_INFOW { pmszRequiredPrivileges: keep.as_mut_ptr() };
        ChangeServiceConfig2W(s.0, SERVICE_CONFIG_REQUIRED_PRIVILEGES_INFO, (&raw const k).cast());
        // The person at the PC may start and stop it without being asked again, but not change what it runs.
        let rules = Rules::new("D:(A;;CCLCSWRPWPDTLOCRSDRCWDWO;;;BA)(A;;CCLCSWRPWPDTLOCRRC;;;SY)(A;;LCRPWPLO;;;IU)")
            .ok_or("Windows didn't take the permissions.")?;
        if SetServiceObjectSecurity(s.0, windows_sys::Win32::Security::DACL_SECURITY_INFORMATION, rules.0.lpSecurityDescriptor) == 0 {
            return Err(last("Windows didn't take the permissions"));
        }
        if StartServiceW(s.0, 0, std::ptr::null()) == 0 {
            return Err(last("The sensor part didn't start"));
        }
    }
    Ok(())
}

/// Takes the service away again. PawnIO stays, because other programs may be using it; Windows lists it under apps.
pub fn turn_off() -> Result<(), String> {
    let m = Manager::open(SC_MANAGER_CONNECT).ok_or("This needs administrator rights.")?;
    let _ = take_away(&m, BEFORE.0, BEFORE.1);
    take_away(&m, SERVICE, FOLDER)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ryzen_registers() {
        // 70.5 degrees plainly, with the shifted scale, and on a model that adds 20.
        assert_eq!(ryzen(564 << 21, "Ryzen 7 5700X3D"), Some(70.5));
        assert_eq!(ryzen(956 << 21 | 1 << 19, "Ryzen 9 7950X"), Some(70.5));
        assert_eq!(ryzen(956 << 21 | 3 << 16, "Ryzen 9 7950X"), Some(70.5));
        assert_eq!(ryzen(724 << 21, "Ryzen 7 1700X"), Some(70.5));
        assert_eq!(ryzen(0, "Ryzen 7 5700X3D"), None);
    }

    #[test]
    fn intel_counts_down() {
        assert_eq!(intel(1 << 31 | 35 << 16, 100 << 16), Some(65.0));
        assert_eq!(intel(35 << 16, 100 << 16), None, "not valid yet");
    }

    #[test]
    fn hotspots_need_their_valid_bit() {
        assert_eq!(hotspot(1 << 30 | 0x4680), Some(70.5));
        assert_eq!(hotspot(0x4680), None);
        assert_eq!(hotspot(0xFFFF_FFFF), None, "a card that is switched off answers with ones");
    }

    #[test]
    fn asking_without_the_service_is_harmless() {
        let mut p = Pc { cpu_temp: Some(40.0), ..Default::default() };
        Client::default().read(&mut p);
        assert!(p.cpu_temp.is_some());
        let _ = (installed(), driver_there());
    }

    #[test]
    fn numbers_cross_the_board() {
        let map = unsafe { CreateFileMappingW(INVALID_HANDLE_VALUE, std::ptr::null(), PAGE_READWRITE, 0, 16, std::ptr::null()) };
        let b = Board::view(map, FILE_MAP_WRITE | FILE_MAP_READ).unwrap();
        assert_eq!(b.read(), None);
        b.write([Some(65.5), None]);
        assert_eq!(b.read(), Some((1, [Some(65.5), None])));
    }
}
