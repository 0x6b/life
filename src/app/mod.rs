mod builder;
mod draw;
mod event;
pub mod state;

use std::{
    io::{Result, Stdout},
    sync::{Arc, atomic::Ordering},
};

use alacritty_terminal::{
    event_loop::EventLoopSender, sync::FairMutex, term::Term, vte::ansi::Rgb,
};
use crossterm::event::EventStream;
use futures::StreamExt;
use state::{DirtyFlags, Focus, FocusDelays, LifeStepper};
use tokio::{select, time::sleep};

use crate::{
    layout::Layout,
    life::{Life, StepOutcome},
    render::TermCell,
    term::{TermGuard, TermListener},
};

pub struct App {
    cmd_name: String,
    layout: Layout,
    out: Stdout,
    _guard: TermGuard,

    term: Arc<FairMutex<Term<TermListener>>>,
    listener: TermListener,
    tx: EventLoopSender,
    events: EventStream,

    life: Life,
    life_prev: Box<[(char, u8)]>,
    term_prev: Box<[TermCell]>,
    palette_prev: Box<[Option<Rgb>]>,

    life_stepper: LifeStepper,
    dirty: DirtyFlags,
    focus: Focus,
    delays: FocusDelays,
}

impl App {
    pub async fn run(mut self) -> Result<i32> {
        loop {
            select! {
                _ = sleep(self.focus.delay(&self.delays)) => {
                    if self.listener.exited.load(Ordering::Relaxed) {
                        break;
                    }
                    self.on_tick()?;
                }
                ev = self.events.next() => {
                    if let Some(Ok(ev)) = ev
                        && self.on_event(ev)? {
                            return Ok(0);
                        }
                }
            }
        }
        Ok(self.listener.exit_code.load(Ordering::Relaxed))
    }

    fn on_tick(&mut self) -> Result<()> {
        if self.listener.term_dirty.swap(false, Ordering::Relaxed) {
            self.dirty |= DirtyFlags::TERM;
        }
        self.check_palette();

        let mut life_dirty = false;
        if self.life_stepper.tick() {
            life_dirty = true;
            if matches!(self.life.step(), StepOutcome::Stale) {
                self.life.randomize();
                self.dirty |= DirtyFlags::REDRAW;
            }
        }

        if self.dirty.intersects(DirtyFlags::REDRAW | DirtyFlags::TERM) || life_dirty {
            self.draw(life_dirty)?;
        }
        Ok(())
    }
}
