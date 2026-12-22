//! Woodcut (Estampe) tokens, matching Trellis Desktop 3's default style: warm graphite neutrals,
//! warm grey ink, amber live signal, Schibsted Grotesk text and OpenMono details.

use rune::{Color, Family, TextStyle};

pub fn hex(v: u32) -> Color {
    rune::color::hex(&format!("#{v:06x}")).unwrap()
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    pub canvas: Color,
    pub sidebar: Color,
    pub composer: Color,
    pub ink: Color,
    pub on_accent: Color,
    pub contrast: Color,
    pub quiet: Color,
    pub secondary: Color,
    pub live: Color,
    pub signal: Color,
}

impl Palette {
    pub fn c(&self, alpha: f32) -> Color {
        self.contrast.alpha(alpha)
    }
    pub fn edge(&self) -> Color {
        self.c(0.085)
    }
    pub fn panel(&self) -> Color {
        self.c(0.04)
    }
    pub fn success(&self) -> Color {
        if self.dark {
            hex(0x7CC498)
        } else {
            hex(0x2C6A48)
        }
    }
    pub fn failure(&self) -> Color {
        if self.dark {
            hex(0xEC7A72)
        } else {
            hex(0xB8342C)
        }
    }
    pub fn warning(&self) -> Color {
        if self.dark {
            hex(0xE5A562)
        } else {
            hex(0x8F5411)
        }
    }
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            dark,
            canvas: hex(0x1C1C1B),
            sidebar: hex(0x151514),
            composer: hex(0x212120),
            ink: hex(0xF2F1EE),
            on_accent: hex(0x161514),
            contrast: hex(0xFAF9F6),
            quiet: Color::WHITE.alpha(0.63),
            secondary: Color::WHITE.alpha(0.78),
            live: hex(0xE3A25F),
            signal: hex(0xDDD8D0),
        }
    } else {
        Palette {
            dark,
            canvas: hex(0xFCFBF9),
            sidebar: hex(0xF2F1EE),
            composer: hex(0xFFFFFF),
            ink: hex(0x21211F),
            on_accent: hex(0xFFFFFF),
            contrast: hex(0x191917),
            quiet: Color::BLACK.alpha(0.66),
            secondary: Color::BLACK.alpha(0.74),
            live: hex(0xB4661C),
            signal: hex(0x2B2926),
        }
    }
}

pub fn style(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).family(Family::Named("Schibsted Grotesk"))
}

pub fn mono(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).family(Family::Named("OpenMono"))
}

/// Woodcut headings and composer text: the platform serif, as Desktop's `book()`.
pub fn book(size: f32) -> TextStyle {
    TextStyle::new(size, 400.0).family(Family::Named("serif"))
}
