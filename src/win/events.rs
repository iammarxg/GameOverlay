//! Listens to what programs report to Windows by themselves. Needs the permission to read frames, and nothing goes into a game.
use super::wide;
use std::sync::Arc;
use windows_sys::Win32::Foundation::ERROR_TIMEOUT;
use windows_sys::Win32::System::Diagnostics::Etw::*;
use windows_sys::core::GUID;

pub type OnEvent = unsafe extern "system" fn(*mut EVENT_RECORD);

pub struct Listener {
    name: &'static str,
    session: CONTROLTRACE_HANDLE,
    trace: PROCESSTRACE_HANDLE,
    thread: Option<std::thread::JoinHandle<()>>,
}

/// Which events are wanted from whom.
pub struct From<'a> {
    pub provider: GUID,
    /// Kinds of events: one of `any`, and all of `all` when that isn't 0.
    pub any: u64,
    pub all: u64,
    /// Only one program is asked, so all others go on as if nobody listened.
    pub pid: Option<u32>,
    /// Empty for every event.
    pub only: &'a [u16],
}

#[repr(C)]
struct Properties {
    main: EVENT_TRACE_PROPERTIES,
    name: [u16; 64],
}

fn properties((size, most): (u32, u32)) -> Properties {
    let mut p: Properties = unsafe { std::mem::zeroed() };
    p.main.Wnode.BufferSize = size_of::<Properties>() as u32;
    p.main.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
    p.main.Wnode.ClientContext = 1;
    p.main.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
    p.main.LoggerNameOffset = std::mem::offset_of!(Properties, name) as u32;
    p.main.BufferSize = size;
    p.main.MinimumBuffers = 4;
    p.main.MaximumBuffers = most;
    p.main.FlushTimer = 1;
    p
}

fn stop(name: &str) {
    unsafe { ControlTraceW(CONTROLTRACE_HANDLE { Value: 0 }, wide(name).as_ptr(), &mut properties((16, 8)).main, EVENT_TRACE_CONTROL_STOP) };
}

impl Listener {
    /// `on_event` gets a pointer to `seen` with each event, and runs on a thread of its own. What comes in waits in
    /// `buffers`: how many KB each, and how many at most. What doesn't fit is lost.
    pub fn start<T: Send + Sync + 'static>(name: &'static str, buffers: (u32, u32), seen: &Arc<T>, on_event: OnEvent) -> Option<Listener> {
        stop(name); // One left behind by a crash.
        let text = wide(name);
        let mut session = CONTROLTRACE_HANDLE::default();
        if unsafe { StartTraceW(&mut session, text.as_ptr(), &mut properties(buffers).main) } != 0 {
            return None;
        }
        let mut log: EVENT_TRACE_LOGFILEW = unsafe { std::mem::zeroed() };
        log.LoggerName = text.as_ptr().cast_mut();
        log.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
        log.Anonymous2.EventRecordCallback = Some(on_event);
        log.Context = Arc::as_ptr(seen).cast_mut().cast();
        let trace = unsafe { OpenTraceW(&mut log) };
        if trace.Value == u64::MAX {
            stop(name);
            return None;
        }
        // The thread keeps its own share of `seen`, so the pointer given to Windows stays good until it ends.
        let hold = seen.clone();
        let thread = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                unsafe { ProcessTrace(&trace, 1, std::ptr::null(), std::ptr::null()) };
                drop(hold);
            })
            .ok();
        Some(Listener { name, session, trace, thread })
    }

    /// Reports what happens from now on.
    pub fn listen(&self, from: &From) -> bool {
        self.control(from, EVENT_CONTROL_CODE_ENABLE_PROVIDER, 0)
    }
    /// The same, and asks for a list of everything that is there already.
    pub fn listen_and_list(&self, from: &From) -> bool {
        // A program that hasn't heard yet that somebody listens would ignore being asked for the list, so wait for that.
        const MOMENT: u32 = 200;
        self.control(from, EVENT_CONTROL_CODE_ENABLE_PROVIDER, MOMENT) && self.control(from, EVENT_CONTROL_CODE_CAPTURE_STATE, 0)
    }

    fn control(&self, from: &From, code: u32, wait: u32) -> bool {
        let pid = from.pid.unwrap_or_default();
        // Windows' own shape for a list of events: let these through, nothing, how many, which.
        let mut only = vec![1u16, from.only.len() as u16];
        only.extend(from.only);
        let mut filters = vec![];
        if from.pid.is_some() {
            filters.push(EVENT_FILTER_DESCRIPTOR { Ptr: (&raw const pid) as u64, Size: 4, Type: EVENT_FILTER_TYPE_PID });
        }
        if !from.only.is_empty() {
            filters.push(EVENT_FILTER_DESCRIPTOR { Ptr: only.as_ptr() as u64, Size: 2 * only.len() as u32, Type: EVENT_FILTER_TYPE_EVENT_ID });
        }
        let mut p: ENABLE_TRACE_PARAMETERS = unsafe { std::mem::zeroed() };
        p.Version = ENABLE_TRACE_PARAMETERS_VERSION_2;
        p.EnableFilterDesc = filters.as_mut_ptr();
        p.FilterDescCount = filters.len() as u32;
        let r = unsafe { EnableTraceEx2(self.session, &from.provider, code, TRACE_LEVEL_VERBOSE as u8, from.any, from.all, wait, &p) };
        // Some program always sleeps too deeply to answer in time.
        r == 0 || r == ERROR_TIMEOUT
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        stop(self.name);
        unsafe { CloseTrace(self.trace) };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
