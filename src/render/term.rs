use std::{
    io::{Result, Write},
    mem::swap,
};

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
use bitflags::bitflags;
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

bitflags! {
    #[derive(Clone, Copy, PartialEq, Eq, Default)]
    pub struct CellFlags: u8 {
        const BOLD      = 0b0001;
        const DIM       = 0b0010;
        const ITALIC    = 0b0100;
        const UNDERLINE = 0b1000;
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CellStyle {
    pub fg: Color,
    pub bg: Color,
    pub flags: CellFlags,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct TermCell {
    pub ch: char,
    pub style: CellStyle,
}

impl Default for TermCell {
    fn default() -> Self {
        Self { ch: ' ', style: CellStyle::default() }
    }
}

impl Default for CellStyle {
    fn default() -> Self {
        Self {
            fg: Color::Reset,
            bg: Color::Reset,
            flags: CellFlags::empty(),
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
                    let mut flags = CellFlags::empty();
                    if cell.flags.contains(Flags::BOLD) {
                        flags |= CellFlags::BOLD;
                    }
                    if cell.flags.contains(Flags::DIM) {
                        flags |= CellFlags::DIM;
                    }
                    if cell.flags.contains(Flags::ITALIC) {
                        flags |= CellFlags::ITALIC;
                    }
                    if cell.flags.contains(Flags::UNDERLINE) {
                        flags |= CellFlags::UNDERLINE;
                    }
                    TermCell {
                        ch: if cell.c == '\0' { ' ' } else { cell.c },
                        style: CellStyle { fg, bg, flags },
                    }
                } else {
                    TermCell::default()
                }
            } else {
                TermCell::default()
            };
            if !force && prev[idx] == cur {
                continue;
            }
            prev[idx] = cur;
            queue!(out, MoveTo(col as u16, row as u16))?;
            queue!(out, SetForegroundColor(cur.style.fg), SetBackgroundColor(cur.style.bg))?;
            if cur.style.flags.contains(CellFlags::BOLD) {
                queue!(out, SetAttribute(Attribute::Bold))?;
            }
            if cur.style.flags.contains(CellFlags::DIM) {
                queue!(out, SetAttribute(Attribute::Dim))?;
            }
            if cur.style.flags.contains(CellFlags::ITALIC) {
                queue!(out, SetAttribute(Attribute::Italic))?;
            }
            if cur.style.flags.contains(CellFlags::UNDERLINE) {
                queue!(out, SetAttribute(Attribute::Underlined))?;
            }
            write!(out, "{}", cur.ch)?;
            queue!(out, SetAttribute(Attribute::Reset), ResetColor)?;
        }
    }
    Ok(())
}
