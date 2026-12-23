//! What goes where. Widgets come in fixed sizes on a grid, like the ones on a phone's home screen.
use crate::canvas::Rect;
use serde::{Deserialize, Serialize};

/// Side of one grid square.
pub const UNIT: f32 = 66.0;
pub const GAP: f32 = 4.0;
/// From one square to the next.
pub const STEP: f32 = UNIT + GAP;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Fps,
    FrameTime,
    Limit,
    Gpu,
    Cpu,
    Vram,
    Memory,
    Latency,
    Graphics,
    Battery,
    Clock,
    Bar,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Size {
    Small,
    Medium,
    Large,
    Wide,
}

impl Size {
    pub const ALL: [Size; 4] = [Size::Small, Size::Medium, Size::Large, Size::Wide];
    pub fn name(self) -> &'static str {
        match self {
            Size::Small => "Small",
            Size::Medium => "Medium",
            Size::Large => "Large",
            Size::Wide => "Wide",
        }
    }
    pub fn squares(self) -> (u32, u32) {
        match self {
            Size::Small => (1, 1),
            Size::Medium => (2, 1),
            Size::Large => (2, 2),
            Size::Wide => (4, 2),
        }
    }
    pub fn points(self) -> (f32, f32) {
        let (w, h) = self.squares();
        (w as f32 * STEP - GAP, h as f32 * STEP - GAP)
    }
}

impl Kind {
    /// Everything that can be added by hand. A bar is chosen as a layout instead.
    pub const CARDS: [Kind; 11] = [
        Kind::Fps,
        Kind::FrameTime,
        Kind::Limit,
        Kind::Gpu,
        Kind::Cpu,
        Kind::Vram,
        Kind::Memory,
        Kind::Latency,
        Kind::Graphics,
        Kind::Battery,
        Kind::Clock,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Kind::Fps => "FPS",
            Kind::FrameTime => "Frame time",
            Kind::Limit => "What's limiting FPS",
            Kind::Gpu => "GPU",
            Kind::Cpu => "CPU",
            Kind::Vram => "VRAM",
            Kind::Memory => "Memory",
            Kind::Latency => "Latency",
            Kind::Graphics => "Graphics",
            Kind::Battery => "Battery",
            Kind::Clock => "Clock",
            Kind::Bar => "Bar",
        }
    }
    pub fn sizes(self) -> &'static [Size] {
        use Size::*;
        match self {
            Kind::Fps => &[Small, Medium, Large],
            Kind::FrameTime => &[Medium, Large, Wide],
            Kind::Gpu | Kind::Cpu => &[Small, Medium, Large],
            Kind::Vram => &[Small, Medium],
            Kind::Limit | Kind::Graphics => &[Medium],
            Kind::Memory | Kind::Latency | Kind::Battery | Kind::Clock => &[Small],
            // Medium is as wide as what it shows, wide goes across the screen.
            Kind::Bar => &[Medium, Wide],
        }
    }
}

/// One entry in a bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Part {
    Fps,
    Rendered,
    Low,
    FrameTime,
    Graph,
    Gpu,
    Cpu,
    Vram,
    Memory,
    Latency,
    Battery,
    Clock,
}

