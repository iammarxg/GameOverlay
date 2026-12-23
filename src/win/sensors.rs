//! Temperatures, clocks, load and memory. Each reading has several sources; the cheapest that works is used, and what
//! none of them has stays empty.
use super::gpu::{Amd, Card};
use super::pdh::{Counter, Query};
use super::process::Snapshot;
use super::{from_wide, function, system_library, wide};
use crate::layout::Kind;
use crate::live::Pc;
use crate::reading::{Reading, Set};
use std::collections::HashMap;
use std::ffi::c_void;
use std::time::Instant;
use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};

const GB: f32 = 1024.0 * 1024.0 * 1024.0;

pub struct Sensors {
    nvidia: Option<Nvidia>,
    amd: Option<Amd>,
    /// Only for cards that aren't NVIDIA's, whose own library knows everything this does.
    card: Option<Card>,
    deep: super::deep::Client,
    cpu: Cpu,
    counters: Option<Counters>,
    shared: SharedReadings,
    threads: Threads,
    names: (Option<String>, Option<String>),
    round: u32,
    last: Pc,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    CpuLoad,
    Memory,
    Battery,
    Counters,
    GpuTemp,
    GpuPower,
    GpuLoad,
    GpuClocks,
    GpuFan,
    GpuVram,
    GpuHeldBack,
    GpuChips,
    GpuOthers,
    Deep,
    Shared,
    BusiestThread,
}

impl Part {
    pub const ALL: [Part; 16] = [
        Part::CpuLoad,
        Part::Memory,
        Part::Battery,
        Part::Counters,
        Part::GpuTemp,
        Part::GpuPower,
        Part::GpuLoad,
        Part::GpuClocks,
        Part::GpuFan,
        Part::GpuVram,
        Part::GpuHeldBack,
        Part::GpuChips,
        Part::GpuOthers,
        Part::Deep,
        Part::Shared,
        Part::BusiestThread,
    ];

    /// Whether anything that is shown comes from here. What limits the frame rate needs a few readings of its own.
    fn needed(self, shown: Set) -> bool {
        use Reading::*;
        let limit = shown.has(Limit);
        match self {
            Part::CpuLoad => limit || shown.has(CpuLoad),
            Part::Memory => shown.any(&[RamUsed, RamShare]),
            Part::Battery => shown.any(&[Reading::Battery, BatteryTime, BatteryPower]),
            Part::GpuTemp => shown.has(GpuTemp),
            Part::GpuPower => shown.has(GpuPower),
            Part::GpuLoad => limit || shown.has(GpuLoad),
            Part::GpuClocks => shown.any(&[GpuClock, GpuMemoryClock]),
            Part::GpuFan => shown.has(GpuFan),
            Part::GpuVram => shown.any(&[VramUsed, VramShare, VramGame]),
            Part::GpuHeldBack => shown.has(GpuHeldBack),
            Part::GpuChips => shown.any(&[GpuHotspot, GpuMemoryTemp]),
            Part::Deep => shown.any(&[CpuTemp, GpuHotspot]),
            Part::BusiestThread => limit || shown.has(CpuBusiest),
            // These give several readings at once.
            Part::Counters => limit || shown.any(&[CpuPower, CpuClock, VramGame, VramUsed, VramShare, GpuLoad]),
            Part::GpuOthers => limit || Reading::ALL.iter().any(|r| shown.has(*r) && matches!(r.home(), Kind::Gpu | Kind::Vram)),
            Part::Shared => true,
        }
    }
}

impl Default for Sensors {
    fn default() -> Self {
        Self::new()
    }
}

impl Sensors {
    pub fn new() -> Sensors {
        let nvidia = Nvidia::open();
        let card = if nvidia.is_none() { Card::open() } else { None };
        let gpu = nvidia.as_ref().and_then(|n| n.name.clone()).or_else(|| card.as_ref().map(|c| c.name.clone()));
        Sensors {
            cpu: Cpu::default(),
            amd: card.as_ref().filter(|c| c.name.contains("AMD") || c.name.contains("Radeon")).and_then(|c| Amd::open(&c.name)),
            counters: Counters::open(card.as_ref().map(|c| c.luid.clone())),
            card,
            deep: Default::default(),
            shared: SharedReadings,
            threads: Threads::default(),
            names: (gpu.map(|n| n.replace("NVIDIA ", "").replace("AMD ", "").replace("(R)", "").replace("(TM)", "")), cpu_name()),
            nvidia,
            round: 0,
            last: Pc::default(),
        }
    }

