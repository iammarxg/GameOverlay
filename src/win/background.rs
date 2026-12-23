//! The part that keeps running: it notices games, reads them, and draws the overlay. It has no window of its own to
//! look at and never loads the settings window's code, which keeps it small.
use super::frames::{self, Feed, State};
use super::process::{self, Alive, Snapshot};
use super::sensors::Sensors;
use super::window::{Front, Overlay, front, refresh_rate};
use super::{games, ipc, keys, markers::Markers, textures::Textures, tray, wide};
use crate::canvas::Fonts;
use crate::cards::{Options, arrange, draw};
use crate::config::{self, Config, GameChoice};
use crate::layout::{Kind, Layout, Size};
use crate::live::{FramesState, Game, Live, Pc};
use crate::reading::{Reading, Set, Units};
use crate::stats::{Stats, limit};
use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Child;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const TICK: usize = 1;
const KEY_TOGGLE: i32 = 1;
const KEY_LAYOUT: i32 = 2;

thread_local! {
    static BACKGROUND: RefCell<Option<Background>> = const { RefCell::new(None) };
}

/// A game being read.
struct Watched {
    pid: u32,
    exe: String,
    name: String,
    hwnd: isize,
    area: crate::canvas::Rect,
    front: bool,
    since: Instant,
    alive: Option<Alive>,
    anti_cheat: Option<&'static str>,
    refresh: f32,
    feed: Feed,
    markers: Option<Markers>,
    textures: Option<Textures>,
    stats: Stats,
    state: FramesState,
    api: Option<String>,
    told_exclusive: bool,
}

struct Background {
    hwnd: HWND,
    path: PathBuf,
    config: Config,
    overlay: Overlay,
    fonts: Fonts,
    tray: tray::Tray,
    sensors: SensorThread,
    board: Option<ipc::Board>,
    /// The settings window wants numbers until then.
    listening: Option<Instant>,
    game: Option<Watched>,
    not_a_game: HashSet<String>,
    snapshot: Snapshot,
    settings: Option<Child>,
    taskbar_restarted: u32,
    interval: u32,
}

/// Starts the overlay and stays until it is told to quit.
pub fn run(open_settings: bool) -> Result<(), String> {
    use windows_sys::Win32::UI::HiDpi::*;
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let module = GetModuleHandleW(std::ptr::null());
        let class = wide(ipc::CLASS);
        let c = WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: module, lpszClassName: class.as_ptr(), ..Default::default() };
        RegisterClassW(&c);
        let none = std::ptr::null_mut();
        let hwnd = CreateWindowExW(0, class.as_ptr(), wide(crate::NAME).as_ptr(), WS_POPUP, 0, 0, 0, 0, none, none, module, std::ptr::null());
        if hwnd.is_null() {
            return Err("Windows didn't let the overlay start.".into());
        }
        let path = config::file();
        let mut b = Background {
            hwnd,
            config: config::load(&path),
            path,
            overlay: Overlay::new(),
            fonts: Fonts::default(),
            tray: tray::Tray::new(hwnd),
            sensors: SensorThread::start(),
            board: None,
            listening: None,
            game: None,
            not_a_game: HashSet::new(),
            snapshot: Snapshot::default(),
            settings: None,
            taskbar_restarted: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
            interval: 0,
        };
        b.apply();
        if open_settings || !b.config.welcomed {
            b.open_settings();
        }
        b.tick();
        BACKGROUND.set(Some(b));

        let hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            none,
            Some(on_front),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        let mut m = MSG::default();
        while GetMessageW(&mut m, none, 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        UnhookWinEvent(hook);
        // Closes PresentMon and takes the icon away.
        BACKGROUND.set(None);
    }
    Ok(())
}

fn with(f: impl FnOnce(&mut Background)) {
    BACKGROUND.with(|b| {
        // Showing a menu handles messages while we are still busy; those can wait for the next tick.
        if let Ok(mut b) = b.try_borrow_mut()
            && let Some(b) = b.as_mut()
        {
            f(b);
        }
    });
}

unsafe extern "system" fn on_front(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    with(Background::tick);
}