impl Part {
    pub const ALL: [Part; 12] = [
        Part::Fps,
        Part::Rendered,
        Part::Low,
        Part::FrameTime,
        Part::Graph,
        Part::Gpu,
        Part::Cpu,
        Part::Vram,
        Part::Memory,
        Part::Latency,
        Part::Battery,
        Part::Clock,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Part::Fps => "FPS",
            Part::Rendered => "Rendered FPS",
            Part::Low => "1% low",
            Part::FrameTime => "Frame time",
            Part::Graph => "Graph",
            Part::Gpu => "GPU",
            Part::Cpu => "CPU",
            Part::Vram => "VRAM",
            Part::Memory => "Memory",
            Part::Latency => "Latency",
            Part::Battery => "Battery",
            Part::Clock => "Clock",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub kind: Kind,
    pub size: Size,
    pub x: f32,
    pub y: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<Part>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Place {
    #[default]
    TopLeft,
    Top,
    TopRight,
    Left,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl Place {
    pub const ALL: [Place; 8] =
        [Place::TopLeft, Place::Top, Place::TopRight, Place::Left, Place::Right, Place::BottomLeft, Place::Bottom, Place::BottomRight];
    pub fn name(self) -> &'static str {
        match self {
            Place::TopLeft => "Top left",
            Place::Top => "Top",
            Place::TopRight => "Top right",
            Place::Left => "Left",
            Place::Right => "Right",
            Place::BottomLeft => "Bottom left",
            Place::Bottom => "Bottom",
            Place::BottomRight => "Bottom right",
        }
    }
    /// Column and row, each 0, 1 or 2.
    pub fn cell(self) -> (u8, u8) {
        match self {
            Place::TopLeft => (0, 0),
            Place::Top => (1, 0),
            Place::TopRight => (2, 0),
            Place::Left => (0, 1),
            Place::Right => (2, 1),
            Place::BottomLeft => (0, 2),
            Place::Bottom => (1, 2),
            Place::BottomRight => (2, 2),
        }
    }
    /// Top left corner of something `w` by `h` inside `area`, `margin` from the edges.
    pub fn position(self, area: Rect, w: f32, h: f32, margin: f32) -> (f32, f32) {
        let along = |cell: u8, start: f32, room: f32, len: f32| match cell {
            0 => start + margin.min((room - len).max(0.0)),
            1 => start + (room - len) / 2.0,
            _ => start + (room - len - margin).max(0.0),
        };
        let (c, r) = self.cell();
        (along(c, area.x, area.w, w), along(r, area.y, area.h, h))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub name: String,
    #[serde(default)]
    pub place: Place,
    pub items: Vec<Item>,
}

pub struct Ready {
    pub name: &'static str,
    pub about: &'static str,
    place: Place,
    items: &'static [(Kind, Size, u8, u8)],
    parts: &'static [Part],
}

pub const DEFAULT: &str = "Everything";

pub const READY: &[Ready] = {
    use Kind::*;
    use Size::*;
    &[
        Ready {
            name: "Everything",
            about: "One column down the side",
            place: Place::TopLeft,
            items: &[
                (Fps, Large, 0, 0),
                (FrameTime, Medium, 0, 2),
                (Limit, Medium, 0, 3),
                (Gpu, Medium, 0, 4),
                (Cpu, Medium, 0, 5),
                (Vram, Medium, 0, 6),
                (Memory, Small, 0, 7),
                (Latency, Small, 1, 7),
            ],
            parts: &[],
        },
        Ready {
            name: "Essentials",
            about: "FPS, graph, GPU and CPU",
            place: Place::TopLeft,
            items: &[(Fps, Medium, 0, 0), (FrameTime, Medium, 0, 1), (Gpu, Small, 0, 2), (Cpu, Small, 1, 2)],
            parts: &[],
        },
        Ready {
            name: "Bar",
            about: "One small line at the top",
            place: Place::Top,
            items: &[(Bar, Medium, 0, 0)],
            parts: &[Part::Fps, Part::Rendered, Part::FrameTime, Part::Gpu, Part::Cpu, Part::Memory],
        },
        Ready {
            name: "Tiny",
            about: "FPS and nothing else",
            place: Place::TopLeft,
            items: &[(Bar, Medium, 0, 0)],
            parts: &[Part::Fps, Part::Rendered],
        },
        Ready {
            name: "Two columns",
            about: "Everything, half as tall",
            place: Place::TopLeft,
            items: &[
                (Fps, Large, 0, 0),
                (Gpu, Large, 2, 0),
                (FrameTime, Large, 0, 2),
                (Cpu, Large, 2, 2),
                (Limit, Medium, 0, 4),
                (Vram, Medium, 2, 4),
                (Graphics, Medium, 0, 5),
                (Memory, Small, 2, 5),
                (Latency, Small, 3, 5),
            ],
            parts: &[],
        },
        Ready {
            name: "Game only",
            about: "Frames, latency and what limits them",
            place: Place::TopLeft,
            items: &[(Fps, Large, 0, 0), (FrameTime, Medium, 0, 2), (Limit, Medium, 0, 3), (Latency, Small, 0, 4), (Clock, Small, 1, 4)],
            parts: &[],
        },
        Ready {
            name: "PC only",
            about: "Temperatures, load and memory",
            place: Place::TopLeft,
            items: &[(Gpu, Large, 0, 0), (Cpu, Large, 0, 2), (Vram, Medium, 0, 4), (Memory, Small, 0, 5), (Clock, Small, 1, 5)],
            parts: &[],
        },
        Ready {
            name: "Graph",
            about: "A wide frame time graph",
            place: Place::BottomLeft,
            items: &[(FrameTime, Wide, 0, 0), (Fps, Medium, 0, 2), (Limit, Medium, 2, 2)],
            parts: &[],
        },
        Ready {
            name: "Handheld",
            about: "A thin line across small screens",
            place: Place::Top,
            items: &[(Bar, Wide, 0, 0)],
            parts: &[Part::Fps, Part::Graph, Part::Gpu, Part::Cpu, Part::Memory, Part::Battery, Part::Clock],
        },
    ]
};

impl Layout {
    pub fn ready(name: &str) -> Option<Layout> {
        let r = READY.iter().find(|r| r.name == name)?;
        let items = r
            .items
            .iter()
            .map(|&(kind, size, x, y)| Item {
                kind,
                size,
                x: f32::from(x) * STEP,
                y: f32::from(y) * STEP,
                parts: if kind == Kind::Bar { r.parts.to_vec() } else { vec![] },
            })
            .collect();
        Some(Layout { name: r.name.into(), place: r.place, items })
    }
    pub fn standard() -> Layout {
        Layout::ready(DEFAULT).expect("the default layout exists")
    }
    pub fn has_part(&self, part: Part) -> bool {
        self.items.iter().any(|i| i.kind == Kind::Bar && i.parts.contains(&part))
    }
    pub fn is_bar(&self) -> bool {
        self.items.iter().any(|i| i.kind == Kind::Bar)
    }
    pub fn shows(&self, kind: Kind) -> bool {
        self.items.iter().any(|i| i.kind == kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_layouts_have_no_overlaps_and_only_real_sizes() {
        for r in READY {
            let l = Layout::ready(r.name).unwrap();
            let rects: Vec<Rect> = l
                .items
                .iter()
                .map(|i| {
                    assert!(i.kind.sizes().contains(&i.size), "{}: {:?} has no {:?} size", l.name, i.kind, i.size);
                    let (w, h) = i.size.points();
                    Rect::new(i.x, i.y, w, h)
                })
                .collect();
            for (a, ra) in rects.iter().enumerate() {
                for (b, rb) in rects.iter().enumerate().skip(a + 1) {
                    assert!(!ra.overlaps(*rb), "{}: {:?} covers {:?}", l.name, l.items[a].kind, l.items[b].kind);
                }
            }
        }
    }

    #[test]
    fn the_default_is_one_column_in_the_top_left() {
        let l = Layout::standard();
        assert_eq!(l.place, Place::TopLeft);
        assert!(l.items.iter().all(|i| i.x + i.size.points().0 <= Size::Medium.points().0));
    }

    #[test]
    fn a_layout_survives_saving() {
        for r in READY {
            let l = Layout::ready(r.name).unwrap();
            let back: Layout = serde_json::from_str(&serde_json::to_string(&l).unwrap()).unwrap();
            assert_eq!(l, back);
        }
    }

    #[test]
    fn places_stay_on_the_screen() {
        let screen = Rect::new(100.0, 50.0, 800.0, 600.0);
        for p in Place::ALL {
            for (w, h) in [(100.0, 40.0), (795.0, 590.0), (800.0, 600.0)] {
                let (x, y) = p.position(screen, w, h, 12.0);
                assert!(x >= 100.0 && y >= 50.0 && x + w <= 900.0 && y + h <= 650.0, "{p:?} {w}x{h} at {x},{y}");
            }
        }
        assert_eq!(Place::TopLeft.position(screen, 100.0, 40.0, 12.0), (112.0, 62.0));
        assert_eq!(Place::BottomRight.position(screen, 100.0, 40.0, 12.0), (788.0, 598.0));
        assert_eq!(Place::Top.position(screen, 100.0, 40.0, 12.0), (450.0, 62.0));
    }
}
