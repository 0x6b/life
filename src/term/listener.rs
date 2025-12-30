use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicI32, Ordering},
};

use alacritty_terminal::{
    event::{Event, EventListener},
    event_loop::EventLoopSender,
    vte::ansi::{NamedColor, Rgb},
};

use super::channel::PtyChannel;
use crate::color::{ColorDefaults, xterm_color};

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
                self.channel.send(formatter(rgb).into_bytes());
            }
            Event::PtyWrite(s) => {
                self.channel.send(s.into_bytes());
            }
            _ => {}
        }
    }
}
