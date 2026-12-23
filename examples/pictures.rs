//! Draws every ready-made layout into PNG files: `cargo run --example pictures -- <folder>`
use gameoverlay::{
    canvas::Fonts,
    cards,
    layout::{Layout, READY},
    live::Live,
    look::{Colours, Look},
    reading::Units,
};
use tiny_skia::{Color, Pixmap, PixmapPaint, Transform};

fn main() {
    let out = std::env::args().nth(1).expect("say where to put the pictures");
    let mut fonts = Fonts::default();
    let units = Units { fahrenheit: false, time: *b"21:48", minutes_played: 72 };
    let o = cards::Options { units, ..Default::default() };
    for joined in [false, true] {
        sheet(joined, &out, &mut fonts, &o);
    }
}

fn sheet(joined: bool, out: &str, fonts: &mut Fonts, o: &cards::Options) {
    let mut pics = vec![];
    for (i, r) in READY.iter().enumerate() {
        let l = Layout::ready(r.name).unwrap();
        let c = Colours::ALL[i % Colours::ALL.len()];
        pics.push(cards::draw(
            &l,
            &Live::sample(4.0, [2, 1, 2, 3, 4, 1, 1, 2, 1, 2][i % 10]),
            &Look { joined, ..c.look(0.85) },
            o,
            fonts,
            2.0,
            640.0,
        ));
    }
    let (mut x, mut y, mut row) = (20, 20, 0);
    let mut sheet = Pixmap::new(2000, 2900).unwrap();
    sheet.fill(Color::from_rgba8(70, 90, 140, 255));
    for p in &pics {
        if x + p.width() as i32 > 1980 {
            (x, y, row) = (20, y + row + 24, 0);
        }
        sheet.draw_pixmap(x, y, p.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        x += p.width() as i32 + 24;
        row = row.max(p.height() as i32);
    }
    save(&sheet, &format!("{out}/layouts{}.png", if joined { "-joined" } else { "" }));
}

fn save(p: &Pixmap, path: &str) {
    let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path).unwrap()), p.width(), p.height());
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    let data: Vec<u8> = p
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    e.write_header().unwrap().write_image_data(&data).unwrap();
    println!("{path}");
}