unsafe extern "system" fn on_message(hwnd: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_TIMER => with(Background::tick),
        ipc::RELOAD => with(|b| {
            b.config = config::load(&b.path);
            b.apply();
            b.tick();
        }),
        ipc::OPEN_SETTINGS => with(Background::open_settings),
        ipc::LISTENING => with(|b| {
            b.listening = Some(Instant::now() + Duration::from_secs(4));
            b.tick();
        }),
        ipc::QUIT => unsafe { PostQuitMessage(0) },
        // Also sent, with a zero, when another program stopped Windows from shutting down.
        WM_ENDSESSION if w != 0 => unsafe { PostQuitMessage(0) },
        WM_HOTKEY => with(|b| b.key(w as i32)),
        ipc::TRAY => match (l & 0xFFFF) as u32 {
            WM_CONTEXTMENU => {
                let mut ask = None;
                with(|b| ask = Some(b.menu()));
                // The menu runs its own message loop, so nothing may be borrowed while it is open.
                if let Some((game, layouts, current)) = ask {
                    let game = game.as_ref().map(|(n, on)| (n.as_str(), *on));
                    let choice = tray::menu(hwnd, &tray::Menu { game, layouts: &layouts, current: &current });
                    with(|b| b.chosen(choice, &layouts));
                }
            }
            NIN_SELECT => with(Background::open_settings),
            _ => {}
        },
        _ => {
            let mut again = false;
            with(|b| again = m == b.taskbar_restarted);
            if again {
                with(|b| b.tray.add());
            }
            return unsafe { DefWindowProcW(hwnd, m, w, l) };
        }
    }
    0
}

const NIN_SELECT: u32 = WM_USER;

type MenuState = (Option<(String, bool)>, Vec<String>, String);

impl Background {
    /// Takes over changed settings.
    fn apply(&mut self) {
        self.overlay.hide_from_capture(self.config.hide_from_capture);
        let mut taken = vec![];
        for (id, text) in [(KEY_TOGGLE, &self.config.keys.toggle), (KEY_LAYOUT, &self.config.keys.next_layout)] {
            unsafe {
                UnregisterHotKey(self.hwnd, id);
                if let Some((held, key)) = keys::parse(text)
                    && RegisterHotKey(self.hwnd, id, held, key) == 0
                {
                    taken.push(text.as_str());
                }
            }
        }
        if !taken.is_empty() {
            let t = format!("Another program already uses {}. Pick a different one in settings.", taken.join(" and "));
            self.tray.say("Shortcut not available", &t);
        }
        super::startup(self.config.start_with_windows);
    }

    fn change(&mut self, f: impl FnOnce(&mut Config)) {
        if let Ok(c) = config::change(&self.path, f) {
            self.config = c;
        }
        self.tick();
    }

    fn key(&mut self, id: i32) {
        match id {
            KEY_TOGGLE => self.toggle(),
            KEY_LAYOUT => {
                let all = self.config.layout_names();
                let now = all.iter().position(|n| *n == self.config.layout).map_or(0, |i| i + 1);
                let next = all[now % all.len()].clone();
                self.change(|c| c.layout = next);
            }
            _ => {}
        }
    }

    /// Switches the overlay on or off in the program in front. One that wasn't taken for a game gets added.
    fn toggle(&mut self) {
        let mut path = front().filter(|f| f.pid != std::process::id()).and_then(|f| process::path(f.pid));
        let exe = |path: &str| process::exe_name(path).to_lowercase();
        let refused = path.take_if(|p| !self.config.games.contains_key(&exe(p)) && games::never_a_game(process::exe_name(p)));
        if let Some(path) = path {
            let exe = exe(&path);
            let name =
                if self.config.games.contains_key(&exe) { None } else { games::from_store(&path).or_else(|| Some(games::name_from_file(&path))) };
            self.change(|c| {
                let g = c.games.entry(exe).or_default();
                if let Some(name) = name {
                    (g.name, g.path, g.played) = (name, path, now());
                }
                g.show = !g.show;
            });
        } else if self.game.is_some() {
            self.toggle_game();
        } else {
            // Without the name, somebody whose game is wrongly on that list would never find out why nothing happens.
            let why = refused.map(|p| format!("{} counts as an everyday program. ", process::exe_name(&p))).unwrap_or_default();
            let t = format!("{why}Press {} again while a game is in front.", self.config.keys.toggle.replace('+', " + "));
            self.tray.say("No game to show the overlay in", &t);
        }
    }

    fn toggle_game(&mut self) {
        if let Some(exe) = self.game.as_ref().map(|g| g.exe.clone()) {
            self.change(|c| {
                let g = c.games.entry(exe).or_default();
                g.show = !g.show;
            });
        }
    }

    fn menu(&mut self) -> MenuState {
        let game = self.game.as_ref().map(|g| (g.name.clone(), self.config.shows_in(&g.exe)));
        (game, self.config.layout_names(), self.config.layout.clone())
    }

