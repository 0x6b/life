use std::io::{Result, Write};

use alacritty_terminal::{
    event::EventListener,
    grid::Dimensions,
    index::{Column, Line},
    term::{Term, cell::Flags},
    vte::ansi::{Color as VteColor, NamedColor},
};
use crossterm::{
    cursor::MoveTo,
    queue,
    style::{Attribute, Color, ResetColor, SetAttribute, SetBackgroundColor, SetForegroundColor},
};

use crate::life::Life;

fn life_color(state: i8) -> Color {
    if state > 0 {
        let v = match state {
            1 => 255,
            2 => 220,
            3 => 190,
            4 => 160,
            5..=10 => 130,
            11..=20 => 100,
            21..=50 => 70,
            _ => 50,
        };
        Color::Rgb { r: v, g: v, b: v }
    } else {
        let v = match state {
            -1 => 80,
            -2 => 50,
            -3 => 30,
            -4 => 18,
            _ => 10,
        };
        Color::Rgb { r: v, g: v / 2, b: v / 3 }
    }
}

fn vte_color(c: VteColor) -> Color {
    match c {
        VteColor::Named(n) => match n {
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
            _ => Color::Reset,
        },
        VteColor::Spec(rgb) => Color::Rgb { r: rgb.r, g: rgb.g, b: rgb.b },
        VteColor::Indexed(i) => Color::AnsiValue(i),
    }
}

pub fn render_term<W: Write, T: EventListener>(
    out: &mut W,
    term: &Term<T>,
    w: usize,
    h: usize,
) -> Result<()> {
    let grid = term.grid();
    for row in 0..h {
        queue!(out, MoveTo(0, row as u16), SetAttribute(Attribute::Reset), ResetColor)?;
        let line_idx = Line(row as i32);
        if line_idx.0 >= grid.screen_lines() as i32 {
            write!(out, "{:w$}", "")?;
            continue;
        }
        let line = &grid[line_idx];
        for col in 0..w.min(grid.columns()) {
            let cell = &line[Column(col)];
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                continue;
            }
            queue!(
                out,
                SetForegroundColor(vte_color(cell.fg)),
                SetBackgroundColor(vte_color(cell.bg))
            )?;
            if cell.flags.contains(Flags::BOLD) {
                queue!(out, SetAttribute(Attribute::Bold))?;
            }
            if cell.flags.contains(Flags::DIM) {
                queue!(out, SetAttribute(Attribute::Dim))?;
            }
            if cell.flags.contains(Flags::ITALIC) {
                queue!(out, SetAttribute(Attribute::Italic))?;
            }
            if cell.flags.contains(Flags::UNDERLINE) {
                queue!(out, SetAttribute(Attribute::Underlined))?;
            }
            write!(out, "{}", if cell.c == '\0' { ' ' } else { cell.c })?;
            queue!(out, SetAttribute(Attribute::Reset), ResetColor)?;
        }
    }
    Ok(())
}

pub fn render_border<W: Write>(
    out: &mut W,
    x: u16,
    w: usize,
    h: usize,
    generation: usize,
) -> Result<()> {
    queue!(out, SetForegroundColor(Color::Rgb { r: 60, g: 60, b: 60 }))?;
    queue!(out, MoveTo(x, 0))?;
    write!(out, "╭{}╮", "─".repeat(w))?;
    for y in 1..h - 1 {
        queue!(out, MoveTo(x, y as u16))?;
        write!(out, "│")?;
        queue!(out, MoveTo(x + w as u16 + 1, y as u16))?;
        write!(out, "│")?;
    }
    queue!(out, MoveTo(x, h as u16 - 1))?;
    let gen_str = format!(" {} ", generation);
    let dashes = w.saturating_sub(gen_str.len());
    write!(out, "╰{}{}╯", "─".repeat(dashes), gen_str)?;
    queue!(out, ResetColor)?;
    Ok(())
}

pub fn render_life<W: Write>(
    out: &mut W,
    life: &Life,
    prev: &mut [(char, i8)],
    x: u16,
    tw: usize,
    th: usize,
    force: bool,
) -> Result<()> {
    for ty in 0..th {
        let row = &mut prev[ty * tw..][..tw];
        for (tx, p) in row.iter_mut().enumerate() {
            let cur = life.braille(tx, ty);
            if !force && *p == cur {
                continue;
            }
            *p = cur;
            queue!(
                out,
                MoveTo(x + tx as u16 + 1, ty as u16 + 1),
                SetForegroundColor(if cur.1 != 0 { life_color(cur.1) } else { Color::Reset })
            )?;
            write!(out, "{}", cur.0)?;
        }
    }
    Ok(())
}

pub fn render_status<W: Write>(out: &mut W, x: u16, y: u16, w: usize, cmd: &str) -> Result<()> {
    queue!(out, SetForegroundColor(Color::Rgb { r: 100, g: 100, b: 100 }))?;
    queue!(out, MoveTo(x, y))?;
    let cmd_display: String = cmd.chars().take(w + 2).collect();
    write!(out, "{:>w$}", cmd_display, w = w + 2)?;
    queue!(out, ResetColor)?;
    Ok(())
}
