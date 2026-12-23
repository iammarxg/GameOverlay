//! What goes where. Widgets come in fixed sizes on a grid, like the ones on a phone's home screen.
use crate::canvas::Rect;
use crate::reading::{Reading, Set};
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
    /// Any readings, one below the other.
    List,
    Bar,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Size {
    Small,
    Medium,
    Large,
    Tall,
    Tallest,
    Wide,
}

impl Size {
    pub fn name(self) -> &'static str {
        match self {
            Size::Small => "Small",
            Size::Medium => "Medium",
            Size::Large => "Large",
            Size::Tall => "Tall",
            Size::Tallest => "Tallest",
            Size::Wide => "Wide",
        }
    }
    pub fn squares(self) -> (u32, u32) {
        match self {
            Size::Small => (1, 1),
            Size::Medium => (2, 1),
            Size::Large => (2, 2),
            Size::Tall => (2, 3),
            Size::Tallest => (2, 4),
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
    pub const CARDS: [Kind; 12] = [
        Kind::Fps,
        Kind::FrameTime,
        Kind::Limit,
        Kind::Latency,
        Kind::Gpu,
        Kind::Vram,
        Kind::Cpu,
        Kind::Memory,
        Kind::Graphics,
        Kind::Battery,
        Kind::Clock,
        Kind::List,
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
            Kind::List => "List",
            Kind::Bar => "Bar",
        }
    }
    /// From small to big, so a widget can grow into the next one.
    pub fn sizes(self) -> &'static [Size] {
        use Size::*;
        match self {
            Kind::Fps => &[Small, Medium, Large, Tall],
            Kind::FrameTime => &[Medium, Large, Tall, Wide],
            Kind::Gpu => &[Small, Medium, Large, Tall],
            Kind::Cpu => &[Small, Medium, Large],
            Kind::Vram | Kind::Memory | Kind::Battery => &[Small, Medium],
            Kind::Graphics => &[Medium, Large],
            Kind::Limit => &[Medium],
            Kind::Latency | Kind::Clock => &[Small],
            Kind::List => &[Medium, Large, Tall, Tallest],
            // Medium is as wide as what it shows, wide goes across the screen.
            Kind::Bar => &[Medium, Wide],
        }
    }

    /// Every reading the widget can hold, in their usual order.
    pub fn readings(self) -> Vec<Reading> {
        let fits = |r: &Reading| match self {
            Kind::Bar => true,
            // A graph needs a widget of its own.
            Kind::List => *r != Reading::Graph,
            k => r.home() == k,
        };
        Reading::ALL.into_iter().filter(fits).collect()
    }

    /// How many readings a size has room for.
    pub fn room(self, size: Size) -> usize {
        match (self, size) {
            (Kind::Bar, _) => usize::MAX,
            (_, Size::Small) => 2,
            // One line below the big number.
            (Kind::Fps, Size::Medium) => 2,
            (Kind::Fps, Size::Large) => 5,
            (Kind::Fps, _) => 8,
            // The graph is one of them.
            (Kind::FrameTime, Size::Medium) => 2,
            (Kind::FrameTime, _) => 4,
            (Kind::List | Kind::Vram, Size::Medium) => 3,
            (_, Size::Medium) => 4,
            (_, Size::Large) => 7,
            (_, Size::Tall) => 10,
            _ => 15,
        }
    }

    /// What a new widget shows. A few have one more than there is room for: it steps in when another is empty.
    pub fn usual(self, size: Size) -> Vec<Reading> {
        use Reading::*;
        match (self, size) {
            (Kind::Fps, Size::Small | Size::Medium) => vec![Fps, Rendered, Low1],
            (Kind::Fps, Size::Large) => vec![Fps, Rendered, Average, Low1, Low01],
            (Kind::Fps, _) => vec![Fps, Rendered, Average, Low1, Low01, Stutters],
            (Kind::FrameTime, Size::Medium) => vec![Graph, FrameTime],
            (Kind::FrameTime, Size::Wide) => vec![Graph, FrameTime, Longest],
            (Kind::FrameTime, _) => vec![Graph, FrameTime, Median, Longest],
            (Kind::Limit, _) => vec![Limit],
            (Kind::Latency, _) => vec![Latency],
            (Kind::Gpu, Size::Small) => vec![GpuLoad, GpuTemp],
            (Kind::Gpu, Size::Medium) => vec![GpuLoad, GpuTemp, GpuPower, GpuFan],
            (Kind::Gpu, Size::Large) => vec![GpuLoad, GpuTemp, GpuHotspot, GpuMemoryTemp, GpuPower, GpuClock, GpuFan],
            (Kind::Gpu, _) => Kind::Gpu.readings(),
            (Kind::Vram, Size::Small) => vec![VramShare, VramUsed],
            (Kind::Vram, _) => vec![VramUsed, VramGame],
            (Kind::Cpu, Size::Small) => vec![CpuLoad, CpuTemp, CpuPower],
            (Kind::Cpu, Size::Medium) => vec![CpuLoad, CpuTemp, CpuPower, CpuClock],
            (Kind::Cpu, _) => vec![CpuLoad, CpuBusiest, CpuTemp, CpuPower, CpuClock, CpuFan],
            (Kind::Memory, Size::Small) => vec![RamShare, RamUsed],
            (Kind::Memory, _) => vec![RamUsed],
            (Kind::Graphics, _) => vec![Api, Resolution, RenderResolution, Generated],
            (Kind::Battery, _) => vec![Battery, BatteryTime, BatteryPower],
            (Kind::Clock, _) => vec![Time, Played],
            (Kind::List, Size::Medium) => vec![Fps, GpuTemp, CpuTemp],
            (Kind::List, Size::Large) => vec![Fps, Low1, FrameTime, GpuLoad, GpuTemp, CpuLoad, CpuTemp],
            (Kind::List, Size::Tall) => vec![Fps, Low1, FrameTime, GpuLoad, GpuTemp, VramUsed, CpuLoad, CpuTemp, RamUsed, Time],
            (Kind::List, _) => {
                vec![
                    Fps, Average, Low1, Low01, FrameTime, GpuLoad, GpuTemp, GpuPower, GpuClock, VramUsed, CpuLoad, CpuTemp, CpuPower, CpuClock,
                    RamUsed,
                ]
            }
            (Kind::Bar, _) => vec![Fps, Rendered, FrameTime, GpuLoad, GpuTemp, CpuLoad, CpuTemp, RamUsed],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub kind: Kind,
    pub size: Size,
    pub x: f32,
    pub y: f32,
    /// What it shows, the most important first.
    #[serde(default)]
    pub show: Vec<Reading>,
}

impl Item {
    pub fn new(kind: Kind, size: Size, x: f32, y: f32) -> Item {
        Item { kind, size, x, y, show: kind.usual(size) }
    }
    pub fn area(&self) -> Rect {
        let (w, h) = self.size.points();
        Rect::new(self.x, self.y, w, h)
    }
    /// The readings that end up on the screen, given which ones there is something to say about.
    pub fn visible(&self, have: impl Fn(Reading) -> bool) -> Vec<Reading> {
        self.show.iter().copied().filter(|r| *r == Reading::Graph || have(*r)).take(self.kind.room(self.size)).collect()
    }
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
    /// Top left corner of something `w` by `h` inside `area`. `margin` is how far from the sides, and from top and bottom.
    pub fn position(self, area: Rect, w: f32, h: f32, margin: (f32, f32)) -> (f32, f32) {
        let along = |cell: u8, start: f32, room: f32, len: f32, margin: f32| match cell {
            0 => start + margin.min((room - len).max(0.0)),
            1 => start + (room - len) / 2.0,
            _ => start + (room - len - margin).max(0.0),
        };
        let (c, r) = self.cell();
        (along(c, area.x, area.w, w, margin.0), along(r, area.y, area.h, h, margin.1))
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
    /// For a bar. The other widgets start with what they usually show.
    bar: &'static [Reading],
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
            bar: &[],
        },
        Ready {
            name: "Essentials",
            about: "FPS, graph, GPU and CPU",
            place: Place::TopLeft,
            items: &[(Fps, Medium, 0, 0), (FrameTime, Medium, 0, 1), (Gpu, Small, 0, 2), (Cpu, Small, 1, 2)],
            bar: &[],
        },
        Ready {
            name: "Bar",
            about: "One small line at the top",
            place: Place::Top,
            items: &[(Bar, Medium, 0, 0)],
            bar: &[
                Reading::Fps,
                Reading::Rendered,
                Reading::FrameTime,
                Reading::GpuLoad,
                Reading::GpuTemp,
                Reading::CpuLoad,
                Reading::CpuTemp,
                Reading::RamUsed,
            ],
        },
        Ready {
            name: "Tiny",
            about: "FPS and nothing else",
            place: Place::TopLeft,
            items: &[(Bar, Medium, 0, 0)],
            bar: &[Reading::Fps, Reading::Rendered],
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
            bar: &[],
        },
        Ready {
            name: "Game only",
            about: "Frames, latency and what limits them",
            place: Place::TopLeft,
            items: &[(Fps, Large, 0, 0), (FrameTime, Medium, 0, 2), (Limit, Medium, 0, 3), (Latency, Small, 0, 4), (Clock, Small, 1, 4)],
            bar: &[],
        },
        Ready {
            name: "PC only",
            about: "Temperatures, load and memory",
            place: Place::TopLeft,
            items: &[(Gpu, Large, 0, 0), (Cpu, Large, 0, 2), (Vram, Medium, 0, 4), (Memory, Small, 0, 5), (Clock, Small, 1, 5)],
            bar: &[],
        },
        Ready {
            name: "Graph",
            about: "A wide frame time graph",
            place: Place::BottomLeft,
            items: &[(FrameTime, Wide, 0, 0), (Fps, Medium, 0, 2), (Limit, Medium, 2, 2)],
            bar: &[],
        },
        Ready {
            name: "Handheld",
            about: "A thin line across small screens",
            place: Place::Top,
            items: &[(Bar, Wide, 0, 0)],
            bar: &[
                Reading::Fps,
                Reading::Graph,
                Reading::GpuLoad,
                Reading::GpuTemp,
                Reading::CpuLoad,
                Reading::CpuTemp,
                Reading::RamUsed,
                Reading::Battery,
                Reading::BatteryPower,
                Reading::Time,
            ],
        },
        Ready { name: "List", about: "Plain lines, one reading each", place: Place::TopLeft, items: &[(List, Tallest, 0, 0)], bar: &[] },
    ]
};

