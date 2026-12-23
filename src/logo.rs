//! The app's mark: a screen corner, a frame the game drew, and two made in between. Drawn here so every size is sharp.
use crate::canvas::{Canvas, Fonts, Rect};
use crate::look::Rgba;
use tiny_skia::Pixmap;

const BACK: Rgba = [0x10, 0x26, 0x2C, 255];
const LINE: Rgba = [0xEA, 0xF3, 0xF1, 255];
const FRAME: Rgba = [0xFF, 0xB2, 0x7A, 255];

/// A square picture `px` wide.
pub fn draw(px: u32) -> Pixmap {
    let mut fonts = Fonts::default();
    let mut c = Canvas::new(&mut fonts, 64.0, 64.0, px as f32 / 64.0);
    // Small icons need fewer and thicker parts.
    let small = px <= 24;
    c.fill(Rect::new(0.0, 0.0, 64.0, 64.0), 15.0, BACK);
    if small {
        c.fill(Rect::new(12.0, 16.0, 13.0, 32.0), 3.0, FRAME);
        c.outline(Rect::new(31.0, 16.0, 21.0, 32.0), 4.0, 5.0, FRAME);
    } else {
        c.line(&[(12.5, 28.0), (12.5, 18.0), (18.0, 12.5), (28.0, 12.5)], 5.0, LINE);
        c.fill(Rect::new(22.0, 25.0, 9.0, 26.0), 2.5, FRAME);
        c.outline(Rect::new(34.0, 25.0, 9.0, 26.0), 2.5, 2.6, FRAME);
        c.outline(Rect::new(46.0, 25.0, 9.0, 26.0), 2.5, 2.6, FRAME);
    }
    c.pix
}

/// Plain red, green, blue and alpha, as window icons want it.
pub fn rgba(px: u32) -> Vec<u8> {
    draw(px)
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect()
}
