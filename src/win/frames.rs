//! Reads a game's frames through Intel's PresentMon, which listens to what Windows reports. Nothing goes into the game.
//!
//! PresentMon normally also follows the work of the graphics card. Turning that on froze the game for 20 to 44 ms every
//! time it was measured (`examples/cost.rs`), so it stays off here.
use crate::stats::Frame;
use std::io::{BufRead, BufReader, Read};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::HANDLE;

const PRESENTMON: &[u8] = include_bytes!("../../third_party/presentmon/PresentMon-2.6.1-x64.exe");
const PRESENTMON_NAME: &str = "PresentMon-2.6.1-x64.exe";
const NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Starting,
    Reading,
    NeedsPermission,
    Failed(String),
}

#[derive(Default)]
pub struct Shared {
    pub state: State,
    /// Frames since they were last taken.
    pub frames: Vec<Frame>,
    pub api: Option<String>,
    pub present_mode: Option<String>,
}

/// How far frames are followed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    /// Until the game hands them over. Next to free, and enough for everything but latency and most frame generation.
    Game,
    /// Until they are on the screen. Takes about 5% of one processor core.
    Screen,
}

impl Depth {
    fn session(self) -> &'static str {
        match self {
            Depth::Game => "Misfire frames",
            Depth::Screen => "Misfire screen",
        }
    }
}

pub struct Reader {
    child: Child,
    _job: Job,
    depth: Depth,
    pub shared: Arc<Mutex<Shared>>,
}

