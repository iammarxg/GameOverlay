//! Every single thing the overlay can show: what it is called, what it says now, and when it is a warning.
use crate::layout::Kind;
use crate::live::{FramesState, Generation, Limit as Holds, Live};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Stands in for a number that isn't known.
pub const NONE: &str = "–";

/// New ones can go anywhere in this list: settings files keep the names, not the order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Reading {
    Fps,
    Rendered,
    Average,
    Low1,
    Low01,
    Stutters,
    Graph,
    FrameTime,
    Median,
    Longest,
    Limit,
    Latency,
    GpuLoad,
    GpuTemp,
    GpuHotspot,
    GpuMemoryTemp,
    GpuPower,
    GpuClock,
    GpuMemoryClock,
    GpuFan,
    GpuHeldBack,
    GpuName,
    VramUsed,
    VramShare,
    VramGame,
    CpuLoad,
    CpuBusiest,
    CpuTemp,
    CpuPower,
    CpuClock,
    CpuFan,
    CpuName,
    RamShare,
    RamUsed,
    Api,
    Resolution,
    RenderResolution,
    Generated,
    GameName,
    Battery,
    BatteryTime,
    BatteryPower,
    Time,
    Played,
}

/// Which side of a number is the bad one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bad {
    Above,
    Below,
}

/// A number that can turn red: which side is bad, the usual point (0 for never) and how far it can be set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Warning {
    pub bad: Bad,
    pub usual: f32,
    pub from: f32,
    pub to: f32,
    pub unit: &'static str,
}

/// What the user changed about one reading, wherever it is shown.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    pub name: Option<String>,
    pub colour: Option<[u8; 3]>,
    /// Turns red from here on. 0 means never.
    pub warn: Option<f32>,
}

pub type Styles = BTreeMap<Reading, Style>;

/// One reading as it is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub value: String,
    /// With its own space in front when it needs one.
    pub unit: &'static str,
    pub warn: bool,
}

impl Cell {
    fn new(value: String, unit: &'static str) -> Cell {
        Cell { value, unit, warn: false }
    }
    pub fn text(&self) -> String {
        if self.known() { format!("{}{}", self.value, self.unit) } else { self.value.clone() }
    }
    pub fn known(&self) -> bool {
        self.value != NONE
    }
}

/// How numbers are written, apart from their names and colours.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Units {
    pub fahrenheit: bool,
    /// "21:48", from the system clock.
    pub time: [u8; 5],
    pub minutes_played: u32,
}

impl Reading {
    pub const ALL: [Reading; 44] = {
        use Reading::*;
        [
            Fps,
            Rendered,
            Average,
            Low1,
            Low01,
            Stutters,
            Graph,
            FrameTime,
            Median,
            Longest,
            Limit,
            Latency,
            GpuLoad,
            GpuTemp,
            GpuHotspot,
            GpuMemoryTemp,
            GpuPower,
            GpuClock,
            GpuMemoryClock,
            GpuFan,
            GpuHeldBack,
            GpuName,
            VramUsed,
            VramShare,
            VramGame,
            CpuLoad,
            CpuBusiest,
            CpuTemp,
            CpuPower,
            CpuClock,
            CpuFan,
            CpuName,
            RamShare,
            RamUsed,
            Api,
            Resolution,
            RenderResolution,
            Generated,
            GameName,
            Battery,
            BatteryTime,
            BatteryPower,
            Time,
            Played,
        ]
    };

    /// The widget it belongs to.
    pub fn home(self) -> Kind {
        use Reading::*;
        match self {
            Fps | Rendered | Average | Low1 | Low01 | Stutters => Kind::Fps,
            Graph | FrameTime | Median | Longest => Kind::FrameTime,
            Limit => Kind::Limit,
            Latency => Kind::Latency,
            GpuLoad | GpuTemp | GpuHotspot | GpuMemoryTemp | GpuPower | GpuClock | GpuMemoryClock | GpuFan | GpuHeldBack | GpuName => Kind::Gpu,
            VramUsed | VramShare | VramGame => Kind::Vram,
            CpuLoad | CpuBusiest | CpuTemp | CpuPower | CpuClock | CpuFan | CpuName => Kind::Cpu,
            RamShare | RamUsed => Kind::Memory,
            Api | Resolution | RenderResolution | Generated | GameName => Kind::Graphics,
            Battery | BatteryTime | BatteryPower => Kind::Battery,
            Time | Played => Kind::Clock,
        }
    }

