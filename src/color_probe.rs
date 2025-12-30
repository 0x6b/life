use std::{
    io::{self, Read, Write, stdout},
    time::{Duration, Instant},
};

use alacritty_terminal::vte::ansi::Rgb;
use crossterm::terminal::{disable_raw_mode, enable_raw_mode};
use polling::{Event, Events, Poller};

use crate::color::ColorDefaults;

#[derive(Default)]
struct ProbeColors {
    fg: Option<Rgb>,
    bg: Option<Rgb>,
    cursor: Option<Rgb>,
}

impl ProbeColors {
    fn is_complete(&self) -> bool {
        self.fg.is_some() && self.bg.is_some() && self.cursor.is_some()
    }

    fn apply(&mut self, response: OscColorResponse) {
        match (response.kind, response.rgb) {
            (OscColorKind::Foreground, Some(rgb)) => {
                self.fg.get_or_insert(rgb);
            }
            (OscColorKind::Background, Some(rgb)) => {
                self.bg.get_or_insert(rgb);
            }
            (OscColorKind::Cursor, Some(rgb)) => {
                self.cursor.get_or_insert(rgb);
            }
            _ => {}
        }
    }

    fn into_defaults(self) -> ColorDefaults {
        let mut defaults = ColorDefaults::default();
        if let Some(fg) = self.fg {
            defaults.fg = fg;
        }
        if let Some(bg) = self.bg {
            defaults.bg = bg;
        }
        if let Some(cursor) = self.cursor {
            defaults.cursor = cursor;
        } else if let Some(fg) = self.fg {
            defaults.cursor = fg;
        }
        defaults
    }
}

enum OscColorKind {
    Foreground,
    Background,
    Cursor,
}

impl OscColorKind {
    fn from_code(code: u8) -> Option<Self> {
        match code {
            10 => Some(Self::Foreground),
            11 => Some(Self::Background),
            12 => Some(Self::Cursor),
            _ => None,
        }
    }
}

struct OscColorResponse {
    kind: OscColorKind,
    rgb: Option<Rgb>,
}

impl OscColorResponse {
    fn parse(content: &[u8]) -> Option<Self> {
        let text = std::str::from_utf8(content).ok()?;
        let (code, rest) = text.split_once(';')?;
        let code: u8 = code.parse().ok()?;
        let kind = OscColorKind::from_code(code)?;
        Some(Self { kind, rgb: ColorProbe::parse_osc_rgb(rest) })
    }
}

pub struct ProbeResult {
    pub defaults: ColorDefaults,
    pub buffered_input: Vec<u8>,
}

pub struct ColorProbe {
    colors: ProbeColors,
    buffer: Vec<u8>,
}

impl ColorProbe {
    const QUERY: &'static [u8] = b"\x1b]10;?\x07\x1b]11;?\x07\x1b]12;?\x07";
    const TIMEOUT: Duration = Duration::from_millis(200);
    const SLICE: Duration = Duration::from_millis(50);

    pub fn run() -> ProbeResult {
        let mut probe = Self { colors: ProbeColors::default(), buffer: Vec::new() };
        if enable_raw_mode().is_err() {
            return probe.finish();
        }
        struct RawModeGuard;
        impl Drop for RawModeGuard {
            fn drop(&mut self) {
                let _ = disable_raw_mode();
            }
        }
        let _guard = RawModeGuard;
        let mut out = stdout();
        let _ = out.write_all(Self::QUERY);
        let _ = out.flush();

        let stdin = io::stdin();
        let mut input = stdin.lock();
        let poller = match Poller::new() {
            Ok(poller) => poller,
            Err(_) => return probe.finish(),
        };
        let key = 1;
        if unsafe { poller.add(&stdin, Event::readable(key)) }.is_err() {
            return probe.finish();
        }
        let mut events = Events::new();
        let start = Instant::now();

        while start.elapsed() < Self::TIMEOUT && !probe.colors.is_complete() {
            let remaining = Self::TIMEOUT.saturating_sub(start.elapsed());
            let wait = remaining.min(Self::SLICE);
            let _ = poller.wait(&mut events, Some(wait));
            let readable = events.iter().any(|event| event.key == key && event.readable);
            events.clear();
            if !readable {
                continue;
            }
            let mut scratch = [0u8; 512];
            match input.read(&mut scratch) {
                Ok(0) => {}
                Ok(n) => {
                    probe.buffer.extend_from_slice(&scratch[..n]);
                    probe.extract_responses();
                }
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => {}
                Err(_) => {}
            }
            let _ = poller.modify(&stdin, Event::readable(key));
        }
        let _ = poller.delete(&stdin);
        probe.strip_incomplete_osc();
        probe.finish()
    }

