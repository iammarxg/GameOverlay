//! Draws a layout: every widget in every size, and the bar.
use crate::canvas::{Align, Canvas, Face, Fonts, Rect};
use crate::layout::{GAP, Item, Kind, Layout, Part, STEP, Size};
use crate::live::{FramesState, Generation, Live};
use crate::look::{Look, Rgba, with_alpha};
use tiny_skia::Pixmap;

const PAD: f32 = 9.0;
const RADIUS: f32 = 10.0;
const SMALL: f32 = 12.0;
const BAR_H: f32 = 30.0;
const NONE: &str = "–";

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Options {
    pub fahrenheit: bool,
    /// "21:48", from the system clock.
    pub time: [u8; 5],
    pub minutes_played: u32,
}

impl Options {
    fn clock(&self) -> &str {
        std::str::from_utf8(&self.time).ok().filter(|t| !t.starts_with('\0')).unwrap_or(NONE)
    }
}

// ---- Numbers as text ----

fn whole(v: f32) -> String {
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
fn with(v: Option<f32>, unit: &str) -> String {
    v.map_or(NONE.into(), |v| format!("{}{unit}", whole(v)))
}
fn percent(v: Option<f32>) -> String {
    with(v.map(|v| v.clamp(0.0, 100.0)), "%")
}
fn gb(v: Option<f32>) -> String {
    v.map_or(NONE.into(), |v| format!("{v:.1}"))
}
fn ghz(v: Option<f32>) -> String {
    v.map_or(NONE.into(), |v| format!("{:.2} GHz", v / 1000.0))
}
fn millis(v: f32) -> String {
    if v >= 100.0 { format!("{v:.0} ms") } else { format!("{v:.1} ms") }
}
fn duration(minutes: f32) -> String {
    let m = minutes.round() as u32;
    if m >= 60 { format!("{} h {:02} m", m / 60, m % 60) } else { format!("{m} min") }
}
impl Options {
    fn temp(&self, c: Option<f32>) -> String {
        c.map_or(NONE.into(), |c| if self.fahrenheit { format!("{:.0} °F", c * 1.8 + 32.0) } else { format!("{c:.0} °C") })
    }
    fn temp_short(&self, c: f32) -> String {
        if self.fahrenheit { format!("{:.0}°", c * 1.8 + 32.0) } else { format!("{c:.0}°") }
    }
}

/// Where a part starts to be too hot, in °C.
fn hot(v: Option<f32>, at: f32) -> bool {
    v.is_some_and(|v| v >= at)
}

/// Said in place of the numbers while there are none.
fn missing(state: FramesState) -> &'static str {
    match state {
        FramesState::NoGame => "No game",
        FramesState::Starting => "Starting",
        FramesState::Reading => "Waiting",
        FramesState::NeedsPermission => "Not allowed",
        FramesState::Failed => "Can't read",
    }
}

// ---- Sizes ----

/// Where each item goes, and how big the whole thing is. `screen` is the width a full-width bar should fill.
pub fn arrange(layout: &Layout, live: &Live, o: &Options, fonts: &Fonts, screen: f32) -> (Vec<Rect>, f32, f32) {
    let rects: Vec<Rect> = layout
        .items
        .iter()
        .map(|i| {
            let (w, h) = match (i.kind, i.size) {
                (Kind::Bar, Size::Wide) => (screen, BAR_H - 4.0),
                (Kind::Bar, _) => (bar_width(i, live, o, fonts), BAR_H),
                _ => i.size.points(),
            };
            Rect::new(i.x, i.y, w, h)
        })
        .collect();
    let left = rects.iter().map(|r| r.x).fold(f32::MAX, f32::min);
    let top = rects.iter().map(|r| r.y).fold(f32::MAX, f32::min);
    let moved: Vec<Rect> = rects.iter().map(|r| Rect::new(r.x - left, r.y - top, r.w, r.h)).collect();
    let w = moved.iter().map(|r| r.right()).fold(0.0, f32::max);
    let h = moved.iter().map(|r| r.bottom()).fold(0.0, f32::max);
    (moved, w, h)
}