    /// Its name inside its own widget, where the rest is clear.
    pub fn name(self) -> &'static str {
        use Reading::*;
        match self {
            Fps => "FPS",
            Rendered => "Rendered",
            Average => "Average",
            Low1 => "1% low",
            Low01 => "0.1% low",
            Stutters => "Stutters",
            Graph => "Graph",
            FrameTime => "Frame time",
            Median => "Median",
            Longest => "Longest",
            Limit => "Limit",
            Latency => "Latency",
            GpuLoad | CpuLoad => "Load",
            GpuTemp | CpuTemp => "Temperature",
            GpuHotspot => "Hotspot",
            GpuMemoryTemp => "Memory chips",
            GpuPower | CpuPower | BatteryPower => "Power",
            GpuClock | CpuClock => "Clock",
            GpuMemoryClock => "Memory clock",
            GpuFan | CpuFan => "Fan",
            GpuHeldBack => "Held back by",
            GpuName | CpuName => "Model",
            VramUsed | RamUsed => "Used",
            VramShare | RamShare => "Share used",
            VramGame => "Used by the game",
            CpuBusiest => "Busiest thread",
            Api => "Drawn with",
            Resolution => "Resolution",
            RenderResolution => "Render resolution",
            Generated => "Frame generation",
            GameName => "Game",
            Battery => "Charge",
            BatteryTime => "Time left",
            Time => "Time",
            Played => "Time played",
        }
    }

    /// Its name on its own, in a list of all kinds of things.
    pub fn full_name(self) -> &'static str {
        use Reading::*;
        match self {
            Average => "Average FPS",
            GpuLoad => "GPU",
            GpuTemp => "GPU temp",
            GpuHotspot => "GPU hotspot",
            GpuMemoryTemp => "VRAM temp",
            GpuPower => "GPU power",
            GpuClock => "GPU clock",
            GpuMemoryClock => "VRAM clock",
            GpuFan => "GPU fan",
            GpuHeldBack => "GPU held by",
            GpuName => "GPU model",
            VramUsed | VramShare => "VRAM",
            VramGame => "VRAM, game",
            CpuLoad => "CPU",
            CpuBusiest => "CPU thread",
            CpuTemp => "CPU temp",
            CpuPower => "CPU power",
            CpuClock => "CPU clock",
            CpuFan => "CPU fan",
            CpuName => "CPU model",
            RamShare | RamUsed => "RAM",
            Battery => "Battery",
            BatteryTime => "Battery left",
            BatteryPower => "Battery power",
            Played => "Played",
            RenderResolution => "Rendered at",
            Generated => "Generation",
            r => r.name(),
        }
    }

    /// Its name with that of its widget in front, for lists of everything.
    pub fn listed(self) -> String {
        let home = self.home();
        match self.name() {
            _ if home.readings().len() == 1 => self.full_name().into(),
            n if n == home.name() => n.into(),
            n => format!("{}: {n}", home.name()),
        }
    }

    /// Put before a number that would be a mystery without it, where there is no room for names.
    pub fn hint(self) -> Option<&'static str> {
        use Reading::*;
        Some(match self {
            GpuHotspot => "Hot",
            GpuMemoryTemp | GpuMemoryClock => "Mem",
            CpuBusiest => "Thread",
            Average => "Average",
            Low1 => "1% low",
            Low01 => "0.1% low",
            Median => "Median",
            Longest => "Longest",
            Stutters => "Stutters",
            VramGame => "Game",
            RenderResolution => "Rendered at",
            _ => return None,
        })
    }

    /// One line about it for the settings window, where the name alone doesn't say enough.
    pub fn about(self) -> &'static str {
        use Reading::*;
        match self {
            Fps => "Every frame that reaches the screen, generated ones too",
            Rendered => "Drawn by the game itself, the filled block. Hollow blocks are generated frames",
            Average => "Over the same stretch of time as the lows",
            Low1 => "The slowest 1 in 100 frames",
            Low01 => "The slowest 1 in 1,000 frames",
            Stutters => "Frames that took twice as long as usual, since the start",
            Graph => "Red dots mark stutters",
            FrameTime => "How long a frame takes, on average",
            Median => "How long a frame usually takes",
            Longest => "The worst frame in the graph",
            Limit => "Says if the GPU, the CPU or a frame cap holds FPS back",
            Latency => "From the start of a frame to the screen. Takes about 5% of one CPU core",
            GpuHotspot => "The hottest spot on the chip",
            GpuMemoryTemp => "The memory chips around the GPU",
            GpuHeldBack => "What keeps the clock down, such as power or heat",
            VramGame => "The rest belongs to other programs",
            CpuBusiest => "A game can be held back by one thread while the CPU looks idle",
            Api => "DirectX, Vulkan or OpenGL",
            RenderResolution => "What DLSS, FSR or XeSS start from. Appears after the game's next start",
            Generated => "How many frames are shown for each one drawn",
            _ => "",
        }
    }

    pub fn warning(self) -> Option<Warning> {
        use Reading::*;
        let above = |usual, from, to, unit| Some(Warning { bad: Bad::Above, usual, from, to, unit });
        let below = |usual, from, to, unit| Some(Warning { bad: Bad::Below, usual, from, to, unit });
        match self {
            GpuTemp => above(85.0, 50.0, 110.0, "°"),
            GpuHotspot | GpuMemoryTemp => above(100.0, 50.0, 120.0, "°"),
            CpuTemp => above(90.0, 50.0, 110.0, "°"),
            CpuBusiest => above(95.0, 50.0, 100.0, "%"),
            VramShare | VramUsed | RamShare | RamUsed => above(95.0, 50.0, 100.0, "%"),
            Battery => below(10.0, 5.0, 50.0, "%"),
            GpuLoad | CpuLoad => above(0.0, 50.0, 100.0, "%"),
            Fps | Rendered | Average | Low1 | Low01 => below(0.0, 20.0, 240.0, " FPS"),
            FrameTime | Median | Longest => above(0.0, 4.0, 100.0, " ms"),
            Latency => above(0.0, 10.0, 200.0, " ms"),
            GpuPower | CpuPower => above(0.0, 50.0, 600.0, " W"),
            _ => None,
        }
    }

    /// The plain number behind it, in the unit of its warning.
    fn number(self, live: &Live) -> Option<f32> {
        use Reading::*;
        let (f, p) = (live.frames.as_ref(), &live.pc);
        let share = |a: Option<f32>, b: Option<f32>| a.zip(b).filter(|(_, b)| *b > 0.0).map(|(a, b)| a / b * 100.0);
        match self {
            Fps => f.map(|f| f.fps),
            Rendered => f.and_then(|f| f.rendered),
            Average => f.and_then(|f| f.average),
            Low1 => f.and_then(|f| f.low1),
            Low01 => f.and_then(|f| f.low01),
            FrameTime => f.map(|f| f.ms),
            Median => f.map(|f| f.median),
            Longest => f.map(|f| f.longest),
            Latency => f.and_then(|f| f.latency),
            GpuLoad => p.gpu_load,
            GpuTemp => p.gpu_temp,
            GpuHotspot => p.gpu_hotspot,
            GpuMemoryTemp => p.gpu_memory_temp,
            GpuPower => p.gpu_watts,
            CpuLoad => p.cpu_load,
            CpuBusiest => p.cpu_busiest,
            CpuTemp => p.cpu_temp,
            CpuPower => p.cpu_watts,
            VramUsed | VramShare => share(p.vram_used, p.vram_total),
            RamUsed | RamShare => share(p.ram_used, p.ram_total),
            Battery => p.battery_percent,
            _ => None,
        }
    }

    /// Whether it is past the point where it turns red.
    fn warns(self, live: &Live, style: Option<&Style>) -> bool {
        let (Some(w), Some(v)) = (self.warning(), self.number(live)) else { return false };
        // Plugged in, an empty battery is nothing to worry about.
        if self == Reading::Battery && live.pc.charging {
            return false;
        }
        let at = style.and_then(|s| s.warn).unwrap_or(w.usual);
        at > 0.0 && if w.bad == Bad::Above { v >= at } else { v <= at }
    }

    /// What it says now. `None` when there is nothing to say on this PC or in this game, so it takes no room.
    pub fn cell(self, live: &Live, u: &Units, style: Option<&Style>) -> Option<Cell> {
        use Reading::*;
        let p = &live.pc;
        let f = live.frames.as_ref();
        let num = |v: Option<f32>, unit| Cell::new(v.map_or(NONE.into(), whole), unit);
        let percent = |v: Option<f32>| num(v.map(|v| v.clamp(0.0, 100.0)), "%");
        let degrees = |v: Option<f32>| if u.fahrenheit { num(v.map(|c| c * 1.8 + 32.0), " °F") } else { num(v, " °C") };
        let gb = |v: Option<f32>| Cell::new(v.map_or(NONE.into(), |v| format!("{v:.1}")), " GB");
        let share = |a: Option<f32>, b: Option<f32>| percent(a.zip(b).filter(|(_, b)| *b > 0.0).map(|(a, b)| a / b * 100.0));
        let size = |(w, h): (u32, u32)| format!("{w}×{h}");
        let words = |s: Option<&str>| Cell::new(s.unwrap_or(NONE).into(), "");
        let made = f.and_then(|f| if let Generation::On(x) = f.generation { Some(x) } else { None });
        let mut c = match self {
            Fps => num(f.map(|f| f.fps), ""),
            Rendered => {
                made?;
                num(f.and_then(|f| f.rendered), "")
            }
            Average => num(f.and_then(|f| f.average), ""),
            Low1 => num(f.and_then(|f| f.low1), ""),
            Low01 => num(f.and_then(|f| f.low01), ""),
            Stutters => num(f.map(|f| f.stutters as f32), ""),
            Graph => return None,
            FrameTime => millis(f.map(|f| f.ms)),
            Median => millis(f.map(|f| f.median)),
            Longest => millis(f.map(|f| f.longest)),
            Limit => match live.limit {
                _ if f.is_none() => words(None),
                Holds::Unknown => words(Some("Not clear")),
                Holds::Gpu => words(Some("GPU")),
                Holds::Cpu | Holds::CpuThread => words(Some("CPU")),
                Holds::Cap(x) => Cell::new(whole(x), " cap"),
            },
            Latency => num(f.and_then(|f| f.latency), " ms"),
            GpuLoad => percent(p.gpu_load),
            GpuTemp => degrees(p.gpu_temp),
            GpuHotspot => degrees(Some(p.gpu_hotspot?)),
            GpuMemoryTemp => degrees(Some(p.gpu_memory_temp?)),
            GpuPower => num(p.gpu_watts, " W"),
            GpuClock => num(p.gpu_mhz, " MHz"),
            GpuMemoryClock => num(p.gpu_memory_mhz, " MHz"),
            GpuFan => match (p.gpu_fan_rpm, p.gpu_fan_percent) {
                (Some(r), _) => num(Some(r), " rpm"),
                (None, Some(s)) => num(Some(s), "% fan"),
                _ => num(None, ""),
            },
            GpuHeldBack => words(Some(p.gpu_throttle.as_deref().unwrap_or("Nothing"))),
            GpuName => words(p.gpu_name.as_deref()),
            VramUsed => gb(p.vram_used),
            VramShare => share(p.vram_used, p.vram_total),
            VramGame => gb(Some(p.vram_game?)),
            CpuLoad => percent(p.cpu_load),
            CpuBusiest => percent(p.cpu_busiest),
            CpuTemp => degrees(Some(p.cpu_temp?)),
            CpuPower => num(p.cpu_watts, " W"),
            CpuClock => Cell::new(p.cpu_mhz.map_or(NONE.into(), |v| format!("{:.2}", v / 1000.0)), " GHz"),
            CpuFan => num(Some(p.cpu_fan_rpm?), " rpm"),
            CpuName => words(p.cpu_name.as_deref()),
            RamShare => share(p.ram_used, p.ram_total),
            RamUsed => gb(p.ram_used),
            Api => words(Some(live.game.as_ref().and_then(|g| g.api.as_deref()).unwrap_or(NONE))),
            Resolution => Cell::new(live.game.as_ref().and_then(|g| g.resolution).map_or(NONE.into(), size), ""),
            RenderResolution => Cell::new(size(live.game.as_ref()?.drawn?), ""),
            Generated => Cell::new(made.map_or("Off".into(), |x| format!("{x:.0}x")), ""),
            GameName => words(live.game.as_ref().map(|g| g.name.as_str())),
            // Desktops have none, so there is nothing to leave a gap for.
            Battery => percent(Some(p.battery_percent?)),
            BatteryTime => {
                p.battery_percent?;
                // Without a guess from Windows, the next reading in line takes its spot.
                if p.charging { words(Some("Charging")) } else { Cell::new(duration(p.battery_minutes?), "") }
            }
            BatteryPower => {
                p.battery_percent?;
                num(p.battery_watts, " W")
            }
            Time => words(std::str::from_utf8(&u.time).ok().filter(|t| !t.starts_with('\0'))),
            Played => Cell::new(duration(u.minutes_played as f32), ""),
        };
        c.warn = self.warns(live, style);
        Some(c)
    }

    /// True for what only frames can tell, so it's empty until a game is read.
    pub fn from_frames(self) -> bool {
        matches!(self.home(), Kind::Fps | Kind::FrameTime | Kind::Limit | Kind::Latency) || self == Reading::Generated
    }

    /// True for what says nothing about the PC itself, only about a game while it runs.
    pub fn needs_game(self) -> bool {
        self.from_frames() || matches!(self, Reading::VramGame | Reading::CpuBusiest | Reading::Played) || self.home() == Kind::Graphics
    }
}

