//! Colour themes and the egui style built from them.
use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, vec2};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pal {
    pub bg: Color32,
    pub side: Color32,
    pub panel: Color32,
    pub raised: Color32,
    pub line: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub ink: Color32,
    pub danger: Color32,
}

const fn c(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

const fn pal(h: [u32; 9], danger: u32) -> Pal {
    Pal {
        bg: c(h[0]),
        side: c(h[1]),
        panel: c(h[2]),
        raised: c(h[3]),
        line: c(h[4]),
        text: c(h[5]),
        muted: c(h[6]),
        accent: c(h[7]),
        ink: c(h[8]),
        danger: c(danger),
    }
}

pub struct Theme {
    pub name: &'static str,
    pub dark: Pal,
    pub light: Pal,
}

const D: u32 = 0xFF9C94;
const L: u32 = 0xB3261E;

pub const THEMES: &[Theme] = &[
    Theme {
        name: "Petrol",
        dark: pal([0x10262C, 0x0C1E23, 0x17323A, 0x204049, 0x2C515B, 0xEAF3F1, 0x9BB6B8, 0xFFB27A, 0x33180A], D),
        light: pal([0xE9F0EF, 0xDCE7E6, 0xF8FBFB, 0xCFDEDD, 0xB9CDCC, 0x12292E, 0x47626A, 0xA4460F, 0xFFFFFF], L),
    },
    Theme {
        name: "Graphite",
        dark: pal([0x1E1F22, 0x18191B, 0x27292D, 0x34373C, 0x43474E, 0xF0F0F2, 0xA9ACB3, 0x8AB4FF, 0x0B1B38], D),
        light: pal([0xF2F2F4, 0xE6E7EA, 0xFFFFFF, 0xDADCE1, 0xC8CBD2, 0x1D1E21, 0x565A64, 0x2A5BD0, 0xFFFFFF], L),
    },
    Theme {
        name: "Grove",
        dark: pal([0x17251B, 0x121D15, 0x203226, 0x2C4333, 0x3A5644, 0xEDF3E7, 0xA3B9A6, 0xD3E46F, 0x232B05], D),
        light: pal([0xEDF2E8, 0xE0E8D9, 0xFAFCF7, 0xD3DFCA, 0xBECDB4, 0x1A2A1E, 0x4F6451, 0x3A6420, 0xFFFFFF], L),
    },
    Theme {
        name: "Ocean",
        dark: pal([0x0F2036, 0x0B192B, 0x172D49, 0x203B5C, 0x2F4F75, 0xE9F1FA, 0x9BB2CD, 0x6FD3E8, 0x04262E], D),
        light: pal([0xEAF1F8, 0xDCE7F2, 0xFBFDFF, 0xCDDDED, 0xB6CBE0, 0x10233B, 0x465E7A, 0x0A6582, 0xFFFFFF], L),
    },
    Theme {
        name: "Ember",
        dark: pal([0x2A1A17, 0x211311, 0x382420, 0x4A302A, 0x614138, 0xF8EDE8, 0xC7AAA0, 0xFF8B5E, 0x371003], D),
        light: pal([0xF7EDE9, 0xEEDFD9, 0xFFFAF8, 0xE6D1C9, 0xD5BBB0, 0x321B15, 0x6E5046, 0xA93810, 0xFFFFFF], L),
    },
    Theme {
        name: "Iris",
        dark: pal([0x1F1B33, 0x181529, 0x2A2545, 0x383259, 0x4B4374, 0xF0EDFA, 0xB1AAD0, 0xB9A5FF, 0x1D1147], D),
        light: pal([0xF0EDF9, 0xE4DFF3, 0xFCFBFF, 0xD7CFEC, 0xC3B9DE, 0x231C3D, 0x5B5279, 0x6241C4, 0xFFFFFF], L),
    },
    Theme {
        name: "Sorbet",
        dark: pal([0x311A2B, 0x271321, 0x422439, 0x56304A, 0x6E4160, 0xFBECF4, 0xD1A9BF, 0xFF9CC2, 0x470D2A], 0xFFA79A),
        light: pal([0xFBECF2, 0xF5DEE8, 0xFFFAFC, 0xEFCBDA, 0xE0B2C5, 0x3D152A, 0x784D61, 0xAE2460, 0xFFFFFF], L),
    },
];

impl Pal {
    pub fn mix(self, to: Pal, t: f32) -> Pal {
        let m = |a: Color32, b: Color32| a.lerp_to_gamma(b, t);
        Pal {
            bg: m(self.bg, to.bg),
            side: m(self.side, to.side),
            panel: m(self.panel, to.panel),
            raised: m(self.raised, to.raised),
            line: m(self.line, to.line),
            text: m(self.text, to.text),
            muted: m(self.muted, to.muted),
            accent: m(self.accent, to.accent),
            ink: m(self.ink, to.ink),
            danger: m(self.danger, to.danger),
        }
    }

    pub fn of(ctx: &egui::Context) -> Pal {
        ctx.data(|d| d.get_temp(egui::Id::NULL)).unwrap_or(THEMES[0].dark)
    }

    /// Makes this the palette for the frame, for our widgets and for egui's own.
    pub fn install(self, ctx: &egui::Context) {
        if ctx.data(|d| d.get_temp::<Pal>(egui::Id::NULL)) == Some(self) {
            return;
        }
        ctx.data_mut(|d| d.insert_temp(egui::Id::NULL, self));
        ctx.set_theme(egui::Theme::Dark);
        ctx.global_style_mut(|s| {
            let v = &mut s.visuals;
            v.override_text_color = Some(self.text);
            v.weak_text_color = Some(self.muted);
            v.panel_fill = self.bg;
            v.window_fill = self.panel;
            v.window_stroke = Stroke::new(1.0, self.line);
            v.window_corner_radius = CornerRadius::same(12);
            v.menu_corner_radius = CornerRadius::same(12);
            v.popup_shadow = egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(60) };
            v.extreme_bg_color = self.bg;
            v.text_edit_bg_color = Some(self.bg);
            v.selection.bg_fill = self.accent.gamma_multiply(0.35);
            v.selection.stroke = Stroke::new(1.0, self.text);
            v.hyperlink_color = self.accent;
            v.text_cursor.stroke = Stroke::new(2.0, self.accent);
            v.interact_cursor = Some(egui::CursorIcon::PointingHand);
            for (w, fill, line) in [
                (&mut v.widgets.noninteractive, self.panel, self.line),
                (&mut v.widgets.inactive, self.bg, self.line),
                (&mut v.widgets.hovered, self.raised, self.muted),
                (&mut v.widgets.active, self.raised, self.accent),
                (&mut v.widgets.open, self.raised, self.accent),
            ] {
                w.bg_fill = fill;
                w.weak_bg_fill = fill;
                w.bg_stroke = Stroke::new(1.0, line);
                w.fg_stroke = Stroke::new(1.0, self.text);
                w.corner_radius = CornerRadius::same(10);
                w.expansion = 0.0;
            }
        });
    }
}

