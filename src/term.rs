use std::{
    io::{Result, stdout},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicI32, Ordering},
    },
};

use alacritty_terminal::event::{Event, EventListener};
use crossterm::{
    cursor::{Hide, Show},
    execute,
    terminal::{
        Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode,
        enable_raw_mode,
    },
};

pub struct TermGuard;

impl TermGuard {
    pub fn new() -> Result<Self> {
        execute!(stdout(), EnterAlternateScreen, Hide, Clear(ClearType::All))?;
        enable_raw_mode()?;
        Ok(Self)
    }
}

impl Drop for TermGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(stdout(), Show, LeaveAlternateScreen);
    }
}

#[derive(Clone)]
pub struct Listener {
    pub exited: Arc<AtomicBool>,
    pub exit_code: Arc<AtomicI32>,
}

impl Listener {
    pub fn new() -> Self {
        Self {
            exited: Arc::new(AtomicBool::new(false)),
            exit_code: Arc::new(AtomicI32::new(0)),
        }
    }
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        match event {
            Event::Exit => self.exited.store(true, Ordering::Relaxed),
            Event::ChildExit(code) => {
                self.exit_code.store(code, Ordering::Relaxed);
                self.exited.store(true, Ordering::Relaxed);
            }
            _ => {}
        }
    }
}