impl Layout {
    pub fn ready(name: &str) -> Option<Layout> {
        let r = READY.iter().find(|r| r.name == name)?;
        let item = |&(kind, size, x, y): &(Kind, Size, u8, u8)| {
            let i = Item::new(kind, size, f32::from(x) * STEP, f32::from(y) * STEP);
            if r.bar.is_empty() { i } else { Item { show: r.bar.to_vec(), ..i } }
        };
        Some(Layout { name: r.name.into(), place: r.place, items: r.items.iter().map(item).collect() })
    }
    pub fn standard() -> Layout {
        Layout::ready(DEFAULT).expect("the default layout exists")
    }
    pub fn is_bar(&self) -> bool {
        self.items.iter().any(|i| i.kind == Kind::Bar)
    }
    pub fn shows(&self, kind: Kind) -> bool {
        self.items.iter().any(|i| i.kind == kind)
    }
    pub fn has(&self, r: Reading) -> bool {
        self.items.iter().any(|i| i.show.contains(&r))
    }
    /// Everything it shows, for reading only what is needed.
    pub fn readings(&self) -> Set {
        self.items.iter().flat_map(|i| i.show.iter().copied()).collect()
    }

    /// The widget a new reading goes to: its own kind, or a list with a free line.
    fn holder(&self, r: Reading, have: impl Fn(Reading) -> bool) -> Option<usize> {
        let free = |i: &Item| i.show.iter().filter(|r| have(**r)).count() < Kind::List.room(Size::Tallest);
        let own = self.items.iter().position(|i| i.kind == Kind::Bar || i.kind == r.home());
        own.or_else(|| self.items.iter().position(|i| i.kind == Kind::List && r != Reading::Graph && free(i)))
    }

