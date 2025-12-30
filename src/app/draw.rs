use std::io::{Result, Write};

use crossterm::{
    cursor::{Hide, MoveTo, SetCursorStyle, Show},
    queue,
};

use super::{App, state::DirtyFlags};
use crate::render::{
    palette_changed, render_border_footer, render_border_frame, render_life, render_status,
    render_term,
};

impl App {
    pub fn draw(&mut self, life_dirty: bool) -> Result<()> {
        let force = self.dirty.contains(DirtyFlags::REDRAW);
        let draw_term = force || self.dirty.contains(DirtyFlags::TERM);
        let draw_life = force || life_dirty;

        queue!(self.out, Hide)?;

        if draw_term {
            self.draw_term(force)?;
        }
        if draw_life {
            self.draw_life(force)?;
        }

        let cursor = self.term.lock().grid().cursor.point;
        queue!(
            self.out,
            MoveTo(cursor.column.0 as u16, cursor.line.0 as u16),
            SetCursorStyle::SteadyBar,
            Show
        )?;

        self.dirty.remove(DirtyFlags::REDRAW | DirtyFlags::TERM);
        self.out.flush()
    }

    fn draw_term(&mut self, force: bool) -> Result<()> {
        render_term(
            &mut self.out,
            &self.term.lock(),
            &mut self.term_prev,
            self.layout.term_w,
            self.layout.term_h,
            force,
        )
    }

    fn draw_life(&mut self, force: bool) -> Result<()> {
        if self.dirty.contains(DirtyFlags::BORDER) {
            render_border_frame(
                &mut self.out,
                self.layout.life_x(),
                self.layout.life_w,
                self.layout.box_h,
            )?;
            render_status(
                &mut self.out,
                self.layout.life_x(),
                self.layout.box_h as u16,
                self.layout.life_w,
                &self.cmd_name,
            )?;
            self.dirty.remove(DirtyFlags::BORDER);
        }

        render_border_footer(
            &mut self.out,
            self.layout.life_x(),
            self.layout.life_w,
            self.layout.box_h,
            self.life.generation,
        )?;

        render_life(
            &mut self.out,
            &self.life,
            &mut self.life_prev,
            self.layout.life_x(),
            self.layout.life_w,
            self.layout.life_h,
            force,
        )
    }

    pub fn check_palette(&mut self) {
        if palette_changed(&self.term.lock(), &mut self.palette_prev) {
            self.dirty |= DirtyFlags::REDRAW;
        }
    }
}