    /// `pid` is the game's, 0 for none. Only what is shown gets read.
    pub fn read(&mut self, pid: u32, shown: Set) -> Pc {
        let mut p = Pc { gpu_name: self.names.0.clone(), cpu_name: self.names.1.clone(), ..Default::default() };
        let rest = |every: u32| !self.round.is_multiple_of(every);
        let (rest2, rest3) = (rest(2), rest(3));
        for part in Part::ALL {
            // What takes longest to read and changes slowly is read less often.
            match part {
                p if !p.needed(shown) => {}
                Part::BusiestThread if rest3 && self.last.cpu_busiest.is_some() => p.cpu_busiest = self.last.cpu_busiest,
                Part::GpuFan if rest2 => (p.gpu_fan_percent, p.gpu_fan_rpm) = (self.last.gpu_fan_percent, self.last.gpu_fan_rpm),
                Part::GpuChips if rest2 => (p.gpu_memory_temp, p.gpu_hotspot) = (self.last.gpu_memory_temp, self.last.gpu_hotspot),
                _ => self.read_part(part, pid, &mut p),
            }
        }
        self.round += 1;
        self.last = p.clone();
        p
    }

    /// One source at a time, so `examples/cost.rs` can tell what each of them does to a game's frames.
    pub fn read_part(&mut self, part: Part, pid: u32, p: &mut Pc) {
        match part {
            Part::CpuLoad => p.cpu_load = self.cpu.load(),
            Part::Memory => memory(p),
            Part::Battery => battery(p),
            Part::Counters => {
                if let Some(c) = &mut self.counters {
                    c.read(pid, p);
                }
            }
            Part::Shared => self.shared.read(p),
            Part::Deep => self.deep.read(p),
            Part::GpuOthers => {
                if let Some(a) = &self.amd {
                    a.read(p);
                }
                if let Some(c) = &self.card {
                    c.read(p);
                }
            }
            Part::BusiestThread if pid != 0 => p.cpu_busiest = self.threads.busiest(pid),
            Part::BusiestThread => {}
            gpu => {
                if let Some(n) = &self.nvidia {
                    n.read(gpu, p);
                }
            }
        }
    }
}

// ---- NVIDIA ----

type Device = *mut c_void;
type Get32 = unsafe extern "C" fn(Device, *mut u32) -> i32;
type Get32With = unsafe extern "C" fn(Device, u32, *mut u32) -> i32;

struct Nvidia {
    name: Option<String>,
    device: Device,
    temperature: Option<Get32With>,
    power: Option<Get32>,
    load: Option<unsafe extern "C" fn(Device, *mut [u32; 2]) -> i32>,
    clock: Option<Get32With>,
    memory: Option<unsafe extern "C" fn(Device, *mut MemoryV2) -> i32>,
    fan_percent: Option<Get32>,
    fan_rpm: Option<unsafe extern "C" fn(Device, *mut [u32; 3]) -> i32>,
    held_back: Option<unsafe extern "C" fn(Device, *mut u64) -> i32>,
    chips: Option<MemoryChips>,
}
unsafe impl Send for Nvidia {}

#[repr(C)]
#[derive(Default)]
struct MemoryV2 {
    version: u32,
    total: u64,
    reserved: u64,
    free: u64,
    used: u64,
}

impl Nvidia {
    fn open() -> Option<Nvidia> {
        let lib = system_library("nvml.dll")?;
        unsafe {
            let init: unsafe extern "C" fn() -> i32 = function(lib, c"nvmlInit_v2")?;
            if init() != 0 {
                return None;
            }
            let handle: unsafe extern "C" fn(u32, *mut Device) -> i32 = function(lib, c"nvmlDeviceGetHandleByIndex_v2")?;
            let mut device = std::ptr::null_mut();
            if handle(0, &mut device) != 0 {
                return None;
            }
            let name: Option<unsafe extern "C" fn(Device, *mut u8, u32) -> i32> = function(lib, c"nvmlDeviceGetName");
            let mut buf = [0u8; 96];
            let name = name.filter(|f| f(device, buf.as_mut_ptr(), 96) == 0).map(|_| {
                let end = buf.iter().position(|b| *b == 0).unwrap_or(96);
                String::from_utf8_lossy(&buf[..end]).into_owned()
            });
            Some(Nvidia {
                name,
                device,
                temperature: function(lib, c"nvmlDeviceGetTemperature"),
                power: function(lib, c"nvmlDeviceGetPowerUsage"),
                load: function(lib, c"nvmlDeviceGetUtilizationRates"),
                clock: function(lib, c"nvmlDeviceGetClockInfo"),
                memory: function(lib, c"nvmlDeviceGetMemoryInfo_v2"),
                fan_percent: function(lib, c"nvmlDeviceGetFanSpeed"),
                fan_rpm: function(lib, c"nvmlDeviceGetFanSpeedRPM"),
                held_back: function(lib, c"nvmlDeviceGetCurrentClocksEventReasons"),
                chips: MemoryChips::open(),
            })
        }
    }