    /// Adds a reading to the widget it belongs to, which grows if it has to. Without that widget it gets a new one.
    pub fn turn_on(&mut self, r: Reading, have: impl Fn(Reading) -> bool) {
        if self.has(r) {
            return;
        }
        match self.holder(r, &have) {
            Some(i) => self.put(i, r, have),
            None => {
                let i = self.add(r.home());
                (self.items[i].show, self.items[i].size) = (vec![r], r.home().sizes()[0]);
            }
        }
    }

    /// Adds a reading to one widget, which grows if it has to.
    pub fn put(&mut self, i: usize, r: Reading, have: impl Fn(Reading) -> bool) {
        let have = |x| x == r || have(x);
        let mut seen = self.items[i].visible(have);
        seen.push(r);
        // Next to what usually comes before it.
        let show = &mut self.items[i].show;
        let at = show.iter().rposition(|x| *x < r && x.home() == r.home()).map(|n| n + 1);
        let first = show.iter().position(|x| x.home() == r.home());
        show.insert(at.or(first).unwrap_or(show.len()), r);
        let kind = self.items[i].kind;
        let bigger = kind.sizes().iter().skip_while(|s| **s != self.items[i].size).skip(1);
        for size in bigger.copied().collect::<Vec<_>>() {
            let now = self.items[i].visible(have);
            if seen.iter().all(|r| now.contains(r)) {
                break;
            }
            self.resize(i, size);
        }
    }

