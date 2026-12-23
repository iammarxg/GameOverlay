//! Everything the overlay can show at one moment. A reading that isn't available is `None`, never 0.
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Live {
    pub game: Option<Game>,
    pub frames: Option<Frames>,
    pub frames_state: FramesState,
    /// Newest last, in milliseconds. Long frames are kept when several share a point.
    pub graph: Vec<f32>,
    pub pc: Pc,
    pub limit: Limit,
}

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Game {
    pub name: String,
    pub exe: String,
    pub pid: u32,
    /// "DirectX 12", "Vulkan" and so on.
    pub api: Option<String>,
    /// How Windows puts the game on the screen, in PresentMon's words.
    pub present_mode: Option<String>,
    /// What is on the screen.
    pub resolution: Option<(u32, u32)>,
    /// What the game draws before DLSS, FSR or XeSS make it bigger. `None` when it's the same, or can't be found out.
    pub drawn: Option<(u32, u32)>,
}

/// Why there are or aren't frame numbers.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FramesState {
    #[default]
    NoGame,
    Starting,
    Reading,
    /// Windows only lets administrators and one group of accounts read frames.
    NeedsPermission,
    Failed,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Frames {
    /// Everything that reaches the screen, generated frames included.
    pub fps: f32,
    /// Only what the game drew itself. `None` when it can't be told apart.
    pub rendered: Option<f32>,
    pub generation: Generation,
    pub ms: f32,
    pub median: f32,
    pub longest: f32,
    /// Over the same time as the lows.
    pub average: Option<f32>,
    pub low1: Option<f32>,
    pub low01: Option<f32>,
    pub stutters: u32,
    /// From the start of the frame to the screen.
    pub latency: Option<f32>,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
pub enum Generation {
    #[default]
    Unknown,
    Off,
    /// Frames on screen for each one the game drew.
    On(f32),
}

impl Generation {
    pub fn factor(self) -> usize {
        match self {
            Generation::On(f) => (f.round() as usize).clamp(2, 6),
            _ => 1,
        }
    }
}

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pc {
    pub gpu_name: Option<String>,
    pub gpu_load: Option<f32>,
    pub gpu_temp: Option<f32>,
    pub gpu_hotspot: Option<f32>,
    pub gpu_memory_temp: Option<f32>,
    pub gpu_watts: Option<f32>,
    pub gpu_mhz: Option<f32>,
    pub gpu_memory_mhz: Option<f32>,
    pub gpu_fan_rpm: Option<f32>,
    pub gpu_fan_percent: Option<f32>,
    /// What is holding the GPU's clock back, if it says.
    pub gpu_throttle: Option<String>,

    pub vram_used: Option<f32>,
    pub vram_total: Option<f32>,
    pub vram_game: Option<f32>,

    pub cpu_name: Option<String>,
    pub cpu_load: Option<f32>,
    /// The game's busiest thread, as a share of one core.
    pub cpu_busiest: Option<f32>,
    pub cpu_temp: Option<f32>,
    pub cpu_watts: Option<f32>,
    pub cpu_mhz: Option<f32>,
    pub cpu_fan_rpm: Option<f32>,

    pub ram_used: Option<f32>,
    pub ram_total: Option<f32>,

    pub battery_percent: Option<f32>,
    pub battery_watts: Option<f32>,
    pub battery_minutes: Option<f32>,
    pub charging: bool,
}

/// What keeps the frame rate from being higher.
#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
pub enum Limit {
    #[default]
    Unknown,
    Gpu,
    /// One of the game's threads can't go faster.
    CpuThread,
    /// Every core is busy.
    Cpu,
    /// A frame cap or VSync, at about this many FPS.
    Cap(f32),
}

impl Limit {
    pub fn title(self) -> String {
        match self {
            Limit::Unknown => "Limit not clear".into(),
            Limit::Gpu => "GPU is the limit".into(),
            Limit::CpuThread | Limit::Cpu => "CPU is the limit".into(),
            Limit::Cap(fps) => format!("Capped at {fps:.0} FPS"),
        }
    }
    pub fn tip(self) -> &'static str {
        match self {
            Limit::Unknown => "Nothing is full",
            Limit::Gpu => "Lower the resolution",
            Limit::CpuThread => "One thread is full",
            Limit::Cpu => "Every core is busy",
            Limit::Cap(_) => "VSync or a frame limit",
        }
    }
}