/// Draws the whole layout. `scale` is screen pixels for each layout unit.
pub fn draw(layout: &Layout, live: &Live, look: &Look, o: &Options, fonts: &mut Fonts, scale: f32, screen: f32) -> Pixmap {
    let (rects, w, h) = arrange(layout, live, o, fonts, screen);
    let mut c = Canvas::new(fonts, w, h, scale);
    backgrounds(&mut c, layout, &rects, look);
    for (i, r) in layout.items.iter().zip(rects) {
        Card { c: &mut c, r, live, look, o }.item(i);
    }
    c.pix
}

/// What the text stands on: a card for each widget, or one shape for all.
fn backgrounds(c: &mut Canvas, layout: &Layout, rects: &[Rect], look: &Look) {
    let col = with_alpha(look.back, look.solid);
    if look.joined && !layout.is_bar() {
        c.fill_joined(rects, GAP, RADIUS, col);
        return;
    }
    for (i, r) in layout.items.iter().zip(rects) {
        let across = i.kind == Kind::Bar && i.size == Size::Wide;
        c.fill(*r, if across { 0.0 } else { RADIUS }, col);
    }
}

/// Only the shared background of widgets at `rects`, for the editor, where they can be on the move.
pub fn joined_background(rects: &[Rect], look: &Look, fonts: &mut Fonts, w: f32, h: f32, scale: f32) -> Pixmap {
    let mut c = Canvas::new(fonts, w, h, scale);
    c.fill_joined(rects, GAP, RADIUS, with_alpha(look.back, look.solid));
    c.pix
}

struct Card<'a, 'b> {
    c: &'a mut Canvas<'b>,
    r: Rect,
    live: &'a Live,
    look: &'a Look,
    o: &'a Options,
}

impl Card<'_, '_> {
    fn text_col(&self) -> Rgba {
        with_alpha(self.look.text, 1.0)
    }
    fn muted(&self) -> Rgba {
        with_alpha(self.look.muted, 1.0)
    }
    fn accent(&self) -> Rgba {
        with_alpha(self.look.accent, 1.0)
    }
    fn bad(&self) -> Rgba {
        with_alpha(self.look.bad, 1.0)
    }
    fn left(&self) -> f32 {
        self.r.x + PAD
    }
    fn right(&self) -> f32 {
        self.r.right() - PAD
    }
    /// `y` counts from the top of the card to the top of the capitals.
    fn label(&mut self, y: f32, text: &str) {
        let (x, y, col) = (self.left(), self.r.y + y, self.muted());
        self.c.text(x, y, text, Face::Regular, SMALL, col, Align::Left);
    }
    fn value(&mut self, y: f32, text: &str, col: Rgba) {
        let (x, y) = (self.right(), self.r.y + y);
        self.c.text(x, y, text, Face::Strong, SMALL, col, Align::Right);
    }
    fn row(&mut self, y: f32, name: &str, value: &str, warn: bool) {
        self.label(y, name);
        let col = if warn { self.bad() } else { self.text_col() };
        self.value(y, value, col);
    }
    /// The biggest size up to `size` at which `text` fits in `room`.
    fn fit(&self, text: &str, face: Face, size: f32, room: f32) -> f32 {
        let w = self.c.fonts.width(text, face, size);
        if w > room { size * room / w } else { size }
    }
    fn small(&mut self, name: &str, big: &str, under: &str, warn: bool) {
        self.label(9.0, name);
        let size = self.fit(big, Face::Big, 23.0, self.r.w - 2.0 * PAD);
        let (x, y, col) = (self.left(), self.r.y + 25.5, self.text_col());
        self.c.text(x, y, big, Face::Big, size, col, Align::Left);
        let size = self.fit(under, Face::Regular, SMALL, self.r.w - 1.6 * PAD);
        let col = if warn { self.bad() } else { self.muted() };
        let y = self.r.y + 49.0;
        self.c.text(x, y, under, Face::Regular, size, col, Align::Left);
    }
    /// A big value on the left and three lines on the right.
    fn medium(&mut self, name: &str, big: &str, lines: [(String, bool); 3]) {
        self.label(9.0, name);
        let (x, y, col) = (self.left(), self.r.y + 32.0, self.text_col());
        self.c.text(x, y, big, Face::Big, 30.0, col, Align::Left);
        for (i, (t, warn)) in lines.iter().enumerate() {
            let col = if *warn { self.bad() } else { self.text_col() };
            let y = self.r.y + 9.0 + 20.0 * i as f32;
            let x = self.right();
            if i == 2 {
                let col = self.muted();
                self.c.text(x, y, t, Face::Regular, SMALL, col, Align::Right);
            } else {
                self.c.text(x, y, t, Face::Strong, SMALL, col, Align::Right);
            }
        }
    }