    fn read(&self, part: Part, p: &mut Pc) {
        let d = self.device;
        let get = |f: Option<Get32>| {
            let mut v = 0u32;
            f.filter(|f| unsafe { f(d, &mut v) } == 0).map(|_| v as f32)
        };
        let get_with = |f: Option<Get32With>, i: u32| {
            let mut v = 0u32;
            f.filter(|f| unsafe { f(d, i, &mut v) } == 0).map(|_| v as f32)
        };
        // Structures carry their own size and version, so an older driver can refuse them safely.
        match part {
            Part::GpuTemp => p.gpu_temp = get_with(self.temperature, 0),
            Part::GpuPower => p.gpu_watts = get(self.power).map(|v| v / 1000.0),
            Part::GpuClocks => {
                p.gpu_mhz = get_with(self.clock, 0);
                p.gpu_memory_mhz = get_with(self.clock, 2);
            }
            Part::GpuLoad => {
                let mut load = [0u32; 2];
                p.gpu_load = self.load.filter(|f| unsafe { f(d, &mut load) } == 0).map(|_| load[0] as f32);
            }
            Part::GpuFan => {
                p.gpu_fan_percent = get(self.fan_percent);
                let mut fan = [12 | (1 << 24), 0, 0];
                p.gpu_fan_rpm = self.fan_rpm.filter(|f| unsafe { f(d, &mut fan) } == 0).map(|_| fan[2] as f32);
            }
            Part::GpuVram => {
                let mut m = MemoryV2 { version: size_of::<MemoryV2>() as u32 | (2 << 24), ..Default::default() };
                if self.memory.is_some_and(|f| unsafe { f(d, &mut m) } == 0) {
                    p.vram_used = Some(m.used as f32 / GB);
                    p.vram_total = Some(m.total as f32 / GB);
                }
            }
            Part::GpuHeldBack => {
                let mut why = 0u64;
                if self.held_back.is_some_and(|f| unsafe { f(d, &mut why) } == 0) {
                    p.gpu_throttle = held_back(why).map(Into::into);
                }
            }
            Part::GpuChips => {
                if let Some(c) = &self.chips {
                    c.read(p);
                }
            }
            _ => {}
        }
    }
}

/// Being too hot is worth saying. Reaching the power limit is normal for a busy card.
fn held_back(reasons: u64) -> Option<&'static str> {
    const HARDWARE: u64 = 0x08;
    const SOFTWARE_HEAT: u64 = 0x20;
    const HARDWARE_HEAT: u64 = 0x40;
    const POWER_CABLE: u64 = 0x80;
    if reasons & (SOFTWARE_HEAT | HARDWARE_HEAT) != 0 {
        Some("Too hot")
    } else if reasons & (POWER_CABLE | HARDWARE) != 0 {
        Some("Power supply")
    } else {
        None
    }
}

/// Memory and hotspot temperature through a call in NVIDIA's driver that isn't documented. Other monitoring tools use
/// it too. It needs no administrator rights, and still gives the memory temperature on RTX 50 cards, where NVIDIA's
/// public library says it isn't available.
struct MemoryChips {
    gpu: *mut c_void,
    mask: u32,
    read: ThermalCall,
    /// Places of the hotspot and the memory in the answer; they moved between generations.
    hotspot: Option<usize>,
    memory: usize,
}
type ThermalCall = unsafe extern "C" fn(*mut c_void, *mut Thermal) -> i32;

