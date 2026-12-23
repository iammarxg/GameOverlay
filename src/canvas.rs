//! Draws shapes and text into a plain picture. The same picture goes to the overlay window, the settings preview and,
//! later, small screens, so all of them look the same and none needs the graphics card.
use crate::look::Rgba;
use ab_glyph::{Font, FontRef, GlyphId, PxScale, ScaleFont, point};
use std::collections::HashMap;
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, PremultipliedColorU8, Stroke, Transform};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    /// Labels.
    Regular,
    /// Values.
    Strong,
    /// The big numbers.
    Big,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn right(self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(self) -> f32 {
        self.y + self.h
    }
    pub fn shrink(self, x: f32, y: f32) -> Rect {
        Rect::new(self.x + x, self.y + y, self.w - 2.0 * x, self.h - 2.0 * y)
    }
    pub fn overlaps(self, o: Rect) -> bool {
        self.x < o.right() && o.x < self.right() && self.y < o.bottom() && o.y < self.bottom()
    }
}

struct Glyph {
    left: i32,
    top: i32,
    w: usize,
    cover: Vec<u8>,
}

/// The fonts and the letters already drawn once.
pub struct Fonts {
    faces: [FontRef<'static>; 3],
    done: HashMap<(Face, GlyphId, u32, u8), Glyph>,
}

impl Default for Fonts {
    fn default() -> Self {
        let f = |b: &'static [u8]| FontRef::try_from_slice(b).expect("built-in font");
        Fonts {
            faces: [
                f(include_bytes!("../assets/fonts/Saira-Regular.ttf")),
                f(include_bytes!("../assets/fonts/Saira-Strong.ttf")),
                f(include_bytes!("../assets/fonts/Saira-Big.ttf")),
            ],
            done: HashMap::new(),
        }
    }
}

impl Fonts {
    fn face(&self, face: Face) -> &FontRef<'static> {
        &self.faces[face as usize]
    }
    /// `size` counts like CSS pixels: the size of the em square.
    fn px(&self, face: Face, size: f32) -> PxScale {
        let f = self.face(face);
        PxScale::from(size * f.height_unscaled() / f.units_per_em().unwrap_or(1000.0))
    }
    pub fn width(&self, text: &str, face: Face, size: f32) -> f32 {
        let f = self.face(face).as_scaled(self.px(face, size));
        text.chars().map(|c| f.h_advance(f.glyph_id(c))).sum()
    }
    /// Height of a capital letter or digit.
    pub fn cap(size: f32) -> f32 {
        size * 0.7
    }
}

pub struct Canvas<'a> {
    pub pix: Pixmap,
    pub fonts: &'a mut Fonts,
    /// Screen pixels for each layout unit.
    pub scale: f32,
    /// Drawn around letters so they can be read on anything.
    pub edge: Option<Rgba>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Align {
    Left,
    Right,
    Centre,
}

impl<'a> Canvas<'a> {
    pub fn new(fonts: &'a mut Fonts, width: f32, height: f32, scale: f32) -> Canvas<'a> {
        let px = |v: f32| ((v * scale).ceil() as u32).clamp(1, 8192);
        Canvas { pix: Pixmap::new(px(width), px(height)).expect("size is never zero"), fonts, scale, edge: None }
    }

    fn paint(c: Rgba) -> Paint<'static> {
        let mut p = Paint { anti_alias: true, ..Default::default() };
        p.set_color_rgba8(c[0], c[1], c[2], c[3]);
        p
    }

    fn rounded(r: Rect, radius: f32) -> Option<Path> {
        let radius = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
        if r.w <= 0.0 || r.h <= 0.0 {
            return None;
        }
        let k = radius * 0.5523;
        let (l, t, rr, b) = (r.x, r.y, r.right(), r.bottom());
        let mut p = PathBuilder::new();
        p.move_to(l + radius, t);
        p.line_to(rr - radius, t);
        p.cubic_to(rr - radius + k, t, rr, t + radius - k, rr, t + radius);
        p.line_to(rr, b - radius);
        p.cubic_to(rr, b - radius + k, rr - radius + k, b, rr - radius, b);
        p.line_to(l + radius, b);
        p.cubic_to(l + radius - k, b, l, b - radius + k, l, b - radius);
        p.line_to(l, t + radius);
        p.cubic_to(l, t + radius - k, l + radius - k, t, l + radius, t);
        p.close();
        p.finish()
    }