    fn item(&mut self, i: &Item) {
        match i.kind {
            Kind::Fps => self.fps(i.size),
            Kind::FrameTime => self.frame_time(i.size),
            Kind::Limit => self.limit(),
            Kind::Gpu => self.gpu(i.size),
            Kind::Cpu => self.cpu(i.size),
            Kind::Vram => self.vram(i.size),
            Kind::Memory => {
                let p = &self.live.pc;
                let share = p.ram_used.zip(p.ram_total).map(|(u, t)| u / t * 100.0);
                self.small("Memory", &percent(share), &format!("{} GB", gb(p.ram_used)), hot(share, 95.0));
            }
            Kind::Latency => {
                let v = self.live.frames.and_then(|f| f.latency);
                self.small("Latency", &with(v, ""), "ms", false);
            }
            Kind::Graphics => self.graphics(),
            Kind::Battery => {
                let p = &self.live.pc;
                let under = if p.charging { "Charging".into() } else { p.battery_minutes.map_or(with(p.battery_watts, " W"), duration) };
                self.small("Battery", &percent(p.battery_percent), &under, !p.charging && p.battery_percent.is_some_and(|v| v <= 10.0));
            }
            Kind::Clock => {
                let time = self.o.clock().to_string();
                let played = duration(self.o.minutes_played as f32);
                self.small("Clock", &time, &played, false);
            }
            Kind::Bar => self.bar(i),
        }
    }

    /// A filled block for the frame the game drew, outlined ones for the frames made in between.
    fn blocks(&mut self, x: f32, y: f32, w: f32, h: f32, generation: Generation) {
        let n = generation.factor();
        let gap = 3.0;
        let each = (w - gap * (n - 1) as f32) / n as f32;
        let col = self.accent();
        for i in 0..n {
            let r = Rect::new(x + i as f32 * (each + gap), y, each, h);
            if i == 0 {
                self.c.fill(r, 2.0, col);
            } else {
                self.c.outline(r, 2.0, 1.5, col);
            }
        }
    }

