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
use crossterm::{
    cursor::MoveTo,
    queue,
    style::{Attribute, ResetColor, SetAttribute, SetBackgroundColor, SetForegroundColor},
};

use super::cell::{CellFlags, CellStyle, TermCell};
use crate::color::vte_to_crossterm;

pub fn palette_changed<T: EventListener>(term: &Term<T>, prev: &mut [Option<Rgb>]) -> bool {
    term.colors()
        .iter()
        .zip(prev.iter_mut())
        .fold(false, |changed, (cur, prev_slot)| {
            if *prev_slot != *cur {
                *prev_slot = *cur;
                true
            } else {
                changed
            }
        })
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
        let line = Line(row as i32);
        let line = if line.0 < grid.screen_lines() as i32 { Some(&grid[line]) } else { None };

        for col in 0..w {
            let cur = build_cell(line, col, grid.columns(), colors);
            let idx = row * w + col;

            if cur.is_none() {
                continue;
            }
            let cur = cur.unwrap();
            if !force && prev[idx] == cur {
                continue;
            }

            prev[idx] = cur;
            render_cell(out, cur, col as u16, row as u16)?;
        }
    }
    Ok(())
}

fn build_cell(
    line: Option<&Row<Cell>>,
    col: usize,
    max_cols: usize,
    colors: &Colors,
) -> Option<TermCell> {
    let Some(line) = line else { return Some(TermCell::default()) };
    if col >= max_cols {
        return Some(TermCell::default());
    };

    let cell = &line[Column(col)];
    if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
        return None;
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

    Some(TermCell {
        ch: if cell.c == '\0' { ' ' } else { cell.c },
        style: CellStyle { fg, bg, flags },
    })
}

fn render_cell<W: Write>(out: &mut W, cell: TermCell, x: u16, y: u16) -> Result<()> {
    queue!(out, MoveTo(x, y))?;
    queue!(out, SetForegroundColor(cell.style.fg), SetBackgroundColor(cell.style.bg))?;
    if cell.style.flags.contains(CellFlags::BOLD) {
        queue!(out, SetAttribute(Attribute::Bold))?;
    }
    if cell.style.flags.contains(CellFlags::DIM) {
        queue!(out, SetAttribute(Attribute::Dim))?;
    }
    if cell.style.flags.contains(CellFlags::ITALIC) {
        queue!(out, SetAttribute(Attribute::Italic))?;
    }
    if cell.style.flags.contains(CellFlags::UNDERLINE) {
        queue!(out, SetAttribute(Attribute::Underlined))?;
    }
    write!(out, "{}", cell.ch)?;
    queue!(out, SetAttribute(Attribute::Reset), ResetColor)
}
