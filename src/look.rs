//! The overlay's colours.
use serde::{Deserialize, Serialize};

pub type Rgba = [u8; 4];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub back: [u8; 3],
    pub text: [u8; 3],
    pub muted: [u8; 3],
    pub accent: [u8; 3],
    pub bad: [u8; 3],
    /// How solid the background is, 0 to 1.
    pub solid: f32,
    /// One background behind all widgets instead of a card for each.
    pub joined: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Colours {
    #[default]
    Petrol,
    Graphite,
    Grove,
    Ocean,
    Ember,
    Iris,
    Sorbet,
    Black,
    Paper,
}

impl Colours {
    pub const ALL: [Colours; 9] = [
        Colours::Petrol,
        Colours::Graphite,
        Colours::Grove,
        Colours::Ocean,
        Colours::Ember,
        Colours::Iris,
        Colours::Sorbet,
        Colours::Black,
        Colours::Paper,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Colours::Petrol => "Petrol",
            Colours::Graphite => "Graphite",
            Colours::Grove => "Grove",
            Colours::Ocean => "Ocean",
            Colours::Ember => "Ember",
            Colours::Iris => "Iris",
            Colours::Sorbet => "Sorbet",
            Colours::Black => "Black",
            Colours::Paper => "Paper",
        }
    }
    pub fn look(self, solid: f32) -> Look {
        let h = |v: u32| [(v >> 16) as u8, (v >> 8) as u8, v as u8];
        let (back, text, muted, accent, bad) = match self {
            Colours::Petrol => (0x10262C, 0xEAF3F1, 0xA9C2C3, 0xFFB27A, 0xFF9C94),
            Colours::Graphite => (0x1E1F22, 0xF0F0F2, 0xB4B7BE, 0x8AB4FF, 0xFF9C94),
            Colours::Grove => (0x17251B, 0xEDF3E7, 0xAFC3B2, 0xD3E46F, 0xFF9C94),
            Colours::Ocean => (0x0F2036, 0xE9F1FA, 0xA7BDD6, 0x6FD3E8, 0xFF9C94),
            Colours::Ember => (0x2A1A17, 0xF8EDE8, 0xCFB4AB, 0xFF8B5E, 0xFFB0A8),
            Colours::Iris => (0x1F1B33, 0xF0EDFA, 0xBBB4D8, 0xB9A5FF, 0xFF9C94),
            Colours::Sorbet => (0x311A2B, 0xFBECF4, 0xD8B4C8, 0xFF9CC2, 0xFFA79A),
            Colours::Black => (0x000000, 0xFFFFFF, 0xB8B8B8, 0xFFFFFF, 0xFF8A80),
            Colours::Paper => (0xF8FBFB, 0x12292E, 0x47626A, 0xA4460F, 0xB3261E),
        };
        Look { back: h(back), text: h(text), muted: h(muted), accent: h(accent), bad: h(bad), solid, joined: false }
    }
}

pub fn with_alpha(c: [u8; 3], a: f32) -> Rgba {
    [c[0], c[1], c[2], (a.clamp(0.0, 1.0) * 255.0).round() as u8]
}
