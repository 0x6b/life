use std::io::{Result, Write};

use crossterm::{
    cursor::{Hide, MoveTo, SetCursorStyle, Show},
    queue,
};

use super::App;
use crate::render::{
    DynRenderMode, RenderMode, RenderStrategy, Renderer, palette_changed, render_border_footer,
    render_border_frame, render_life, render_status, render_term,
};

impl App {
    pub fn draw(&mut self, life_dirty: bool) -> Result<()> {
        let plan = self.dirty.plan(life_dirty);
        let mode = if plan.force { DynRenderMode::Force } else { DynRenderMode::Normal };

        queue!(self.out, Hide)?;

        if plan.term {
            mode.apply(TermRenderer { app: self })?;
        }
        if plan.life {
            mode.apply(LifeRenderer { app: self, draw_border: plan.border })?;
        }

        let cursor = self.term.lock().grid().cursor.point;
        queue!(
            self.out,
            MoveTo(cursor.column.0 as u16, cursor.line.0 as u16),
            SetCursorStyle::SteadyBar,
            Show
        )?;

        self.dirty.clear_frame();
        self.out.flush()
    }

    pub fn check_palette(&mut self) {
        if palette_changed(&self.term.lock(), &mut self.palette_prev) {
            self.dirty |= super::state::DirtyFlags::REDRAW;
        }
    }
}

struct TermRenderer<'a> {
    app: &'a mut App,
}

impl Renderer<Result<()>> for TermRenderer<'_> {
    fn render<S: RenderStrategy>(self, mode: RenderMode<S>) -> Result<()> {
        render_term(
            &mut self.app.out,
            &self.app.term.lock(),
            &mut self.app.term_prev,
            self.app.layout.term_w,
            self.app.layout.term_h,
            mode,
        )
    }
}

struct LifeRenderer<'a> {
    app: &'a mut App,
    draw_border: bool,
}

impl Renderer<Result<()>> for LifeRenderer<'_> {
    fn render<S: RenderStrategy>(self, mode: RenderMode<S>) -> Result<()> {
        if self.draw_border {
            render_border_frame(
                &mut self.app.out,
                self.app.layout.life_x(),
                self.app.layout.life_w,
                self.app.layout.box_h,
            )?;
            render_status(
                &mut self.app.out,
                self.app.layout.life_x(),
                self.app.layout.box_h as u16,
                self.app.layout.life_w,
                &self.app.cmd_name,
            )?;
            self.app.dirty.remove(super::state::DirtyFlags::BORDER);
        }

        render_border_footer(
            &mut self.app.out,
            self.app.layout.life_x(),
            self.app.layout.life_w,
            self.app.layout.box_h,
            self.app.life.generation,
        )?;

        render_life(
            &mut self.app.out,
            &self.app.life,
            &mut self.app.life_prev,
            self.app.layout.life_x(),
            self.app.layout.life_w,
            self.app.layout.life_h,
            mode,
        )
    }
}
