use std::{
    collections::VecDeque,
    env::current_dir,
    io::{BufRead, BufReader, Result, Write, stdout},
    mem::swap,
    process::exit,
    result,
    thread::spawn,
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
use portable_pty::{CommandBuilder, MasterPty, NativePtySystem, PtySize, PtySystem};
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

#[derive(Clone, Copy, Default, PartialEq)]
struct Style {
    fg: Option<Color>,
    bg: Option<Color>,
    bold: bool,
    dim: bool,
    italic: bool,
    underline: bool,
}

#[derive(Clone, Copy)]
struct StyledChar {
    ch: char,
    style: Style,
}

#[derive(Clone, Default)]
struct OutputLine {
    chars: Vec<StyledChar>,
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
        Self { line: OutputLine::default(), style, is_stderr }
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
    stale_count: usize,
}

impl Life {
    fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            cells: vec![0; w * h].into(),
            buf: vec![0; w * h].into(),
            stale_count: 0,
        }
    }

    fn randomize(&mut self) {
        let mut r = rng();
        for cell in &mut *self.cells {
            *cell = if rand::Rng::random_bool(&mut r, 0.3) { 1 } else { 0 };
        }
        self.stale_count = 0;
    }

    fn braille_and_age(&self, tx: usize, ty: usize) -> (char, u8) {
        let mut bits = 0u32;
        let mut max_age = 0u8;
        for i in 0..8 {
            let idx = (ty * 4 + i % 4) * self.w + tx * 2 + i / 4;
            let age = self.cells.get(idx).copied().unwrap_or(0);
            if age > 0 {
                bits += DOTS[i / 4][i % 4];
                max_age = max_age.max(age);
            }
        }
        (char::from_u32(0x2800 + bits).unwrap(), max_age)
    }

    fn step(&mut self) -> bool {
        let (w, h) = (self.w, self.h);
        let mut changed = 0usize;
        for i in 0..self.buf.len() {
            let (x, y) = (i % w, i / w);
            let n = NEIGHBORS
                .iter()
                .filter(|&&(dx, dy)| {
                    let (nx, ny) = (x.wrapping_add_signed(dx), y.wrapping_add_signed(dy));
                    nx < w && ny < h && self.cells[ny * w + nx] > 0
                })
                .count();
            let was_alive = self.cells[i] > 0;
            let is_alive = n == 3 || (n == 2 && was_alive);
            self.buf[i] = if is_alive { self.cells[i].saturating_add(1) } else { 0 };
            changed += (was_alive != is_alive) as usize;
        }
        swap(&mut self.cells, &mut self.buf);
        let threshold = self.cells.len() / 33;
        if changed < threshold {
            self.stale_count += 1;
        } else {
            self.stale_count = 0;
        }
        self.stale_count >= 10
    }
}

const fn life_color(age: u8) -> Color {
    let v = if age < 20 { 200 - age * 4 } else { 120 };
    Color::Rgb { r: v, g: v, b: v }
}

enum OutputMsg {
    Line(OutputLine),
    ProcessExited,
}

struct Args {
    command: Vec<String>,
    life_delay: u64,
}