    /// Takes a reading out everywhere. A widget left empty goes too, except for the last one. False when nothing
    /// could be done.
    pub fn turn_off(&mut self, r: Reading, have: impl Fn(Reading) -> bool) -> bool {
        if self.items.iter().all(|i| i.show.iter().all(|x| *x == r)) {
            return false;
        }
        while let Some(i) = self.items.iter().position(|i| i.show.contains(&r)) {
            let item = &mut self.items[i];
            let count = |show: &[Reading]| show.iter().filter(|x| **x == Reading::Graph || have(**x)).count();
            let before = count(&item.show);
            item.show.retain(|x| *x != r);
            if item.show.is_empty() {
                self.remove(i);
                continue;
            }
            // Gives back the room it only took because of this reading.
            let (kind, size, after) = (item.kind, item.size, count(&item.show));
            let smaller = kind.sizes().iter().take_while(|s| **s != size).last().copied();
            if let Some(s) = smaller.filter(|s| s.squares().0 == size.squares().0 && before > kind.room(*s) && after <= kind.room(*s)) {
                let old = self.items[i].area();
                self.items[i].size = s;
                self.close_up(old, old.h - s.points().1);
            }
        }
        true
    }

    /// Moves a reading one step up or down among those shown with it. The first one gets the big number.
    pub fn shift(&mut self, r: Reading, down: bool) -> bool {
        let Some(show) = self.items.iter_mut().map(|i| &mut i.show).find(|s| s.contains(&r)) else { return false };
        let at = show.iter().position(|x| *x == r).expect("just found");
        let to = if down { at + 1 } else { at.wrapping_sub(1) };
        if to < show.len() {
            show.swap(at, to);
        }
        to < show.len()
    }

    /// Where a reading stands in its widget, counted from 0, and among how many.
    pub fn rank(&self, r: Reading) -> Option<(usize, usize)> {
        self.items.iter().find_map(|i| i.show.iter().position(|x| *x == r).map(|n| (n, i.show.len())))
    }