    fn fps(&mut self, size: Size) {
        let f = self.live.frames;
        let big = f.map_or(NONE.into(), |f| whole(f.fps));
        let made = f.is_some_and(|f| matches!(f.generation, Generation::On(_)));
        let state = self.live.frames_state;
        let low = f.map_or(missing(state).into(), |f| f.low1.map_or("1% low –".to_string(), |v| format!("1% low {}", whole(v))));
        match size {
            Size::Small => {
                let under = match f {
                    Some(f) if made => format!("{} real", with(f.rendered, "")),
                    _ => low,
                };
                self.small("FPS", &big, &under, false);
            }
            Size::Medium => {
                let (x, col, muted) = (self.left(), self.text_col(), self.muted());
                let size = self.fit(&big, Face::Big, 38.0, 84.0);
                let w = self.c.text(x, self.r.y + 9.5, &big, Face::Big, size, col, Align::Left);
                let y = self.r.y + 9.5 + Fonts::cap(size) - Fonts::cap(SMALL);
                self.c.text(x + w + 6.0, y, "FPS", Face::Regular, SMALL, muted, Align::Left);
                let y = self.r.y + 47.5;
                if let (Some(f), true) = (f, made) {
                    let t = format!("{} rendered", with(f.rendered, ""));
                    let right = self.right();
                    let tw = self.c.text(right, y, &t, Face::Strong, SMALL, col, Align::Right);
                    self.blocks(x, y + 1.0, self.r.w - 2.0 * PAD - tw - 7.0, 6.5, f.generation);
                } else {
                    self.c.text(x, y, &low, Face::Regular, SMALL, muted, Align::Left);
                }
            }
            _ => {
                let (x, right, col, muted) = (self.left(), self.right(), self.text_col(), self.muted());
                let size = self.fit(&big, Face::Big, 56.0, 92.0);
                self.c.text(x, self.r.y + 11.0, &big, Face::Big, size, col, Align::Left);
                let y = self.r.y + 11.0 + Fonts::cap(56.0) - Fonts::cap(SMALL);
                self.c.text(right, y, "FPS", Face::Regular, SMALL, muted, Align::Right);
                let y = self.r.y + 60.0;
                let Some(f) = f else {
                    self.label(76.0, missing(state));
                    return;
                };
                let first = if made {
                    self.blocks(x, y, self.r.w - 2.0 * PAD, 6.5, f.generation);
                    ("Rendered", with(f.rendered, " FPS"))
                } else {
                    self.c.fill(Rect::new(x, y + 2.5, self.r.w - 2.0 * PAD, 1.0), 0.0, with_alpha(self.look.text, 0.16));
                    ("Median", millis(f.median))
                };
                self.row(76.0, first.0, &first.1, false);
                self.row(94.5, "1% low", &with(f.low1, ""), false);
                self.row(113.0, "0.1% low", &with(f.low01, ""), false);
            }
        }
    }

    fn graph(&mut self, r: Rect, radius: f32) {
        // On a shared panel there is no card edge to end at, so the graph lines up with the text.
        let (r, radius) = if self.look.joined && radius > 0.0 { (Rect::new(r.x + PAD, r.y, r.w - 2.0 * PAD, r.h), 3.0) } else { (r, radius) };
        let data = &self.live.graph;
        if data.len() < 2 {
            return;
        }
        let mut sorted = data.clone();
        sorted.sort_by(f32::total_cmp);
        let median = sorted[sorted.len() / 2].max(0.1);
        let longest = sorted[sorted.len() - 1];
        // An even game sits near the bottom third, with room above it for long frames.
        let top = longest.clamp(median * 2.6, median * 5.0);
        let last = (data.len() - 1) as f32;
        let points: Vec<(f32, f32)> =
            data.iter().enumerate().map(|(i, v)| (r.x + r.w * i as f32 / last, r.bottom() - 3.0 - (v / top).min(1.0) * (r.h - 7.0))).collect();
        let look = self.look;
        self.c.area(&points, r.bottom(), radius, with_alpha(look.accent, 0.16));
        self.c.line(&points, 1.6, with_alpha(look.accent, 1.0));
        let bad = self.bad();
        for (p, v) in points.iter().zip(data) {
            if is_long(*v, median) {
                self.c.dot(p.0.clamp(r.x + 3.0, r.right() - 3.0), p.1, 2.6, bad);
            }
        }
    }

    fn frame_time(&mut self, size: Size) {
        let f = self.live.frames;
        let ms = f.map_or(NONE.into(), |f| millis(f.ms));
        let r = self.r;
        match size {
            Size::Medium => {
                self.graph(Rect::new(r.x, r.y + 22.0, r.w, r.h - 22.0), RADIUS);
                self.row(9.0, "Frame time", &ms, false);
            }
            Size::Large => {
                self.graph(Rect::new(r.x, r.y + 66.0, r.w, r.h - 66.0), RADIUS);
                self.row(9.0, "Frame time", &ms, false);
                self.row(28.0, "Median", &f.map_or(NONE.into(), |f| millis(f.median)), false);
                self.row(47.0, "Longest", &f.map_or(NONE.into(), |f| millis(f.longest)), false);
            }
            _ => {
                self.graph(Rect::new(r.x, r.y + 30.0, r.w, r.h - 30.0), RADIUS);
                let (muted, text) = (self.muted(), self.text_col());
                let y = r.y + 10.0;
                let x = self.left();
                let w = self.c.text(x, y, "Frame time ", Face::Regular, SMALL, muted, Align::Left);
                self.c.text(x + w, y, &ms, Face::Strong, SMALL, text, Align::Left);
                let long = f.map_or(NONE.into(), |f| millis(f.longest));
                let right = self.right();
                let w = self.c.text(right, y, &long, Face::Strong, SMALL, text, Align::Right);
                self.c.text(right - w, y, "Longest ", Face::Regular, SMALL, muted, Align::Right);
            }
        }
    }