    fn chosen(&mut self, c: Option<tray::Choice>, layouts: &[String]) {
        match c {
            Some(tray::Choice::Toggle) => self.toggle_game(),
            Some(tray::Choice::Layout(i)) => {
                if let Some(n) = layouts.get(i).cloned() {
                    self.change(|c| c.layout = n);
                }
            }
            Some(tray::Choice::Settings) => self.open_settings(),
            Some(tray::Choice::Quit) => unsafe { PostQuitMessage(0) },
            None => {}
        }
    }

    fn open_settings(&mut self) {
        if let Some(c) = &mut self.settings
            && matches!(c.try_wait(), Ok(None))
        {
            super::bring_forward(c.id());
            return;
        }
        if let Ok(exe) = std::env::current_exe() {
            self.settings = std::process::Command::new(exe).arg("--settings").spawn().ok();
        }
    }

    /// How often to look again. Without a game there is next to nothing to do.
    fn pace(&mut self, listening: bool) {
        let ms = if self.overlay.visible() || listening {
            (1000.0 / self.config.speed) as u32
        } else if self.game.is_some() {
            1000
        } else {
            2000
        };
        if ms != self.interval {
            self.interval = ms;
            unsafe { SetTimer(self.hwnd, TICK, ms, None) };
        }
    }

    fn tick(&mut self) {
        let front = front();
        self.follow(front.as_ref());
        let listening = self.listening.is_some_and(|t| t > Instant::now());
        if !listening {
            self.listening = None;
            self.board = None;
        }
        let shows = self.game.as_ref().is_some_and(|g| g.front && self.config.shows_in(&g.exe));
        let layout = self.game.as_ref().map(|g| self.config.layout_for(&g.exe));

        if shows || listening {
            let pid = self.game.as_ref().map_or(0, |g| g.pid);
            // The settings window can show anything. A game only gets what its layout has.
            let wanted = if listening { Set::EVERYTHING } else { layout.as_ref().map(Layout::readings).unwrap_or_default() };
            self.sensors.ask(Some((pid, wanted)));
        } else {
            self.sensors.ask(None);
        }
        let latency = shows && layout.as_ref().is_some_and(|l| l.has(Reading::Latency));
        let drawn = listening || layout.as_ref().is_some_and(|l| l.has(Reading::RenderResolution));
        let live = self.collect(latency, drawn);
        if listening {
            if self.board.is_none() {
                self.board = ipc::Board::writer();
            }
            if let Some(b) = &self.board {
                b.write(&live);
            }
        }
        match (shows, layout) {
            (true, Some(l)) => self.paint(&l, &live),
            _ => self.overlay.hide(),
        }
        let tip = match &self.game {
            Some(g) => format!("{}: {}", crate::NAME, g.name),
            None => crate::NAME.into(),
        };
        self.tray.tip(&tip);
        self.pace(listening);
    }

    /// Starts reading a game that came to the front, and lets go of one that closed.
    fn follow(&mut self, front: Option<&Front>) {
        if self.game.as_ref().is_some_and(|g| g.alive.as_ref().is_some_and(|a| !a.running())) {
            self.game = None;
        }
        let Some(f) = front else {
            if let Some(g) = &mut self.game {
                g.front = false;
            }
            return;
        };
        if let Some(g) = &mut self.game {
            let back = !g.front && g.pid == f.pid;
            g.front = g.pid == f.pid;
            if g.front {
                if back || (g.area.w, g.area.h) != (f.area.w, f.area.h) {
                    g.feed.check_again();
                }
                g.area = f.area;
                if g.hwnd != f.hwnd {
                    g.hwnd = f.hwnd;
                    g.refresh = refresh_rate(f.hwnd);
                }
                return;
            }
        }
        if f.pid == std::process::id() {
            return;
        }
        let Some(path) = process::path(f.pid) else { return };
        let exe = process::exe_name(&path).to_lowercase();
        let name = match self.config.games.get(&exe) {
            Some(g) if !g.name.is_empty() => g.name.clone(),
            Some(_) => games::name_from_file(&path),
            // Looking through the lists of games takes a moment, so programs that aren't one are remembered.
            None if self.not_a_game.contains(&exe) => return,
            None => {
                let Some(name) = games::recognise(&path) else {
                    self.not_a_game.insert(exe);
                    return;
                };
                name
            }
        };
        self.snapshot.take();
        let anti_cheat = games::anti_cheat(&path, &self.snapshot);
        let since = Instant::now();
        self.game = Some(Watched {
            pid: f.pid,
            exe: exe.clone(),
            name: name.clone(),
            hwnd: f.hwnd,
            area: f.area,
            front: true,
            since,
            alive: Alive::new(f.pid),
            anti_cheat,
            refresh: refresh_rate(f.hwnd),
            feed: Feed::new(f.pid, since),
            markers: None,
            textures: None,
            stats: Stats::default(),
            state: FramesState::Starting,
            api: None,
            told_exclusive: false,
        });
        let _ = config::change(&self.path, |c| {
            let auto = c.auto;
            let e = c.games.entry(exe).or_insert_with(|| GameChoice { show: auto, ..Default::default() });
            (e.name, e.path, e.played) = (name, path, now());
        })
        .map(|c| self.config = c);
    }