    pub fn fill(&mut self, r: Rect, radius: f32, c: Rgba) {
        if let Some(p) = Self::rounded(r, radius) {
            self.pix.fill_path(&p, &Self::paint(c), FillRule::Winding, Transform::from_scale(self.scale, self.scale), None);
        }
    }

    /// One shape behind all of `rects`, closing gaps of up to twice `reach` between them.
    pub fn fill_joined(&mut self, rects: &[Rect], reach: f32, radius: f32, c: Rgba) {
        if let Some(p) = joined(rects, reach, radius) {
            self.pix.fill_path(&p, &Self::paint(c), FillRule::Winding, Transform::from_scale(self.scale, self.scale), None);
        }
    }

    pub fn outline(&mut self, r: Rect, radius: f32, width: f32, c: Rgba) {
        if let Some(p) = Self::rounded(r.shrink(width / 2.0, width / 2.0), radius - width / 2.0) {
            let s = Stroke { width, ..Default::default() };
            self.pix.stroke_path(&p, &Self::paint(c), &s, Transform::from_scale(self.scale, self.scale), None);
        }
    }

    pub fn dot(&mut self, x: f32, y: f32, radius: f32, c: Rgba) {
        self.fill(Rect::new(x - radius, y - radius, radius * 2.0, radius * 2.0), radius, c);
    }

    pub fn line(&mut self, points: &[(f32, f32)], width: f32, c: Rgba) {
        let mut p = PathBuilder::new();
        for (i, (x, y)) in points.iter().enumerate() {
            if i == 0 { p.move_to(*x, *y) } else { p.line_to(*x, *y) }
        }
        if let Some(p) = p.finish() {
            let s = Stroke { width, line_join: LineJoin::Round, line_cap: LineCap::Butt, ..Default::default() };
            self.pix.stroke_path(&p, &Self::paint(c), &s, Transform::from_scale(self.scale, self.scale), None);
        }
    }

    /// Fills between the points and `floor`, inside a card with rounded bottom corners.
    pub fn area(&mut self, points: &[(f32, f32)], floor: f32, radius: f32, c: Rgba) {
        let (Some(first), Some(last)) = (points.first(), points.last()) else { return };
        let k = radius * 0.4477;
        let mut p = PathBuilder::new();
        p.move_to(first.0, first.1);
        for (x, y) in &points[1..] {
            p.line_to(*x, *y);
        }
        p.line_to(last.0, floor - radius);
        p.cubic_to(last.0, floor - k, last.0 - k, floor, last.0 - radius, floor);
        p.line_to(first.0 + radius, floor);
        p.cubic_to(first.0 + k, floor, first.0, floor - k, first.0, floor - radius);
        p.close();
        if let Some(p) = p.finish() {
            self.pix.fill_path(&p, &Self::paint(c), FillRule::Winding, Transform::from_scale(self.scale, self.scale), None);
        }
    }

