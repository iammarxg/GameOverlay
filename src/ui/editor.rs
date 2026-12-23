//! The preview, and moving widgets around in it.
use super::theme::Pal;
use super::widgets::{glide, spring};
use crate::canvas::{Fonts, Rect as Area};
use crate::cards::{self, Options, arrange};
use crate::layout::{GAP, Item, Kind, Layout, Place, STEP, Size};
use crate::live::Live;
use crate::look::Look;
use eframe::egui::{
    self, Color32, ColorImage, CornerRadius, CursorIcon, Id, Key, Pos2, Rect, Role, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui,
    Vec2, WidgetInfo, pos2, vec2,
};
use std::collections::HashMap;

/// Pictures of widgets, made again only when what they show changes.
#[derive(Default)]
pub struct Pictures {
    kept: HashMap<Id, (Stamp, TextureHandle)>,
}

#[derive(Clone, PartialEq)]
pub struct Stamp {
    pub tick: u64,
    pub look: Look,
    pub scale: f32,
    pub item: Vec<Item>,
    pub areas: Vec<Area>,
}

impl Pictures {
    pub fn get(&mut self, ctx: &egui::Context, id: Id, stamp: Stamp, make: impl FnOnce() -> tiny_skia::Pixmap) -> TextureHandle {
        if let Some((s, t)) = self.kept.get(&id)
            && *s == stamp
        {
            return t.clone();
        }
        let p = make();
        let image = ColorImage::from_rgba_premultiplied([p.width() as usize, p.height() as usize], p.data());
        let t = match self.kept.remove(&id) {
            Some((_, mut t)) => {
                t.set(image, TextureOptions::LINEAR);
                t
            }
            None => ctx.load_texture("widget", image, TextureOptions::LINEAR),
        };
        self.kept.insert(id, (stamp, t.clone()));
        t
    }
}

pub struct Shown<'a> {
    pub live: &'a Live,
    pub tick: u64,
    pub look: Look,
    pub options: Options,
    pub size: f32,
    pub margin: f32,
}

pub struct Editor {
    pub on: bool,
    pub snap: bool,
    pub chosen: Option<usize>,
    drag: Option<Drag>,
    /// How far the whole overlay has been dragged from its place.
    pulled: Vec2,
    undo: Vec<Layout>,
}

struct Drag {
    item: usize,
    /// Where the item was, and how far the mouse has moved it.
    from: (f32, f32),
    by: Vec2,
}

impl Default for Editor {
    fn default() -> Self {
        Editor { on: false, snap: true, chosen: None, drag: None, pulled: Vec2::ZERO, undo: vec![] }
    }
}

/// What the user did in the preview.
#[derive(Default)]
pub struct Did {
    pub changed: bool,
    pub moved_to: Option<Place>,
}

impl Editor {
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn remember(&mut self, l: &Layout) {
        self.undo.push(l.clone());
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
    }
    pub fn undo(&mut self, l: &mut Layout) -> bool {
        let Some(old) = self.undo.pop() else { return false };
        *l = old;
        self.chosen = None;
        true
    }
    pub fn stop(&mut self) {
        *self = Editor { snap: self.snap, ..Default::default() };
    }