    fn collect(&mut self, latency: bool, drawn: bool) -> Live {
        let pc = self.sensors.latest();
        let Some(g) = &mut self.game else { return Live { pc, ..Default::default() } };
        // A game the overlay is switched off for isn't read either.
        if self.config.shows_in(&g.exe) || self.listening.is_some() {
            if g.markers.is_none() {
                g.markers = Markers::start(g.pid);
            }
            match &g.textures {
                None if drawn => g.textures = Textures::start(g.pid, process::age(g.pid)),
                Some(_) if !drawn => g.textures = None,
                _ => {}
            }
            g.stats.cover(self.config.graph_seconds, self.config.low_minutes);
            g.read(latency);
        } else {
            g.feed.pause();
            (g.markers, g.textures) = (None, None);
        }
        // Some protected games refuse to be waited for, so look for them in the list of running programs.
        if g.alive.is_none() && g.since.elapsed() > Duration::from_secs(3) {
            let mut found = false;
            self.snapshot.take();
            self.snapshot.names(|pid, _| found |= pid == g.pid);
            if !found {
                self.game = None;
                return Live { pc, ..Default::default() };
            }
        }
        let frames = g.stats.read(g.markers.as_ref().and_then(Markers::per_second));
        if let (Some(m), false) = (&g.feed.present_mode, g.told_exclusive)
            && frames::exclusive(m)
        {
            g.told_exclusive = true;
            let t = "This game has the screen to itself, so the overlay can't be seen. Borderless mode in the game's settings fixes that.";
            self.tray.say(&g.name, t);
        }
        let shown = (g.area.w as u32, g.area.h as u32);
        Live {
            limit: frames.map(|f| limit(&g.stats, &f, &pc, g.refresh)).unwrap_or_default(),
            frames,
            frames_state: g.state,
            graph: g.stats.graph(),
            game: Some(Game {
                name: g.name.clone(),
                exe: g.exe.clone(),
                pid: g.pid,
                api: g.api.clone(),
                present_mode: g.feed.present_mode.clone(),
                resolution: Some(shown),
                drawn: g.textures.as_ref().and_then(|t| t.drawn(shown)),
            }),
            pc,
        }
    }

    fn paint(&mut self, layout: &Layout, live: &Live) {
        let Some(g) = &self.game else { return };
        let o = options(&self.config, g.since);
        let look = self.config.look();
        let (scale, place) = fit(layout, live, &o, &self.fonts, g.area.w, g.area.h, self.config.scale, (self.config.margin, self.config.margin_y));
        let p = draw(layout, live, &look, &o, &mut self.fonts, scale, g.area.w / scale);
        self.overlay.show(&p, (g.area.x + place.0) as i32, (g.area.y + place.1) as i32);
        self.overlay.raise();
    }
}

impl Watched {
    fn read(&mut self, latency: bool) {
        let (front, stats) = (self.front, &mut self.stats);
        // Games slow down on purpose in the background; that isn't stutter.
        self.feed.read(latency || stats.needs_screen(), |f| {
            if front {
                stats.push(f);
            }
        });
        self.state = match &self.feed.state {
            State::Starting => FramesState::Starting,
            State::Reading => FramesState::Reading,
            State::NeedsPermission => FramesState::NeedsPermission,
            State::Failed(_) => FramesState::Failed,
        };
        if self.api.is_none()
            && let Some(runtime) = &self.feed.api
        {
            // Telling DirectX 11 and 12 apart means looking at the game's files in memory. Not with an anti-cheat around.
            let modules = if self.anti_cheat.is_none() { super::modules(self.pid) } else { vec![] };
            self.api = frames::api_name(runtime, |m| modules.iter().any(|n| n == m));
        }
    }
}

pub fn options(c: &Config, since: Instant) -> Options {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    let mut t = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut t) };
    let d = |v: u16| [b'0' + (v / 10) as u8, b'0' + (v % 10) as u8];
    let (h, m) = (d(t.wHour), d(t.wMinute));
    let minutes_played = (since.elapsed().as_secs() / 60) as u32;
    Options { units: Units { fahrenheit: c.fahrenheit, time: [h[0], h[1], b':', m[0], m[1]], minutes_played }, styles: c.readings.clone() }
}

