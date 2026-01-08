use std::io::{Result, Write};

use crossterm::{
    cursor::MoveTo,
    queue,
    style::{Color, Color::Rgb, ResetColor, SetForegroundColor},
};

use super::{RenderMode, RenderStrategy};
use crate::{
    layout::Size,
    life::{BrailleCell, Generation, Life},
};

impl BrailleCell {
    fn color(self) -> Color {
        if self.is_empty() {
            return Color::Reset;
        }
        let v = match self.age {
            1 => 255,
            2 => 220,
            3 => 190,
            4 => 160,
            5..=10 => 130,
            11..=20 => 100,
            21..=50 => 70,
            _ => 50,
        };
        Rgb { r: v, g: v, b: v }
    }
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
    generation: Generation,
) -> Result<()> {
    queue!(out, MoveTo(x, h as u16 - 1))?;
    let gen_str = format!(" {} ", generation.0);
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

pub fn render_life<W: Write, S: RenderStrategy>(
    out: &mut W,
    life: &Life,
    prev: &mut [BrailleCell],
    x: u16,
    size: Size,
    mode: RenderMode<S>,
) -> Result<()> {
    for ty in 0..size.h {
        let row = &mut prev[ty * size.w..][..size.w];
        for (tx, p) in row.iter_mut().enumerate() {
            let cur = life.braille(tx, ty);
            if !mode.should_render(p, &cur) {
                continue;
            }
            *p = cur;
            queue!(out, MoveTo(x + tx as u16 + 1, ty as u16 + 1), SetForegroundColor(cur.color()))?;
            write!(out, "{}", cur.ch)?;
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