#[repr(C)]
#[derive(Clone, Copy)]
struct Thermal {
    version: u32,
    mask: u32,
    _reserved: [i32; 8],
    /// In 1/256 of a degree.
    values: [i32; 32],
}

impl MemoryChips {
    fn open() -> Option<MemoryChips> {
        let lib = system_library("nvapi64.dll")?;
        unsafe {
            let find: unsafe extern "C" fn(u32) -> *const c_void = function(lib, c"nvapi_QueryInterface")?;
            let get = |id| Some(find(id)).filter(|p| !p.is_null());
            let init: unsafe extern "C" fn() -> i32 = std::mem::transmute(get(0x0150_E828)?);
            let list: unsafe extern "C" fn(*mut [*mut c_void; 64], *mut u32) -> i32 = std::mem::transmute(get(0xE5AC_921F)?);
            let full_name: unsafe extern "C" fn(*mut c_void, *mut [u8; 64]) -> i32 = std::mem::transmute(get(0xCEEE_8E9F)?);
            let read: ThermalCall = std::mem::transmute(get(0x65FE_3AAD)?);
            let (mut gpus, mut n) = ([std::ptr::null_mut(); 64], 0);
            if init() != 0 || list(&mut gpus, &mut n) != 0 || n == 0 {
                return None;
            }
            let mut name = [0u8; 64];
            full_name(gpus[0], &mut name);
            let name = String::from_utf8_lossy(&name).into_owned();
            let (hotspot, memory) = places(&name)?;
            // The call fails when asked for more sensors than the card has.
            let mut mask = 0;
            for bit in 0..32 {
                if read(gpus[0], &mut Thermal::asking(1 << bit)) != 0 {
                    break;
                }
                mask |= 1 << bit;
            }
            (mask != 0).then_some(MemoryChips { gpu: gpus[0], mask, read, hotspot, memory })
        }
    }

    fn read(&self, p: &mut Pc) {
        let mut t = Thermal::asking(self.mask);
        if unsafe { (self.read)(self.gpu, &mut t) } != 0 {
            return;
        }
        p.gpu_memory_temp = t.degrees(self.memory);
        p.gpu_hotspot = self.hotspot.and_then(|i| t.degrees(i));
    }
}

impl Thermal {
    fn degrees(&self, i: usize) -> Option<f32> {
        Some(self.values[i] as f32 / 256.0).filter(|v| (1.0..200.0).contains(v))
    }

    fn asking(mask: u32) -> Thermal {
        Thermal { version: size_of::<Thermal>() as u32 | (2 << 16), mask, _reserved: [0; 8], values: [0; 32] }
    }
}

/// Hotspot and memory positions by generation, as found by LibreHardwareMonitor. Unknown cards are left alone rather
/// than showing a number that might mean something else.
fn places(name: &str) -> Option<(Option<usize>, usize)> {
    let number: u32 = name.split_whitespace().find_map(|w| w.trim_end_matches(|c: char| c.is_alphabetic()).parse().ok().filter(|n| *n >= 1000))?;
    match (name.contains("RTX"), number / 1000) {
        (true, 5) => Some((None, 2)),
        (true, 4) => Some((Some(1), 7)),
        (true, 2 | 3) => Some((Some(1), 9)),
        _ => None,
    }
}

// ---- Counters Windows keeps for every maker's hardware ----

struct Counters {
    query: Query,
    performance: Option<Counter>,
    power: Option<Counter>,
    /// Load and memory of a card that isn't NVIDIA's.
    engines: Option<Counter>,
    vram: Option<Counter>,
    luid: Option<String>,
    game_vram: Option<(u32, Counter)>,
    base_mhz: Option<f32>,
}

impl Counters {
    fn open(luid: Option<String>) -> Option<Counters> {
        let mut query = Query::new()?;
        let c = Counters {
            performance: query.add(r"\Processor Information(_Total)\% Processor Performance"),
            power: query.add(r"\Energy Meter(*)\Power"),
            engines: luid.as_ref().and_then(|_| query.add(r"\GPU Engine(*)\Utilization Percentage")),
            vram: luid.as_ref().and_then(|l| query.add(&format!(r"\GPU Adapter Memory({l}*)\Dedicated Usage"))),
            luid,
            game_vram: None,
            base_mhz: registry_number(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "~MHz").map(|v| v as f32),
            query,
        };
        Some(c)
    }

