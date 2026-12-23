//! A made-up game to look at the overlay on.
use eframe::egui::{Color32, CornerRadius, Mesh, Painter, Pos2, Rect, Shape, pos2};

/// Heights along the width, both from 0 to 1.
type Ridge = &'static [(f32, f32)];

const FAR: Ridge = &[(0.0, 0.57), (0.13, 0.40), (0.24, 0.53), (0.38, 0.32), (0.53, 0.55), (0.66, 0.42), (0.83, 0.58), (1.0, 0.43)];
const NEAR: Ridge = &[(0.0, 0.70), (0.17, 0.58), (0.35, 0.69), (0.56, 0.57), (0.79, 0.71), (1.0, 0.60)];
const GROUND: Ridge = &[(0.0, 0.84), (0.12, 0.80), (0.28, 0.785), (0.42, 0.79), (0.56, 0.82), (0.72, 0.84), (0.88, 0.82), (1.0, 0.79)];

pub fn draw(p: &Painter, r: Rect, day: bool) {
    let c = |v: u32| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
    let (sky, sun, far, near, ground, tree) =
        if day { (0xBFE0EE, 0xFFFBE6, 0xF1F7FA, 0xDCEBF1, 0xFDFEFE, 0x5E7F8C) } else { (0x1A2140, 0xE9E4D0, 0x26305A, 0x1B2346, 0x11172F, 0x0B1022) };
    let p = p.with_clip_rect(r.intersect(p.clip_rect()));
    p.rect_filled(r, CornerRadius::same(12), c(sky));
    let at = |x: f32, y: f32| pos2(r.left() + r.width() * x, r.top() + r.height() * y);
    p.circle_filled(at(0.79, 0.19), r.height() * 0.07, c(sun));
    ridge(&p, r, FAR, c(far));
    ridge(&p, r, NEAR, c(near));
    ridge(&p, r, GROUND, c(ground));
    for (x, foot, tall) in [(0.70, 0.835, 0.13), (0.79, 0.835, 0.22), (0.845, 0.835, 0.17), (0.90, 0.825, 0.24)] {
        let half = tall * r.height() * 0.23;
        let foot = at(x, foot);
        let tip = pos2(foot.x, foot.y - tall * r.height());
        p.add(Shape::convex_polygon(vec![tip, pos2(foot.x + half, foot.y), pos2(foot.x - half, foot.y)], c(tree), (0.0, Color32::TRANSPARENT)));
    }
}

/// Behind small pictures of layouts: lighter than the sky, so dark cards stand out.
pub fn sky(day: bool) -> Color32 {
    if day { Color32::from_rgb(0xBF, 0xE0, 0xEE) } else { Color32::from_rgb(0x46, 0x53, 0x8C) }
}

fn ridge(p: &Painter, r: Rect, line: Ridge, col: Color32) {
    let mut m = Mesh::default();
    for (x, y) in line {
        let x = r.left() + r.width() * x;
        m.colored_vertex(Pos2::new(x, r.top() + r.height() * y), col);
        m.colored_vertex(Pos2::new(x, r.bottom()), col);
    }
    for i in 0..(line.len() as u32 - 1) * 2 {
        m.add_triangle(i, i + 1, i + 2);
    }
    p.add(m);
}
