use alacritty_terminal::{
    term::color::Colors,
    vte::{
        ansi,
        ansi::{Color as VteColor, NamedColor},
    },
};
use crossterm::style::{Color, Color::Rgb};

pub fn vte_to_crossterm(color: VteColor, palette: &Colors) -> Color {
    let palette_color = |named: NamedColor| {
        palette[named]
            .as_ref()
            .map(|rgb| Rgb { r: rgb.r, g: rgb.g, b: rgb.b })
    };
    match color {
        ansi::Color::Named(n) => palette_color(n).unwrap_or_else(|| named_to_crossterm(n)),
        ansi::Color::Spec(rgb) => Rgb { r: rgb.r, g: rgb.g, b: rgb.b },
        ansi::Color::Indexed(i) => palette[i as usize]
            .as_ref()
            .map_or(Color::AnsiValue(i), |rgb| Rgb { r: rgb.r, g: rgb.g, b: rgb.b }),
    }
}

fn named_to_crossterm(n: NamedColor) -> Color {
    match n {
        NamedColor::Black | NamedColor::DimBlack => Color::Black,
        NamedColor::Red | NamedColor::DimRed => Color::DarkRed,
        NamedColor::Green | NamedColor::DimGreen => Color::DarkGreen,
        NamedColor::Yellow | NamedColor::DimYellow => Color::DarkYellow,
        NamedColor::Blue | NamedColor::DimBlue => Color::DarkBlue,
        NamedColor::Cyan | NamedColor::DimCyan => Color::DarkCyan,
        NamedColor::Magenta | NamedColor::DimMagenta => Color::DarkMagenta,
        NamedColor::White => Color::Grey,
        NamedColor::BrightRed => Color::Red,
        NamedColor::BrightGreen => Color::Green,
        NamedColor::BrightYellow => Color::Yellow,
        NamedColor::BrightBlack | NamedColor::DimWhite => Color::DarkGrey,
        NamedColor::BrightBlue => Color::Blue,
        NamedColor::BrightMagenta => Color::Magenta,
        NamedColor::BrightCyan => Color::Cyan,
        NamedColor::BrightWhite => Color::White,
        _ => Color::Reset,
    }
}
