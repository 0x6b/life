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
    vte::ansi::{NamedColor, Rgb},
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

use crate::color::{ColorDefaults, xterm_color};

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
pub struct PtyChannel(Arc<Mutex<Option<EventLoopSender>>>);

impl PtyChannel {
    fn new() -> Self {
        Self(Arc::new(Mutex::new(None)))
    }

    pub fn bind(&self, tx: EventLoopSender) {
        *self.0.lock().unwrap() = Some(tx);
    }

    fn send(&self, bytes: Vec<u8>) {
        if let Some(tx) = self.0.lock().unwrap().as_ref() {
            let _ = tx.send(Msg::Input(bytes.into()));
        }
    }
}

#[derive(Clone)]
pub struct TermListener {
    pub exited: Arc<AtomicBool>,
    pub exit_code: Arc<AtomicI32>,
    pub term_dirty: Arc<AtomicBool>,
    channel: PtyChannel,
    color_defaults: ColorDefaults,
}

impl TermListener {
    pub fn with_colors(color_defaults: ColorDefaults) -> Self {
        Self {
            exited: Arc::new(AtomicBool::new(false)),
            exit_code: Arc::new(AtomicI32::new(0)),
            term_dirty: Arc::new(AtomicBool::new(false)),
            channel: PtyChannel::new(),
            color_defaults,
        }
    }

    pub fn bind_channel(&self, tx: EventLoopSender) {
        self.channel.bind(tx);
    }

    fn color_request_rgb(&self, index: usize) -> Rgb {
        match index {
            0..=255 => xterm_color(index as u8),
            idx if idx == NamedColor::Foreground as usize => self.color_defaults.fg,
            idx if idx == NamedColor::Background as usize => self.color_defaults.bg,
            idx if idx == NamedColor::Cursor as usize => self.color_defaults.cursor,
            idx if idx == NamedColor::BrightForeground as usize => self.color_defaults.fg,
            idx if idx == NamedColor::DimForeground as usize => self.color_defaults.fg,
            _ => self.color_defaults.fg,
        }
    }
}

impl EventListener for TermListener {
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
            Event::ColorRequest(index, formatter) => {
                let rgb = self.color_request_rgb(index);
                let response = formatter(rgb);
                self.channel.send(response.into_bytes());
            }
            Event::PtyWrite(s) => {
                self.channel.send(s.into_bytes());
            }
            _ => {}
        }
    }
}