    fn finish(self) -> ProbeResult {
        ProbeResult {
            defaults: self.colors.into_defaults(),
            buffered_input: self.buffer,
        }
    }

    fn parse_rgb_component(value: &str) -> Option<u8> {
        let len = value.len();
        if len == 0 || len > 4 {
            return None;
        }
        let max = match len {
            1 => 0xF,
            2 => 0xFF,
            3 => 0xFFF,
            4 => 0xFFFF,
            _ => return None,
        };
        let raw = u32::from_str_radix(value, 16).ok()?;
        let scaled = (raw * 255 + (max / 2)) / max;
        Some(scaled as u8)
    }

    fn parse_osc_rgb(content: &str) -> Option<Rgb> {
        let value = content.strip_prefix("rgb:")?;
        let mut parts = value.split('/');
        let r = Self::parse_rgb_component(parts.next()?)?;
        let g = Self::parse_rgb_component(parts.next()?)?;
        let b = Self::parse_rgb_component(parts.next()?)?;
        Some(Rgb { r, g, b })
    }

    fn extract_responses(&mut self) {
        let mut ranges = Vec::new();
        let mut i = 0;
        while i + 1 < self.buffer.len() {
            if self.buffer[i] == 0x1b && self.buffer[i + 1] == b']' {
                let mut j = i + 2;
                let mut end = None;
                let mut content_end = None;
                while j < self.buffer.len() {
                    if self.buffer[j] == 0x07 {
                        end = Some(j + 1);
                        content_end = Some(j);
                        break;
                    }
                    if self.buffer[j] == 0x1b
                        && j + 1 < self.buffer.len()
                        && self.buffer[j + 1] == b'\\'
                    {
                        end = Some(j + 2);
                        content_end = Some(j);
                        break;
                    }
                    j += 1;
                }
                let (end, content_end) = match (end, content_end) {
                    (Some(end), Some(content_end)) => (end, content_end),
                    _ => break,
                };
                let content = &self.buffer[i + 2..content_end];
                if let Some(response) = OscColorResponse::parse(content) {
                    self.colors.apply(response);
                    ranges.push(i..end);
                }
                i = end;
            } else {
                i += 1;
            }
        }
        if ranges.is_empty() {
            return;
        }
        let mut next = 0;
        let mut remaining = Vec::with_capacity(self.buffer.len());
        for range in ranges {
            if next < range.start {
                remaining.extend_from_slice(&self.buffer[next..range.start]);
            }
            next = range.end;
        }
        if next < self.buffer.len() {
            remaining.extend_from_slice(&self.buffer[next..]);
        }
        self.buffer = remaining;
    }

    fn strip_incomplete_osc(&mut self) {
        let mut i = 0;
        while i + 1 < self.buffer.len() {
            if self.buffer[i] == 0x1b && self.buffer[i + 1] == b']' {
                let mut j = i + 2;
                let mut complete = false;
                while j < self.buffer.len() {
                    if self.buffer[j] == 0x07
                        || (self.buffer[j] == 0x1b
                            && j + 1 < self.buffer.len()
                            && self.buffer[j + 1] == b'\\')
                    {
                        complete = true;
                        break;
                    }
                    j += 1;
                }
                if !complete {
                    self.buffer.truncate(i);
                    return;
                }
                i = j + 1;
            } else {
                i += 1;
            }
        }
    }
}