/// How big to draw a layout on a screen, and where. Bigger screens get bigger widgets, and what doesn't fit shrinks.
#[allow(clippy::too_many_arguments)]
pub fn fit(l: &Layout, live: &Live, o: &Options, fonts: &Fonts, w: f32, h: f32, size: f32, margin: (f32, f32)) -> (f32, (f32, f32)) {
    let mut scale = (h / 1080.0).clamp(0.7, 3.0) * size;
    let wide = l.items.iter().any(|i| i.kind == Kind::Bar && i.size == Size::Wide);
    let (_, lw, lh) = arrange(l, live, o, fonts, if wide { w / scale } else { 0.0 });
    let edge = if wide { (0.0, 0.0) } else { margin };
    // A big distance may push the overlay along, but not make it smaller.
    let room = |all: f32, len: f32, edge: f32| if len > 0.0 { all / (len + 2.0 * edge.min(12.0)) } else { f32::MAX };
    if !wide {
        scale = scale.min(room(w, lw, edge.0));
    }
    scale = scale.min(room(h, lh, edge.1)).max(0.2);
    let area = crate::canvas::Rect::new(0.0, 0.0, w, h);
    let lw = if wide { w / scale } else { lw };
    let (x, y) = l.place.position(area, lw * scale, lh * scale, (edge.0 * scale, edge.1 * scale));
    (scale, (x.round(), y.round()))
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Reads sensors away from the drawing, so a slow one never holds the overlay up. Sleeps while nobody asks.
struct SensorThread {
    shared: Arc<(Mutex<SensorState>, Condvar)>,
}
#[derive(Default)]
struct SensorState {
    ask: Option<(u32, Set)>,
    latest: Pc,
    quit: bool,
}

impl SensorThread {
    fn start() -> SensorThread {
        let shared: Arc<(Mutex<SensorState>, Condvar)> = Arc::default();
        let s = shared.clone();
        std::thread::Builder::new()
            .name("sensors".into())
            .spawn(move || {
                super::work_quietly();
                let mut sensors: Option<Sensors> = None;
                loop {
                    let mut st = s.0.lock().expect("not poisoned");
                    while st.ask.is_none() && !st.quit {
                        st = s.1.wait(st).expect("not poisoned");
                    }
                    if st.quit {
                        return;
                    }
                    let (pid, want) = st.ask.unwrap_or_default();
                    drop(st);
                    let first = sensors.is_none();
                    let pc = sensors.get_or_insert_with(Sensors::new).read(pid, want);
                    let mut st = s.0.lock().expect("not poisoned");
                    st.latest = pc;
                    // Loads need two looks, so take the second one soon.
                    let wait = Duration::from_millis(if first { 250 } else { 1000 });
                    let _unused = s.1.wait_timeout_while(st, wait, |st| !st.quit).expect("not poisoned");
                }
            })
            .expect("a thread");
        SensorThread { shared }
    }
    fn ask(&self, a: Option<(u32, Set)>) {
        if let Ok(mut s) = self.shared.0.lock()
            && s.ask != a
        {
            s.ask = a;
            self.shared.1.notify_all();
        }
    }
    fn latest(&self) -> Pc {
        self.shared.0.lock().map(|s| s.latest.clone()).unwrap_or_default()
    }
}

impl Drop for SensorThread {
    fn drop(&mut self) {
        if let Ok(mut s) = self.shared.0.lock() {
            s.quit = true;
            self.shared.1.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::READY;

    #[test]
    fn every_layout_fits_every_screen() {
        let fonts = Fonts::default();
        let live = Live::sample(1.0, 2);
        let o = crate::cards::tests::options();
        for (w, h) in [(640.0, 480.0), (1280.0, 800.0), (1920.0, 1080.0), (2560.0, 1440.0), (3440.0, 1440.0), (3840.0, 2160.0), (1920.0, 480.0)] {
            for r in READY {
                let l = Layout::ready(r.name).unwrap();
                for size in [0.5, 1.0, 2.0] {
                    let (scale, (x, y)) = fit(&l, &live, &o, &fonts, w, h, size, (12.0, 40.0));
                    let (_, lw, lh) = arrange(&l, &live, &o, &fonts, w / scale);
                    let fits = x >= 0.0 && y >= 0.0 && x + lw * scale <= w + 1.5 && y + lh * scale <= h + 1.5;
                    assert!(fits, "{} at {size} on {w}x{h}: {x},{y} {}x{}", r.name, lw * scale, lh * scale);
                }
            }
        }
    }
}