    fn read(&mut self, pid: u32, p: &mut Pc) {
        if self.game_vram.is_some_and(|(of, _)| of != pid)
            && let Some((_, c)) = self.game_vram.take()
        {
            self.query.remove(c);
        }
        if pid != 0 && self.game_vram.is_none() {
            self.game_vram = self.query.add(&format!(r"\GPU Process Memory(pid_{pid}_*)\Dedicated Usage")).map(|c| (pid, c));
        }
        if !self.query.collect() {
            return;
        }
        p.cpu_mhz = self.performance.and_then(|c| self.query.one(c)).zip(self.base_mhz).map(|(v, b)| v as f32 / 100.0 * b);
        if let Some(c) = self.power {
            let (mut package, mut any) = (0.0, false);
            self.query.many(c, |name, v| {
                let name = name.to_ascii_lowercase();
                if name.ends_with("_pkg") {
                    package += v / 1000.0;
                    any = true;
                }
            });
            p.cpu_watts = any.then_some(package as f32).filter(|w| (0.5..2000.0).contains(w));
        }
        if let Some((_, c)) = self.game_vram {
            let mut bytes = 0.0;
            self.query.many(c, |_, v| bytes += v);
            p.vram_game = (bytes > 0.0).then_some(bytes as f32 / GB);
        }
        if let Some(c) = self.engines {
            // Names look like "pid_1234_luid_0x0_0xE5A2_phys_0_eng_0_engtype_3D". Every program has its own share of an
            // engine, and the busiest engine counts, as in Task Manager.
            let mut engines: HashMap<String, f64> = HashMap::new();
            let luid = self.luid.as_deref().unwrap_or_default();
            self.query.many(c, |name, v| {
                let name = name.to_ascii_lowercase();
                if let Some(at) = name.find(luid) {
                    *engines.entry(name[at..].to_owned()).or_default() += v;
                }
            });
            p.gpu_load = engines.values().copied().reduce(f64::max).map(|v| v.min(100.0) as f32);
        }
        if let Some(c) = self.vram {
            let mut bytes = 0.0;
            self.query.many(c, |_, v| bytes += v);
            p.vram_used = (bytes > 0.0).then_some(bytes as f32 / GB);
        }
    }
}

// ---- Processor, memory, battery ----

#[derive(Default)]
struct Cpu {
    before: Option<(u64, u64)>,
}

impl Cpu {
    fn load(&mut self) -> Option<f32> {
        use windows_sys::Win32::System::Threading::GetSystemTimes;
        let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
            return None;
        }
        let n = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
        // Time in the kernel already includes idle time.
        let now = (n(idle), n(kernel) + n(user));
        let before = self.before.replace(now)?;
        let (idle, all) = (now.0.checked_sub(before.0)?, now.1.checked_sub(before.1)?);
        (all > 0).then(|| (1.0 - idle as f32 / all as f32).clamp(0.0, 1.0) * 100.0)
    }
}

fn memory(p: &mut Pc) {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut m) } != 0 {
        p.ram_total = Some(m.ullTotalPhys as f32 / GB);
        p.ram_used = Some((m.ullTotalPhys - m.ullAvailPhys) as f32 / GB);
    }
}

fn battery(p: &mut Pc) {
    use windows_sys::Win32::System::Power::{
        CallNtPowerInformation, GetSystemPowerStatus, SYSTEM_BATTERY_STATE, SYSTEM_POWER_STATUS, SystemBatteryState,
    };
    let mut s = SYSTEM_POWER_STATUS::default();
    const NO_BATTERY: u8 = 128;
    if unsafe { GetSystemPowerStatus(&mut s) } == 0 || s.BatteryFlag & NO_BATTERY != 0 || s.BatteryLifePercent > 100 {
        return;
    }
    p.battery_percent = Some(f32::from(s.BatteryLifePercent));
    p.charging = s.ACLineStatus == 1;
    p.battery_minutes = (s.BatteryLifeTime != u32::MAX).then_some(s.BatteryLifeTime as f32 / 60.0);
    let mut b: SYSTEM_BATTERY_STATE = unsafe { std::mem::zeroed() };
    let r = unsafe { CallNtPowerInformation(SystemBatteryState, std::ptr::null(), 0, (&raw mut b).cast(), size_of_val(&b) as u32) };
    let rate = b.Rate as i32;
    if r == 0 && rate != 0 && rate != i32::MIN {
        p.battery_watts = Some(rate.unsigned_abs() as f32 / 1000.0);
    }
}