    fn limit(&mut self) {
        let l = self.live.limit;
        let (title, tip) = if self.live.frames.is_some() { (l.title(), l.tip()) } else { ("No frames yet".into(), missing(self.live.frames_state)) };
        let room = self.r.w - 2.0 * PAD;
        let size = self.fit(&title, Face::Strong, 14.5, room);
        let (x, y, text, muted) = (self.left(), self.r.y, self.text_col(), self.muted());
        self.c.text(x, y + 17.0, &title, Face::Strong, size, text, Align::Left);
        self.c.text(x, y + 39.5, tip, Face::Regular, SMALL, muted, Align::Left);
    }

    fn rows(&mut self, rows: Vec<(&str, String, bool)>) {
        for (i, (name, value, warn)) in rows.into_iter().take(6).enumerate() {
            self.row(11.0 + 20.5 * i as f32, name, &value, warn);
        }
    }

    fn fan(rpm: Option<f32>, share: Option<f32>) -> String {
        match (rpm, share) {
            (Some(r), _) => with(Some(r), " rpm"),
            (None, Some(s)) => format!("{} fan", percent(Some(s))),
            _ => NONE.into(),
        }
    }

    fn gpu(&mut self, size: Size) {
        let (p, o) = (&self.live.pc, self.o);
        let warn = hot(p.gpu_temp, 85.0);
        match size {
            Size::Small => self.small("GPU", &percent(p.gpu_load), &o.temp(p.gpu_temp), warn),
            Size::Medium => self.medium(
                "GPU",
                &percent(p.gpu_load),
                [(o.temp(p.gpu_temp), warn), (with(p.gpu_watts, " W"), false), (Self::fan(p.gpu_fan_rpm, p.gpu_fan_percent), false)],
            ),
            _ => {
                let mut rows = vec![("GPU", percent(p.gpu_load), false), ("Temperature", o.temp(p.gpu_temp), warn)];
                if p.gpu_hotspot.is_some() {
                    rows.push(("Hotspot", o.temp(p.gpu_hotspot), hot(p.gpu_hotspot, 100.0)));
                }
                if p.gpu_memory_temp.is_some() {
                    rows.push(("Memory chips", o.temp(p.gpu_memory_temp), hot(p.gpu_memory_temp, 100.0)));
                }
                rows.push(("Power", with(p.gpu_watts, " W"), false));
                rows.push(("Clock", with(p.gpu_mhz, " MHz"), false));
                rows.push(("Fan", Self::fan(p.gpu_fan_rpm, p.gpu_fan_percent).replace(" fan", ""), false));
                self.rows(rows);
            }
        }
    }

    fn cpu(&mut self, size: Size) {
        let (p, o) = (&self.live.pc, self.o);
        let warn = hot(p.cpu_temp, 90.0);
        match size {
            // Without a temperature there is still something useful to say.
            Size::Small if p.cpu_temp.is_none() => self.small("CPU", &percent(p.cpu_load), &with(p.cpu_watts, " W"), false),
            Size::Small => self.small("CPU", &percent(p.cpu_load), &o.temp(p.cpu_temp), warn),
            Size::Medium => {
                let first = if p.cpu_temp.is_some() { (o.temp(p.cpu_temp), warn) } else { (ghz(p.cpu_mhz), false) };
                let third =
                    if p.cpu_temp.is_some() { ghz(p.cpu_mhz) } else { p.cpu_busiest.map_or(NONE.into(), |v| format!("Thread {}", percent(Some(v)))) };
                self.medium("CPU", &percent(p.cpu_load), [first, (with(p.cpu_watts, " W"), false), (third, false)]);
            }
            _ => {
                let mut rows = vec![("CPU", percent(p.cpu_load), false), ("Busiest thread", percent(p.cpu_busiest), hot(p.cpu_busiest, 95.0))];
                rows.push(("Temperature", o.temp(p.cpu_temp), warn));
                rows.push(("Power", with(p.cpu_watts, " W"), false));
                rows.push(("Clock", ghz(p.cpu_mhz), false));
                if p.cpu_fan_rpm.is_some() {
                    rows.push(("Fan", with(p.cpu_fan_rpm, " rpm"), false));
                }
                self.rows(rows);
            }
        }
    }

