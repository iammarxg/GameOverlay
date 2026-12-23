//! Draws a layout: every widget in every size, and the bar. What a widget says comes from its list of readings.
use crate::canvas::{Align, Canvas, Face, Fonts, Rect};
use crate::layout::{GAP, Item, Kind, Layout, STEP, Size};
use crate::live::{Generation, Live};
use crate::look::{Look, Rgba, with_alpha};
use crate::reading::{Cell, NONE, Reading, Style, Styles, Units, waiting};
use tiny_skia::Pixmap;

const PAD: f32 = 9.0;
const SMALL: f32 = 12.0;
const BAR_H: f32 = 30.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Options {
    pub units: Units,
    /// Names, colours and warnings the user changed.
    pub styles: Styles,
}

impl Options {
    pub fn cell(&self, r: Reading, live: &Live) -> Option<Cell> {
        r.cell(live, &self.units, self.styles.get(&r))
    }
    fn style(&self, r: Reading) -> Option<&Style> {
        self.styles.get(&r)
    }
    /// The user's name for a reading, or `usual`.
    fn name<'a>(&'a self, r: Reading, usual: &'a str) -> &'a str {
        self.style(r).and_then(|s| s.name.as_deref()).unwrap_or(usual)
    }
    /// Whether there is anything to say about a reading at the moment.
    pub fn have(&self, live: &Live) -> impl Fn(Reading) -> bool {
        move |r| self.cell(r, live).is_some()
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
    c.edge = look.edge.then(|| with_alpha(look.back, 0.75));
    backgrounds(&mut c, layout, &rects, look);
    for (i, r) in layout.items.iter().zip(rects) {
        let visible = i.visible(o.have(live));
        Card { c: &mut c, r, live, look, o }.item(i, &visible);
    }
    c.pix
}

/// What the text stands on: a card for each widget, or one shape for all.
fn backgrounds(c: &mut Canvas, layout: &Layout, rects: &[Rect], look: &Look) {
    let col = with_alpha(look.back, look.solid);
    if look.joined && !layout.is_bar() {
        c.fill_joined(rects, GAP, look.radius, col);
        return;
    }
    for (i, r) in layout.items.iter().zip(rects) {
        let across = i.kind == Kind::Bar && i.size == Size::Wide;
        c.fill(*r, if across { 0.0 } else { look.radius }, col);
    }
}

/// Only the shared background of widgets at `rects`, for the editor, where they can be on the move.
pub fn joined_background(rects: &[Rect], look: &Look, fonts: &mut Fonts, w: f32, h: f32, scale: f32) -> Pixmap {
    let mut c = Canvas::new(fonts, w, h, scale);
    c.fill_joined(rects, GAP, look.radius, with_alpha(look.back, look.solid));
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
    /// Red for a warning, else the user's colour, else `usual`. What isn't known stays in the background.
    fn colour(&self, r: Reading, c: &Cell, usual: Rgba) -> Rgba {
        if !c.known() {
            return with_alpha(self.look.muted, 0.7);
        }
        let own = self.o.style(r).and_then(|s| s.colour).map(|c| with_alpha(c, 1.0));
        if c.warn { self.bad() } else { own.unwrap_or(usual) }
    }
    fn left(&self) -> f32 {
        self.r.x + PAD
    }
    fn right(&self) -> f32 {
        self.r.right() - PAD
    }
    fn width(&self) -> f32 {
        self.r.w - 2.0 * PAD
    }
    fn cell(&self, r: Reading) -> Cell {
        self.o.cell(r, self.live).unwrap_or(Cell { value: NONE.into(), unit: "", warn: false })
    }
    /// The biggest size up to `size` at which `text` fits in `room`.
    fn fit(&self, text: &str, face: Face, size: f32, room: f32) -> f32 {
        let w = self.c.fonts.width(text, face, size);
        if w > room { size * room / w } else { size }
    }
    /// Draws text that shrinks when there isn't enough room. `y` is the top of the capitals from the top of the card.
    #[allow(clippy::too_many_arguments)]
    fn write(&mut self, x: f32, y: f32, text: &str, face: Face, size: f32, col: Rgba, align: Align, room: f32) -> f32 {
        let fitted = self.fit(text, face, size, room);
        // Smaller letters stay on the same line.
        let y = self.r.y + y + Fonts::cap(size) - Fonts::cap(fitted);
        self.c.text(x, y, text, face, fitted, col, align)
    }
    fn label(&mut self, y: f32, text: &str) {
        let (x, col, room) = (self.left(), self.muted(), self.width());
        self.write(x, y, text, Face::Regular, SMALL, col, Align::Left, room);
    }
    /// A name on the left and what it says on the right.
    fn row(&mut self, y: f32, r: Reading, usual: &str) {
        let c = self.cell(r);
        let (left, right, room, muted) = (self.left(), self.right(), self.width(), self.muted());
        let col = self.colour(r, &c, self.text_col());
        let w = self.write(right, y, &c.text(), Face::Strong, SMALL, col, Align::Right, room * 0.72);
        let o = self.o;
        self.write(left, y, o.name(r, usual), Face::Regular, SMALL, muted, Align::Left, room - w - 5.0);
    }
    /// Rows spread evenly between `top` and the bottom edge, closer together when there are many.
    fn rows(&mut self, top: f32, shown: &[Reading], name: fn(Reading) -> &'static str) {
        let room = self.r.h - top - 11.0 - Fonts::cap(SMALL);
        let step = (room / shown.len().saturating_sub(1).max(1) as f32).min(20.5);
        for (i, r) in shown.iter().enumerate() {
            self.row(top + step * i as f32, *r, name(*r));
        }
    }

    /// What a widget is called: by its kind, or by its reading when that isn't the usual first one.
    fn title(&self, i: &Item) -> String {
        let r = i.show[0];
        let main = matches!(r, Reading::GpuLoad | Reading::CpuLoad | Reading::VramShare | Reading::VramUsed | Reading::RamShare | Reading::RamUsed);
        let own = r.home() == i.kind && main || i.kind.usual(i.size)[0] == r;
        self.o.name(r, if own { i.kind.name() } else { r.full_name() }).to_string()
    }

    fn item(&mut self, i: &Item, shown: &[Reading]) {
        let Some(first) = shown.first() else {
            // Everything it shows is missing on this PC.
            let t = self.title(i);
            self.label(9.0, &t);
            self.write(self.left(), 28.0, "Not available", Face::Regular, SMALL, self.muted(), Align::Left, self.width());
            return;
        };
        match (i.kind, i.size) {
            (Kind::Bar, _) => self.bar(i, shown),
            (Kind::Fps, _) if self.live.frames.is_none() => self.no_frames(),
            (Kind::Fps, Size::Medium) => self.fps_medium(shown),
            (Kind::Fps, Size::Large | Size::Tall) => self.fps_large(shown),
            (Kind::FrameTime, s) => self.frame_time(s, shown),
            (Kind::Limit, _) => self.limit(),
            (Kind::Graphics, Size::Medium) => self.graphics(shown),
            (Kind::Vram | Kind::Memory, Size::Medium) => self.meter(i.kind, shown),
            (Kind::List, _) => self.rows(11.0, shown, Reading::full_name),
            (_, Size::Small) => {
                let t = self.title(i);
                self.small(&t, *first, shown.get(1).copied());
            }
            (_, Size::Medium) => {
                let t = self.title(i);
                self.medium(&t, *first, &shown[1..]);
            }
            _ => {
                let name = |r: Reading| if matches!(r, Reading::GpuLoad | Reading::CpuLoad) { r.home().name() } else { r.name() };
                self.rows(11.0, shown, name);
            }
        }
    }

    /// The big number of a widget. One that isn't known is drawn small and dim: a big dash looks like a white block.
    #[allow(clippy::too_many_arguments)]
    fn big(&mut self, y: f32, r: Reading, c: &Cell, text: &str, size: f32, room: f32) -> f32 {
        let col = self.colour(r, c, self.text_col());
        if !c.known() {
            let y = y + (Fonts::cap(size) - Fonts::cap(16.0)) / 2.0;
            return self.write(self.left(), y, text, Face::Regular, 16.0, col, Align::Left, room);
        }
        self.write(self.left(), y, text, Face::Big, size, col, Align::Left, room)
    }

    /// A number and its unit, close together when the unit is only a sign.
    fn tight(c: &Cell) -> bool {
        matches!(c.unit, "%" | " °C" | " °F")
    }

    fn small(&mut self, title: &str, first: Reading, second: Option<Reading>) {
        self.label(9.0, title);
        let c = self.cell(first);
        // Without a second reading the unit goes below, where there is room for it.
        let alone = second.is_none() && !Self::tight(&c) && !c.unit.is_empty();
        let text = if alone || !c.known() { c.value.clone() } else { c.text() };
        self.big(25.5, first, &c, &text, 23.0, self.width());
        let (x, room, muted) = (self.left(), self.r.w - 1.6 * PAD, self.muted());
        match second {
            Some(r) => {
                let c = self.cell(r);
                let col = self.colour(r, &c, muted);
                let t = Self::hinted(self.o, r, &c, true);
                self.write(x, 49.0, &t, Face::Regular, SMALL, col, Align::Left, room);
            }
            None if alone => {
                self.write(x, 49.0, c.unit.trim(), Face::Regular, SMALL, muted, Align::Left, room);
            }
            None => {}
        }
    }

    /// A value with just enough in front of it to know what it is.
    fn hinted(o: &Options, r: Reading, c: &Cell, narrow: bool) -> String {
        match (o.style(r).and_then(|s| s.name.as_deref()), r.hint()) {
            (Some(own), Some(_)) => format!("{own} {}", c.text()),
            (_, Some(h)) => format!("{h} {}", c.text()),
            _ if r == Reading::Rendered => format!("{} {}", c.value, if narrow { "real" } else { "rendered" }),
            _ => c.text(),
        }
    }

    /// A big value on the left and up to three lines on the right.
    fn medium(&mut self, title: &str, first: Reading, rest: &[Reading]) {
        self.label(9.0, title);
        let c = self.cell(first);
        let room = if rest.is_empty() { self.width() } else { 56.0 };
        let text = if c.known() { c.text() } else { c.value.clone() };
        let used = self.big(32.0, first, &c, &text, 30.0, room);
        let room = (self.width() - used - 8.0).max(30.0);
        let top = 39.0 - 10.0 * rest.len() as f32;
        for (n, r) in rest.iter().enumerate() {
            let c = self.cell(*r);
            // The last of three is the least important.
            let last = n == 2;
            let col = self.colour(*r, &c, if last { self.muted() } else { self.text_col() });
            let face = if last { Face::Regular } else { Face::Strong };
            let t = Self::hinted(self.o, *r, &c, true);
            self.write(self.right(), top + 20.0 * n as f32, &t, face, SMALL, col, Align::Right, room);
        }
    }

    // ---- FPS ----

    fn no_frames(&mut self) {
        self.label(9.0, "FPS");
        let (x, room, col) = (self.left(), self.width(), self.muted());
        self.write(x, 28.0, waiting(self.live.frames_state), Face::Strong, 14.5, col, Align::Left, room);
    }

    fn generation(&self) -> Option<Generation> {
        self.live.frames.map(|f| f.generation).filter(|g| matches!(g, Generation::On(_)))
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

    fn fps_medium(&mut self, shown: &[Reading]) {
        let (first, c) = (shown[0], self.cell(shown[0]));
        let (x, muted) = (self.left(), self.muted());
        let w = self.big(9.5, first, &c, &c.value, 38.0, 84.0);
        let y = 9.5 + Fonts::cap(38.0) - Fonts::cap(SMALL);
        let o = self.o;
        self.write(x + w + 6.0, y, o.name(first, first.name()), Face::Regular, SMALL, muted, Align::Left, self.width() - w - 6.0);
        let Some(second) = shown.get(1).copied() else { return };
        let c = self.cell(second);
        let t = Self::hinted(self.o, second, &c, false);
        if let (Reading::Rendered, Some(g)) = (second, self.generation()) {
            let (right, col) = (self.right(), self.colour(second, &c, self.text_col()));
            let tw = self.write(right, 47.5, &t, Face::Strong, SMALL, col, Align::Right, 90.0);
            self.blocks(x, self.r.y + 48.5, self.width() - tw - 7.0, 6.5, g);
        } else {
            let col = self.colour(second, &c, muted);
            self.write(x, 47.5, &t, Face::Regular, SMALL, col, Align::Left, self.width());
        }
    }

    fn fps_large(&mut self, shown: &[Reading]) {
        let (first, c) = (shown[0], self.cell(shown[0]));
        let muted = self.muted();
        // A fourth line fits under a slightly smaller number.
        let full = shown.len() > 4 && self.r.h < 160.0;
        let (size, up) = if full { (46.0, Fonts::cap(56.0) - Fonts::cap(46.0)) } else { (56.0, 0.0) };
        let w = self.big(11.0, first, &c, &c.value, size, 92.0);
        let y = 11.0 + Fonts::cap(size) - Fonts::cap(SMALL);
        let o = self.o;
        self.write(self.right(), y, o.name(first, first.name()), Face::Regular, SMALL, muted, Align::Right, self.width() - w - 5.0);
        let x = self.left();
        match self.generation() {
            Some(g) if shown.contains(&Reading::Rendered) => {
                // Without words nobody could know what the blocks stand for.
                let t = format!("{}x frame gen", g.factor());
                let (y, high) = (60.0 - up, Fonts::cap(SMALL));
                let tw = self.write(self.right(), y + (6.5 - high) / 2.0, &t, Face::Regular, SMALL, muted, Align::Right, 80.0);
                self.blocks(x, self.r.y + y, self.width() - tw - 7.0, 6.5, g);
            }
            _ => self.c.fill(Rect::new(x, self.r.y + 62.5 - up, self.width(), 1.0), 0.0, with_alpha(self.look.text, 0.16)),
        }
        self.rows(76.0 - if full { up + 2.0 } else { 0.0 }, &shown[1..], Reading::name);
    }

    // ---- Graph ----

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
        let look = self.look;
        // An even game sits near the bottom third, with room above it for long frames.
        let top = if look.graph_top > 0.0 { look.graph_top } else { longest.clamp(median * 2.6, median * 5.0) };
        let height = |v: f32| (v / top).min(1.0) * (r.h - 7.0);
        let bad = self.bad();
        if look.bars {
            let n = ((r.w / 3.0) as usize).clamp(1, data.len());
            for i in 0..n {
                let part = &data[i * data.len() / n..((i + 1) * data.len() / n).max(i * data.len() / n + 1)];
                let v = part.iter().copied().fold(0.0, f32::max);
                let h = height(v).max(1.0);
                let col = if is_long(v, median) { bad } else { with_alpha(look.accent, 0.85) };
                // Corners are only rounded on a card, so the outer bars stay clear of them.
                let x = r.x + (r.w * i as f32 / n as f32).clamp(0.0, r.w - 2.0);
                let edge = (radius - (x - r.x).min(r.right() - x - 2.0)).max(0.0);
                let up = if radius > 3.0 { radius - (radius * radius - edge * edge).max(0.0).sqrt() } else { 0.0 };
                self.c.fill(Rect::new(x, r.bottom() - h.max(up + 1.0), 2.0, (h - up).max(1.0)), 0.0, col);
            }
            return;
        }
        let last = (data.len() - 1) as f32;
        let points: Vec<(f32, f32)> = data.iter().enumerate().map(|(i, v)| (r.x + r.w * i as f32 / last, r.bottom() - 3.0 - height(*v))).collect();
        self.c.area(&points, r.bottom(), radius, with_alpha(look.accent, 0.16));
        self.c.line(&points, 1.6, with_alpha(look.accent, 1.0));
        for (p, v) in points.iter().zip(data) {
            if is_long(*v, median) {
                self.c.dot(p.0.clamp(r.x + 3.0, r.right() - 3.0), p.1, 2.6, bad);
            }
        }
    }

    fn frame_time(&mut self, size: Size, shown: &[Reading]) {
        let texts: Vec<Reading> = shown.iter().copied().filter(|r| *r != Reading::Graph).collect();
        let (r, n) = (self.r, texts.len());
        let drawn = shown.contains(&Reading::Graph);
        if size == Size::Wide {
            if drawn {
                let from = if n > 0 { 30.0 } else { 8.0 };
                self.graph(Rect::new(r.x, r.y + from, r.w, r.h - from), self.look.radius);
            }
            // Spread along the top: left, middle, right.
            let (left, right) = (self.left(), self.right());
            for (i, t) in texts.iter().enumerate() {
                let c = self.cell(*t);
                let (name, col, muted) = (format!("{} ", self.o.name(*t, t.name())), self.colour(*t, &c, self.text_col()), self.muted());
                let text = c.text();
                let (a, b) = (self.c.fonts.width(&name, Face::Regular, SMALL), self.c.fonts.width(&text, Face::Strong, SMALL));
                let x = if n == 1 { left } else { left + (right - left - a - b) * i as f32 / (n - 1) as f32 };
                self.write(x, 10.0, &name, Face::Regular, SMALL, muted, Align::Left, a);
                self.write(x + a, 10.0, &text, Face::Strong, SMALL, col, Align::Left, b);
            }
            return;
        }
        if !drawn {
            self.rows(11.0, &texts, Reading::name);
            return;
        }
        let from = if n > 0 { 3.0 + 19.0 * n as f32 + if n > 1 { 6.0 } else { 0.0 } } else { 8.0 };
        self.graph(Rect::new(r.x, r.y + from, r.w, r.h - from), self.look.radius);
        for (i, t) in texts.iter().enumerate() {
            self.row(9.0 + 19.0 * i as f32, *t, t.name());
        }
    }

    // ---- The others ----

    fn two_lines(&mut self, title: &str, under: &str, col: Rgba) {
        let (x, room, muted) = (self.left(), self.width(), self.muted());
        self.write(x, 17.0, title, Face::Strong, 14.5, col, Align::Left, room);
        self.write(x, 39.5, under, Face::Regular, SMALL, muted, Align::Left, room);
    }

    fn limit(&mut self) {
        let l = self.live.limit;
        if self.live.frames.is_none() {
            let (state, muted) = (waiting(self.live.frames_state), self.muted());
            self.two_lines("No frames yet", state, muted);
            return;
        }
        let col = self.o.style(Reading::Limit).and_then(|s| s.colour).map_or(self.text_col(), |c| with_alpha(c, 1.0));
        self.two_lines(&l.title(), l.tip(), col);
    }

    fn graphics(&mut self, shown: &[Reading]) {
        if shown.contains(&Reading::RenderResolution) {
            return self.upscaled(shown);
        }
        let c = self.cell(shown[0]);
        let title = if c.known() { c.text() } else { self.o.name(shown[0], "Graphics").to_string() };
        let under: Vec<String> = shown[1..].iter().filter_map(|r| self.said(*r)).collect();
        let col = self.colour(shown[0], &Cell { value: title.clone(), ..c }, self.text_col());
        self.two_lines(&title, &under.join(", "), col);
    }

    /// Two resolutions are too long for one line, so each gets its own, below what else there is to say.
    fn upscaled(&mut self, shown: &[Reading]) {
        let (sizes, rest): (Vec<Reading>, Vec<Reading>) = shown.iter().partition(|r| matches!(r, Reading::Resolution | Reading::RenderResolution));
        let said: Vec<(Reading, String)> = rest.into_iter().filter_map(|r| self.said(r).map(|s| (r, s))).collect();
        let step = (self.r.h - 22.0 - Fonts::cap(SMALL)) / 2.0;
        if let Some((r, title)) = said.first() {
            let (left, right, room, muted) = (self.left(), self.right(), self.width(), self.muted());
            let col = self.colour(*r, &self.cell(*r), self.text_col());
            let others: Vec<&str> = said[1..].iter().map(|s| s.1.as_str()).collect();
            let w = self.write(right, 11.0, &others.join(", "), Face::Regular, SMALL, muted, Align::Right, room * 0.45);
            self.write(left, 11.0, title, Face::Strong, SMALL, col, Align::Left, room - w - 5.0);
        }
        let first = if said.is_empty() { 0 } else { 3 - sizes.len() };
        for (i, r) in sizes.into_iter().enumerate() {
            self.row(11.0 + step * (first + i) as f32, r, if r == Reading::Resolution { "Screen" } else { "Rendered" });
        }
    }

    /// One reading of the graphics widget in words, if there is something to say.
    fn said(&self, r: Reading) -> Option<String> {
        let c = self.cell(r);
        match r {
            Reading::Generated => self.generation().map(|_| format!("{} frames", c.text())),
            _ => c.known().then(|| c.text()),
        }
    }

    /// How full the memory is, as a line that fills up.
    fn meter(&mut self, kind: Kind, shown: &[Reading]) {
        let p = &self.live.pc;
        let (used, total, game, sum, part) = match kind {
            Kind::Vram => (p.vram_used, p.vram_total, p.vram_game, Reading::VramUsed, Reading::VramShare),
            _ => (p.ram_used, p.ram_total, None, Reading::RamUsed, Reading::RamShare),
        };
        let first = shown[0];
        let c = self.cell(if shown.contains(&sum) { sum } else { first });
        let col = self.colour(first, &c, self.text_col());
        let (right, muted) = (self.right(), self.muted());
        let mut name = self.o.name(first, kind.name()).to_string();
        if shown.contains(&sum) {
            let of = total.map_or(String::new(), |t| format!(" of {t:.0} GB"));
            let w = self.write(right, 9.0, &of, Face::Regular, SMALL, muted, Align::Right, 60.0);
            let w = w + self.write(right - w, 9.0, &c.value, Face::Strong, SMALL, col, Align::Right, 40.0);
            if shown.contains(&part) {
                name = format!("{name} {}", self.cell(part).text());
            }
            self.write(self.left(), 9.0, &name, Face::Regular, SMALL, muted, Align::Left, self.width() - w - 5.0);
        } else {
            self.row(9.0, first, kind.name());
        }

        let share = used.zip(total).filter(|(_, t)| *t > 0.0).map(|(u, t)| u / t);
        let bar = Rect::new(self.left(), self.r.y + 28.0, self.width(), 6.0);
        self.c.fill(bar, 3.0, with_alpha(self.look.text, 0.16));
        let game = game.filter(|_| shown.contains(&Reading::VramGame));
        if let (Some(share), Some(total)) = (share, total) {
            let whole = if game.is_some() { with_alpha(self.look.muted, 0.6) } else { col };
            self.c.fill(Rect { w: (bar.w * share.min(1.0)).max(6.0), ..bar }, 3.0, whole);
            if let Some(g) = game {
                self.c.fill(Rect { w: (bar.w * (g / total).min(share)).max(6.0), ..bar }, 3.0, col);
            }
        }
        let under = match game.zip(used) {
            Some((g, u)) => format!("Game {g:.1}, others {:.1}", (u - g).max(0.0)),
            None => used.zip(total).map_or(String::new(), |(u, t)| format!("{:.1} GB free", (t - u).max(0.0))),
        };
        self.label(45.0, &under);
    }

    // ---- The bar ----

    fn bar(&mut self, i: &Item, shown: &[Reading]) {
        let parts = parts(shown, self.live, self.o);
        let used: f32 = parts.iter().map(|p| part_width(p, self.c.fonts)).sum();
        // Across the screen the parts spread out, up to a point.
        let gap = if i.size == Size::Wide && parts.len() > 1 {
            ((self.r.w - 2.0 * BAR_PAD - used) / (parts.len() - 1) as f32).clamp(8.0, 34.0)
        } else {
            BAR_GAP
        };
        let mut x = self.r.x + BAR_PAD;
        let mid = self.r.y + self.r.h / 2.0;
        for part in &parts {
            let w = part_width(part, self.c.fonts);
            let mut at = x;
            for piece in part {
                if piece.reading == Reading::Graph {
                    self.graph(Rect::new(x, self.r.y + 4.0, w, self.r.h - 8.0), 0.0);
                    continue;
                }
                let (face, size) = piece.kind.font();
                let usual = match piece.kind {
                    PieceKind::Label => self.muted(),
                    PieceKind::Big if i.size != Size::Wide => self.accent(),
                    _ => self.text_col(),
                };
                let col = match &piece.cell {
                    Some(c) => self.colour(piece.reading, c, usual),
                    None => usual,
                };
                let room = piece_width(piece, self.c.fonts);
                // Digits stay next to their unit when a number gets shorter.
                self.c.text(at + room, mid - Fonts::cap(size) / 2.0, &piece.text, face, size, col, Align::Right);
                at += room + PIECE_GAP;
            }
            x += w + gap;
        }
    }
}

/// A frame that stands out: at least twice as long as usual, and by at least 8 ms.
pub fn is_long(ms: f32, usual: f32) -> bool {
    ms >= usual * 2.0 && ms - usual >= 8.0
}

const BAR_PAD: f32 = 12.0;
const BAR_GAP: f32 = 15.0;
const PIECE_GAP: f32 = 4.5;

#[derive(Clone, Copy, PartialEq)]
enum PieceKind {
    Label,
    Value,
    Big,
}
impl PieceKind {
    fn font(self) -> (Face, f32) {
        match self {
            PieceKind::Label => (Face::Regular, 13.0),
            PieceKind::Value => (Face::Strong, 13.5),
            PieceKind::Big => (Face::Big, 18.0),
        }
    }
}

struct Piece {
    reading: Reading,
    text: String,
    /// The widest this usually gets, so the bar doesn't change size with every number.
    room: &'static str,
    kind: PieceKind,
    /// What it stands for, when it isn't a label.
    cell: Option<Cell>,
}

/// What a bar says, one part after the other. Readings of the same thing share one part and one name.
fn parts(shown: &[Reading], live: &Live, o: &Options) -> Vec<Vec<Piece>> {
    let mut out: Vec<Vec<Piece>> = vec![];
    let mut before = None;
    for r in shown.iter().copied() {
        let piece = |text: String, room, kind, cell| Piece { reading: r, text, room, kind, cell };
        let label = |t: &str| piece(t.into(), "", PieceKind::Label, None);
        if r == Reading::Graph {
            out.push(vec![piece(String::new(), "0000000000", PieceKind::Value, None)]);
            before = None;
            continue;
        }
        let Some(c) = o.cell(r, live) else { continue };
        let own = o.styles.get(&r).and_then(|s| s.name.as_deref());
        let hot = matches!(c.unit, " °C" | " °F");
        let text = match c.unit {
            _ if !c.known() => c.value.clone(),
            _ if hot => format!("{}°", c.value),
            "%" => c.text(),
            _ => c.value.clone(),
        };
        let room = match r {
            Reading::Fps | Reading::Average | Reading::Low1 | Reading::Low01 | Reading::GpuPower => "000",
            Reading::GpuClock | Reading::GpuMemoryClock | Reading::GpuFan | Reading::CpuFan => "0,000",
            _ if hot => "00°",
            _ => match c.unit {
                "%" => "00%",
                " GB" | " ms" if text.contains('.') => "00.0",
                " GHz" => "0.00",
                _ => "00",
            },
        };
        let kind = if r == Reading::Fps { PieceKind::Big } else { PieceKind::Value };
        let unit = c.unit.trim_start().to_string();
        let value = piece(text, room, kind, Some(c));
        let mut pieces = vec![];
        match r {
            // These read best with their name behind them.
            Reading::Fps => pieces.extend([value, label(own.unwrap_or("FPS"))]),
            Reading::Rendered => pieces.extend([value, label(own.unwrap_or("rendered"))]),
            Reading::Stutters => pieces.extend([value, label(own.unwrap_or("stutters"))]),
            _ => {
                let same = before == Some(r.home()) && !matches!(r.home(), Kind::Fps | Kind::FrameTime);
                let plain = matches!(r, Reading::Time | Reading::FrameTime | Reading::Api | Reading::Resolution | Reading::GameName);
                let name = if same {
                    r.hint()
                } else if plain {
                    None
                } else {
                    Some(r.full_name())
                };
                pieces.extend(own.or(name).map(&label));
                pieces.push(value);
                if !matches!(unit.as_str(), "" | "%" | "°C" | "°F") {
                    pieces.push(label(&unit));
                }
                if same {
                    out.last_mut().expect("something came before").extend(pieces);
                    continue;
                }
            }
        }
        out.push(pieces);
        before = Some(r.home());
    }
    out
}

fn piece_width(p: &Piece, fonts: &Fonts) -> f32 {
    let (face, size) = p.kind.font();
    fonts.width(&p.text, face, size).max(fonts.width(p.room, face, size))
}

fn part_width(pieces: &[Piece], fonts: &Fonts) -> f32 {
    pieces.iter().map(|p| piece_width(p, fonts) + PIECE_GAP).sum::<f32>() - PIECE_GAP
}

fn bar_width(i: &Item, live: &Live, o: &Options, fonts: &Fonts) -> f32 {
    let w: Vec<f32> = parts(&i.show, live, o).iter().map(|p| part_width(p, fonts)).collect();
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
        Options { units: Units { fahrenheit: false, time: *b"21:48", minutes_played: 72 }, ..Default::default() }
    }