    /// `y` is the top of the capital letters. Returns the width.
    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, x: f32, y: f32, text: &str, face: Face, size: f32, c: Rgba, align: Align) -> f32 {
        let width = self.fonts.width(text, face, size);
        let x = match align {
            Align::Left => x,
            Align::Right => x - width,
            Align::Centre => x - width / 2.0,
        };
        let base = ((y + Fonts::cap(size)) * self.scale).round() as i32;
        if let Some(e) = self.edge {
            let d = (self.scale * 0.9).round().max(1.0) as i32;
            for (dx, dy) in [(-d, -d), (d, -d), (-d, d), (d, d)] {
                self.letters(x * self.scale + dx as f32, base + dy, text, face, size, e);
            }
        }
        self.letters(x * self.scale, base, text, face, size, c);
        width
    }

    /// `at` and `base` are in screen pixels.
    fn letters(&mut self, mut at: f32, base: i32, text: &str, face: Face, size: f32, c: Rgba) {
        let real = size * self.scale;
        let scale = self.fonts.px(face, real);
        for ch in text.chars() {
            let f = self.fonts.face(face);
            let id = f.glyph_id(ch);
            // Quarter pixels are enough to keep the spacing even.
            let quarter = ((at.fract().rem_euclid(1.0)) * 4.0).floor() as u8;
            let key = (face, id, real.to_bits(), quarter);
            if !self.fonts.done.contains_key(&key) {
                if self.fonts.done.len() > 2000 {
                    self.fonts.done.clear();
                }
                let g = Self::draw_glyph(self.fonts.face(face), id, scale, f32::from(quarter) / 4.0);
                self.fonts.done.insert(key, g);
            }
            let g = &self.fonts.done[&key];
            Self::stamp(&mut self.pix, g, at.floor() as i32, base, c);
            at += self.fonts.face(face).as_scaled(scale).h_advance(id);
        }
    }

    fn draw_glyph(f: &FontRef, id: GlyphId, scale: PxScale, shift: f32) -> Glyph {
        let Some(o) = f.outline_glyph(id.with_scale_and_position(scale, point(shift, 0.0))) else {
            return Glyph { left: 0, top: 0, w: 0, cover: vec![] };
        };
        let b = o.px_bounds();
        let (w, h) = (b.width().ceil() as usize, b.height().ceil() as usize);
        let mut cover = vec![0u8; w * h];
        o.draw(|x, y, v| {
            if let Some(p) = cover.get_mut(y as usize * w + x as usize) {
                *p = (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            }
        });
        Glyph { left: b.min.x as i32, top: b.min.y as i32, w, cover }
    }

    fn stamp(pix: &mut Pixmap, g: &Glyph, x: i32, base: i32, c: Rgba) {
        if g.w == 0 {
            return;
        }
        let (pw, ph) = (pix.width() as i32, pix.height() as i32);
        let out = pix.pixels_mut();
        for (row, line) in g.cover.chunks_exact(g.w).enumerate() {
            let py = base + g.top + row as i32;
            if !(0..ph).contains(&py) {
                continue;
            }
            for (col, cover) in line.iter().enumerate() {
                let px = x + g.left + col as i32;
                if *cover == 0 || !(0..pw).contains(&px) {
                    continue;
                }
                let a = u32::from(*cover) * u32::from(c[3]) / 255;
                let p = &mut out[(py * pw + px) as usize];
                let mix = |s: u8, d: u8| ((u32::from(s) * a + u32::from(d) * (255 - a) + 127) / 255) as u8;
                let alpha = mix(255, p.alpha());
                let (r, gr, b) = (mix(c[0], p.red()), mix(c[1], p.green()), mix(c[2], p.blue()));
                if let Some(v) = PremultipliedColorU8::from_rgba(r.min(alpha), gr.min(alpha), b.min(alpha), alpha) {
                    *p = v;
                }
            }
        }
    }
}