    fn vram(&mut self, size: Size) {
        let p = &self.live.pc;
        let share = p.vram_used.zip(p.vram_total).map(|(u, t)| u / t);
        let full = hot(share, 0.95);
        if size == Size::Small {
            self.small("VRAM", &percent(share.map(|s| s * 100.0)), &format!("{} GB", gb(p.vram_used)), full);
            return;
        }
        self.label(9.0, "VRAM");
        let (right, y, muted) = (self.right(), self.r.y + 9.0, self.muted());
        let of = p.vram_total.map_or(String::new(), |t| format!(" of {t:.0} GB"));
        let w = self.c.text(right, y, &of, Face::Regular, SMALL, muted, Align::Right);
        let col = if full { self.bad() } else { self.text_col() };
        self.c.text(right - w, y, &gb(p.vram_used), Face::Strong, SMALL, col, Align::Right);

        let bar = Rect::new(self.left(), self.r.y + 28.0, self.r.w - 2.0 * PAD, 6.0);
        self.c.fill(bar, 3.0, with_alpha(self.look.text, 0.16));
        if let (Some(share), Some(total)) = (share, p.vram_total) {
            self.c.fill(Rect { w: (bar.w * share.min(1.0)).max(6.0), ..bar }, 3.0, with_alpha(self.look.muted, 0.6));
            if let Some(g) = p.vram_game {
                self.c.fill(Rect { w: (bar.w * (g / total).min(share)).max(6.0), ..bar }, 3.0, if full { self.bad() } else { self.text_col() });
            }
        }
        let under = match p.vram_game.zip(p.vram_used) {
            Some((g, u)) => format!("Game {g:.1}, others {:.1}", (u - g).max(0.0)),
            None => p.vram_used.zip(p.vram_total).map_or(NONE.into(), |(u, t)| format!("{:.1} GB free", (t - u).max(0.0))),
        };
        self.label(45.0, &under);
    }

    fn graphics(&mut self) {
        let g = self.live.game.clone().unwrap_or_default();
        let title = g.api.unwrap_or_else(|| "Graphics".into());
        let mut under = vec![];
        if let Some((w, h)) = g.resolution {
            under.push(format!("{w}×{h}"));
        }
        if let Some(Generation::On(f)) = self.live.frames.map(|f| f.generation) {
            under.push(format!("{f:.0}x frames"));
        }
        let under = if under.is_empty() { NONE.into() } else { under.join(", ") };
        let (x, y, text, muted) = (self.left(), self.r.y, self.text_col(), self.muted());
        self.c.text(x, y + 17.0, &title, Face::Strong, 14.5, text, Align::Left);
        self.c.text(x, y + 39.5, &under, Face::Regular, SMALL, muted, Align::Left);
    }