/// Said in place of the numbers while there are none.
pub fn waiting(state: FramesState) -> &'static str {
    match state {
        FramesState::NoGame => "No game",
        FramesState::Starting => "Starting",
        FramesState::Reading => "Waiting",
        FramesState::NeedsPermission => "Not allowed",
        FramesState::Failed => "Can't read",
    }
}

/// A handful of readings. Tells the sensors what is worth taking.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Set(u64);

const _: () = assert!(Reading::ALL.len() <= 64);

impl Set {
    pub const EVERYTHING: Set = Set(u64::MAX);
    pub fn add(&mut self, r: Reading) {
        self.0 |= 1 << r as u32;
    }
    pub fn has(self, r: Reading) -> bool {
        self.0 & (1 << r as u32) != 0
    }
    pub fn any(self, rs: &[Reading]) -> bool {
        rs.iter().any(|r| self.has(*r))
    }
}

impl FromIterator<Reading> for Set {
    fn from_iter<T: IntoIterator<Item = Reading>>(all: T) -> Set {
        let mut s = Set::default();
        all.into_iter().for_each(|r| s.add(r));
        s
    }
}

// ---- Numbers as text ----

pub fn whole(v: f32) -> String {
    let n = v.round() as i64;
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}
fn millis(v: Option<f32>) -> Cell {
    Cell::new(v.map_or(NONE.into(), |v| if v >= 100.0 { format!("{v:.0}") } else { format!("{v:.1}") }), " ms")
}
fn duration(minutes: f32) -> String {
    let m = minutes.round() as u32;
    if m >= 60 { format!("{} h {:02} m", m / 60, m % 60) } else { format!("{m} min") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(r: Reading, live: &Live) -> String {
        r.cell(live, &Units { time: *b"21:48", ..Default::default() }, None).map_or("nothing".into(), |c| c.text())
    }

    #[test]
    fn the_list_is_complete_and_in_order() {
        for (i, r) in Reading::ALL.iter().enumerate() {
            assert_eq!(*r as usize, i, "{r:?} is out of place");
        }
    }

    #[test]
    fn every_reading_can_be_picked_in_its_own_widget() {
        for r in Reading::ALL {
            assert!(r.home().readings().contains(&r), "{r:?}");
            assert_eq!(Kind::CARDS.iter().filter(|k| **k != Kind::List && k.readings().contains(&r)).count(), 1, "{r:?} has two homes");
        }
    }

    #[test]
    fn numbers_read_well() {
        assert_eq!(whole(1234.6), "1,235");
        assert_eq!(whole(999.4), "999");
        assert_eq!(whole(1234567.0), "1,234,567");
        assert_eq!(whole(-1234.0), "-1,234");
        assert_eq!(duration(130.0), "2 h 10 m");
        assert_eq!(duration(59.0), "59 min");
        let mut live = Live::sample(0.0, 2);
        assert_eq!(said(Reading::GpuTemp, &live), "64 °C");
        assert_eq!(said(Reading::CpuClock, &live), "4.04 GHz");
        assert_eq!(said(Reading::Rendered, &live), "62");
        live.pc.gpu_load = Some(104.0);
        assert_eq!(said(Reading::GpuLoad, &live), "100%");
        let warm = Units { fahrenheit: true, ..Default::default() };
        assert_eq!(Reading::GpuTemp.cell(&live, &warm, None).unwrap().text(), "147 °F");
    }

    #[test]
    fn what_a_pc_does_not_have_takes_no_room() {
        let empty = Live::default();
        for r in [Reading::GpuHotspot, Reading::CpuTemp, Reading::CpuFan, Reading::Battery, Reading::BatteryTime, Reading::Rendered] {
            assert_eq!(said(r, &empty), "nothing", "{r:?}");
        }
        assert_eq!((said(Reading::Fps, &empty), said(Reading::GpuLoad, &empty)), ("–".into(), "–".into()));
    }

    #[test]
    fn warnings_follow_the_users_choice() {
        let mut live = Live::sample(0.0, 1);
        live.pc.gpu_temp = Some(80.0);
        let warns =
            |r: Reading, live: &Live, at: Option<f32>| r.cell(live, &Units::default(), Some(&Style { warn: at, ..Default::default() })).unwrap().warn;
        assert!(!warns(Reading::GpuTemp, &live, None));
        assert!(warns(Reading::GpuTemp, &live, Some(75.0)));
        live.pc.gpu_temp = Some(95.0);
        assert!(warns(Reading::GpuTemp, &live, None) && !warns(Reading::GpuTemp, &live, Some(0.0)));
        // FPS is bad when it is low.
        assert!(!warns(Reading::Fps, &live, None) && warns(Reading::Fps, &live, Some(144.0)) && !warns(Reading::Fps, &live, Some(30.0)));
        live.pc.battery_percent = Some(5.0);
        assert!(warns(Reading::Battery, &live, None));
        live.pc.charging = true;
        assert!(!warns(Reading::Battery, &live, None));
    }

    #[test]
    fn a_set_remembers_what_was_put_in() {
        let s: Set = [Reading::Fps, Reading::Played].into_iter().collect();
        assert!(s.has(Reading::Fps) && s.has(Reading::Played) && !s.has(Reading::GpuTemp));
        assert!(s.any(&[Reading::GpuTemp, Reading::Played]) && Set::EVERYTHING.has(Reading::Time));
    }
}