impl Reader {
    /// `since` is where the frames' times start counting.
    pub fn start(pid: u32, depth: Depth, since: Instant) -> std::io::Result<Reader> {
        let exe = unpack()?;
        let tracking: &[&str] = match depth {
            Depth::Game => &["--no_track_gpu", "--no_track_input", "--no_track_display"],
            Depth::Screen => &["--no_track_gpu", "--no_track_input", "--track_frame_type", "--track_pc_latency"],
        };
        let offset = since.elapsed().as_secs_f64() * 1000.0;
        let mut child = Command::new(exe)
            .args(["--process_id", &pid.to_string(), "--output_stdout", "--no_console_stats"])
            .args(tracking)
            .args(["--session_name", depth.session(), "--stop_existing_session", "--terminate_on_proc_exit"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(NO_WINDOW)
            .spawn()?;
        let job = Job::holding(&child);
        let shared = Arc::new(Mutex::new(Shared::default()));
        let (out, err) = (child.stdout.take().expect("piped"), child.stderr.take().expect("piped"));
        let s = shared.clone();
        std::thread::Builder::new().name("frames".into()).spawn(move || read_rows(out, err, offset, &s))?;
        Ok(Reader { child, _job: job, depth, shared })
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        // Stopping the session lets PresentMon finish by itself and leaves nothing running in Windows.
        stop_session(self.depth.session());
        for _ in 0..20 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// How long a new game is followed to the screen, to learn how it is shown and whether the driver adds frames.
const CHECK: Duration = Duration::from_secs(4);

/// A game's frames, followed only as far as needed at the moment.
pub struct Feed {
    pid: u32,
    since: Instant,
    game: Option<Reader>,
    screen: Option<Reader>,
    check_until: Option<Instant>,
    /// The driver adds frames that only show up on the way to the screen.
    driver_frames: bool,
    last: f64,
    pub state: State,
    pub api: Option<String>,
    pub present_mode: Option<String>,
}

impl Feed {
    pub fn new(pid: u32, since: Instant) -> Feed {
        Feed {
            pid,
            since,
            game: None,
            screen: None,
            check_until: Some(Instant::now() + CHECK),
            driver_frames: false,
            last: 0.0,
            state: State::Starting,
            api: None,
            present_mode: None,
        }
    }

    /// Looks again at how the game is shown, for example after it changed its window.
    pub fn check_again(&mut self) {
        self.check_until = Some(Instant::now() + CHECK);
    }

    /// Reads nothing at all until the next `read`.
    pub fn pause(&mut self) {
        (self.game, self.screen) = (None, None);
        self.check_again();
    }

    /// Starts and stops readers as needed and hands over new frames, followed `to_screen` when that is needed.
    pub fn read(&mut self, to_screen: bool, mut each: impl FnMut(Frame)) {
        let to_screen = to_screen || self.driver_frames;
        // The check only starts counting once frames arrive; a game can take a while to show its first one.
        if self.state != State::Reading && self.check_until.is_some() {
            self.check_again();
        }
        let checking = self.check_until.is_some_and(|t| t > Instant::now());
        if !checking {
            self.check_until = None;
        }
        let failed = matches!(self.state, State::NeedsPermission | State::Failed(_));
        let start = |r: &mut Option<Reader>, depth, state: &mut State| {
            if r.is_none() && !failed {
                match Reader::start(self.pid, depth, self.since) {
                    Ok(new) => *r = Some(new),
                    Err(e) => *state = State::Failed(e.to_string()),
                }
            }
        };
        if to_screen || checking {
            start(&mut self.screen, Depth::Screen, &mut self.state);
        } else {
            self.screen = None;
        }
        let reading = |r: &Option<Reader>| r.as_ref().and_then(|r| r.shared.lock().ok().map(|s| s.state == State::Reading)).unwrap_or(false);
        // The one keeps going until the other has taken over.
        if !to_screen {
            start(&mut self.game, Depth::Game, &mut self.state);
        } else if reading(&self.screen) {
            self.game = None;
        }
        let from_screen = to_screen && reading(&self.screen) || self.game.is_none();

        for (r, used) in [(&self.game, !from_screen), (&self.screen, from_screen)] {
            let Some(mut s) = r.as_ref().and_then(|r| r.shared.lock().ok()) else { continue };
            if used {
                self.state = s.state.clone();
            }
            if s.api.is_some() && self.api != s.api {
                self.api = s.api.clone();
            }
            if s.present_mode.is_some() && self.present_mode != s.present_mode {
                self.present_mode = s.present_mode.clone();
            }
            for f in s.frames.drain(..) {
                self.driver_frames |= f.generated;
                // Both readers report the same frames around a change of hands. A frame made by the driver has the same
                // time as the one it was made for.
                if used && f.at >= self.last {
                    self.last = f.at;
                    each(f);
                }
            }
        }
    }
}

fn stop_session(name: &str) {
    use windows_sys::Win32::System::Diagnostics::Etw::*;
    #[repr(C)]
    struct P {
        main: EVENT_TRACE_PROPERTIES,
        names: [u16; 512],
    }
    let mut p: P = unsafe { std::mem::zeroed() };
    p.main.Wnode.BufferSize = size_of::<P>() as u32;
    p.main.LoggerNameOffset = std::mem::offset_of!(P, names) as u32;
    p.main.LogFileNameOffset = p.main.LoggerNameOffset + 512;
    unsafe { ControlTraceW(CONTROLTRACE_HANDLE { Value: 0 }, super::wide(name).as_ptr(), &mut p.main, EVENT_TRACE_CONTROL_STOP) };
}

/// Writes the built-in PresentMon next to our settings, unless the very same file is there already.
fn unpack() -> std::io::Result<PathBuf> {
    let dir = crate::config::machine_folder();
    let path = dir.join(PRESENTMON_NAME);
    if std::fs::read(&path).is_ok_and(|f| f == PRESENTMON) {
        return Ok(path);
    }
    std::fs::create_dir_all(&dir)?;
    std::fs::write(&path, PRESENTMON)?;
    Ok(path)
}

/// Makes sure PresentMon never outlives us, even after a crash.
struct Job(HANDLE);
unsafe impl Send for Job {}

impl Job {
    fn holding(child: &Child) -> Job {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::*;
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of_val(&limits) as u32);
            AssignProcessToJobObject(job, child.as_raw_handle());
            Job(job)
        }
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0) };
    }
}

fn read_rows(out: impl Read, mut err: impl Read, offset: f64, shared: &Mutex<Shared>) {
    let mut lines = BufReader::with_capacity(32 * 1024, out);
    let mut line = String::new();
    let mut columns: Option<Columns> = None;
    let mut chains = Chains::default();
    while matches!(lines.read_line(&mut line), Ok(n) if n > 0) {
        let text = line.trim_end().trim_start_matches('\u{feff}');
        if let Some(c) = &columns {
            if let Some(mut row) = c.row(text) {
                row.frame.at += offset;
                if chains.main(row.chain, row.frame.at)
                    && let Ok(mut s) = shared.lock()
                {
                    s.state = State::Reading;
                    if s.api.as_deref() != Some(row.api) {
                        s.api = Some(row.api.into());
                    }
                    if row.mode.is_some() && s.present_mode.as_deref() != row.mode {
                        s.present_mode = row.mode.map(Into::into);
                    }
                    // Nobody is taking them, so don't pile up.
                    if s.frames.len() > 20_000 {
                        s.frames.clear();
                    }
                    s.frames.push(row.frame);
                }
            }
        } else if text.contains("ProcessID") {
            columns = Columns::new(text);
        }
        line.clear();
    }
    // The program ended. If it never got going, say why.
    let mut why = String::new();
    let _ = err.read_to_string(&mut why);
    if let Ok(mut s) = shared.lock()
        && s.state == State::Starting
    {
        let low = why.to_lowercase();
        s.state = if low.contains("access denied") || low.contains("administrator") || low.contains("privilege") {
            State::NeedsPermission
        } else if why.trim().is_empty() {
            State::Starting
        } else {
            State::Failed(why.lines().find(|l| !l.trim().is_empty()).unwrap_or_default().trim().into())
        };
    }
}

