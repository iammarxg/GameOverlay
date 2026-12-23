//! Counts the frames a game really starts.
//!
//! Games with DLSS frame generation must also have NVIDIA Reflex, and Reflex reports each step of a frame to Windows
//! with the frame's number. Frames made in between never start, so counting the numbers gives the rendered rate.
use super::wide;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use windows_sys::Win32::System::Diagnostics::Etw::*;
use windows_sys::core::GUID;

const SESSION: &str = "GameOverlay markers";
/// "PCLStatsTraceLoggingProvider".
const PROVIDER: GUID = GUID::from_u128(0x0d216f06_82a6_4d49_bc4f_8f38ae56efab);
const TICKS_PER_SECOND: i64 = 10_000_000;

#[derive(Default)]
struct Seen {
    pid: u32,
    /// Frame number and time, one for each frame.
    frames: VecDeque<(u64, i64)>,
}

pub struct Markers {
    seen: Arc<Mutex<Seen>>,
    trace: PROCESSTRACE_HANDLE,
    thread: Option<std::thread::JoinHandle<()>>,
}

#[repr(C)]
struct Properties {
    main: EVENT_TRACE_PROPERTIES,
    name: [u16; 64],
}

fn properties() -> Properties {
    let mut p: Properties = unsafe { std::mem::zeroed() };
    p.main.Wnode.BufferSize = size_of::<Properties>() as u32;
    p.main.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
    p.main.Wnode.ClientContext = 1;
    p.main.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
    p.main.LoggerNameOffset = std::mem::offset_of!(Properties, name) as u32;
    p.main.BufferSize = 16;
    p.main.MinimumBuffers = 4;
    p.main.MaximumBuffers = 8;
    p.main.FlushTimer = 1;
    p
}

fn stop_session() {
    let mut p = properties();
    unsafe { ControlTraceW(CONTROLTRACE_HANDLE { Value: 0 }, wide(SESSION).as_ptr(), &mut p.main, EVENT_TRACE_CONTROL_STOP) };
}

impl Markers {
    pub fn start(pid: u32) -> Option<Markers> {
        stop_session(); // One left behind by a crash.
        let name = wide(SESSION);
        let mut session = CONTROLTRACE_HANDLE::default();
        let mut p = properties();
        if unsafe { StartTraceW(&mut session, name.as_ptr(), &mut p.main) } != 0 {
            return None;
        }
        let on = unsafe {
            EnableTraceEx2(session, &PROVIDER, EVENT_CONTROL_CODE_ENABLE_PROVIDER, TRACE_LEVEL_VERBOSE as u8, u64::MAX, 0, 0, std::ptr::null())
        };
        if on != 0 {
            stop_session();
            return None;
        }
        let seen = Arc::new(Mutex::new(Seen { pid, ..Default::default() }));
        let mut log: EVENT_TRACE_LOGFILEW = unsafe { std::mem::zeroed() };
        log.LoggerName = name.as_ptr().cast_mut();
        log.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
        log.Anonymous2.EventRecordCallback = Some(on_event);
        log.Context = Arc::as_ptr(&seen).cast_mut().cast();
        let trace = unsafe { OpenTraceW(&mut log) };
        if trace.Value == u64::MAX {
            stop_session();
            return None;
        }
        // The thread keeps its own share of `seen`, so the pointer given to Windows stays good until it ends.
        let hold = seen.clone();
        let thread = std::thread::Builder::new()
            .name("markers".into())
            .spawn(move || {
                unsafe { ProcessTrace(&trace, 1, std::ptr::null(), std::ptr::null()) };
                drop(hold);
            })
            .ok()?;
        Some(Markers { seen, trace, thread: Some(thread) })
    }

    /// Frames the game started each second, or `None` when it doesn't say.
    pub fn per_second(&self) -> Option<f32> {
        let s = self.seen.lock().ok()?;
        rate(&s.frames, now())
    }
}

impl Drop for Markers {
    fn drop(&mut self) {
        stop_session();
        unsafe { CloseTrace(self.trace) };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn now() -> i64 {
    use windows_sys::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
    let mut t = Default::default();
    unsafe { GetSystemTimePreciseAsFileTime(&mut t) };
    ((t.dwHighDateTime as i64) << 32) | t.dwLowDateTime as i64
}

/// Windows hands events over up to a second late, so the rate comes from the frames themselves.
fn rate(frames: &VecDeque<(u64, i64)>, now: i64) -> Option<f32> {
    let last = frames.back()?.1;
    if now - last > 4 * TICKS_PER_SECOND {
        return None;
    }
    let recent: Vec<i64> = frames.iter().rev().map(|f| f.1).take_while(|t| last - t <= TICKS_PER_SECOND).collect();
    let span = last - recent.last()?;
    (recent.len() > 2 && span > 0).then(|| (recent.len() - 1) as f32 * TICKS_PER_SECOND as f32 / span as f32)
}

unsafe extern "system" fn on_event(e: *mut EVENT_RECORD) {
    let e = unsafe { &*e };
    if e.EventHeader.ProviderId.data1 != PROVIDER.data1 || e.UserDataLength < 12 || e.UserContext.is_null() {
        return;
    }
    let seen = unsafe { &*e.UserContext.cast::<Mutex<Seen>>() };
    let Ok(mut s) = seen.lock() else { return };
    if s.pid != e.EventHeader.ProcessId {
        return;
    }
    // Marker and frame number come first in every version of the event. The others are shorter.
    let data = unsafe { std::slice::from_raw_parts(e.UserData.cast::<u8>(), 12) };
    let marker = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
    let frame = u64::from_le_bytes([data[4], data[5], data[6], data[7], data[8], data[9], data[10], data[11]]);
    note(&mut s.frames, marker, frame, e.EventHeader.TimeStamp);
}

fn note(frames: &mut VecDeque<(u64, i64)>, marker: u32, frame: u64, time: i64) {
    const SIMULATION_START: u32 = 0;
    if marker != SIMULATION_START || frames.back().is_some_and(|f| f.0 == frame) {
        return;
    }
    frames.push_back((frame, time));
    while frames.front().is_some_and(|f| time - f.1 > 3 * TICKS_PER_SECOND) {
        frames.pop_front();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_each_started_frame_once() {
        let mut f = VecDeque::new();
        let step = TICKS_PER_SECOND / 50;
        for i in 0..200i64 {
            for marker in 0..6 {
                note(&mut f, marker, i as u64, i * step + i64::from(marker));
            }
            note(&mut f, 0, i as u64, i * step + 9);
        }
        let now = 200 * step;
        assert!((rate(&f, now).unwrap() - 50.0).abs() < 0.5);
        assert_eq!(rate(&f, now + 10 * TICKS_PER_SECOND), None, "a game that stopped says nothing");
    }
}