#[derive(Default)]
struct Threads {
    snapshot: Snapshot,
    before: HashMap<usize, i64>,
    pid: u32,
    at: Option<Instant>,
}

impl Threads {
    fn busiest(&mut self, pid: u32) -> Option<f32> {
        if !self.snapshot.take() {
            return None;
        }
        let now = Instant::now();
        let threads = self.snapshot.threads(pid);
        let passed = self.at.replace(now).map(|t| (now - t).as_secs_f32());
        let known = std::mem::replace(&mut self.before, threads.iter().copied().collect());
        if std::mem::replace(&mut self.pid, pid) != pid {
            return None;
        }
        let most = threads.iter().filter_map(|(id, t)| known.get(id).map(|b| t - b)).max()?;
        passed.filter(|s| *s > 0.05).map(|s| (most as f32 / 1e7 / s * 100.0).clamp(0.0, 100.0))
    }
}

fn registry_number(path: &str, name: &str) -> Option<u32> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW};
    let (mut v, mut n) = (0u32, 4u32);
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(path).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut v).cast(),
            &mut n,
        )
    };
    (r == 0).then_some(v)
}

pub fn cpu_name() -> Option<String> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let mut buf = [0u16; 128];
    let mut n = size_of_val(&buf) as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0").as_ptr(),
            wide("ProcessorNameString").as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut n,
        )
    };
    (r == 0).then(|| tidy_cpu(&from_wide(&buf)))
}

/// "AMD Ryzen 7 5700X3D 8-Core Processor" becomes "Ryzen 7 5700X3D".
fn tidy_cpu(name: &str) -> String {
    let mut s = name.replace("(R)", "").replace("(TM)", "").replace("(tm)", "");
    for junk in ["AMD ", "Intel ", " CPU", " Processor", "Genuine "] {
        s = s.replace(junk, if junk.starts_with(' ') { "" } else { " " });
    }
    let s = s.split('@').next().unwrap_or_default();
    s.split_whitespace().filter(|w| !w.ends_with("-Core")).collect::<Vec<_>>().join(" ")
}

// ---- Readings other monitoring programs share ----

/// MSI Afterburner and HWiNFO share what they read, which fills gaps such as the processor's fan.
struct SharedReadings;

struct View {
    map: HANDLE,
    at: windows_sys::Win32::System::Memory::MEMORY_MAPPED_VIEW_ADDRESS,
    len: usize,
}

impl View {
    fn open(name: &str) -> Option<View> {
        use windows_sys::Win32::System::Memory::*;
        unsafe {
            let map = OpenFileMappingW(FILE_MAP_READ, 0, wide(name).as_ptr());
            if map.is_null() {
                return None;
            }
            let at = MapViewOfFile(map, FILE_MAP_READ, 0, 0, 0);
            if at.Value.is_null() {
                CloseHandle(map);
                return None;
            }
            let mut info = MEMORY_BASIC_INFORMATION::default();
            VirtualQuery(at.Value, &mut info, size_of_val(&info));
            Some(View { map, at, len: info.RegionSize })
        }
    }
    fn bytes(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.at.Value.cast(), self.len) }
    }
}
impl Drop for View {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::System::Memory::UnmapViewOfFile(self.at);
            CloseHandle(self.map);
        }
    }
}

impl SharedReadings {
    fn read(&self, p: &mut Pc) {
        if let Some(v) = View::open(r"Global\HWiNFO_SENS_SM2") {
            hwinfo(v.bytes(), p);
        }
        if p.cpu_temp.is_none()
            && let Some(v) = View::open("MAHMSharedMemory")
        {
            afterburner(v.bytes(), p);
        }
    }
}

fn u32_at(b: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize)
}
fn text_at(b: &[u8], at: usize, len: usize) -> Option<String> {
    let s = b.get(at..at + len)?;
    let end = s.iter().position(|c| *c == 0).unwrap_or(len);
    Some(s[..end].iter().map(|c| *c as char).collect())
}

/// Fills in only what is still missing.
fn give(slot: &mut Option<f32>, v: f32, sane: std::ops::Range<f32>) {
    if slot.is_none() && sane.contains(&v) {
        *slot = Some(v);
    }
}

