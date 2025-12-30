mod probe;

use alacritty_terminal::{
    term::color::Colors,
    vte::ansi::{Color as VteColor, NamedColor, Rgb},
};
use crossterm::style::Color;
pub use probe::ColorProbe;

#[derive(Clone, Copy)]
pub struct ColorDefaults {
    pub fg: Rgb,
    pub bg: Rgb,
    pub cursor: Rgb,
}

pub fn vte_to_crossterm(color: VteColor, palette: &Colors) -> Color {
    let palette_color = |named: NamedColor| {
        palette[named]
            .as_ref()
            .map(|rgb| Color::Rgb { r: rgb.r, g: rgb.g, b: rgb.b })
    };
    match color {
        VteColor::Named(n) => {
            if let Some(color) = palette_color(n) {
                return color;
            }
            match n {
                NamedColor::Black => Color::Black,
                NamedColor::Red => Color::DarkRed,
                NamedColor::Green => Color::DarkGreen,
                NamedColor::Yellow => Color::DarkYellow,
                NamedColor::Blue => Color::DarkBlue,
                NamedColor::Magenta => Color::DarkMagenta,
                NamedColor::Cyan => Color::DarkCyan,
                NamedColor::White => Color::Grey,
                NamedColor::BrightBlack => Color::DarkGrey,
                NamedColor::BrightRed => Color::Red,
                NamedColor::BrightGreen => Color::Green,
                NamedColor::BrightYellow => Color::Yellow,
                NamedColor::BrightBlue => Color::Blue,
                NamedColor::BrightMagenta => Color::Magenta,
                NamedColor::BrightCyan => Color::Cyan,
                NamedColor::BrightWhite => Color::White,
                NamedColor::DimBlack => Color::Black,
                NamedColor::DimRed => Color::DarkRed,
                NamedColor::DimGreen => Color::DarkGreen,
                NamedColor::DimYellow => Color::DarkYellow,
                NamedColor::DimBlue => Color::DarkBlue,
                NamedColor::DimMagenta => Color::DarkMagenta,
                NamedColor::DimCyan => Color::DarkCyan,
                NamedColor::DimWhite => Color::DarkGrey,
                NamedColor::Foreground
                | NamedColor::Background
                | NamedColor::Cursor
                | NamedColor::BrightForeground
                | NamedColor::DimForeground => Color::Reset,
            }
        }
        VteColor::Spec(rgb) => Color::Rgb { r: rgb.r, g: rgb.g, b: rgb.b },
        VteColor::Indexed(i) => palette[i as usize]
            .as_ref()
            .map(|rgb| Color::Rgb { r: rgb.r, g: rgb.g, b: rgb.b })
            .unwrap_or(Color::AnsiValue(i)),
    }
}

impl ColorDefaults {
    pub const fn fallback() -> Self {
        Self {
            fg: Rgb { r: 255, g: 255, b: 255 },
            bg: Rgb { r: 0, g: 0, b: 0 },
            cursor: Rgb { r: 255, g: 255, b: 255 },
        }
    }
}

impl Default for ColorDefaults {
    fn default() -> Self {
        Self::fallback()
    }
}

pub fn xterm_color(index: u8) -> Rgb {
    const ANSI16: [Rgb; 16] = [
        Rgb { r: 0, g: 0, b: 0 },
        Rgb { r: 205, g: 0, b: 0 },
        Rgb { r: 0, g: 205, b: 0 },
        Rgb { r: 205, g: 205, b: 0 },
        Rgb { r: 0, g: 0, b: 238 },
        Rgb { r: 205, g: 0, b: 205 },
        Rgb { r: 0, g: 205, b: 205 },
        Rgb { r: 229, g: 229, b: 229 },
        Rgb { r: 127, g: 127, b: 127 },
        Rgb { r: 255, g: 0, b: 0 },
        Rgb { r: 0, g: 255, b: 0 },
        Rgb { r: 255, g: 255, b: 0 },
        Rgb { r: 92, g: 92, b: 255 },
        Rgb { r: 255, g: 0, b: 255 },
        Rgb { r: 0, g: 255, b: 255 },
        Rgb { r: 255, g: 255, b: 255 },
    ];

    match index {
        0..=15 => ANSI16[index as usize],
        16..=231 => {
            let i = index - 16;
            let r = i / 36;
            let g = (i % 36) / 6;
            let b = i % 6;
            let steps = [0, 95, 135, 175, 215, 255];
            Rgb {
                r: steps[r as usize],
                g: steps[g as usize],
                b: steps[b as usize],
            }
        }
        232..=255 => {
            let shade = 8 + (index - 232) * 10;
            Rgb { r: shade, g: shade, b: shade }
        }
    }
}