    /// Adds a widget below the others, or beside them when there is a gap.
    pub fn add(&mut self, kind: Kind) -> usize {
        let size = if kind.sizes().contains(&Size::Medium) { Size::Medium } else { kind.sizes()[0] };
        let (others, i) = (&self.items, self.items.len());
        let bottom = others.iter().map(|o| o.area().bottom() + GAP).fold(0.0, f32::max);
        let last = others.iter().max_by(|a, b| (a.y, a.x).partial_cmp(&(b.y, b.x)).expect("finite")).map(Item::area);
        // Next to a small widget at the bottom, there may be room for another.
        let beside = last.map(|r| (r.right() + GAP, r.y)).filter(|(x, y)| {
            let (w, h) = size.points();
            let me = Rect::new(*x, *y, w, h);
            let wide = others.iter().map(|o| o.area().right()).fold(0.0, f32::max);
            me.right() <= wide + 0.5 && !others.iter().any(|o| o.area().overlaps(me))
        });
        let (x, y) = beside.unwrap_or((0.0, bottom));
        self.items.push(Item::new(kind, size, x, y));
        i
    }

    /// Takes a widget out and closes the hole it leaves.
    pub fn remove(&mut self, i: usize) {
        let old = self.items.remove(i).area();
        self.close_up(old, old.h + GAP);
        self.tidy();
    }

    /// Changes a widget's size and moves the ones it would now cover. One that shows what it came with, shows what
    /// the new size comes with.
    pub fn resize(&mut self, i: usize, size: Size) {
        let item = &mut self.items[i];
        if item.show == item.kind.usual(item.size) {
            item.show = item.kind.usual(size);
        }
        item.size = size;
        let mut placed = vec![i];
        for n in self.top_down().into_iter().filter(|n| *n != i) {
            // Those below make room by moving down, and keep their order.
            while let Some(o) = placed.iter().map(|p| self.items[*p].area()).find(|o| o.overlaps(self.items[n].area())) {
                self.items[n].y = o.bottom() + GAP;
            }
            placed.push(n);
        }
        self.tidy();
    }

    fn top_down(&self) -> Vec<usize> {
        let mut all: Vec<usize> = (0..self.items.len()).collect();
        all.sort_by(|a, b| (self.items[*a].y, self.items[*a].x).partial_cmp(&(self.items[*b].y, self.items[*b].x)).expect("finite"));
        all
    }

    /// Moves what was below `old` up by `by`, unless something else is still in the way.
    fn close_up(&mut self, old: Rect, by: f32) {
        for n in self.top_down() {
            let a = self.items[n].area();
            if a.y < old.bottom() || a.x >= old.right() || a.right() <= old.x {
                continue;
            }
            let up = Rect { y: a.y - by, ..a };
            if !self.items.iter().enumerate().any(|(o, i)| o != n && i.area().overlaps(up)) {
                self.items[n].y = up.y;
            }
        }
    }

