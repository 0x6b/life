use std::{
    io::{self, Read, Write, stdout},
    time::{Duration, Instant},
};

use alacritty_terminal::vte::ansi::Rgb;
use crossterm::terminal::{disable_raw_mode, enable_raw_mode};
use polling::{Event, Events, Poller};

use super::{
    ColorDefaults,
    osc::{OscColorKind, OscColorResponse},
};

struct ProbeFlags;

impl ProbeFlags {
    const FG: u8 = 0b001;
    const BG: u8 = 0b010;
    const CURSOR: u8 = 0b100;
    const ALL: u8 = Self::FG | Self::BG | Self::CURSOR;
}

#[derive(Default)]
pub(super) struct ProbeColors {
    received: u8,
    fg: Rgb,
    bg: Rgb,
    cursor: Rgb,
}

impl ProbeColors {
    fn is_complete(&self) -> bool {
        self.received == ProbeFlags::ALL
    }

    pub(super) fn apply(&mut self, response: &OscColorResponse) {
        let Some(rgb) = response.rgb else { return };
        let flag = match response.kind {
            OscColorKind::Foreground => ProbeFlags::FG,
            OscColorKind::Background => ProbeFlags::BG,
            OscColorKind::Cursor => ProbeFlags::CURSOR,
        };
        if self.received & flag == 0 {
            self.received |= flag;
            match response.kind {
                OscColorKind::Foreground => self.fg = rgb,
                OscColorKind::Background => self.bg = rgb,
                OscColorKind::Cursor => self.cursor = rgb,
            }
        }
    }

    pub(super) fn into_defaults(self) -> ColorDefaults {
        let mut d = ColorDefaults::default();
        if self.received & ProbeFlags::FG != 0 {
            d.fg = self.fg;
        }
        if self.received & ProbeFlags::BG != 0 {
            d.bg = self.bg;
        }
        if self.received & ProbeFlags::CURSOR != 0 {
            d.cursor = self.cursor;
        } else if self.received & ProbeFlags::FG != 0 {
            d.cursor = self.fg;
        }
        d
    }
}

pub struct ProbeResult {
    pub defaults: ColorDefaults,
    pub buffered_input: Vec<u8>,
}

pub struct ColorProbe {
    pub(super) colors: ProbeColors,
    pub(super) buffer: Vec<u8>,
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
        let _guard = RawModeGuard;
        probe.query_and_collect();
        probe.strip_incomplete_osc();
        probe.finish()
    }

    fn query_and_collect(&mut self) {
        let mut out = stdout();
        let _ = out.write_all(Self::QUERY);
        let _ = out.flush();

        let stdin = io::stdin();
        let mut input = stdin.lock();
        let Ok(poller) = Poller::new() else { return };
        if unsafe { poller.add(&stdin, Event::readable(1)) }.is_err() {
            return;
        }

        let mut events = Events::new();
        let start = Instant::now();

        while start.elapsed() < Self::TIMEOUT && !self.colors.is_complete() {
            let wait = Self::TIMEOUT.saturating_sub(start.elapsed()).min(Self::SLICE);
            let _ = poller.wait(&mut events, Some(wait));
            if events.iter().any(|e| e.key == 1 && e.readable) {
                self.read_input(&mut input);
            }
            events.clear();
            let _ = poller.modify(&stdin, Event::readable(1));
        }
        let _ = poller.delete(&stdin);
    }

    fn read_input(&mut self, input: &mut impl Read) {
        let mut scratch = [0u8; 512];
        match input.read(&mut scratch) {
            Ok(n) if n > 0 => {
                self.buffer.extend_from_slice(&scratch[..n]);
                self.extract_responses();
            }
            _ => {}
        }
    }
}

struct RawModeGuard;
impl Drop for RawModeGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
    }
}
