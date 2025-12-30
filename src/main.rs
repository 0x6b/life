mod args;
mod life;
mod render;
mod term;

use std::{
    collections::HashMap,
    env::current_dir,
    io::{self, Read, Result, Write, stdout},
    process::ExitCode,
    sync::atomic::Ordering,
    thread::spawn,
    time::{Duration, Instant},
};

use alacritty_terminal::{
    event::{EventListener, WindowSize},
    event_loop::{EventLoop, Msg},
    sync::FairMutex,
    term::{Config, Term, color::COUNT, test::TermSize},
    tty,
    tty::new,
    vte::ansi::Rgb,
};
use args::Args;
use crossterm::{
    cursor::{Hide, MoveTo, SetCursorStyle, Show},
    event::{Event as CtEvent, EventStream, KeyCode, KeyEventKind, KeyModifiers},
    execute, queue,
    terminal::{Clear, ClearType, disable_raw_mode, enable_raw_mode, size},
};
use futures::StreamExt;
use life::Life;
use polling::{Event, Events, Poller};
use render::{
    TermCell, render_border_footer, render_border_frame, render_life, render_status, render_term,
};
use term::{ColorDefaults, Listener, TermGuard};
use tokio::{
    select,
    time::sleep,
};

fn palette_changed<T: EventListener>(term: &Term<T>, prev: &mut [Option<Rgb>]) -> bool {
    let colors = term.colors();
    let mut changed = false;
    for i in 0..COUNT {
        let cur = colors[i];
        if prev[i] != cur {
            prev[i] = cur;
            changed = true;
        }
    }
    changed
}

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

struct ProbeResult {
    defaults: ColorDefaults,
    buffered_input: Vec<u8>,
}

struct ColorProbe {
    colors: ProbeColors,
    buffer: Vec<u8>,
}

impl ColorProbe {
    const QUERY: &'static [u8] = b"\x1b]10;?\x07\x1b]11;?\x07\x1b]12;?\x07";
    const TIMEOUT: Duration = Duration::from_millis(200);
    const SLICE: Duration = Duration::from_millis(50);