    /// Draws the layout inside `scene` and handles the mouse and keyboard on it.
    pub fn show(&mut self, ui: &mut Ui, scene: Rect, l: &mut Layout, s: &Shown, fonts: &mut Fonts, pics: &mut Pictures) -> Did {
        let mut did = Did::default();
        let p = Pal::of(ui.ctx());
        let ctx = ui.ctx().clone();
        let wide = l.items.iter().any(|i| i.kind == Kind::Bar && i.size == Size::Wide);

        // The preview is smaller than a screen, so widgets are drawn at a size that can be read.
        let base = 0.92 * s.size;
        let (_, w, h) = arrange(l, s.live, &s.options, fonts, if wide { scene.width() / base } else { 0.0 });
        let edge = if wide { 0.0 } else { s.margin };
        let mut scale = base.min(scene.height() / (h + 2.0 * edge));
        if !wide {
            scale = scale.min(scene.width() / (w + 2.0 * edge));
        }
        let scale = if self.on { glide(&ctx, Id::unique("preview-scale"), scale, 0.25) } else { scale };
        let (rects, w, h) = arrange(l, s.live, &s.options, fonts, if wide { scene.width() / scale } else { 0.0 });
        let area = Area::new(scene.left(), scene.top(), scene.width(), scene.height());
        let (ox, oy) = l.place.position(area, w * scale, h * scale, edge * scale);
        let origin = pos2(ox, oy);

        if self.on && self.snap && !l.is_bar() {
            self.dots(ui, scene, origin, scale);
        }

        let whole = Rect::from_min_size(origin, vec2(w, h) * scale);
        let mut shift = Vec2::ZERO;
        if !self.on {
            let r = ui.interact(whole.expand(4.0), Id::unique("whole overlay"), Sense::click_and_drag()).on_hover_cursor(CursorIcon::Grab);
            r.widget_info(|| WidgetInfo::labeled(Role::Image, true, format!("Overlay preview, {}", l.place.name())));
            if r.dragged() {
                self.pulled += r.drag_delta();
                shift = self.pulled;
                ctx.set_cursor_icon(CursorIcon::Grabbing);
            }
            if r.drag_stopped() {
                let c = whole.center() + std::mem::take(&mut self.pulled) + r.drag_delta();
                did.moved_to = Some(nearest_place((c - scene.min) / scene.size()));
            }
        }

        let mut seen: HashMap<Kind, usize> = HashMap::new();
        let mut order: Vec<usize> = (0..l.items.len()).collect();
        // The one being dragged goes on top.
        if let Some(d) = &self.drag {
            order.retain(|i| *i != d.item);
            order.push(d.item);
        }
        let ids: Vec<Id> = l
            .items
            .iter()
            .map(|i| {
                let n = seen.entry(i.kind).or_default();
                *n += 1;
                Id::unique(("widget", i.kind, *n))
            })
            .collect();
        let pixels = ctx.pixels_per_point();
        let mut change = None;
        let mut spots: Vec<(Rect, f32)> = vec![];
        for i in &order {
            let (r, id) = (rects[*i], ids[*i]);
            let held = self.drag.as_ref().filter(|d| d.item == *i).map(|d| d.by);
            let home = Rect::from_min_size(origin + vec2(r.x, r.y) * scale, vec2(r.w, r.h) * scale);

            // Every widget keeps its identity between layouts, so it glides to its new place.
            let to = home.min - scene.min;
            let secs = if held.is_some() || shift != Vec2::ZERO { 0.0 } else { 0.32 };
            let at = if let Some(by) = held {
                // Keeps the animation's memory at the held place, so letting go starts from there.
                let now = to + by;
                vec2(glide(&ctx, id.with("x"), now.x, 0.001), glide(&ctx, id.with("y"), now.y, 0.001))
            } else if secs == 0.0 {
                let now = to + shift;
                vec2(glide(&ctx, id.with("x"), now.x, 0.001), glide(&ctx, id.with("y"), now.y, 0.001))
            } else {
                vec2(spring(&ctx, id.with("x"), to.x, secs), spring(&ctx, id.with("y"), to.y, secs))
            };
            let lift = glide(&ctx, id.with("lift"), if held.is_some() { 1.0 } else { 0.0 }, 0.16);
            let size = vec2(glide(&ctx, id.with("w"), home.width(), 0.22), glide(&ctx, id.with("h"), home.height(), 0.22));
            spots.push((Rect::from_min_size(scene.min + at, size).expand(3.0 * lift), lift));
        }

        let joined = s.look.joined && !l.is_bar();
        if joined {
            self.panel(ui, scene, &order, &spots, scale, s, fonts, pics);
        }
        for (i, (shown, lift)) in order.into_iter().zip(spots) {
            let (item, r, id) = (l.items[i].clone(), rects[i], ids[i]);
            let held = self.drag.as_ref().is_some_and(|d| d.item == i);
            // Widgets on the shared panel have no card of their own, except while one is lifted off it.
            let look = if joined && !held { Look { solid: 0.0, ..s.look } } else { Look { joined: false, ..s.look } };
            let stamp = Stamp { tick: s.tick, look, scale: scale * pixels, item: vec![item.clone()], areas: vec![] };
            let one = Layout { name: String::new(), place: l.place, items: vec![item.clone()] };
            let texture = pics.get(&ctx, id, stamp, || cards::draw(&one, s.live, &look, &s.options, fonts, scale * pixels, r.w));
            let paint = ui.painter().with_clip_rect(scene);
            if lift > 0.0 {
                let shadow = egui::Shadow { offset: [0, 6], blur: 20, spread: 0, color: Color32::from_black_alpha((90.0 * lift) as u8) };
                paint.add(shadow.as_shape(shown, CornerRadius::same(10)));
            }
            paint.image(texture.id(), shown, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);

            if !self.on {
                continue;
            }
            let r = ui.interact(shown, id, Sense::click_and_drag()).on_hover_cursor(if held { CursorIcon::Grabbing } else { CursorIcon::Grab });
            let what = format!("{}, {}", item.kind.name(), item.size.name().to_lowercase());
            r.widget_info(|| WidgetInfo::selected(Role::Button, true, self.chosen == Some(i), &what));
            if r.clicked() || r.drag_started() || r.gained_focus() {
                self.chosen = Some(i);
            }
            if item.kind != Kind::Bar {
                if r.drag_started() {
                    r.request_focus();
                    self.drag = Some(Drag { item: i, from: (item.x, item.y), by: Vec2::ZERO });
                }
                if let Some(d) = self.drag.as_mut().filter(|d| d.item == i) {
                    d.by += r.drag_delta();
                    if r.drag_stopped() {
                        change = Some((i, d.from.0 + d.by.x / scale, d.from.1 + d.by.y / scale));
                    }
                }
                if r.has_focus() {
                    let arrows = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
                    ui.memory_mut(|m| m.set_focus_lock_filter(id, arrows));
                    let step = if self.snap { STEP } else { 4.0 };
                    let key = |k| ui.input(|i| i.key_pressed(k));
                    let d = [(Key::ArrowLeft, -1.0, 0.0), (Key::ArrowRight, 1.0, 0.0), (Key::ArrowUp, 0.0, -1.0), (Key::ArrowDown, 0.0, 1.0)]
                        .into_iter()
                        .find(|(k, ..)| key(*k));
                    if let Some((_, x, y)) = d {
                        change = Some((i, item.x + x * step, item.y + y * step));
                    }
                }
            }
            let ring = glide(
                &ctx,
                id.with("ring"),
                if self.chosen == Some(i) {
                    1.0
                } else if r.hovered() {
                    0.45
                } else {
                    0.0
                },
                0.14,
            );
            if ring > 0.0 {
                let col = if r.has_focus() { Color32::WHITE } else { p.accent };
                paint.rect_stroke(shown.expand(1.5), CornerRadius::same(11), Stroke::new(2.0, col.gamma_multiply(ring)), StrokeKind::Middle);
            }
        }
        if let Some((i, x, y)) = change {
            self.drag = None;
            self.remember(l);
            settle(l, i, x, y, self.snap);
            did.changed = true;
        }
        did
    }

