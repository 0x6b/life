use std::sync::{
    Arc,
    atomic::{AtomicI32, AtomicU8, Ordering},
};

use alacritty_terminal::{
    event::{Event, EventListener},
    event_loop::EventLoopSender,
    vte::ansi::{NamedColor, Rgb},
};

use super::channel::PtyChannel;
use crate::color::{ColorDefaults, xterm_color};

struct TermFlags;

impl TermFlags {
    const EXITED: u8 = 0b01;
    const DIRTY: u8 = 0b10;
}

#[derive(Clone)]
pub struct TermListener {
    flags: Arc<AtomicU8>,
    pub exit_code: Arc<AtomicI32>,
    channel: PtyChannel,
    color_defaults: ColorDefaults,
}

impl TermListener {
    pub fn with_colors(color_defaults: ColorDefaults) -> Self {
        Self {
            flags: Arc::new(AtomicU8::new(0)),
            exit_code: Arc::new(AtomicI32::new(0)),
            channel: PtyChannel::new(),
            color_defaults,
        }
    }

    pub fn bind_channel(&self, tx: EventLoopSender) {
        self.channel.bind(tx);
    }

    pub fn exited(&self) -> bool {
        self.flags.load(Ordering::Relaxed) & TermFlags::EXITED != 0
    }

    pub fn take_dirty(&self) -> bool {
        self.flags.fetch_and(!TermFlags::DIRTY, Ordering::Relaxed) & TermFlags::DIRTY != 0
    }

    fn set_exited(&self) {
        self.flags.fetch_or(TermFlags::EXITED, Ordering::Relaxed);
    }

    fn set_dirty(&self) {
        self.flags.fetch_or(TermFlags::DIRTY, Ordering::Relaxed);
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
                self.set_dirty();
            }
            Event::Exit => self.set_exited(),
            Event::ChildExit(code) => {
                self.exit_code.store(code.code().unwrap(), Ordering::Relaxed);
                self.set_exited();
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
