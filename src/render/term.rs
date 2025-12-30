use std::{io::{Result, Write}, mem::swap};

use alacritty_terminal::{
    event::EventListener,
    grid::{Dimensions, Row},
    index::{Column, Line},
    term::{
        Term,
        cell::{Cell, Flags},
        color::{COUNT, Colors},
    },
    vte::ansi::Rgb,
};
use crossterm::{
    cursor::MoveTo,
    queue,
    style::{Attribute, Color, ResetColor, SetAttribute, SetBackgroundColor, SetForegroundColor},
};

use crate::color::vte_to_crossterm;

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

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct TermCell {
    pub c: char,
    pub fg: Color,
    pub bg: Color,
    pub flags: u8,
}

impl Default for TermCell {
    fn default() -> Self {
        Self { c: ' ', fg: Color::Reset, bg: Color::Reset, flags: 0 }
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
    let colors = term.colors();
    for row in 0..h {
        let line_idx = Line(row as i32);
        let line =
            if line_idx.0 < grid.screen_lines() as i32 { Some(&grid[line_idx]) } else { None };
        for col in 0..w {
            let idx = row * w + col;
            let cur = if let Some(line) = line {
                if col < grid.columns() {
                    let cell = &line[Column(col)];
                    if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                        continue;
                    }
                    let mut fg = vte_to_crossterm(cell.fg, colors);
                    let mut bg = vte_to_crossterm(cell.bg, colors);
                    if cell.flags.contains(Flags::INVERSE) {
                        swap(&mut fg, &mut bg);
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
                    }
                } else {
                    TermCell { c: ' ', ..Default::default() }
                }
            } else {
                TermCell { c: ' ', ..Default::default() }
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
