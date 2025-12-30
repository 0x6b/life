use std::io::{Result, Write};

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

use super::{
    RenderMode, RenderStrategy,
    cell::{CellStyle, TermCell},
};
use crate::{color::vte_to_crossterm, layout::Size};

pub fn palette_changed<T: EventListener>(term: &Term<T>, prev: &mut [Option<Rgb>]) -> bool {
    let colors = term.colors();
    (0..COUNT).fold(false, |changed, i| {
        let cur = colors[i];
        if prev[i] != cur {
            prev[i] = cur;
            true
        } else {
            changed
        }
    })
}

pub fn render_term<W: Write, T: EventListener, S: RenderStrategy>(
    out: &mut W,
    term: &Term<T>,
    prev: &mut [TermCell],
    size: Size,
    mode: RenderMode<S>,
) -> Result<()> {
    let grid = term.grid();
    let colors = term.colors();

    for row in 0..size.h {
        let line = Line(row as i32);
        let line = if line.0 < grid.screen_lines() as i32 { Some(&grid[line]) } else { None };

        for col in 0..size.w {
            let Some(cur) = build_cell(line, col, grid.columns(), colors) else {
                continue;
            };
            let idx = row * size.w + col;
            if !mode.should_render(&prev[idx], &cur) {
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

    let (fg, bg) = {
        let fg = vte_to_crossterm(cell.fg, colors);
        let bg = vte_to_crossterm(cell.bg, colors);
        if cell.flags.contains(Flags::INVERSE) { (bg, fg) } else { (fg, bg) }
    };

    Some(TermCell {
        ch: if cell.c == '\0' { ' ' } else { cell.c },
        style: CellStyle { fg, bg, flags: cell.flags.into() },
    })
}

fn render_cell<W: Write>(out: &mut W, cell: TermCell, x: u16, y: u16) -> Result<()> {
    queue!(out, MoveTo(x, y))?;
    queue!(out, SetForegroundColor(cell.style.fg), SetBackgroundColor(cell.style.bg))?;
    for attr in cell.style.flags.attributes() {
        queue!(out, SetAttribute(attr))?;
    }
    write!(out, "{}", cell.ch)?;
    queue!(out, SetAttribute(Attribute::Reset), ResetColor)
}
