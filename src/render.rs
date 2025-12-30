use std::io::{Result, Write};

use alacritty_terminal::{
    event::EventListener,
    grid::Dimensions,
    index::{Column, Line},
    term::{Term, cell::Flags, color::{COUNT, Colors}},
    vte::ansi::{Color as VteColor, NamedColor, Rgb},
};
use crossterm::{
    cursor::MoveTo,
    queue,
    style::{Attribute, Color, ResetColor, SetAttribute, SetBackgroundColor, SetForegroundColor},
};

use crate::life::Life;

pub fn palette_changed<T: EventListener>(term: &Term<T>, prev: &mut [Option<Rgb>]) -> bool {
    let colors = term.colors();
    let mut changed = false;
    for i in 0..COUNT {
        let cur = colors[i];
        if prev[i] != cur {
            prev[i] = cur;
            changed = true;
        }
    }
    changed
}

fn life_color(age: u8) -> Color {
    let v = match age {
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
}

struct VteColorRef<'a> {
    color: VteColor,
    palette: &'a Colors,
}

impl<'a> VteColorRef<'a> {
    fn new(color: VteColor, palette: &'a Colors) -> Self {
        Self { color, palette }
    }
}

impl<'a> From<VteColorRef<'a>> for Color {
    fn from(input: VteColorRef<'a>) -> Self {
        let palette_color = |named: NamedColor| {
            input
                .palette[named]
                .as_ref()
                .map(|rgb| Color::Rgb { r: rgb.r, g: rgb.g, b: rgb.b })
        };
        match input.color {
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
            VteColor::Indexed(i) => input.palette[i as usize]
                .as_ref()
                .map(|rgb| Color::Rgb { r: rgb.r, g: rgb.g, b: rgb.b })
                .unwrap_or(Color::AnsiValue(i)),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct TermCell {
    pub c: char,
    pub fg: Color,
    pub bg: Color,
    pub flags: u8,
    pub cursor: bool,
}

impl Default for TermCell {
    fn default() -> Self {
        Self {
            c: ' ',
            fg: Color::Reset,
            bg: Color::Reset,
            flags: 0,
            cursor: false,
        }
    }
}

pub fn render_term<W: Write, T: EventListener>(
    out: &mut W,
    term: &Term<T>,
    prev: &mut [TermCell],
    w: usize,
    h: usize,
    force: bool,
) -> Result<()> {
    let grid = term.grid();
    let cursor = term.grid().cursor.point;
    let colors = term.colors();
    for row in 0..h {
        let line_idx = Line(row as i32);
        let line =
            if line_idx.0 < grid.screen_lines() as i32 { Some(&grid[line_idx]) } else { None };
        for col in 0..w {
            let idx = row * w + col;
            let is_cursor = cursor.line.0 == row as i32 && cursor.column.0 == col;
            let cur = if let Some(line) = line {
                if col < grid.columns() {
                    let cell = &line[Column(col)];
                    if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                        continue;
                    }
                    let mut fg = Color::from(VteColorRef::new(cell.fg, colors));
                    let mut bg = Color::from(VteColorRef::new(cell.bg, colors));
                    if cell.flags.contains(Flags::INVERSE) {
                        std::mem::swap(&mut fg, &mut bg);
                    }
                    let flags = (cell.flags.contains(Flags::BOLD) as u8)
                        | ((cell.flags.contains(Flags::DIM) as u8) << 1)
                        | ((cell.flags.contains(Flags::ITALIC) as u8) << 2)
                        | ((cell.flags.contains(Flags::UNDERLINE) as u8) << 3);
                    TermCell {
                        c: if cell.c == '\0' { ' ' } else { cell.c },
                        fg,
                        bg,
                        flags,
                        cursor: is_cursor,
                    }
                } else {
                    TermCell { c: ' ', cursor: is_cursor, ..Default::default() }
                }
            } else {
                TermCell { c: ' ', cursor: is_cursor, ..Default::default() }
            };
            if !force && prev[idx] == cur {
                continue;
            }
            prev[idx] = cur;
            queue!(out, MoveTo(col as u16, row as u16))?;
            queue!(out, SetForegroundColor(cur.fg), SetBackgroundColor(cur.bg))?;
            if cur.flags & 1 != 0 {
                queue!(out, SetAttribute(Attribute::Bold))?;
            }
            if cur.flags & 2 != 0 {
                queue!(out, SetAttribute(Attribute::Dim))?;
            }
            if cur.flags & 4 != 0 {
                queue!(out, SetAttribute(Attribute::Italic))?;
            }
            if cur.flags & 8 != 0 {
                queue!(out, SetAttribute(Attribute::Underlined))?;
            }
            write!(out, "{}", cur.c)?;
            queue!(out, SetAttribute(Attribute::Reset), ResetColor)?;
        }
    }
    Ok(())
}

pub fn render_border_frame<W: Write>(out: &mut W, x: u16, w: usize, h: usize) -> Result<()> {
    queue!(out, SetForegroundColor(Color::Rgb { r: 60, g: 60, b: 60 }))?;
    queue!(out, MoveTo(x, 0))?;
    write!(out, "╭{}╮", "─".repeat(w))?;
    for y in 1..h - 1 {
        queue!(out, MoveTo(x, y as u16))?;
        write!(out, "│")?;
        queue!(out, MoveTo(x + w as u16 + 1, y as u16))?;
        write!(out, "│")?;
    }
    queue!(out, ResetColor)?;
    Ok(())
}

pub fn render_border_footer<W: Write>(
    out: &mut W,
    x: u16,
    w: usize,
    h: usize,
    generation: usize,
) -> Result<()> {
    queue!(out, MoveTo(x, h as u16 - 1))?;
    let gen_str = format!(" {generation} ");
    let dashes = w.saturating_sub(gen_str.len());
    queue!(out, SetForegroundColor(Color::Rgb { r: 60, g: 60, b: 60 }))?;
    write!(out, "╰{}", "─".repeat(dashes))?;
    queue!(out, SetForegroundColor(Color::Rgb { r: 100, g: 100, b: 100 }))?;
    write!(out, "{gen_str}")?;
    queue!(out, SetForegroundColor(Color::Rgb { r: 60, g: 60, b: 60 }))?;
    write!(out, "╯")?;
    queue!(out, ResetColor)?;
    Ok(())
}

pub fn render_life<W: Write>(
    out: &mut W,
    life: &Life,
    prev: &mut [(char, u8)],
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
                SetForegroundColor(if cur.1 > 0 { life_color(cur.1) } else { Color::Reset })
            )?;
            write!(out, "{}", cur.0)?;
        }
    }
    Ok(())
}

pub fn render_status<W: Write>(out: &mut W, x: u16, y: u16, w: usize, cmd: &str) -> Result<()> {
    queue!(out, SetForegroundColor(Color::Rgb { r: 100, g: 100, b: 100 }))?;
    queue!(out, MoveTo(x, y))?;
    let mut cmd_display: String = cmd.chars().take(w).collect();
    cmd_display.push_str("  ");
    write!(out, "{cmd_display:>w$}", w = w + 2)?;
    queue!(out, ResetColor)?;
    Ok(())
}
