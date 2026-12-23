//! Windows performance counters.
use super::wide;
use windows_sys::Win32::System::Performance::*;

/// Lets values go past 100%, as a boosted clock does. Missing from the bindings.
const PDH_FMT_NOCAP100: u32 = 0x8000;

pub struct Query {
    query: PDH_HQUERY,
    buffer: Vec<u64>,
}
#[derive(Clone, Copy)]
pub struct Counter(PDH_HCOUNTER);

impl Query {
    pub fn new() -> Option<Query> {
        let mut query = std::ptr::null_mut();
        (unsafe { PdhOpenQueryW(std::ptr::null(), 0, &mut query) } == 0).then(|| Query { query, buffer: vec![] })
    }
    /// The name is always the English one, whatever language Windows is in.
    pub fn add(&mut self, path: &str) -> Option<Counter> {
        let mut c = std::ptr::null_mut();
        (unsafe { PdhAddEnglishCounterW(self.query, wide(path).as_ptr(), 0, &mut c) } == 0).then_some(Counter(c))
    }
    pub fn remove(&mut self, c: Counter) {
        unsafe { PdhRemoveCounter(c.0) };
    }
    pub fn collect(&mut self) -> bool {
        unsafe { PdhCollectQueryData(self.query) == 0 }
    }
    pub fn one(&self, c: Counter) -> Option<f64> {
        let mut v = PDH_FMT_COUNTERVALUE::default();
        let r = unsafe { PdhGetFormattedCounterValue(c.0, PDH_FMT_DOUBLE | PDH_FMT_NOCAP100, std::ptr::null_mut(), &mut v) };
        (r == 0 && v.CStatus <= 1).then_some(unsafe { v.Anonymous.doubleValue })
    }
    /// Every instance of a counter with a `*` in its name.
    pub fn many(&mut self, c: Counter, mut each: impl FnMut(&str, f64)) {
        let (mut bytes, mut count) = ((self.buffer.len() * 8) as u32, 0u32);
        for _ in 0..3 {
            let at = if self.buffer.is_empty() { std::ptr::null_mut() } else { self.buffer.as_mut_ptr().cast() };
            let r = unsafe { PdhGetFormattedCounterArrayW(c.0, PDH_FMT_DOUBLE | PDH_FMT_NOCAP100, &mut bytes, &mut count, at) };
            if r == PDH_MORE_DATA {
                self.buffer.resize(bytes as usize / 8 + 64, 0);
                bytes = (self.buffer.len() * 8) as u32;
                continue;
            }
            if r != 0 || at.is_null() {
                return;
            }
            let items = unsafe { std::slice::from_raw_parts(at.cast::<PDH_FMT_COUNTERVALUE_ITEM_W>(), count as usize) };
            for i in items.iter().filter(|i| i.FmtValue.CStatus <= 1 && !i.szName.is_null()) {
                let name = unsafe {
                    let n = (0..).take_while(|n| *i.szName.add(*n) != 0).count();
                    String::from_utf16_lossy(std::slice::from_raw_parts(i.szName, n))
                };
                each(&name, unsafe { i.FmtValue.Anonymous.doubleValue });
            }
            return;
        }
    }
}

impl Drop for Query {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}
