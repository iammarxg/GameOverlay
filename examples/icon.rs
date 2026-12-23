//! Makes assets/icon.ico and docs/img/logo.png: `cargo run --example icon`
fn main() {
    let png = |px: u32| {
        let mut out = vec![];
        let mut e = png::Encoder::new(&mut out, px, px);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&gameoverlay::logo::rgba(px)).unwrap();
        out
    };
    let sizes = [16u32, 20, 24, 32, 40, 48, 64, 128, 256];
    let pics: Vec<Vec<u8>> = sizes.iter().map(|s| png(*s)).collect();
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut at = 6 + 16 * sizes.len() as u32;
    for (s, p) in sizes.iter().zip(&pics) {
        let side = if *s == 256 { 0 } else { *s as u8 };
        ico.extend([side, side, 0, 0, 1, 0, 32, 0]);
        ico.extend((p.len() as u32).to_le_bytes());
        ico.extend(at.to_le_bytes());
        at += p.len() as u32;
    }
    pics.iter().for_each(|p| ico.extend(p));
    std::fs::write("assets/icon.ico", ico).unwrap();
    std::fs::write("docs/img/logo.png", png(512)).unwrap();
}