pub fn title(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("title".into()))
}
pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("strong".into()))
}

/// Fonts and sizes, set once at start.
pub fn setup(ctx: &egui::Context) {
    let mut f = FontDefinitions::empty();
    for (name, bytes) in [
        ("body", &include_bytes!("../../assets/fonts/Figtree-400.ttf")[..]),
        ("strong", include_bytes!("../../assets/fonts/Figtree-550.ttf")),
        ("title", include_bytes!("../../assets/fonts/Bricolage-SemiBold.ttf")),
    ] {
        f.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }
    f.families.insert(FontFamily::Proportional, vec!["body".into()]);
    f.families.insert(FontFamily::Monospace, vec!["body".into()]);
    f.families.insert(FontFamily::Name("strong".into()), vec!["strong".into(), "body".into()]);
    f.families.insert(FontFamily::Name("title".into()), vec!["title".into(), "body".into()]);
    ctx.set_fonts(f);
    ctx.set_theme(egui::Theme::Dark);
    ctx.global_style_mut(|s| {
        s.text_styles = [
            (TextStyle::Small, body(13.0)),
            (TextStyle::Body, body(15.0)),
            (TextStyle::Button, strong(14.0)),
            (TextStyle::Monospace, body(14.0)),
            (TextStyle::Heading, title(28.0)),
        ]
        .into();
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.interact_size = vec2(40.0, 40.0);
        s.spacing.button_padding = vec2(14.0, 8.0);
        s.spacing.menu_margin = egui::Margin::same(6);
        s.spacing.scroll.floating = true;
        s.interaction.selectable_labels = false;
        s.interaction.tooltip_delay = 0.4;
        s.animation_time = 0.16;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lum(c: Color32) -> f32 {
        let f = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    }
    fn contrast(a: Color32, b: Color32) -> f32 {
        let (a, b) = (lum(a) + 0.05, lum(b) + 0.05);
        if a > b { a / b } else { b / a }
    }

    #[test]
    fn every_theme_is_readable() {
        let mut bad = vec![];
        for t in THEMES {
            for (mode, p) in [("dark", t.dark), ("light", t.light)] {
                for (what, a, b) in [
                    ("text/bg", p.text, p.bg),
                    ("text/raised", p.text, p.raised),
                    ("muted/bg", p.muted, p.bg),
                    ("muted/side", p.muted, p.side),
                    ("muted/panel", p.muted, p.panel),
                    ("muted/raised", p.muted, p.raised),
                    ("accent/panel", p.accent, p.panel),
                    ("ink/accent", p.ink, p.accent),
                    ("danger/bg", p.danger, p.bg),
                ] {
                    let r = contrast(a, b);
                    if r < 4.5 {
                        bad.push(format!("{} {mode} {what} {r:.2}", t.name));
                    }
                }
            }
        }
        for c in crate::look::Colours::ALL {
            let l = c.look(1.0);
            let col = |c: [u8; 3]| Color32::from_rgb(c[0], c[1], c[2]);
            for (what, a) in [("text", l.text), ("muted", l.muted), ("accent", l.accent), ("bad", l.bad)] {
                let r = contrast(col(a), col(l.back));
                if r < 4.5 {
                    bad.push(format!("overlay {} {what} {r:.2}", c.name()));
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }
}