fn hwinfo(b: &[u8], p: &mut Pc) {
    if b.get(..4) != Some(b"SiWH") && b.get(..4) != Some(b"HWiS") {
        return;
    }
    let (Some(start), Some(size), Some(count)) = (u32_at(b, 32), u32_at(b, 36), u32_at(b, 40)) else { return };
    for i in 0..count.min(4000) {
        let e = start + i * size;
        let (Some(kind), Some(name)) = (u32_at(b, e), text_at(b, e + 12, 128)) else { return };
        let Some(v) = b.get(e + 284..e + 292).map(|v| f64::from_le_bytes(v.try_into().expect("8 bytes")) as f32) else { return };
        match (kind, name.as_str()) {
            (1, "CPU (Tctl/Tdie)" | "CPU Package" | "CPU Die (average)") => give(&mut p.cpu_temp, v, 1.0..150.0),
            (1, "GPU Hot Spot Temperature") => give(&mut p.gpu_hotspot, v, 1.0..200.0),
            (1, "GPU Memory Junction Temperature") => give(&mut p.gpu_memory_temp, v, 1.0..200.0),
            (3, "CPU" | "CPU1" | "CPU Fan") => give(&mut p.cpu_fan_rpm, v, 1.0..20_000.0),
            (5, "CPU Package Power") => give(&mut p.cpu_watts, v, 0.5..2000.0),
            _ => {}
        }
    }
}

fn afterburner(b: &[u8], p: &mut Pc) {
    // "MAHM" as the number Afterburner writes, which is backwards in memory.
    if b.get(..4) != Some(b"MHAM") {
        return;
    }
    let (Some(start), Some(count), Some(size)) = (u32_at(b, 8), u32_at(b, 12), u32_at(b, 16)) else { return };
    for i in 0..count.min(1000) {
        let e = start + i * size;
        let Some(name) = text_at(b, e, 260) else { return };
        let Some(v) = u32_at(b, e + 5 * 260).map(|v| f32::from_bits(v as u32)) else { return };
        match name.as_str() {
            "CPU temperature" => give(&mut p.cpu_temp, v, 1.0..150.0),
            "GPU temperature" | "GPU1 temperature" => give(&mut p.gpu_temp, v, 1.0..150.0),
            "CPU power" => give(&mut p.cpu_watts, v, 0.5..2000.0),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_short() {
        assert_eq!(tidy_cpu("AMD Ryzen 7 5700X3D 8-Core Processor           "), "Ryzen 7 5700X3D");
        assert_eq!(tidy_cpu("Intel(R) Core(TM) i7-12700K CPU @ 3.60GHz"), "Core i7-12700K");
        assert_eq!(tidy_cpu("12th Gen Intel(R) Core(TM) i5-12600K"), "12th Gen Core i5-12600K");
    }

    #[test]
    fn only_known_cards_use_the_undocumented_temperatures() {
        assert_eq!(places("NVIDIA GeForce RTX 5070 Ti"), Some((None, 2)));
        assert_eq!(places("NVIDIA GeForce RTX 4090"), Some((Some(1), 7)));
        assert_eq!(places("NVIDIA GeForce RTX 3060 Laptop GPU"), Some((Some(1), 9)));
        assert_eq!(places("NVIDIA GeForce GTX 1080"), None);
        assert_eq!(places("NVIDIA GeForce RTX 6090"), None);
    }

    #[test]
    fn broken_shared_memory_is_ignored() {
        let mut p = Pc::default();
        for junk in
            [&b""[..], b"MHAM", b"SiWH", &[0xFF; 64], &[b"MHAM".as_slice(), &[0xFF; 60]].concat(), &[b"SiWH".as_slice(), &[0xFF; 60]].concat()]
        {
            hwinfo(junk, &mut p);
            afterburner(junk, &mut p);
        }
        assert_eq!(p, Pc::default());
    }

    #[test]
    fn this_pc_reports_the_basics() {
        let mut s = Sensors::new();
        s.read(std::process::id(), Set::EVERYTHING);
        std::thread::sleep(std::time::Duration::from_millis(300));
        let p = s.read(std::process::id(), Set::EVERYTHING);
        let used = p.ram_used.unwrap();
        assert!(used > 0.1 && used < p.ram_total.unwrap());
        assert!((0.0..=100.0).contains(&p.cpu_load.unwrap()));
        assert!(p.cpu_busiest.is_some());
    }
}