impl Live {
    /// Made-up numbers that move like a game's, for previews and tests.
    pub fn sample(seconds: f64, generation: usize) -> Live {
        let wave = |speed: f64, by: f64| ((seconds * speed).sin() * by) as f32;
        let noise = |n: i64| {
            let x = (n as f64 * 12.9898).sin() * 43758.5453;
            (x - x.floor()) as f32
        };
        let now = (seconds * 20.0) as i64;
        let graph: Vec<f32> = (now - 159..=now)
            .map(|n| {
                let spike = if n.rem_euclid(97) == 40 { 15.0 } else { 0.0 };
                8.0 + (n as f32 / 11.0).sin() * 0.35 + noise(n) * 0.8 + spike
            })
            .collect();
        let rendered = 62.0 + wave(0.7, 2.0);
        let factor = generation.max(1) as f32;
        Live {
            game: Some(Game {
                name: "Sample game".into(),
                exe: "sample.exe".into(),
                pid: 0,
                api: Some("DirectX 12".into()),
                present_mode: Some("Hardware: Independent Flip".into()),
                resolution: Some((2560, 1440)),
                drawn: Some((1707, 960)),
            }),
            frames: Some(Frames {
                fps: rendered * factor,
                rendered: Some(rendered),
                generation: if generation > 1 { Generation::On(factor) } else { Generation::Off },
                ms: 1000.0 / (rendered * factor),
                median: 7.9,
                longest: 23.8,
                average: Some(61.0 * factor),
                low1: Some(54.0 * factor),
                low01: Some(41.0 * factor),
                stutters: 2,
                latency: Some(31.0 + wave(0.9, 2.0)),
            }),
            frames_state: FramesState::Reading,
            graph,
            pc: Pc {
                gpu_name: Some("GeForce RTX 5070 Ti".into()),
                gpu_load: Some(97.0 + wave(1.1, 2.0)),
                gpu_temp: Some(64.0 + wave(0.2, 1.4)),
                gpu_hotspot: Some(75.0 + wave(0.2, 1.8)),
                gpu_memory_temp: Some(70.0 + wave(0.2, 1.2)),
                gpu_watts: Some(243.0 + wave(1.3, 7.0)),
                gpu_mhz: Some(2745.0 + wave(0.5, 15.0)),
                gpu_memory_mhz: Some(14001.0),
                gpu_fan_rpm: Some(1420.0 + wave(0.3, 12.0)),
                gpu_fan_percent: Some(43.0),
                gpu_throttle: None,
                vram_used: Some(11.8),
                vram_total: Some(16.0),
                vram_game: Some(9.9),
                cpu_name: Some("Ryzen 7 5700X3D".into()),
                cpu_load: Some(46.0 + wave(0.8, 5.0)),
                cpu_busiest: Some(71.0 + wave(1.2, 6.0)),
                cpu_temp: Some(68.0 + wave(0.25, 2.0)),
                cpu_watts: Some(74.0 + wave(0.9, 5.0)),
                cpu_mhz: Some(4040.0 + wave(0.6, 25.0)),
                cpu_fan_rpm: Some(1120.0),
                ram_used: Some(19.5),
                ram_total: Some(32.0),
                battery_percent: Some(72.0),
                battery_watts: Some(18.4),
                battery_minutes: Some(130.0),
                charging: false,
            },
            limit: Limit::Gpu,
        }
    }
}