/// Where each value is. PresentMon's columns depend on its options, so they are looked up by name.
struct Columns {
    chain: usize,
    api: usize,
    time: usize,
    presents: usize,
    // Only there when frames are followed to the screen.
    mode: Option<usize>,
    kind: Option<usize>,
    display: Option<usize>,
    until_shown: Option<usize>,
    pc_latency: Option<usize>,
    cpu_busy: Option<usize>,
}

struct Row<'a> {
    chain: u64,
    api: &'a str,
    mode: Option<&'a str>,
    frame: Frame,
}

impl Columns {
    fn new(header: &str) -> Option<Columns> {
        let names: Vec<&str> = header.split(',').collect();
        let at = |n: &str| names.iter().position(|c| *c == n);
        Some(Columns {
            chain: at("SwapChainAddress")?,
            api: at("PresentRuntime")?,
            mode: at("PresentMode"),
            kind: at("FrameType"),
            time: at("TimeInMs")?,
            presents: at("MsBetweenPresents")?,
            display: at("MsBetweenDisplayChange"),
            until_shown: at("MsUntilDisplayed"),
            pc_latency: at("MsPCLatency"),
            cpu_busy: at("MsCPUBusy"),
        })
    }

    fn row<'a>(&self, line: &'a str) -> Option<Row<'a>> {
        let v: Vec<&str> = line.split(',').collect();
        let num = |i: usize| v.get(i).and_then(|t| t.parse::<f64>().ok()).filter(|n| n.is_finite());
        let kind = self.kind.and_then(|i| v.get(i).copied()).unwrap_or("Application");
        let generated = !matches!(kind, "Application" | "Repeated" | "Unspecified" | "NotSet" | "NA" | "");
        let (presents, display) = (num(self.presents), self.display.and_then(num));
        // A frame made by the driver has no present of its own, only a moment on the screen.
        let ms = if generated { display.or(presents) } else { presents.or(display) }?;
        let at = num(self.time)?;
        Some(Row {
            chain: u64::from_str_radix(v.get(self.chain)?.trim_start_matches("0x"), 16).unwrap_or(0),
            api: v.get(self.api)?,
            mode: self.mode.and_then(|i| v.get(i).copied()),
            frame: Frame {
                at,
                ms: ms as f32,
                shown: display.map(|v| v as f32),
                generated,
                work: self.cpu_busy.and_then(num).map(|v| v as f32),
                wait: self.until_shown.and_then(num).filter(|v| *v > 0.0).map(|v| v as f32),
                latency: self.pc_latency.and_then(num).map(|v| v as f32),
            },
        })
    }
}

/// A game can draw into more than one place, such as a launcher window. Only the busiest one counts.
#[derive(Default)]
struct Chains {
    main: u64,
    seen: Vec<(u64, u32)>,
    since: f64,
}

impl Chains {
    fn main(&mut self, chain: u64, at: f64) -> bool {
        if self.main == 0 {
            self.main = chain;
        }
        match self.seen.iter_mut().find(|s| s.0 == chain) {
            Some(s) => s.1 += 1,
            None => self.seen.push((chain, 1)),
        }
        if at - self.since > 1000.0 {
            let count = |c: u64| self.seen.iter().find(|s| s.0 == c).map_or(0, |s| s.1);
            if let Some(best) = self.seen.iter().max_by_key(|s| s.1)
                && best.1 > count(self.main) * 3 / 2
            {
                self.main = best.0;
            }
            self.seen.clear();
            self.since = at;
        }
        chain == self.main
    }
}