/// Grows every rectangle by `reach` so that neighbours touch, walks around the outside of the result, and moves that
/// outline back in by the same amount. Outer edges end up exactly where they were.
fn joined(rects: &[Rect], reach: f32, radius: f32) -> Option<Path> {
    let big: Vec<Rect> = rects.iter().map(|r| r.shrink(-reach, -reach)).collect();
    let lines = |f: fn(&Rect) -> [f32; 2]| {
        let mut v: Vec<f32> = big.iter().flat_map(f).collect();
        v.sort_by(f32::total_cmp);
        v.dedup_by(|a, b| (*a - *b).abs() < 0.01);
        v
    };
    let (xs, ys) = (lines(|r| [r.x, r.right()]), lines(|r| [r.y, r.bottom()]));
    let full = |x: usize, y: usize| {
        // Going below zero wraps around to a cell that doesn't exist.
        let (Some(l), Some(r), Some(t), Some(b)) = (xs.get(x), xs.get(x.wrapping_add(1)), ys.get(y), ys.get(y.wrapping_add(1))) else { return false };
        let (cx, cy) = ((l + r) / 2.0, (t + b) / 2.0);
        big.iter().any(|a| a.x < cx && cx < a.right() && a.y < cy && cy < a.bottom())
    };
    // Every piece of outline, with the filled side on its right. Directions: right, down, left, up.
    const WAYS: [(f32, f32); 4] = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)];
    type Spot = (usize, usize);
    let mut edges: HashMap<Spot, Vec<(usize, Spot)>> = HashMap::new();
    for y in 0..ys.len() - 1 {
        for x in 0..xs.len() - 1 {
            if !full(x, y) {
                continue;
            }
            let mut add = |outside: bool, from, way, to| {
                if outside {
                    edges.entry(from).or_default().push((way, to));
                }
            };
            add(!full(x, y.wrapping_sub(1)), (x, y), 0, (x + 1, y));
            add(!full(x + 1, y), (x + 1, y), 1, (x + 1, y + 1));
            add(!full(x, y + 1), (x + 1, y + 1), 2, (x, y + 1));
            add(!full(x.wrapping_sub(1), y), (x, y + 1), 3, (x, y));
        }
    }
    let mut path = PathBuilder::new();
    while let Some(start) = edges.iter().find(|(_, e)| !e.is_empty()).map(|(k, _)| *k) {
        let mut at = start;
        let mut steps: Vec<(usize, Spot)> = vec![];
        while let Some(out) = edges.get_mut(&at).filter(|o| !o.is_empty()) {
            // Where two shapes only touch at a corner, turning right stays on the same one.
            let turn = steps.last().map(|s| (s.0 + 1) % 4);
            let i = out.iter().position(|o| Some(o.0) == turn).unwrap_or(0);
            let (way, to) = out.swap_remove(i);
            steps.push((way, at));
            at = to;
            if at == start && edges.get(&at).is_none_or(|o| o.is_empty()) {
                break;
            }
        }
        let n = steps.len();
        let corners: Vec<(usize, usize, (f32, f32))> = (0..n)
            .filter(|i| steps[*i].0 != steps[(i + n - 1) % n].0)
            .map(|i| {
                let (before, after, (x, y)) = (steps[(i + n - 1) % n].0, steps[i].0, steps[i].1);
                let (a, b) = (WAYS[before], WAYS[after]);
                (before, after, (xs[x] - reach * (a.1 + b.1), ys[y] + reach * (a.0 + b.0)))
            })
            .collect();
        let n = corners.len();
        let far = |i: usize, j: usize| (corners[i].2.0 - corners[j].2.0).abs() + (corners[i].2.1 - corners[j].2.1).abs();
        for (i, &(before, after, (x, y))) in corners.iter().enumerate() {
            let r = radius.min(far(i, (i + n - 1) % n) / 2.0).min(far(i, (i + 1) % n) / 2.0);
            let (a, b, k) = (WAYS[before], WAYS[after], r * 0.4477);
            let first = (x - a.0 * r, y - a.1 * r);
            if i == 0 {
                path.move_to(first.0, first.1)
            } else {
                path.line_to(first.0, first.1)
            }
            path.cubic_to(x - a.0 * k, y - a.1 * k, x + b.0 * k, y + b.1 * k, x + b.0 * r, y + b.1 * r);
        }
        path.close();
    }
    path.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How filled the picture is at some points.
    fn at(rects: &[Rect], points: &[(u32, u32)]) -> Vec<u8> {
        let mut f = Fonts::default();
        let mut c = Canvas::new(&mut f, 220.0, 220.0, 1.0);
        c.fill_joined(rects, 4.0, 10.0, [255; 4]);
        points.iter().map(|(x, y)| c.pix.pixel(*x, *y).unwrap().alpha()).collect()
    }

    #[test]
    fn gaps_close_and_the_outside_stays() {
        let four: Vec<Rect> = [(0.0, 0.0), (70.0, 0.0), (0.0, 70.0), (70.0, 70.0)].map(|(x, y)| Rect::new(x, y, 66.0, 66.0)).into();
        // Both gaps, the middle where four cards meet, a rounded corner, the last pixel inside and the first outside.
        assert_eq!(at(&four, &[(68, 30), (30, 68), (68, 68), (0, 0), (135, 60), (136, 60)]), [255, 255, 255, 0, 255, 0]);
    }

    #[test]
    fn far_apart_and_empty_places_stay_open() {
        // An L, a separate card, and a ring with an empty middle.
        let l =
            [Rect::new(0.0, 0.0, 66.0, 66.0), Rect::new(0.0, 70.0, 66.0, 66.0), Rect::new(70.0, 70.0, 66.0, 66.0), Rect::new(160.0, 0.0, 40.0, 40.0)];
        assert_eq!(at(&l, &[(100, 30), (148, 20), (180, 20), (68, 100)]), [0, 0, 255, 255]);
        let ring = [
            Rect::new(0.0, 0.0, 206.0, 66.0),
            Rect::new(0.0, 70.0, 66.0, 66.0),
            Rect::new(140.0, 70.0, 66.0, 66.0),
            Rect::new(0.0, 140.0, 206.0, 66.0),
        ];
        assert_eq!(at(&ring, &[(100, 100), (68, 40), (100, 68)]), [0, 255, 0]);
    }

    #[test]
    fn cards_touching_at_a_corner_are_all_drawn() {
        let c = [Rect::new(0.0, 0.0, 60.0, 60.0), Rect::new(68.0, 68.0, 60.0, 60.0), Rect::new(0.0, 140.0, 60.0, 60.0)];
        assert_eq!(at(&c, &[(30, 30), (100, 100), (30, 170), (100, 30)]), [255, 255, 255, 0]);
    }
}
