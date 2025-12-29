use std::{
    collections::VecDeque,
    io::{BufRead, BufReader, Result, Write, stdout},
    mem::swap,
    process::exit,
};

use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{Event, EventStream, KeyCode, KeyEventKind},
    execute, queue,
    style::{Attribute, Color, ResetColor, SetAttribute, SetBackgroundColor, SetForegroundColor},
    terminal::{
        Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode,
        enable_raw_mode, size,
    },
};
use futures::StreamExt;
use portable_pty::{CommandBuilder, NativePtySystem, PtySize, PtySystem};
use rand::rng;
use tokio::{
    select,
    sync::mpsc::{UnboundedSender, unbounded_channel},
    time::{Duration, interval},
};
use unicode_width::UnicodeWidthChar;
use vte::{Params, Parser, Perform};

const DOTS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
const NEIGHBORS: [(isize, isize); 8] =
    [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];

#[derive(Clone, Copy, Default)]
struct Style {
    fg: Option<Color>,
    bg: Option<Color>,
    bold: bool,
    dim: bool,
    italic: bool,
    underline: bool,
}

#[derive(Clone)]
struct StyledChar {
    ch: char,
    style: Style,
}

#[derive(Clone)]
struct OutputLine {
    chars: Vec<StyledChar>,
}

impl OutputLine {
    fn new() -> Self {
        Self { chars: Vec::new() }
    }
}

struct AnsiParser {
    line: OutputLine,
    style: Style,
    is_stderr: bool,
}

impl AnsiParser {
    fn new(is_stderr: bool) -> Self {
        let style = if is_stderr {
            Style { fg: Some(Color::Red), ..Style::default() }
        } else {
            Style::default()
        };
        Self { line: OutputLine::new(), style, is_stderr }
    }

    fn parse(mut self, bytes: &[u8]) -> OutputLine {
        let mut parser = Parser::new();
        parser.advance(&mut self, bytes);
        self.line
    }
}

impl Perform for AnsiParser {
    fn print(&mut self, c: char) {
        self.line.chars.push(StyledChar { ch: c, style: self.style });
    }

    fn execute(&mut self, byte: u8) {
        if byte == b'\t' {
            for _ in 0..4 {
                self.line.chars.push(StyledChar { ch: ' ', style: self.style });
            }
        }
    }

    fn csi_dispatch(
        &mut self,
        params: &Params,
        _intermediates: &[u8],
        _ignore: bool,
        action: char,
    ) {
        if action != 'm' {
            return;
        }
        let mut iter = params.iter();
        while let Some(param) = iter.next() {
            match param {
                [0] => {
                    self.style = Style::default();
                    if self.is_stderr {
                        self.style.fg = Some(Color::Red);
                    }
                }
                [1] => self.style.bold = true,
                [2] => self.style.dim = true,
                [3] => self.style.italic = true,
                [4] => self.style.underline = true,
                [22] => {
                    self.style.bold = false;
                    self.style.dim = false;
                }
                [23] => self.style.italic = false,
                [24] => self.style.underline = false,
                [30..=37] => self.style.fg = Some(ansi_color(param[0] - 30)),
                [38, 5] => {
                    if let Some([n]) = iter.next() {
                        self.style.fg = Some(Color::AnsiValue(*n as u8));
                    }
                }
                [38, 2] => {
                    if let (Some([r]), Some([g]), Some([b])) =
                        (iter.next(), iter.next(), iter.next())
                    {
                        self.style.fg = Some(Color::Rgb { r: *r as u8, g: *g as u8, b: *b as u8 });
                    }
                }
                [39] => self.style.fg = None,
                [40..=47] => self.style.bg = Some(ansi_color(param[0] - 40)),
                [48, 5] => {
                    if let Some([n]) = iter.next() {
                        self.style.bg = Some(Color::AnsiValue(*n as u8));
                    }
                }
                [48, 2] => {
                    if let (Some([r]), Some([g]), Some([b])) =
                        (iter.next(), iter.next(), iter.next())
                    {
                        self.style.bg = Some(Color::Rgb { r: *r as u8, g: *g as u8, b: *b as u8 });
                    }
                }
                [49] => self.style.bg = None,
                [90..=97] => self.style.fg = Some(ansi_bright_color(param[0] - 90)),
                [100..=107] => self.style.bg = Some(ansi_bright_color(param[0] - 100)),
                _ => {}
            }
        }
    }

