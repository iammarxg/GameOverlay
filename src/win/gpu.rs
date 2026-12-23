//! Graphics cards of every maker. Windows itself knows temperature, fan and clocks, as Task Manager shows them, and
//! AMD's driver brings a library that knows more. NVIDIA has its own part in `sensors.rs`.
use super::{from_wide, function, system_library};
use crate::live::Pc;
use std::ffi::c_void;
use windows_sys::Wdk::Graphics::Direct3D::*;

const GB: f32 = 1024.0 * 1024.0 * 1024.0;

/// The card with the most memory of its own, asked through Windows.
pub struct Card {
    handle: u32,
    pub name: String,
    /// "luid_0x00000000_0x0000E5A2", as performance counters call it.
    pub luid: String,
    memory: u64,
}

impl Card {
    pub fn open() -> Option<Card> {
        let mut list = [D3DKMT_ADAPTERINFO::default(); 16];
        let mut e = D3DKMT_ENUMADAPTERS2 { NumAdapters: list.len() as u32, pAdapters: list.as_mut_ptr() };
        if unsafe { D3DKMTEnumAdapters2(&mut e) } != 0 {
            return None;
        }
        let mut best: Option<Card> = None;
        for a in &list[..(e.NumAdapters as usize).min(list.len())] {
            let mut c = Card {
                handle: a.hAdapter,
                name: String::new(),
                luid: format!("luid_0x{:08x}_0x{:08x}", a.AdapterLuid.HighPart, a.AdapterLuid.LowPart),
                memory: 0,
            };
            let mut size = D3DKMT_SEGMENTSIZEINFO::default();
            let mut names = D3DKMT_ADAPTERREGISTRYINFO::default();
            if !c.ask(KMTQAITYPE_GETSEGMENTSIZE, &mut size) || !c.ask(KMTQAITYPE_ADAPTERREGISTRYINFO, &mut names) {
                continue;
            }
            c.memory = size.DedicatedVideoMemorySize;
            c.name = from_wide(&names.AdapterString);
            if !c.name.is_empty() && !c.name.starts_with("Microsoft Basic") && best.as_ref().is_none_or(|b| c.memory > b.memory) {
                best = Some(c);
            }
        }
        best
    }

    fn ask<T>(&self, kind: KMTQUERYADAPTERINFOTYPE, answer: &mut T) -> bool {
        let mut q = D3DKMT_QUERYADAPTERINFO {
            hAdapter: self.handle,
            Type: kind,
            pPrivateDriverData: (answer as *mut T).cast(),
            PrivateDriverDataSize: size_of::<T>() as u32,
        };
        unsafe { D3DKMTQueryAdapterInfo(&mut q) == 0 }
    }

    /// Fills in what is still missing.
    pub fn read(&self, p: &mut Pc) {
        let some = |v: f32, sane: std::ops::Range<f32>| Some(v).filter(|v| sane.contains(v));
        let mut d = D3DKMT_ADAPTER_PERFDATA::default();
        if self.ask(KMTQAITYPE_ADAPTERPERFDATA, &mut d) {
            p.gpu_temp = p.gpu_temp.or(some(d.Temperature as f32 / 10.0, 1.0..150.0));
            p.gpu_memory_mhz = p.gpu_memory_mhz.or(some(d.MemoryFrequency as f32 / 1e6, 1.0..50_000.0));
            // A fan that stands still and a card without one both say zero.
            p.gpu_fan_rpm = p.gpu_fan_rpm.or(some(d.FanRPM as f32, 1.0..20_000.0));
        }
        let mut n = D3DKMT_NODE_PERFDATA::default();
        if self.ask(KMTQAITYPE_NODEPERFDATA, &mut n) {
            p.gpu_mhz = p.gpu_mhz.or(some(n.Frequency as f32 / 1e6, 1.0..10_000.0));
        }
        if p.vram_total.is_none() && self.memory > 0 {
            p.vram_total = Some(self.memory as f32 / GB);
        }
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        unsafe { D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: self.handle }) };
    }
}

// ---- AMD ----

type Context = *mut c_void;

/// The measurements AMD's driver keeps for its own overlay.
pub struct Amd {
    context: Context,
    card: i32,
    read: unsafe extern "C" fn(Context, i32, *mut Sensors) -> i32,
    destroy: Option<unsafe extern "C" fn(Context) -> i32>,
}
unsafe impl Send for Amd {}