    fn bar(&mut self, i: &Item) {
        let widths: Vec<f32> = i.parts.iter().map(|p| part(*p, self.live, self.o).map_or(0.0, |t| part_width(&t, self.c.fonts))).collect();
        let shown = widths.iter().filter(|w| **w > 0.0).count();
        let used: f32 = widths.iter().sum();
        // Across the screen the parts spread out, up to a point.
        let gap = if i.size == Size::Wide && shown > 1 { ((self.r.w - 2.0 * BAR_PAD - used) / (shown - 1) as f32).clamp(8.0, 34.0) } else { BAR_GAP };
        let mut x = self.r.x + BAR_PAD;
        let mid = self.r.y + self.r.h / 2.0;
        for (p, w) in i.parts.iter().zip(widths) {
            let Some(t) = part(*p, self.live, self.o) else { continue };
            if *p == Part::Graph {
                self.graph(Rect::new(x, self.r.y + 4.0, w, self.r.h - 8.0), 0.0);
                x += w + gap;
                continue;
            }
            let (text, muted) = (self.text_col(), self.muted());
            let mut at = x;
            for piece in &t {
                let (face, size, col) = match piece.kind {
                    PieceKind::Label => (Face::Regular, 13.0, muted),
                    PieceKind::Value => (Face::Strong, 13.5, text),
                    PieceKind::Warn => (Face::Strong, 13.5, self.bad()),
                    PieceKind::Big => (Face::Big, 18.0, if i.size == Size::Wide { text } else { self.accent() }),
                };
                let room = piece_width(piece, self.c.fonts);
                // Digits stay next to their unit when a number gets shorter.
                self.c.text(at + room, mid - Fonts::cap(size) / 2.0, &piece.text, face, size, col, Align::Right);
                at += room + 4.5;
            }
            x += w + gap;
        }
    }
}

/// A frame that stands out: at least twice as long as usual, and by at least 8 ms.
pub fn is_long(ms: f32, usual: f32) -> bool {
    ms >= usual * 2.0 && ms - usual >= 8.0
}

// ---- The bar ----

const BAR_PAD: f32 = 12.0;
const BAR_GAP: f32 = 15.0;

#[derive(Clone, Copy, PartialEq)]
enum PieceKind {
    Label,
    Value,
    Warn,
    Big,
}
struct Piece {
    text: String,
    /// The widest this usually gets, so the bar doesn't change size with every number.
    room: &'static str,
    kind: PieceKind,
}

fn part(p: Part, live: &Live, o: &Options) -> Option<Vec<Piece>> {
    use PieceKind::*;
    let piece = |text: String, room: &'static str, kind| Piece { text, room, kind };
    let label = |t: &str| Piece { text: t.into(), room: "", kind: Label };
    let f = live.frames;
    let pc = &live.pc;
    let warm = |v, at| if hot(v, at) { Warn } else { Value };
    Some(match p {
        Part::Fps => vec![piece(f.map_or(NONE.into(), |f| whole(f.fps)), "000", Big), label("FPS")],
        // Says nothing new without frame generation.
        Part::Rendered => match f {
            Some(f) if matches!(f.generation, Generation::On(_)) => vec![piece(with(f.rendered, ""), "00", Value), label("rendered")],
            _ => return None,
        },
        Part::Low => vec![label("1% low"), piece(with(f.and_then(|f| f.low1), ""), "000", Value)],
        Part::FrameTime => vec![piece(f.map_or(NONE.into(), |f| format!("{:.1}", f.ms)), "00.0", Value), label("ms")],
        Part::Graph => vec![piece(String::new(), "0000000000", Value)],
        Part::Gpu => {
            let mut v = vec![label("GPU"), piece(percent(pc.gpu_load), "00%", Value)];
            if let Some(t) = pc.gpu_temp {
                v.push(piece(o.temp_short(t), "00°", warm(Some(t), 85.0)));
            }
            v
        }
        Part::Cpu => {
            let mut v = vec![label("CPU"), piece(percent(pc.cpu_load), "00%", Value)];
            if let Some(t) = pc.cpu_temp {
                v.push(piece(o.temp_short(t), "00°", warm(Some(t), 90.0)));
            }
            v
        }
        Part::Vram => vec![label("VRAM"), piece(gb(pc.vram_used), "00.0", Value), label("GB")],
        Part::Memory => vec![label("RAM"), piece(gb(pc.ram_used), "00.0", Value), label("GB")],
        Part::Latency => vec![label("Latency"), piece(with(f.and_then(|f| f.latency), ""), "00", Value), label("ms")],
        // Desktops have no battery, so there is nothing to leave a gap for.
        Part::Battery => {
            pc.battery_percent?;
            let mut v = vec![label("Battery"), piece(percent(pc.battery_percent), "00%", Value)];
            if let Some(w) = pc.battery_watts.filter(|_| !pc.charging) {
                v.push(label(&format!("{w:.0} W")));
            }
            v
        }
        Part::Clock => vec![piece(o.clock().into(), "00:00", Value)],
    })
}

