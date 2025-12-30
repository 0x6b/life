use std::{
    io::{Result, stdout},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicI32, Ordering},
    },
};

use alacritty_terminal::{
    event::{Event, EventListener},
    event_loop::{EventLoopSender, Msg},
};
use crossterm::{
    cursor::Show,
    event::{DisableFocusChange, EnableFocusChange},
    execute,
    terminal::{
        Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode,
        enable_raw_mode,
    },
};

pub struct TermGuard;

impl TermGuard {
    pub fn new() -> Result<Self> {
        execute!(stdout(), EnterAlternateScreen, Clear(ClearType::All), EnableFocusChange)?;
        enable_raw_mode()?;
        Ok(Self)
    }
}

impl Drop for TermGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(stdout(), Show, LeaveAlternateScreen, DisableFocusChange);
    }
}

#[derive(Clone)]
pub struct Listener {
    pub exited: Arc<AtomicBool>,
    pub exit_code: Arc<AtomicI32>,
    pub term_dirty: Arc<AtomicBool>,
    pub pty_tx: Arc<Mutex<Option<EventLoopSender>>>,
}

impl Listener {
    pub fn new() -> Self {
        Self {
            exited: Arc::new(AtomicBool::new(false)),
            exit_code: Arc::new(AtomicI32::new(0)),
            term_dirty: Arc::new(AtomicBool::new(false)),
            pty_tx: Arc::new(std::sync::Mutex::new(None)),
        }
    }

    pub fn set_channel(&self, tx: EventLoopSender) {
        *self.pty_tx.lock().unwrap() = Some(tx);
    }
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        match event {
            Event::Wakeup | Event::MouseCursorDirty | Event::CursorBlinkingChange => {
                self.term_dirty.store(true, Ordering::Relaxed);
            }
            Event::Exit => self.exited.store(true, Ordering::Relaxed),
            Event::ChildExit(code) => {
                self.exit_code.store(code, Ordering::Relaxed);
                self.exited.store(true, Ordering::Relaxed);
            }
            Event::PtyWrite(s) => {
                if let Some(tx) = self.pty_tx.lock().unwrap().as_ref() {
                    let _ = tx.send(Msg::Input(s.into_bytes().into()));
                }
            }
            _ => {}
        }
    }
}