#[repr(C)]
struct Sensors {
    size: i32,
    /// Whether it is supported, and its value.
    values: [[i32; 2]; 256],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct AdapterInfo {
    size: i32,
    index: i32,
    id: [u8; 256],
    place: [i32; 4],
    name: [u8; 256],
    display: [u8; 256],
    present: i32,
    exists: i32,
    driver: [[u8; 256]; 3],
    os_index: i32,
}
const _: () = assert!(size_of::<AdapterInfo>() == 1572);

/// Places in the list, from AMD's published `adl_defines.h`.
mod at {
    pub const CLOCK: usize = 1;
    pub const MEMORY_CLOCK: usize = 2;
    pub const EDGE: usize = 8;
    pub const MEMORY: usize = 9;
    pub const FAN_RPM: usize = 14;
    pub const FAN_PERCENT: usize = 15;
    pub const LOAD: usize = 19;
    pub const CHIP_POWER: usize = 23;
    pub const HOTSPOT: usize = 27;
    pub const GFX: usize = 28;
    pub const GFX_POWER: usize = 30;
    pub const CPU: usize = 32;
    pub const BOARD_POWER: usize = 73;
}

unsafe extern "C" {
    fn malloc(size: usize) -> *mut c_void;
}
unsafe extern "system" fn give_memory(size: i32) -> *mut c_void {
    unsafe { malloc(size.max(0) as usize) }
}

impl Amd {
    /// `name` is the card Windows picked, for PCs with more than one from AMD.
    pub fn open(name: &str) -> Option<Amd> {
        let lib = system_library("atiadlxx.dll")?;
        unsafe {
            let create: unsafe extern "C" fn(unsafe extern "system" fn(i32) -> *mut c_void, i32, *mut Context) -> i32 =
                function(lib, c"ADL2_Main_Control_Create")?;
            let count: unsafe extern "C" fn(Context, *mut i32) -> i32 = function(lib, c"ADL2_Adapter_NumberOfAdapters_Get")?;
            let info: unsafe extern "C" fn(Context, *mut AdapterInfo, i32) -> i32 = function(lib, c"ADL2_Adapter_AdapterInfo_Get")?;
            let read = function(lib, c"ADL2_New_QueryPMLogData_Get")?;
            let mut a = Amd { context: std::ptr::null_mut(), card: -1, read, destroy: function(lib, c"ADL2_Main_Control_Destroy") };
            if create(give_memory, 1, &mut a.context) != 0 {
                return None;
            }
            let mut n = 0;
            if count(a.context, &mut n) != 0 || !(1..=256).contains(&n) {
                return None;
            }
            let mut list = vec![std::mem::zeroed::<AdapterInfo>(); n as usize];
            if info(a.context, list.as_mut_ptr(), (size_of::<AdapterInfo>() * list.len()) as i32) != 0 {
                return None;
            }
            // Each screen output is listed as a card of its own, so many answer the same.
            let named = |i: &&AdapterInfo| i.name.split(|b| *b == 0).next().is_some_and(|t| String::from_utf8_lossy(t) == name);
            let works = |i: &&AdapterInfo| a.values(i.index).is_some_and(|v| v[at::CLOCK][0] != 0);
            let card = list.iter().filter(named).find(works).or_else(|| list.iter().find(works))?.index;
            a.card = card;
            Some(a)
        }
    }

    fn values(&self, card: i32) -> Option<[[i32; 2]; 256]> {
        let mut s = Sensors { size: size_of::<Sensors>() as i32, values: [[0; 2]; 256] };
        (unsafe { (self.read)(self.context, card, &mut s) } == 0).then_some(s.values)
    }

    pub fn read(&self, p: &mut Pc) {
        if let Some(v) = self.values(self.card) {
            fill(&v, p);
        }
    }
}

fn fill(v: &[[i32; 2]; 256], p: &mut Pc) {
    let get = |i: usize, sane: std::ops::Range<i32>| (v[i][0] != 0 && sane.contains(&v[i][1])).then_some(v[i][1] as f32);
    p.gpu_temp = get(at::EDGE, 1..150).or(get(at::GFX, 1..150));
    p.gpu_hotspot = get(at::HOTSPOT, 1..200);
    p.gpu_memory_temp = get(at::MEMORY, 1..200);
    p.gpu_mhz = get(at::CLOCK, 0..10_000);
    p.gpu_memory_mhz = get(at::MEMORY_CLOCK, 0..50_000);
    p.gpu_fan_rpm = get(at::FAN_RPM, 0..20_000);
    p.gpu_fan_percent = get(at::FAN_PERCENT, 0..101);
    p.gpu_load = get(at::LOAD, 0..101);
    p.gpu_watts = get(at::BOARD_POWER, 1..2000).or(get(at::CHIP_POWER, 1..2000)).or(get(at::GFX_POWER, 1..2000));
    // Chips with the processor and graphics in one, as in handhelds.
    p.cpu_temp = p.cpu_temp.or(get(at::CPU, 1..150));
}

impl Drop for Amd {
    fn drop(&mut self) {
        if let Some(f) = self.destroy.filter(|_| !self.context.is_null()) {
            unsafe { f(self.context) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_knows_the_card() {
        // Servers that only run tests have none.
        let Some(c) = Card::open() else { return };
        let mut p = Pc::default();
        c.read(&mut p);
        println!("{} {} {p:?}", c.name, c.luid);
        assert!(!c.name.is_empty());
        assert!(p.gpu_temp.is_none_or(|t| (5.0..120.0).contains(&t)));
    }

    #[test]
    fn amds_list_is_read_by_position() {
        let mut v = [[0; 2]; 256];
        for (i, x) in [(8, 61), (27, 78), (9, 84), (1, 2450), (14, 1430), (19, 97), (23, 0), (73, 301)] {
            v[i] = [1, x];
        }
        // Not supported, whatever it says.
        v[15] = [0, 55];
        let mut p = Pc { cpu_temp: Some(50.0), ..Default::default() };
        fill(&v, &mut p);
        assert_eq!((p.gpu_temp, p.gpu_hotspot, p.gpu_memory_temp), (Some(61.0), Some(78.0), Some(84.0)));
        assert_eq!((p.gpu_mhz, p.gpu_fan_rpm, p.gpu_fan_percent), (Some(2450.0), Some(1430.0), None));
        assert_eq!((p.gpu_load, p.gpu_watts, p.cpu_temp), (Some(97.0), Some(301.0), Some(50.0)));
    }
}