fn piece_width(p: &Piece, fonts: &Fonts) -> f32 {
    let (face, size) = match p.kind {
        PieceKind::Label => (Face::Regular, 13.0),
        PieceKind::Value | PieceKind::Warn => (Face::Strong, 13.5),
        PieceKind::Big => (Face::Big, 18.0),
    };
    fonts.width(&p.text, face, size).max(fonts.width(p.room, face, size))
}

fn part_width(pieces: &[Piece], fonts: &Fonts) -> f32 {
    pieces.iter().map(|p| piece_width(p, fonts) + 4.5).sum::<f32>() - 4.5
}

fn bar_width(i: &Item, live: &Live, o: &Options, fonts: &Fonts) -> f32 {
    let w: Vec<f32> = i.parts.iter().filter_map(|p| part(*p, live, o)).map(|p| part_width(&p, fonts)).collect();
    w.iter().sum::<f32>() + BAR_GAP * w.len().saturating_sub(1) as f32 + 2.0 * BAR_PAD
}

/// The grid square nearest to a point.
pub fn snap(v: f32) -> f32 {
    (v / STEP).round() * STEP
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::layout::READY;
    use crate::look::Colours;

    pub fn options() -> Options {
        Options { fahrenheit: false, time: *b"21:48", minutes_played: 72 }
    }

    #[test]
    fn numbers_read_well() {
        assert_eq!(whole(1234.6), "1,235");
        assert_eq!(whole(999.4), "999");
        assert_eq!(whole(1234567.0), "1,234,567");
        assert_eq!(whole(-1234.0), "-1,234");
        assert_eq!(percent(None), "–");
        assert_eq!(percent(Some(104.0)), "100%");
        assert_eq!(duration(130.0), "2 h 10 m");
        assert_eq!(duration(59.0), "59 min");
        let f = Options { fahrenheit: true, ..options() };
        assert_eq!(f.temp(Some(65.0)), "149 °F");
    }

    #[test]
    fn a_bar_keeps_its_width_while_numbers_change() {
        let fonts = Fonts::default();
        let bar = Layout::ready("Bar").unwrap();
        let width = |t: f64| arrange(&bar, &Live::sample(t, 2), &options(), &fonts, 1920.0).1;
        let first = width(0.0);
        for i in 0..200 {
            assert_eq!(width(f64::from(i) * 0.37), first);
        }
    }

    #[test]
    fn nothing_is_drawn_when_nothing_is_known_but_it_never_fails() {
        let mut fonts = Fonts::default();
        let look = Colours::Petrol.look(0.8);
        for r in READY {
            let l = Layout::ready(r.name).unwrap();
            for live in [Live::default(), Live::sample(1.0, 4)] {
                let p = draw(&l, &live, &look, &options(), &mut fonts, 1.25, 1280.0);
                assert!(p.pixels().iter().any(|p| p.alpha() > 0), "{} is empty", l.name);
            }
        }
    }

    /// Text must stay inside its card: nothing may be drawn in the gaps between cards or outside them.
    #[test]
    fn no_text_leaves_its_card() {
        let mut fonts = Fonts::default();
        let look = Colours::Petrol.look(0.0);
        for fahrenheit in [false, true] {
            let o = Options { fahrenheit, ..options() };
            for r in READY {
                let l = Layout::ready(r.name).unwrap();
                for generation in [1, 2, 4] {
                    let live = Live::sample(3.0, generation);
                    let (rects, ..) = arrange(&l, &live, &o, &fonts, 1280.0);
                    let p = draw(&l, &live, &look, &o, &mut fonts, 1.0, 1280.0);
                    for y in 0..p.height() {
                        for x in 0..p.width() {
                            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                            let inside = rects.iter().any(|r| px > r.x && px < r.right() && py > r.y && py < r.bottom());
                            assert!(inside || p.pixel(x, y).unwrap().alpha() == 0, "{} at {x},{y} with {generation}x", l.name);
                        }
                    }
                }
            }
        }
    }
}