    /// Moves everything so the top left widget starts at zero.
    pub fn tidy(&mut self) {
        let left = self.items.iter().map(|i| i.x).fold(f32::MAX, f32::min);
        let top = self.items.iter().map(|i| i.y).fold(f32::MAX, f32::min);
        for i in &mut self.items {
            i.x -= left;
            i.y -= top;
        }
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
                let (x, y) = p.position(screen, w, h, (12.0, 30.0));
                assert!(x >= 100.0 && y >= 50.0 && x + w <= 900.0 && y + h <= 650.0, "{p:?} {w}x{h} at {x},{y}");
            }
        }
        assert_eq!(Place::TopLeft.position(screen, 100.0, 40.0, (12.0, 30.0)), (112.0, 80.0));
        assert_eq!(Place::BottomRight.position(screen, 100.0, 40.0, (12.0, 30.0)), (788.0, 580.0));
        assert_eq!(Place::Top.position(screen, 100.0, 40.0, (12.0, 30.0)), (450.0, 80.0));
    }

    const ALL: fn(Reading) -> bool = |_| true;

    fn no_overlap(l: &Layout) {
        for (a, x) in l.items.iter().enumerate() {
            for y in l.items.iter().skip(a + 1) {
                assert!(!x.area().overlaps(y.area()), "{:?} covers {:?} in {l:?}", x.kind, y.kind);
            }
        }
        assert!(l.items.iter().all(|i| i.x >= 0.0 && i.y >= 0.0 && !i.show.is_empty()));
    }

    #[test]
    fn what_a_widget_usually_shows_fits_and_belongs_to_it() {
        for k in Kind::CARDS {
            for s in k.sizes() {
                let i = Item::new(k, *s, 0.0, 0.0);
                assert!(i.show.iter().all(|r| k.readings().contains(r)), "{k:?} {s:?}");
                // One may be waiting for another to be empty.
                assert!(i.show.len() <= k.room(*s) + 1 && !i.show.is_empty(), "{k:?} {s:?}");
            }
            let biggest = *k.sizes().iter().rfind(|s| **s != Size::Wide).unwrap();
            assert!(k == Kind::List || k.room(biggest) >= k.readings().len(), "{k:?} can't show everything it has");
        }
    }

    #[test]
    fn everything_can_be_switched_on_and_off_again_anywhere() {
        for r in READY {
            let mut l = Layout::ready(r.name).unwrap();
            for x in Reading::ALL {
                let was = l.has(x);
                l.turn_on(x, ALL);
                assert!(l.has(x), "{} has no room for {x:?}", l.name);
                if !was {
                    let i = l.items.iter().find(|i| i.show.contains(&x)).unwrap();
                    assert!(i.visible(ALL).contains(&x), "{}: {x:?} is on but can't be seen", l.name);
                }
                no_overlap(&l);
            }
            for x in Reading::ALL {
                let left = l.turn_off(x, ALL);
                assert!(left || x == Reading::Played, "{}: {x:?} didn't go", l.name);
                no_overlap(&l);
            }
            assert_eq!(l.items.len(), 1);
        }
    }

    #[test]
    fn a_widget_grows_for_a_reading_and_shrinks_back() {
        let start = Layout::standard();
        let mut l = start.clone();
        l.turn_on(Reading::GpuHotspot, ALL);
        let gpu = |l: &Layout| l.items.iter().find(|i| i.kind == Kind::Gpu).unwrap().clone();
        assert_eq!(gpu(&l).size, Size::Large);
        assert_eq!(gpu(&l).show[..3], [Reading::GpuLoad, Reading::GpuTemp, Reading::GpuHotspot], "it goes next to the temperature");
        l.turn_off(Reading::GpuHotspot, ALL);
        assert_eq!(l, start);
        // A reading this PC doesn't have takes no room.
        l.turn_off(Reading::GpuFan, ALL);
        l.turn_on(Reading::GpuHotspot, |r| r != Reading::GpuFan);
        assert_eq!(gpu(&l).size, Size::Medium);
    }

    #[test]
    fn an_empty_widget_goes_and_the_rest_moves_up() {
        let mut l = Layout::standard();
        let bottom = |l: &Layout| l.items.iter().map(|i| i.area().bottom()).fold(0.0, f32::max);
        let before = bottom(&l);
        assert!(l.turn_off(Reading::Limit, ALL) && !l.shows(Kind::Limit));
        assert_eq!(bottom(&l), before - STEP);
        l.turn_on(Reading::Time, ALL);
        assert!(l.shows(Kind::Clock));
        no_overlap(&l);
        let mut one = Layout::ready("Tiny").unwrap();
        assert!(one.turn_off(Reading::Rendered, ALL) && !one.turn_off(Reading::Fps, ALL), "something always stays");
    }

    #[test]
    fn the_order_can_be_changed() {
        let mut l = Layout::standard();
        assert_eq!(l.rank(Reading::GpuTemp), Some((1, 4)));
        assert!(l.shift(Reading::GpuTemp, false) && !l.shift(Reading::GpuTemp, false));
        assert_eq!(l.rank(Reading::GpuTemp), Some((0, 4)));
        assert!(l.shift(Reading::GpuTemp, true));
        assert_eq!(l, Layout::standard());
    }
}