    fn hook(&mut self, _params: &Params, _intermediates: &[u8], _ignore: bool, _action: char) {}
    fn unhook(&mut self) {}
    fn osc_dispatch(&mut self, _params: &[&[u8]], _bell_terminated: bool) {}
    fn esc_dispatch(&mut self, _intermediates: &[u8], _ignore: bool, _byte: u8) {}
    fn put(&mut self, _byte: u8) {}
}

fn ansi_color(n: u16) -> Color {
    match n {
        0 => Color::Black,
        1 => Color::DarkRed,
        2 => Color::DarkGreen,
        3 => Color::DarkYellow,
        4 => Color::DarkBlue,
        5 => Color::DarkMagenta,
        6 => Color::DarkCyan,
        _ => Color::Grey,
    }
}

fn ansi_bright_color(n: u16) -> Color {
    match n {
        0 => Color::DarkGrey,
        1 => Color::Red,
        2 => Color::Green,
        3 => Color::Yellow,
        4 => Color::Blue,
        5 => Color::Magenta,
        6 => Color::Cyan,
        _ => Color::White,
    }
}

struct Life {
    w: usize,
    h: usize,
    cells: Box<[u8]>,
    buf: Box<[u8]>,
    alive: usize,
    threshold: f64,
}

impl Life {
    fn new(w: usize, h: usize, threshold: f64) -> Self {
        Self {
            w,
            h,
            cells: vec![0u8; w * h].into_boxed_slice(),
            buf: vec![0; w * h].into(),
            alive: 0,
            threshold,
        }
    }

    fn randomize(&mut self) {
        self.cells.fill(0);
        self.alive = 0;
        let mut r = rng();
        let target = (self.w * self.h) * 3 / 10;
        while self.alive < target {
            let idx = rand::Rng::random_range(&mut r, 0..self.cells.len());
            if self.cells[idx] == 0 {
                self.cells[idx] = 1;
                self.alive += 1;
            }
        }
    }

    fn resized(&self, w: usize, h: usize) -> Self {
        Self::new(w, h, self.threshold)
    }

    fn alive_ratio(&self) -> f64 {
        self.alive as f64 / self.cells.len() as f64
    }

    fn get(&self, x: usize, y: usize) -> u8 {
        self.cells.get(y * self.w + x).copied().unwrap_or(0)
    }

    fn braille_and_age(&self, tx: usize, ty: usize) -> (char, u8) {
        let (mut bits, mut max_age) = (0u32, 0u8);
        for i in 0..8 {
            let age = self.get(tx * 2 + i / 4, ty * 4 + i % 4);
            if age > 0 {
                bits += DOTS[i / 4][i % 4];
                max_age = max_age.max(age);
            }
        }
        (char::from_u32(0x2800 + bits).unwrap(), max_age)
    }

    fn step(&mut self) -> f64 {
        let (w, h) = (self.w, self.h);
        let mut alive = 0usize;
        self.buf.iter_mut().enumerate().for_each(|(i, cell)| {
            let (x, y) = (i % w, i / w);
            let mut n = 0u8;
            for &(dx, dy) in &NEIGHBORS {
                let (nx, ny) = (x.wrapping_add_signed(dx), y.wrapping_add_signed(dy));
                if nx < w && ny < h && self.cells[ny * w + nx] > 0 {
                    n += 1;
                }
            }
            *cell = if n == 3 || (n == 2 && self.cells[i] > 0) {
                alive += 1;
                self.cells[i].saturating_add(1)
            } else {
                0
            };
        });
        self.alive = alive;
        swap(&mut self.cells, &mut self.buf);
        self.alive_ratio()
    }
}

const fn life_color(age: u8) -> Color {
    let v = if age < 20 { 200 - age * 4 } else { 120 };
    Color::Rgb { r: v, g: v, b: v }
}

enum OutputMsg {
    Line(OutputLine),
    ProcessExited(i32),
}

struct Args {
    command: Vec<String>,
    threshold: f64,
    life_delay: u64,
}