/// PresentMon's name for how a program draws, in words people know.
pub fn api_name(runtime: &str, modules: impl Fn(&str) -> bool) -> Option<String> {
    Some(match runtime {
        "D3D9" => "DirectX 9".into(),
        "DXGI" if modules("d3d12.dll") => "DirectX 12".into(),
        "DXGI" if modules("d3d11.dll") => "DirectX 11".into(),
        "DXGI" if modules("d3d10.dll") => "DirectX 10".into(),
        "DXGI" => "DirectX".into(),
        "Other" if modules("vulkan-1.dll") => "Vulkan".into(),
        "Other" if modules("opengl32.dll") => "OpenGL".into(),
        _ => return None,
    })
}

/// True when nothing drawn from outside can appear over the game.
pub fn exclusive(present_mode: &str) -> bool {
    present_mode.starts_with("Hardware: Legacy")
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "Application,ProcessID,SwapChainAddress,PresentRuntime,SyncInterval,PresentFlags,AllowsTearing,PresentMode,FrameType,TimeInMs,MsBetweenSimulationStart,MsBetweenPresents,MsBetweenDisplayChange,MsInPresentAPI,MsRenderPresentLatency,MsUntilDisplayed,MsPCLatency,CPUStartTimeInMs,MsBetweenAppStart,MsCPUBusy,MsCPUWait,MsGPULatency,MsGPUTime,MsGPUBusy,MsGPUWait,MsAnimationError,AnimationTime,MsFlipDelay";

    #[test]
    fn reads_a_real_row() {
        let c = Columns::new(HEADER).unwrap();
        let r = c.row("game.exe,35672,0x156E194F640,DXGI,0,0,0,Hardware Composed: Independent Flip,Application,5.3502,NA,5.78,6.97,0.06,0.28,5.88,NA,184,5.73,5.67,0.06,5.31,0.63,0.49,0.14,NA,0.0,NA").unwrap();
        assert_eq!((r.chain, r.api, r.mode), (0x156E194F640, "DXGI", Some("Hardware Composed: Independent Flip")));
        let f = Frame { at: 5.3502, ms: 5.78, shown: Some(6.97), generated: false, work: Some(5.67), wait: Some(5.88), latency: None };
        assert_eq!(r.frame, f);
    }

    #[test]
    fn a_generated_frame_uses_its_time_on_screen() {
        let c = Columns::new(HEADER).unwrap();
        let r = c.row("game.exe,1,0x1,DXGI,0,0,0,Hardware: Independent Flip,AMD_AFMF,5.3,NA,0.0,6.97,0.06,0.28,5.88,30.5,184,5.73,5.67,0.06,5.31,0.63,0.49,0.14,NA,0.0,NA").unwrap();
        assert_eq!((r.frame.ms, r.frame.generated, r.frame.latency), (6.97, true, Some(30.5)));
        assert!(c.row("cut off,1,0x1").is_none());
    }

    #[test]
    fn reads_the_short_rows_of_the_cheap_mode() {
        let c = Columns::new("Application,ProcessID,SwapChainAddress,PresentRuntime,SyncInterval,PresentFlags,TimeInMs,MsBetweenSimulationStart,MsBetweenPresents,MsInPresentAPI,MsRenderPresentLatency,CPUStartTimeInMs,MsBetweenAppStart,MsCPUBusy,MsCPUWait").unwrap();
        let r = c.row("game.exe,33084,0x1f,DXGI,0,0,334.6793,NA,8.46,0.0,0.0,334.2183,0.4610,0.4610,0.0000").unwrap();
        assert_eq!((r.chain, r.api, r.mode), (0x1F, "DXGI", None));
        assert_eq!(r.frame, Frame { at: 334.6793, ms: 8.46, work: Some(0.461), ..Default::default() });
    }

    #[test]
    fn follows_the_busiest_chain() {
        let mut c = Chains::default();
        for i in 0..40 {
            let at = f64::from(i) * 100.0;
            c.main(1, at);
            for _ in 0..10 {
                c.main(2, at);
            }
        }
        assert!(c.main(2, 5000.0));
        assert!(!c.main(1, 5000.1));
    }

    #[test]
    fn exclusive_fullscreen_is_recognised() {
        assert!(exclusive("Hardware: Legacy Flip") && exclusive("Hardware: Legacy Copy to front buffer"));
        assert!(!exclusive("Hardware: Independent Flip") && !exclusive("Composed: Flip"));
    }
}