impl Args {
    fn parse() -> Result<Self> {
        use lexopt::prelude::*;
        let mut life_delay = 100;
        let mut command = Vec::new();

        let mut p = lexopt::Parser::from_env();
        while let Some(arg) = p.next().unwrap() {
            match arg {
                Short('d') | Long("delay") => life_delay = p.value().unwrap().parse().unwrap(),
                Short('h') | Long("help") => {
                    println!("Usage: life [OPTIONS] -- <command> [args...]");
                    println!();
                    println!("Options:");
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

        Ok(Self { command, life_delay })
    }
}

fn render_output_panel<W: Write>(
    out: &mut W,
    lines: &VecDeque<OutputLine>,
    width: usize,
    height: usize,
) -> Result<()> {
    let start = lines.len().saturating_sub(height);
    for row in 0..height {
        queue!(out, MoveTo(0, row as u16), SetAttribute(Attribute::Reset), ResetColor)?;
        let mut prev = Style::default();
        let Some(line) = lines.get(start + row) else {
            write!(out, "{:width$}", "")?;
            continue;
        };
        let mut col = 0;
        for sc in &line.chars {
            let cw = sc.ch.width().unwrap_or(1);
            if col + cw > width {
                break;
            }
            if sc.style != prev {
                queue!(out, SetForegroundColor(sc.style.fg.unwrap_or(Color::Reset)))?;
                queue!(out, SetBackgroundColor(sc.style.bg.unwrap_or(Color::Reset)))?;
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
                prev = sc.style;
            }
            write!(out, "{}", sc.ch)?;
            col += cw;
        }
        if col < width {
            queue!(out, ResetColor, SetAttribute(Attribute::Reset))?;
            write!(out, "{:w$}", "", w = width - col)?;
        }
    }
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
            let cur = life.braille_and_age(tx, ty);
            let idx = ty * tw + tx;
            if !force && prev[idx] == cur {
                continue;
            }
            prev[idx] = cur;
            let (ch, age) = cur;
            queue!(out, MoveTo(x_offset + tx as u16, ty as u16))?;
            queue!(out, SetForegroundColor(if age > 0 { life_color(age) } else { Color::Reset }))?;
            write!(out, "{ch}")?;
        }
    }
    Ok(())
}

fn spawn_pty_command(
    cmd: &[String],
    cols: u16,
    rows: u16,
    tx: UnboundedSender<OutputMsg>,
) -> result::Result<Box<dyn MasterPty + Send>, Box<dyn std::error::Error + Send + Sync>> {
    let pair = NativePtySystem::default().openpty(PtySize {
        rows,
        cols,
        pixel_width: 0,
        pixel_height: 0,
    })?;
    let mut command = if cmd.len() == 1 && cmd[0].contains(' ') {
        let mut c = CommandBuilder::new("sh");
        c.args(["-c", &cmd[0]]);
        c
    } else {
        let mut c = CommandBuilder::new(&cmd[0]);
        c.args(&cmd[1..]);
        c
    };
    command.env("TERM", "xterm-256color");
    if let Ok(cwd) = current_dir() {
        command.cwd(cwd);
    }

    let mut child = pair.slave.spawn_command(command)?;
    drop(pair.slave);
    let reader = pair.master.try_clone_reader()?;

    spawn(move || {
        for line in BufReader::new(reader).lines().map_while(Result::ok) {
            let _ = tx.send(OutputMsg::Line(AnsiParser::new(false).parse(line.as_bytes())));
        }
        let _ = child.wait();
        let _ = tx.send(OutputMsg::ProcessExited);
    });
    Ok(pair.master)
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let args = Args::parse()?;

    let (term_w, term_h) = size()?;
    let left_width = term_w as usize * 3 / 4;
    let right_width = term_w as usize - left_width;
    let panel_height = term_h as usize - 1;

    let mut life = Life::new(right_width * 2, panel_height * 4);
    let mut life_prev: Box<[(char, u8)]> = vec![(' ', 0); right_width * panel_height].into();

    let mut output_lines: VecDeque<OutputLine> = VecDeque::new();
    let max_lines = panel_height * 2;

    let mut out = stdout();
    execute!(out, EnterAlternateScreen, Hide, Clear(ClearType::All))?;
    enable_raw_mode()?;

    let (tx, mut rx) = unbounded_channel();
    let pty_master = match spawn_pty_command(&args.command, left_width as u16, panel_height as u16, tx) {
        Ok(master) => master,
        Err(e) => {
            disable_raw_mode()?;
            execute!(out, LeaveAlternateScreen, Show)?;
            eprintln!("Failed to spawn command: {e}");
            exit(1);
        }
    };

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
                    if life.step() {
                        life.randomize();
                        force_life_redraw = true;
                    }

                    render_life_panel(
                        &mut out,
                        &life,
                        &mut life_prev,
                        current_left_width as u16,
                        current_right_width,
                        current_panel_height,
                        force_life_redraw,
                    )?;
                    force_life_redraw = false;
                    out.flush()?;
                }
                msg = rx.recv() => {
                    match msg {
                        Some(OutputMsg::Line(line)) => {
                            output_lines.push_back(line);
                            while output_lines.len() > max_lines { output_lines.pop_front(); }
                            render_output_panel(&mut out, &output_lines, current_left_width.saturating_sub(1), current_panel_height)?;
                            out.flush()?;
                        }
                        Some(OutputMsg::ProcessExited) => break,
                        None => {}
                    }
                }
                event = event_stream.next() => {
                    match event {
                        Some(Ok(Event::Key(k))) if k.kind == KeyEventKind::Press => match k.code {
                            KeyCode::Char('q') | KeyCode::Esc => break,
                            KeyCode::Char('r') => { life.randomize(); force_life_redraw = true; }
                            _ => {}
                        }
                        Some(Ok(Event::Resize(w, h))) => {
                            current_left_width = w as usize * 3 / 4;
                            current_right_width = w as usize - current_left_width;
                            current_panel_height = h as usize - 1;
                            let _ = pty_master.resize(PtySize {
                                rows: current_panel_height as u16,
                                cols: current_left_width as u16,
                                pixel_width: 0,
                                pixel_height: 0,
                            });
                            life = Life::new(current_right_width * 2, current_panel_height * 4);
                            life.randomize();
                            life_prev = vec![(' ', 0); current_right_width * current_panel_height].into();
                            execute!(out, Clear(ClearType::All))?;
                            force_life_redraw = true;
                        }
                        _ => {}
                    }
                }
            }
        }
        Ok(())
    }.await;

    disable_raw_mode()?;
    execute!(out, Show, LeaveAlternateScreen)?;
    res
}