    #[test]
    fn a_bar_keeps_its_width_while_numbers_change() {
        let fonts = Fonts::default();
        let mut bar = Layout::ready("Bar").unwrap();
        bar.items[0].show.extend([Reading::GpuClock, Reading::GpuFan, Reading::Low1, Reading::CpuClock, Reading::VramUsed]);
        let width = |t: f64| arrange(&bar, &Live::sample(t, 2), &options(), &fonts, 1920.0).1;
        let first = width(0.0);
        for i in 0..200 {
            assert_eq!(width(f64::from(i) * 0.37), first);
        }
    }

    #[test]
    fn a_bar_names_each_thing_once() {
        let said = |show: &[Reading]| {
            let all = parts(show, &Live::sample(0.0, 2), &options());
            all.iter().map(|p| p.iter().map(|x| x.text.as_str()).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join(" | ")
        };
        use Reading::*;
        assert_eq!(said(&[Fps, Rendered, Low1]), "124 FPS | 62 rendered | 1% low 108");
        assert_eq!(said(&[GpuLoad, GpuTemp, GpuHotspot, CpuTemp, CpuClock]), "GPU 97% 64° Hot 75° | CPU temp 68° 4.04 GHz");
        assert_eq!(said(&[FrameTime, VramUsed, RamUsed, Time]), "8.1 ms | VRAM 11.8 GB | RAM 19.5 GB | 21:48");
    }

    /// Every widget in every size, with whatever it can show.
    fn every_widget() -> Vec<Layout> {
        let mut all: Vec<Layout> = READY.iter().map(|r| Layout::ready(r.name).unwrap()).collect();
        let one = |i: Item| Layout { name: format!("{:?} {:?} {:?}", i.kind, i.size, i.show), place: Default::default(), items: vec![i] };
        for k in Kind::CARDS {
            for s in k.sizes() {
                let usual = Item::new(k, *s, 0.0, 0.0);
                all.push(one(usual.clone()));
                let every = k.readings();
                for skip in 0..every.len() {
                    all.push(one(Item { show: every[skip..].to_vec(), ..usual.clone() }));
                    all.push(one(Item { show: vec![every[skip]], ..usual.clone() }));
                }
            }
        }
        for r in Reading::ALL {
            all.push(one(Item { show: vec![r], ..Item::new(Kind::Bar, Size::Medium, 0.0, 0.0) }));
        }
        all
    }

    #[test]
    fn nothing_known_or_everything_known_it_never_fails() {
        let mut fonts = Fonts::default();
        let look = Colours::Petrol.look(0.8);
        for l in every_widget() {
            for live in [Live::default(), Live::sample(1.0, 4), Live { graph: vec![], frames: None, ..Live::sample(1.0, 1) }] {
                let p = draw(&l, &live, &look, &options(), &mut fonts, 1.25, 1280.0);
                assert!(p.pixels().iter().any(|p| p.alpha() > 0), "{} is empty", l.name);
            }
        }
    }

    /// A screenshot tool once made every number go missing, and the big dashes looked like white blocks.
    #[test]
    fn missing_numbers_are_never_bright() {
        let mut fonts = Fonts::default();
        let look = Look { muted: [0, 0, 255], text: [255, 0, 0], ..Colours::Petrol.look(0.0) };
        let live = Live { frames: None, graph: vec![], ..Live::sample(1.0, 1) };
        for kind in [Kind::Fps, Kind::FrameTime, Kind::Limit, Kind::Latency] {
            for size in kind.sizes() {
                let l = Layout { name: String::new(), place: Default::default(), items: vec![Item::new(kind, *size, 0.0, 0.0)] };
                let p = draw(&l, &live, &look, &options(), &mut fonts, 2.0, 0.0);
                assert!(p.pixels().iter().all(|p| p.red() < 60), "{kind:?} {size:?} shows a dash in the text colour");
            }
        }
    }

    #[test]
    fn a_users_name_and_colour_are_used() {
        let mut fonts = Fonts::default();
        let mut o = options();
        let l = Layout { name: String::new(), place: Default::default(), items: vec![Item::new(Kind::Gpu, Size::Large, 0.0, 0.0)] };
        let look = Colours::Black.look(0.0);
        let green = |o: &Options, fonts: &mut Fonts| {
            let p = draw(&l, &Live::sample(1.0, 1), &look, o, fonts, 1.0, 0.0);
            p.pixels().iter().filter(|p| p.green() > 150 && p.red() < 40).count()
        };
        assert_eq!(green(&o, &mut fonts), 0);
        o.styles.insert(Reading::GpuTemp, Style { colour: Some([0, 255, 0]), name: Some("Card".into()), warn: None });
        assert!(green(&o, &mut fonts) > 10);
        assert_eq!(o.name(Reading::GpuTemp, "Temperature"), "Card");
        // A warning goes before it.
        o.styles.get_mut(&Reading::GpuTemp).unwrap().warn = Some(50.0);
        assert_eq!(green(&o, &mut fonts), 0);
    }

    /// Text must stay inside its card: nothing may be drawn in the gaps between cards or outside them.
    #[test]
    fn no_text_leaves_its_card() {
        let mut fonts = Fonts::default();
        let mut long = Styles::new();
        for r in Reading::ALL {
            long.insert(r, Style { name: Some("A rather long name for this".into()), ..Default::default() });
        }
        for (fahrenheit, styles, bars) in [(false, Styles::new(), false), (true, Styles::new(), true), (false, long, false)] {
            let look = Look { edge: fahrenheit, bars, ..Colours::Petrol.look(0.0) };
            let o = Options { units: Units { fahrenheit, ..options().units }, styles };
            for l in every_widget() {
                for generation in [1, 4] {
                    let live = Live::sample(3.0, generation);
                    let (rects, ..) = arrange(&l, &live, &o, &fonts, 1280.0);
                    let p = draw(&l, &live, &look, &o, &mut fonts, 1.0, 1280.0);
                    // Bars only have to stay on the picture, which they always do.
                    if l.is_bar() {
                        continue;
                    }
                    for y in 0..p.height() {
                        for x in 0..p.width() {
                            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                            let inside = rects.iter().any(|r| px > r.x + 1.0 && px < r.right() - 1.0 && py > r.y && py < r.bottom());
                            let edge = rects.iter().any(|r| px > r.x && px < r.right() && py > r.y && py < r.bottom());
                            let graph = l.has(Reading::Graph) && edge;
                            assert!(inside || graph || p.pixel(x, y).unwrap().alpha() == 0, "{} at {x},{y} with {generation}x", l.name);
                        }
                    }
                }
            }
        }
    }
}
