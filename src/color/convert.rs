use alacritty_terminal::{
    term::color::Colors,
    vte::ansi::{Color as VteColor, NamedColor},
};
use crossterm::style::Color;

pub fn vte_to_crossterm(color: VteColor, palette: &Colors) -> Color {
    let palette_color = |named: NamedColor| {
        palette[named]
            .as_ref()
            .map(|rgb| Color::Rgb { r: rgb.r, g: rgb.g, b: rgb.b })
    };
    match color {
        VteColor::Named(n) => palette_color(n).unwrap_or_else(|| named_to_crossterm(n)),
        VteColor::Spec(rgb) => Color::Rgb { r: rgb.r, g: rgb.g, b: rgb.b },
        VteColor::Indexed(i) => palette[i as usize]
            .as_ref()
            .map(|rgb| Color::Rgb { r: rgb.r, g: rgb.g, b: rgb.b })
            .unwrap_or(Color::AnsiValue(i)),
    }
}

fn named_to_crossterm(n: NamedColor) -> Color {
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
        _ => Color::Reset,
    }
}