impl Args {
    fn parse() -> Result<Self> {
        use lexopt::prelude::*;
        let mut threshold = 0.01;
        let mut life_delay = 100;
        let mut command = Vec::new();

        let mut p = lexopt::Parser::from_env();
        while let Some(arg) = p.next().unwrap() {
            match arg {
                Short('t') | Long("threshold") => threshold = p.value().unwrap().parse().unwrap(),
                Short('d') | Long("delay") => life_delay = p.value().unwrap().parse().unwrap(),
                Short('h') | Long("help") => {
                    println!("Usage: life [OPTIONS] -- <command> [args...]");
                    println!();
                    println!("Options:");
                    println!("  -t, --threshold <f64>  Reset threshold (default: 0.05)");
                    println!("  -d, --delay <ms>       Life update delay (default: 100)");
                    println!("  -h, --help             Show this help");
                    exit(0);
                }
                Value(v) => command.push(v.into_string().unwrap()),
                _ => {}
            }
        }

        if command.is_empty() {
            eprintln!("Error: No command specified");
            eprintln!("Usage: life [OPTIONS] -- <command> [args...]");
            exit(1);
        }

        Ok(Self { command, threshold, life_delay })
    }
}

fn render_output_panel<W: Write>(
    out: &mut W,
    lines: &VecDeque<OutputLine>,
    width: usize,
    height: usize,
) -> Result<()> {
    for row in 0..height {
        queue!(out, MoveTo(0, row as u16), ResetColor)?;
        let line = lines.get(lines.len().saturating_sub(height) + row);

        if let Some(line) = line {
            let mut col = 0;
            for sc in &line.chars {
                if col >= width {
                    break;
                }
                let char_width = sc.ch.width().unwrap_or(0);
                if col + char_width > width {
                    break;
                }

                if let Some(fg) = sc.style.fg {
                    queue!(out, SetForegroundColor(fg))?;
                } else {
                    queue!(out, SetForegroundColor(Color::Reset))?;
                }
                if let Some(bg) = sc.style.bg {
                    queue!(out, SetBackgroundColor(bg))?;
                } else {
                    queue!(out, SetBackgroundColor(Color::Reset))?;
                }
                if sc.style.bold {
                    queue!(out, SetAttribute(Attribute::Bold))?;
                }
                if sc.style.dim {
                    queue!(out, SetAttribute(Attribute::Dim))?;
                }
                if sc.style.italic {
                    queue!(out, SetAttribute(Attribute::Italic))?;
                }
                if sc.style.underline {
                    queue!(out, SetAttribute(Attribute::Underlined))?;
                }

                write!(out, "{}", sc.ch)?;
                queue!(out, SetAttribute(Attribute::Reset))?;
                col += char_width;
            }
            for _ in col..width {
                write!(out, " ")?;
            }
        } else {
            for _ in 0..width {
                write!(out, " ")?;
            }
        }
    }
    queue!(out, ResetColor)?;
    Ok(())
}

fn render_life_panel<W: Write>(
    out: &mut W,
    life: &Life,
    prev: &mut [(char, u8)],
    x_offset: u16,
    tw: usize,
    th: usize,
    force: bool,
) -> Result<()> {
    for ty in 0..th {
        for tx in 0..tw {
            let (ch, age) = life.braille_and_age(tx, ty);
            let idx = ty * tw + tx;
            if force || prev[idx] != (ch, age) {
                prev[idx] = (ch, age);
                queue!(out, MoveTo(x_offset + tx as u16, ty as u16))?;
                if age > 0 {
                    queue!(out, SetForegroundColor(life_color(age)))?;
                } else {
                    queue!(out, ResetColor)?;
                }
                write!(out, "{ch}")?;
            }
        }
    }
    Ok(())
}