    /// The background widgets share. It follows them while they glide, and leaves out the one in the user's hand.
    #[allow(clippy::too_many_arguments)]
    fn panel(&self, ui: &Ui, scene: Rect, order: &[usize], spots: &[(Rect, f32)], scale: f32, s: &Shown, fonts: &mut Fonts, pics: &mut Pictures) {
        let held = self.drag.as_ref().map(|d| d.item);
        let shown: Vec<Rect> = order.iter().zip(spots).filter(|(i, _)| Some(**i) != held).map(|(_, s)| s.0).collect();
        let Some(whole) = shown.iter().copied().reduce(Rect::union) else { return };
        let areas: Vec<Area> = shown
            .iter()
            .map(|r| Area::new((r.left() - whole.left()) / scale, (r.top() - whole.top()) / scale, r.width() / scale, r.height() / scale))
            .collect();
        let (w, h, px) = (whole.width() / scale, whole.height() / scale, scale * ui.ctx().pixels_per_point());
        let stamp = Stamp { tick: 0, look: s.look, scale: px, item: vec![], areas: areas.clone() };
        let t = pics.get(ui.ctx(), Id::unique("panel"), stamp, || cards::joined_background(&areas, &s.look, fonts, w, h, px));
        // The picture is made of whole pixels, so it can be a touch bigger than asked for.
        let size = t.resolution_vec2() / ui.ctx().pixels_per_point();
        ui.painter().with_clip_rect(scene).image(
            t.id(),
            Rect::from_min_size(whole.min, size),
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }

    fn dots(&self, ui: &Ui, scene: Rect, origin: Pos2, scale: f32) {
        let paint = ui.painter().with_clip_rect(scene.shrink(2.0));
        let step = STEP * scale;
        let first = |o: f32, start: f32| o - ((o - start) / step).floor() * step - GAP * scale / 2.0;
        let (mut y, x0) = (first(origin.y, scene.top()), first(origin.x, scene.left()));
        while y < scene.bottom() {
            let mut x = x0;
            while x < scene.right() {
                // Light with a dark edge, so they show on any picture.
                paint.circle(pos2(x, y), 1.4, Color32::from_white_alpha(170), Stroke::new(1.0, Color32::from_black_alpha(70)));
                x += step;
            }
            y += step;
        }
    }
}

/// Which of the eight places is closest to a point given from 0 to 1.
fn nearest_place(at: Vec2) -> Place {
    let third = |v: f32| {
        if v < 0.36 {
            0u8
        } else if v > 0.64 {
            2
        } else {
            1
        }
    };
    let cell = match (third(at.x), third(at.y)) {
        // The middle is where the game is, so go to the nearest side.
        (1, 1) => {
            if (at.x - 0.5).abs() > (at.y - 0.5).abs() {
                (if at.x < 0.5 { 0 } else { 2 }, 1)
            } else {
                (1, if at.y < 0.5 { 0 } else { 2 })
            }
        }
        c => c,
    };
    Place::ALL.into_iter().find(|p| p.cell() == cell).unwrap_or_default()
}

fn area_of(i: &Item) -> Area {
    let (w, h) = i.size.points();
    Area::new(i.x, i.y, w, h)
}

/// Puts a widget down near `x`, `y`. On the grid it never covers another: it trades places with one of the same size,
/// or takes the closest free spot.
pub fn settle(l: &mut Layout, i: usize, x: f32, y: f32, snap: bool) {
    let old = (l.items[i].x, l.items[i].y);
    (l.items[i].x, l.items[i].y) = (x, y);
    if snap {
        let me = area_of(&l.items[i]);
        let centre = (me.x + me.w / 2.0, me.y + me.h / 2.0);
        let under = l.items.iter().enumerate().position(|(n, o)| {
            let a = area_of(o);
            n != i && o.size.points() == (me.w, me.h) && (a.x..a.right()).contains(&centre.0) && (a.y..a.bottom()).contains(&centre.1)
        });
        if let Some(o) = under {
            (l.items[i].x, l.items[i].y) = (l.items[o].x, l.items[o].y);
            (l.items[o].x, l.items[o].y) = old;
        } else {
            (l.items[i].x, l.items[i].y) = free_spot(l, i, x, y);
        }
    }
    tidy(l);
}

/// The closest grid spot where item `i` covers nothing.
fn free_spot(l: &Layout, i: usize, x: f32, y: f32) -> (f32, f32) {
    let (gx, gy) = ((x / STEP).round() as i32, (y / STEP).round() as i32);
    let (w, h) = l.items[i].size.points();
    let mut best: Option<(f32, f32, f32)> = None;
    for cy in gy - 12..=gy + 12 {
        for cx in gx - 12..=gx + 12 {
            let (px, py) = (cx as f32 * STEP, cy as f32 * STEP);
            let away = (px - x).powi(2) + (py - y).powi(2);
            let me = Area::new(px, py, w, h);
            if best.is_none_or(|b| away < b.0) && !l.items.iter().enumerate().any(|(n, o)| n != i && area_of(o).overlaps(me)) {
                best = Some((away, px, py));
            }
        }
    }
    best.map_or((x, y), |b| (b.1, b.2))
}

/// Moves everything so the top left widget starts at zero.
fn tidy(l: &mut Layout) {
    let left = l.items.iter().map(|i| i.x).fold(f32::MAX, f32::min);
    let top = l.items.iter().map(|i| i.y).fold(f32::MAX, f32::min);
    for i in &mut l.items {
        i.x -= left;
        i.y -= top;
    }
}

/// Adds a widget below the others, or beside them when there is a gap.
pub fn add(l: &mut Layout, kind: Kind) -> usize {
    let size = if kind.sizes().contains(&Size::Medium) { Size::Medium } else { kind.sizes()[0] };
    l.items.push(Item { kind, size, x: 0.0, y: 0.0, parts: vec![] });
    let i = l.items.len() - 1;
    let bottom = l.items[..i].iter().map(|o| area_of(o).bottom() + GAP).fold(0.0, f32::max);
    let last = l.items[..i].iter().max_by(|a, b| (a.y, a.x).partial_cmp(&(b.y, b.x)).expect("finite")).map(area_of);
    // Next to a small widget at the bottom, there may be room for another.
    let beside = last.map(|r| (r.right() + GAP, r.y)).filter(|(x, y)| {
        let (w, h) = size.points();
        let me = Area::new(*x, *y, w, h);
        let wide = l.items[..i].iter().map(|o| area_of(o).right()).fold(0.0, f32::max);
        me.right() <= wide + 0.5 && !l.items[..i].iter().any(|o| area_of(o).overlaps(me))
    });
    (l.items[i].x, l.items[i].y) = beside.unwrap_or((0.0, bottom));
    i
}

/// Changes a widget's size and moves the ones it would now cover.
pub fn resize(l: &mut Layout, i: usize, size: Size) {
    l.items[i].size = size;
    let mut placed = vec![i];
    let mut rest: Vec<usize> = (0..l.items.len()).filter(|n| *n != i).collect();
    rest.sort_by(|a, b| (l.items[*a].y, l.items[*a].x).partial_cmp(&(l.items[*b].y, l.items[*b].x)).expect("finite"));
    for n in rest {
        // Those below make room by moving down, and keep their order.
        while let Some(o) = placed.iter().map(|p| area_of(&l.items[*p])).find(|o| o.overlaps(area_of(&l.items[n]))) {
            l.items[n].y = o.bottom() + GAP;
        }
        placed.push(n);
    }
    tidy(l);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::READY;

    fn no_overlap(l: &Layout) {
        for (a, x) in l.items.iter().enumerate() {
            for y in l.items.iter().skip(a + 1) {
                assert!(!area_of(x).overlaps(area_of(y)), "{:?} covers {:?}", x.kind, y.kind);
            }
        }
        assert!(l.items.iter().all(|i| i.x >= 0.0 && i.y >= 0.0));
    }

    #[test]
    fn anything_can_go_anywhere_without_covering() {
        for r in READY {
            let start = Layout::ready(r.name).unwrap();
            if start.is_bar() {
                continue;
            }
            for i in 0..start.items.len() {
                for (x, y) in [(0.0, 0.0), (-500.0, 30.0), (75.0, 150.0), (300.0, 900.0), (33.0, 210.0)] {
                    let mut l = start.clone();
                    settle(&mut l, i, x, y, true);
                    no_overlap(&l);
                }
                for size in start.items[i].kind.sizes() {
                    let mut l = start.clone();
                    resize(&mut l, i, *size);
                    no_overlap(&l);
                }
            }
            for k in Kind::CARDS {
                let mut l = start.clone();
                add(&mut l, k);
                no_overlap(&l);
            }
        }
    }

    #[test]
    fn same_sizes_trade_places() {
        let mut l = Layout::ready("Essentials").unwrap();
        let (gpu, cpu) = (2, 3);
        let before = (l.items[gpu].x, l.items[cpu].x);
        let y = l.items[gpu].y;
        settle(&mut l, gpu, before.1 + 5.0, y, true);
        assert_eq!((l.items[gpu].x, l.items[cpu].x), (before.1, before.0));
    }

    #[test]
    fn without_the_grid_things_stay_where_they_are_dropped() {
        let mut l = Layout::ready("Essentials").unwrap();
        settle(&mut l, 3, 201.0, 33.0, false);
        assert_eq!((l.items[3].x, l.items[3].y), (201.0, 33.0));
    }

    #[test]
    fn places_from_a_drop() {
        assert_eq!(nearest_place(vec2(0.1, 0.1)), Place::TopLeft);
        assert_eq!(nearest_place(vec2(0.95, 0.5)), Place::Right);
        assert_eq!(nearest_place(vec2(0.5, 0.45)), Place::Top);
        assert_eq!(nearest_place(vec2(0.5, 0.9)), Place::Bottom);
        assert_eq!(nearest_place(vec2(0.62, 0.5)), Place::Right);
    }
}