    fn run() -> ProbeResult {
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
        ProbeResult { defaults: self.colors.into_defaults(), buffered_input: self.buffer }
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
                    if self.buffer[j] == 0x1b && j + 1 < self.buffer.len()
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
                        || (self.buffer[j] == 0x1b && j + 1 < self.buffer.len()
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

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    match run().await {
        Ok(code) => ExitCode::from(code as u8),
        Err(_) => ExitCode::FAILURE,
    }
}

async fn run() -> Result<i32> {
    let args = Args::parse();
    let cmd_name = args.cmd.join(" ");
    let probe = ColorProbe::run();
    let extra_env = HashMap::from([("TERM".into(), "xterm-256color".into())]);
    let color_defaults = probe.defaults;
    let initial_input = probe.buffered_input;
    let (tw, th) = size()?;
    let (mut lw, mut rw, mut ph) =
        (tw as usize * 3 / 4, tw as usize - tw as usize * 3 / 4, th as usize);
    let (mut box_h, mut life_w, mut life_h) =
        (ph.saturating_sub(1), rw.saturating_sub(3), ph.saturating_sub(3));

    let mut life = Life::new(life_w * 2, life_h * 4);
    life.randomize();
    let mut life_prev: Box<[(char, u8)]> = vec![(' ', 0); life_w * life_h].into();
    let mut term_prev: Box<[TermCell]> = vec![TermCell::default(); lw * ph].into();
    let mut palette_prev: Box<[Option<Rgb>]> = vec![None; COUNT].into();

    let _guard = TermGuard::new()?;
    let mut out = stdout();

    let listener = Listener::with_colors(color_defaults);
    let term = std::sync::Arc::new(FairMutex::new(Term::new(
        Config::default(),
        &TermSize::new(lw, ph),
        listener.clone(),
    )));

    let shell = if args.cmd.len() == 1 && args.cmd[0].contains(' ') {
        tty::Shell::new("sh".into(), vec!["-c".into(), args.cmd[0].clone()])
    } else {
        tty::Shell::new(args.cmd[0].clone(), args.cmd[1..].to_vec())
    };
    let win = WindowSize {
        num_cols: lw as u16,
        num_lines: ph as u16,
        cell_width: 1,
        cell_height: 1,
    };
    let cfg = tty::Options {
        shell: Some(shell),
        working_directory: current_dir().ok(),
        drain_on_exit: false,
        env: extra_env,
    };
    let pty = new(&cfg, win, 0).map_err(|e| std::io::Error::other(e.to_string()))?;
    let el = EventLoop::new(term.clone(), listener.clone(), pty, false, false)
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    let tx = el.channel();
    listener.set_channel(tx.clone());
    spawn(move || el.spawn().join());
    if !initial_input.is_empty() {
        let _ = tx.send(Msg::Input(initial_input.into()));
    }

    let focused_delay = Duration::from_millis(args.delay);
    let unfocused_delay = Duration::from_millis(args.delay.saturating_mul(5));
    let mut events = EventStream::new();
    let mut redraw = true;
    let mut life_step = 0u8;
    let mut frame_dirty = true;
    let mut focused = true;

    loop {
        select! {
            _ = sleep(if focused { focused_delay } else { unfocused_delay }) => {
                if listener.exited.load(Ordering::Relaxed) { break; }
                let term_dirty = listener.term_dirty.swap(false, Ordering::Relaxed);
                let palette_dirty = {
                    let term = term.lock();
                    palette_changed(&term, &mut palette_prev)
                };
                let mut life_dirty = false;
                life_step = life_step.wrapping_add(1);
                if life_step.is_multiple_of(3) {
                    life_dirty = true;
                    if life.step() {
                        life.randomize();
                        redraw = true;
                    }
                }
                if palette_dirty {
                    redraw = true;
                }
                let draw_term = redraw || term_dirty;
                let draw_life = redraw || life_dirty;
                if draw_term || draw_life {
                    queue!(out, Hide)?;
                    if draw_term {
                        render_term(&mut out, &term.lock(), &mut term_prev, lw, ph, redraw)?;
                    }
                    if draw_life {
                        if frame_dirty {
                            render_border_frame(&mut out, lw as u16 + 1, life_w, box_h)?;
                            render_status(&mut out, lw as u16 + 1, box_h as u16, life_w, &cmd_name)?;
                            frame_dirty = false;
                        }
                        render_border_footer(&mut out, lw as u16 + 1, life_w, box_h, life.generation)?;
                        render_life(
                            &mut out,
                            &life,
                            &mut life_prev,
                            lw as u16 + 1,
                            life_w,
                            life_h,
                            redraw,
                        )?;
                    }
                    let cursor = term.lock().grid().cursor.point;
                    queue!(
                        out,
                        MoveTo(cursor.column.0 as u16, cursor.line.0 as u16),
                        SetCursorStyle::SteadyBar
                    )?;
                    queue!(out, Show)?;
                    redraw = false;
                    out.flush()?;
                }
            }
            ev = events.next() => {
                if let Some(Ok(ev)) = ev {
                    match ev {
                        CtEvent::Key(k) if k.kind == KeyEventKind::Press => {
                            let alt = k.modifiers.contains(KeyModifiers::ALT);
                            let with_alt = |mut bytes: Vec<u8>| {
                                if alt {
                                    let mut out = Vec::with_capacity(bytes.len() + 1);
                                    out.push(0x1b);
                                    out.append(&mut bytes);
                                    out
                                } else {
                                    bytes
                                }
                            };
                            let input: Option<Vec<u8>> = match k.code {
                                KeyCode::Char('q') if k.modifiers.contains(KeyModifiers::CONTROL) => return Ok(0),
                                KeyCode::F(5) => { life.randomize(); redraw = true; None }
                                KeyCode::Char(c) => {
                                    if k.modifiers.contains(KeyModifiers::CONTROL) {
                                        let ctrl = (c as u8).wrapping_sub(b'a').wrapping_add(1);
                                        Some(vec![ctrl])
                                    } else if c == '\n' || c == '\r' {
                                        Some(with_alt(vec![b'\r']))
                                    } else {
                                        let mut buf = [0u8; 4];
                                        Some(with_alt(c.encode_utf8(&mut buf).as_bytes().to_vec()))
                                    }
                                }
                                KeyCode::Enter => Some(with_alt(vec![b'\r'])),
                                KeyCode::Backspace => Some(with_alt(vec![0x7f])),
                                KeyCode::Tab => Some(with_alt(vec![b'\t'])),
                                KeyCode::BackTab => Some(with_alt(b"\x1b[Z".to_vec())),
                                KeyCode::Esc => Some(vec![0x1b]),
                                KeyCode::Up => Some(b"\x1b[A".to_vec()),
                                KeyCode::Down => Some(b"\x1b[B".to_vec()),
                                KeyCode::Right => Some(b"\x1b[C".to_vec()),
                                KeyCode::Left => Some(b"\x1b[D".to_vec()),
                                KeyCode::Home => Some(b"\x1b[H".to_vec()),
                                KeyCode::End => Some(b"\x1b[F".to_vec()),
                                KeyCode::Delete => Some(b"\x1b[3~".to_vec()),
                                _ => None,
                            };
                            if let Some(bytes) = input {
                                let _ = tx.send(Msg::Input(bytes.into()));
                            }
                        }
                        CtEvent::Resize(w, h) => {
                            lw = w as usize * 3 / 4;
                            rw = w as usize - lw;
                            ph = h as usize;
                            box_h = ph.saturating_sub(1);
                            life_w = rw.saturating_sub(3);
                            life_h = ph.saturating_sub(3);
                            let win = WindowSize { num_cols: lw as u16, num_lines: ph as u16, cell_width: 1, cell_height: 1 };
                            let _ = tx.send(Msg::Resize(win));
                            term.lock().resize(TermSize::new(lw, ph));
                            life = Life::new(life_w * 2, life_h * 4);
                            life.randomize();
                            life_prev = vec![(' ', 0); life_w * life_h].into();
                            term_prev = vec![TermCell::default(); lw * ph].into();
                            execute!(out, Clear(ClearType::All))?;
                            redraw = true;
                            frame_dirty = true;
                        }
                        CtEvent::FocusGained => {
                            focused = true;
                            redraw = true;
                        }
                        CtEvent::FocusLost => {
                            focused = false;
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    Ok(listener.exit_code.load(Ordering::Relaxed))
}