fn spawn_pty_command(
    cmd: &[String],
    tx: UnboundedSender<OutputMsg>,
) -> std::result::Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let pty_system = NativePtySystem::default();
    let pair = pty_system.openpty(PtySize {
        rows: 24,
        cols: 80,
        pixel_width: 0,
        pixel_height: 0,
    })?;

    let mut command = if cmd.len() == 1 && cmd[0].contains(' ') {
        let mut c = CommandBuilder::new("sh");
        c.arg("-c");
        c.arg(&cmd[0]);
        c
    } else {
        let mut c = CommandBuilder::new(&cmd[0]);
        c.args(&cmd[1..]);
        c
    };
    command.env("TERM", "xterm-256color");
    if let Ok(cwd) = std::env::current_dir() {
        command.cwd(cwd);
    }

    let mut child = pair.slave.spawn_command(command)?;
    drop(pair.slave);

    let mut reader = pair.master.try_clone_reader()?;
    drop(pair.master);

    std::thread::spawn(move || {
        let mut buf_reader = BufReader::new(&mut reader);
        loop {
            let mut line = String::new();
            match buf_reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    let line = line.trim_end_matches(['\r', '\n']);
                    let parsed = AnsiParser::new(false).parse(line.as_bytes());
                    let _ = tx.send(OutputMsg::Line(parsed));
                }
                Err(_) => break,
            }
        }
        let status = child.wait().ok();
        let code = status.map(|s| s.exit_code() as i32).unwrap_or(-1);
        let _ = tx.send(OutputMsg::ProcessExited(code));
    });

    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let args = Args::parse()?;

    let (term_w, term_h) = size()?;
    let left_width = term_w as usize * 3 / 4;
    let right_width = term_w as usize - left_width;
    let panel_height = term_h as usize - 1;

    let life_tw = right_width;
    let life_th = panel_height;
    let mut life = Life::new(life_tw * 2, life_th * 4, args.threshold);
    let mut life_prev: Box<[(char, u8)]> = vec![(' ', 0); life_tw * life_th].into();

    let mut output_lines: VecDeque<OutputLine> = VecDeque::new();
    let max_lines = panel_height * 2;

    let mut out = stdout();
    execute!(out, EnterAlternateScreen, Hide, Clear(ClearType::All))?;
    enable_raw_mode()?;

    let (tx, mut rx) = unbounded_channel();
    if let Err(e) = spawn_pty_command(&args.command, tx) {
        disable_raw_mode()?;
        execute!(out, LeaveAlternateScreen, Show)?;
        eprintln!("Failed to spawn command: {e}");
        exit(1);
    }

    let mut life_interval = interval(Duration::from_millis(args.life_delay));
    let mut event_stream = EventStream::new();
    let mut force_life_redraw = true;
    let mut current_left_width = left_width;
    let mut current_right_width = right_width;
    let mut current_panel_height = panel_height;

    let res: Result<()> = async {
        loop {
            select! {
                _ = life_interval.tick() => {
                    let ratio = life.step();
                    if ratio < life.threshold {
                        life.randomize();
                        force_life_redraw = true;
                    }

                    render_life_panel(
                        &mut out,
                        &life,
                        &mut life_prev,
                        current_left_width as u16,
                        life_tw.min(current_right_width),
                        life_th.min(current_panel_height),
                        force_life_redraw,
                    )?;
                    force_life_redraw = false;
                    out.flush()?;
                }
                msg = rx.recv() => {
                    match msg {
                        Some(OutputMsg::Line(line)) => {
                            output_lines.push_back(line);
                            while output_lines.len() > max_lines {
                                output_lines.pop_front();
                            }
                            render_output_panel(&mut out, &output_lines, current_left_width.saturating_sub(1), current_panel_height)?;
                            out.flush()?;
                        }
                        Some(OutputMsg::ProcessExited(code)) => {
                            let msg = format!("Process exited with code {code}");
                            let mut line = OutputLine::new();
                            let style = if code == 0 {
                                Style { fg: Some(Color::Green), ..Style::default() }
                            } else {
                                Style { fg: Some(Color::Red), ..Style::default() }
                            };
                            for ch in msg.chars() {
                                line.chars.push(StyledChar { ch, style });
                            }
                            output_lines.push_back(line);
                            while output_lines.len() > max_lines {
                                output_lines.pop_front();
                            }
                            render_output_panel(&mut out, &output_lines, current_left_width.saturating_sub(1), current_panel_height)?;
                            out.flush()?;
                        }
                        None => {}
                    }
                }
                event = event_stream.next() => {
                    match event {
                        Some(Ok(Event::Key(k))) if k.kind == KeyEventKind::Press => {
                            match k.code {
                                KeyCode::Char('q') | KeyCode::Esc => break,
                                KeyCode::Char('r') => {
                                    life.randomize();
                                    force_life_redraw = true;
                                }
                                _ => {}
                            }
                        }
                        Some(Ok(Event::Resize(w, h))) => {
                            current_left_width = w as usize * 3 / 4;
                            current_right_width = w as usize - current_left_width;
                            current_panel_height = h as usize - 1;
                            life = life.resized(current_right_width * 2, current_panel_height * 4);
                            life_prev = vec![(' ', 0); current_right_width * current_panel_height].into();
                            life.randomize();
                            execute!(out, Clear(ClearType::All))?;
                            force_life_redraw = true;
                        }
                        _ => {}
                    }
                }
            }
        }
        Ok(())
    }
    .await;

    disable_raw_mode()?;
    execute!(out, Show, LeaveAlternateScreen)?;
    res
}
