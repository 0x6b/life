use std::{
    env,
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

#[derive(Clone, Copy)]
pub struct ColorDefaults {
    pub fg: Rgb,
    pub bg: Rgb,
    pub cursor: Rgb,
}

impl ColorDefaults {
    pub fn from_env() -> Self {
        let (mut fg, mut bg) = parse_colorfgbg()
            .unwrap_or((Rgb { r: 255, g: 255, b: 255 }, Rgb { r: 0, g: 0, b: 0 }));
        if let Some(color) = parse_env_hex("LIFE_FG") {
            fg = color;
        }
        if let Some(color) = parse_env_hex("LIFE_BG") {
            bg = color;
        }
        let cursor = parse_env_hex("LIFE_CURSOR").unwrap_or(fg);
        Self { fg, bg, cursor }
    }
}

fn parse_env_hex(name: &str) -> Option<Rgb> {
    env::var(name).ok().as_deref().and_then(parse_hex_color)
}

fn parse_hex_color(value: &str) -> Option<Rgb> {
    let hex = value.trim().trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(Rgb { r, g, b })
}

fn parse_colorfgbg() -> Option<(Rgb, Rgb)> {
    let value = env::var("COLORFGBG").ok()?;
    let mut parts = value.split(';').filter_map(|part| part.parse::<u8>().ok());
    let fg = parts.next()?;
    let bg = parts.next()?;
    Some((xterm_color(fg), xterm_color(bg)))
}

fn xterm_color(index: u8) -> Rgb {
    const ANSI16: [Rgb; 16] = [
        Rgb { r: 0, g: 0, b: 0 },
        Rgb { r: 205, g: 0, b: 0 },
        Rgb { r: 0, g: 205, b: 0 },
        Rgb { r: 205, g: 205, b: 0 },
        Rgb { r: 0, g: 0, b: 238 },
        Rgb { r: 205, g: 0, b: 205 },
        Rgb { r: 0, g: 205, b: 205 },
        Rgb { r: 229, g: 229, b: 229 },
        Rgb { r: 127, g: 127, b: 127 },
        Rgb { r: 255, g: 0, b: 0 },
        Rgb { r: 0, g: 255, b: 0 },
        Rgb { r: 255, g: 255, b: 0 },
        Rgb { r: 92, g: 92, b: 255 },
        Rgb { r: 255, g: 0, b: 255 },
        Rgb { r: 0, g: 255, b: 255 },
        Rgb { r: 255, g: 255, b: 255 },
    ];

    match index {
        0..=15 => ANSI16[index as usize],
        16..=231 => {
            let i = index - 16;
            let r = i / 36;
            let g = (i % 36) / 6;
            let b = i % 6;
            let steps = [0, 95, 135, 175, 215, 255];
            Rgb {
                r: steps[r as usize],
                g: steps[g as usize],
                b: steps[b as usize],
            }
        }
        232..=255 => {
            let shade = 8 + (index - 232) * 10;
            Rgb { r: shade, g: shade, b: shade }
        }
    }
}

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
    color_defaults: ColorDefaults,
}

impl Listener {
    pub fn new() -> Self {
        Self::with_colors(ColorDefaults::from_env())
    }

    pub fn with_colors(color_defaults: ColorDefaults) -> Self {
        Self {
            exited: Arc::new(AtomicBool::new(false)),
            exit_code: Arc::new(AtomicI32::new(0)),
            term_dirty: Arc::new(AtomicBool::new(false)),
            pty_tx: Arc::new(std::sync::Mutex::new(None)),
            color_defaults,
        }
    }

    pub fn set_channel(&self, tx: EventLoopSender) {
        *self.pty_tx.lock().unwrap() = Some(tx);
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
            Event::ColorRequest(index, formatter) => {
                if let Some(tx) = self.pty_tx.lock().unwrap().as_ref() {
                    let rgb = self.color_request_rgb(index);
                    let response = formatter(rgb);
                    let _ = tx.send(Msg::Input(response.into_bytes().into()));
                }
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
