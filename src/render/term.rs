use std::io::{Result, Write};

use alacritty_terminal::{
    event::EventListener,
    grid::{Dimensions, Row},
    index::{Column, Line},
    term::{
        Term,
        cell::{Cell, Flags},
        color::Colors,
    },
};
use crossterm::{
    cursor::MoveTo,
    queue,
    style::{Attribute, ResetColor, SetAttribute, SetBackgroundColor, SetForegroundColor},
};

use super::{
    RenderMode, RenderStrategy,
    cell::{CellFlags, CellStyle, TermCell},
};
use crate::{color::vte_to_crossterm, layout::Size};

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
            let cur = build_cell(line, col, grid.columns(), colors);
            let idx = row * size.w + col;
            let prev_cell = &mut prev[idx];

            let is_spacer = cur.style.flags.contains(CellFlags::WIDE_CHAR_SPACER);
            let was_spacer = prev_cell.style.flags.contains(CellFlags::WIDE_CHAR_SPACER);

            if is_spacer {
                // Current cell is a spacer: update prev but don't render
                // (the wide char to the left handles this cell)
                *prev_cell = cur;
                continue;
            }

            // Force redraw if this was an orphaned spacer (wide char disappeared)
            let orphaned = was_spacer;
            if !orphaned && !mode.should_render(prev_cell, &cur) {
                continue;
            }

            *prev_cell = cur;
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
) -> TermCell {
    let Some(line) = line else { return TermCell::default() };
    if col >= max_cols {
        return TermCell::default();
    };

    let cell = &line[Column(col)];
    if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
        return TermCell {
            ch: ' ',
            style: CellStyle {
                flags: CellFlags::WIDE_CHAR_SPACER,
                ..CellStyle::default()
            },
        };
    }

    let (fg, bg) = {
        let fg = vte_to_crossterm(cell.fg, colors);
        let bg = vte_to_crossterm(cell.bg, colors);
        if cell.flags.contains(Flags::INVERSE) { (bg, fg) } else { (fg, bg) }
    };

    TermCell {
        ch: if cell.c == '\0' { ' ' } else { cell.c },
        style: CellStyle { fg, bg, flags: cell.flags.into() },
    }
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
