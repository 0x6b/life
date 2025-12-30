use std::{
    env::current_dir,
    io::{Result, Write, stdout},
    mem::swap,
    process::{ExitCode, exit},
    sync::{
        Arc,
        atomic::{AtomicI32, AtomicBool, Ordering},
    },
    thread::spawn,
};

use alacritty_terminal::{
    event::{Event, EventListener, WindowSize},
    event_loop::{EventLoop, Msg},
    grid::Dimensions,
    index::{Column, Line},
    sync::FairMutex,
    term::{Config, Term, cell::Flags, test::TermSize},
    tty,
    vte::ansi::{Color as VteColor, NamedColor},
};
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{Event as CtEvent, EventStream, KeyCode, KeyEventKind},
    execute, queue,
    style::{Attribute, Color, ResetColor, SetAttribute, SetBackgroundColor, SetForegroundColor},
    terminal::{
        Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode,
        enable_raw_mode, size,
    },
};
use futures::StreamExt;
use rand::{Rng, rng};
use tokio::{
    select,
    time::{Duration, interval},
};

const DOTS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
const NEIGHBORS: [(isize, isize); 8] =
    [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];

struct TermGuard;

impl TermGuard {
    fn new() -> Result<Self> {
        execute!(stdout(), EnterAlternateScreen, Hide, Clear(ClearType::All))?;
        enable_raw_mode()?;
        Ok(Self)
    }
}

impl Drop for TermGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(stdout(), Show, LeaveAlternateScreen);
    }
}

#[derive(Clone)]
struct Listener {
    exited: Arc<AtomicBool>,
    exit_code: Arc<AtomicI32>,
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        match event {
            Event::Exit => self.exited.store(true, Ordering::Relaxed),
            Event::ChildExit(code) => {
                self.exit_code.store(code, Ordering::Relaxed);
                self.exited.store(true, Ordering::Relaxed);
            }
            _ => {}
        }
    }
}

const DYING_START: i8 = -1;
const DYING_END: i8 = -5;

struct Life {
    w: usize,
    h: usize,
    cells: Box<[i8]>,
    buf: Box<[i8]>,
    stale: usize,
    generation: usize,
}

impl Life {
    fn new(w: usize, h: usize) -> Self {
        let n = w * h;
        Self {
            w,
            h,
            cells: vec![0; n].into(),
            buf: vec![0; n].into(),
            stale: 0,
            generation: 0,
        }
    }

    fn randomize(&mut self) {
        let mut r = rng();
        for c in &mut *self.cells {
            *c = r.random_bool(0.3) as i8;
        }
        self.stale = 0;
        self.generation = 0;
    }

    fn braille(&self, tx: usize, ty: usize) -> (char, i8) {
        let (mut alive_bits, mut dying_bits) = (0u32, 0u32);
        let (mut alive_state, mut dying_state) = (0i8, 0i8);
        for i in 0..8 {
            let idx = (ty * 4 + i % 4) * self.w + tx * 2 + i / 4;
            if let Some(&s) = self.cells.get(idx).filter(|&&s| s != 0) {
                let dot = DOTS[i / 4][i % 4];
                if s > 0 {
                    alive_bits += dot;
                    alive_state = alive_state.max(s);
                } else {
                    dying_bits += dot;
                    dying_state = dying_state.min(s);
                }
            }
        }
        let (bits, state) = if alive_bits > 0 {
            (alive_bits, alive_state)
        } else {
            (dying_bits, dying_state)
        };
        (char::from_u32(0x2800 + bits).unwrap(), state)
    }

    fn step(&mut self) -> bool {
        let (w, h) = (self.w, self.h);
        let mut changed = 0usize;
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let n = NEIGHBORS
                    .iter()
                    .filter(|&&(dx, dy)| {
                        let (nx, ny) = (x.wrapping_add_signed(dx), y.wrapping_add_signed(dy));
                        nx < w && ny < h && self.cells[ny * w + nx] > 0
                    })
                    .count();
                let alive = self.cells[i] > 0;
                let live = n == 3 || (n == 2 && alive);
                self.buf[i] = if live {
                    self.cells[i].max(1).saturating_add(1).min(127)
                } else if alive {
                    DYING_START
                } else if self.cells[i] < 0 && self.cells[i] > DYING_END {
                    self.cells[i] - 1
                } else {
                    0
                };
                changed += (alive != live) as usize;
            }
        }
        swap(&mut self.cells, &mut self.buf);
        self.generation += 1;
        self.stale = if changed < self.cells.len() / 33 { self.stale + 1 } else { 0 };
        self.stale > 50
    }
}

fn life_color(state: i8) -> Color {
    if state > 0 {
        let v = match state {
            1 => 255,
            2 => 220,
            3 => 190,
            4 => 160,
            5..=10 => 130,
            11..=20 => 100,
            21..=50 => 70,
            _ => 50,
        };
        Color::Rgb { r: v, g: v, b: v }
    } else {
        let v = match state {
            -1 => 80,
            -2 => 50,
            -3 => 30,
            -4 => 18,
            _ => 10,
        };
        Color::Rgb { r: v, g: v / 2, b: v / 3 }
    }
}

struct Args {
    cmd: Vec<String>,
    delay: u64,
}

impl Args {
    fn parse() -> Self {
        use lexopt::prelude::*;
        let (mut delay, mut cmd) = (100, Vec::new());
        let mut p = lexopt::Parser::from_env();
        while let Ok(Some(arg)) = p.next() {
            match arg {
                Short('d') | Long("delay") => {
                    delay = p.value().ok().and_then(|v| v.parse().ok()).unwrap_or(100)
                }
                Short('h') | Long("help") => {
                    eprintln!("Usage: life [-d <ms>] -- <command> [args...]");
                    exit(0);
                }
                Value(v) => {
                    if let Ok(s) = v.into_string() {
                        cmd.push(s);
                    }
                }
                _ => {}
            }
        }
        if cmd.is_empty() {
            eprintln!("Usage: life [-d <ms>] -- <command> [args...]");
            exit(1);
        }
        Self { cmd, delay }
    }
}

fn vte_color(c: VteColor) -> Color {
    match c {
        VteColor::Named(n) => match n {
            NamedColor::Black => Color::Black,
            NamedColor::Red => Color::DarkRed,
            NamedColor::Green => Color::DarkGreen,
            NamedColor::Yellow => Color::DarkYellow,
            NamedColor::Blue => Color::DarkBlue,
            NamedColor::Magenta => Color::DarkMagenta,
            NamedColor::Cyan => Color::DarkCyan,
            NamedColor::White => Color::Grey,
            NamedColor::BrightBlack => Color::DarkGrey,
            NamedColor::BrightRed => Color::Red,
            NamedColor::BrightGreen => Color::Green,
            NamedColor::BrightYellow => Color::Yellow,
            NamedColor::BrightBlue => Color::Blue,
            NamedColor::BrightMagenta => Color::Magenta,
            NamedColor::BrightCyan => Color::Cyan,
            NamedColor::BrightWhite => Color::White,
            _ => Color::Reset,
        },
        VteColor::Spec(rgb) => Color::Rgb { r: rgb.r, g: rgb.g, b: rgb.b },
        VteColor::Indexed(i) => Color::AnsiValue(i),
    }
}

fn render_term<W: Write, T: EventListener>(
    out: &mut W,
    term: &Term<T>,
    w: usize,
    h: usize,
) -> Result<()> {
    let grid = term.grid();
    for row in 0..h {
        queue!(out, MoveTo(0, row as u16), SetAttribute(Attribute::Reset), ResetColor)?;
        let line_idx = Line(row as i32);
        if line_idx.0 >= grid.screen_lines() as i32 {
            write!(out, "{:w$}", "")?;
            continue;
        }
        let line = &grid[line_idx];
        for col in 0..w.min(grid.columns()) {
            let cell = &line[Column(col)];
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                continue;
            }
            queue!(
                out,
                SetForegroundColor(vte_color(cell.fg)),
                SetBackgroundColor(vte_color(cell.bg))
            )?;
            if cell.flags.contains(Flags::BOLD) {
                queue!(out, SetAttribute(Attribute::Bold))?;
            }
            if cell.flags.contains(Flags::DIM) {
                queue!(out, SetAttribute(Attribute::Dim))?;
            }
            if cell.flags.contains(Flags::ITALIC) {
                queue!(out, SetAttribute(Attribute::Italic))?;
            }
            if cell.flags.contains(Flags::UNDERLINE) {
                queue!(out, SetAttribute(Attribute::Underlined))?;
            }
            write!(out, "{}", if cell.c == '\0' { ' ' } else { cell.c })?;
            queue!(out, SetAttribute(Attribute::Reset), ResetColor)?;
        }
    }
    Ok(())
}

fn render_border<W: Write>(out: &mut W, x: u16, w: usize, h: usize, generation: usize) -> Result<()> {
    queue!(out, SetForegroundColor(Color::Rgb { r: 60, g: 60, b: 60 }))?;
    queue!(out, MoveTo(x, 0))?;
    write!(out, "╭{}╮", "─".repeat(w))?;
    for y in 1..h - 1 {
        queue!(out, MoveTo(x, y as u16))?;
        write!(out, "│")?;
        queue!(out, MoveTo(x + w as u16 + 1, y as u16))?;
        write!(out, "│")?;
    }
    queue!(out, MoveTo(x, h as u16 - 1))?;
    let gen_str = format!(" {} ", generation);
    let dashes = w.saturating_sub(gen_str.len());
    write!(out, "╰{}{}╯", "─".repeat(dashes), gen_str)?;
    queue!(out, ResetColor)?;
    Ok(())
}

fn render_life<W: Write>(
    out: &mut W,
    life: &Life,
    prev: &mut [(char, i8)],
    x: u16,
    tw: usize,
    th: usize,
    force: bool,
) -> Result<()> {
    for ty in 0..th {
        let row = &mut prev[ty * tw..][..tw];
        for (tx, p) in row.iter_mut().enumerate() {
            let cur = life.braille(tx, ty);
            if !force && *p == cur {
                continue;
            }
            *p = cur;
            queue!(
                out,
                MoveTo(x + tx as u16 + 1, ty as u16 + 1),
                SetForegroundColor(if cur.1 != 0 { life_color(cur.1) } else { Color::Reset })
            )?;
            write!(out, "{}", cur.0)?;
        }
    }
    Ok(())
}

fn render_status<W: Write>(out: &mut W, x: u16, y: u16, w: usize, cmd: &str) -> Result<()> {
    queue!(out, SetForegroundColor(Color::Rgb { r: 100, g: 100, b: 100 }))?;
    queue!(out, MoveTo(x, y))?;
    let cmd_display: String = cmd.chars().take(w + 2).collect();
    write!(out, "{:>w$}", cmd_display, w = w + 2)?;
    queue!(out, ResetColor)?;
    Ok(())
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
    let (tw, th) = size()?;
    let (mut lw, mut rw, mut ph) =
        (tw as usize * 3 / 4, tw as usize - tw as usize * 3 / 4, th as usize);
    let (mut box_h, mut life_w, mut life_h) = (ph.saturating_sub(1), rw.saturating_sub(2), ph.saturating_sub(3));

    let mut life = Life::new(life_w * 2, life_h * 4);
    life.randomize();
    let mut prev: Box<[(char, i8)]> = vec![(' ', 0); life_w * life_h].into();

    let _guard = TermGuard::new()?;
    let mut out = stdout();

    let exited = Arc::new(AtomicBool::new(false));
    let exit_code = Arc::new(AtomicI32::new(0));
    let listener = Listener { exited: exited.clone(), exit_code: exit_code.clone() };
    let term = Arc::new(FairMutex::new(Term::new(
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
        env: [("TERM".into(), "xterm-256color".into())].into(),
    };
    let pty = tty::new(&cfg, win, 0).map_err(|e| std::io::Error::other(e.to_string()))?;
    let el = EventLoop::new(term.clone(), listener, pty, false, false)
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    let tx = el.channel();
    spawn(move || el.spawn().join());

    let (mut life_tick, mut term_tick) =
        (interval(Duration::from_millis(args.delay)), interval(Duration::from_millis(16)));
    let mut events = EventStream::new();
    let mut redraw = true;

    loop {
        select! {
            _ = life_tick.tick() => {
                if life.step() { life.randomize(); redraw = true; }
                render_border(&mut out, lw as u16, life_w, box_h, life.generation)?;
                render_life(&mut out, &life, &mut prev, lw as u16, life_w, life_h, redraw)?;
                render_status(&mut out, lw as u16, box_h as u16, life_w, &cmd_name)?;
                redraw = false;
                out.flush()?;
            }
            _ = term_tick.tick() => {
                if exited.load(Ordering::Relaxed) { break; }
                render_term(&mut out, &term.lock(), lw, ph)?;
                out.flush()?;
            }
            ev = events.next() => {
                if let Some(Ok(ev)) = ev {
                    match ev {
                        CtEvent::Key(k) if k.kind == KeyEventKind::Press => match k.code {
                            KeyCode::Char('q') | KeyCode::Esc => return Ok(0),
                            KeyCode::Char('r') => { life.randomize(); redraw = true; }
                            _ => {}
                        }
                        CtEvent::Resize(w, h) => {
                            lw = w as usize * 3 / 4;
                            rw = w as usize - lw;
                            ph = h as usize;
                            box_h = ph.saturating_sub(1);
                            life_w = rw.saturating_sub(2);
                            life_h = ph.saturating_sub(3);
                            let win = WindowSize { num_cols: lw as u16, num_lines: ph as u16, cell_width: 1, cell_height: 1 };
                            let _ = tx.send(Msg::Resize(win));
                            term.lock().resize(TermSize::new(lw, ph));
                            life = Life::new(life_w * 2, life_h * 4);
                            life.randomize();
                            prev = vec![(' ', 0); life_w * life_h].into();
                            execute!(out, Clear(ClearType::All))?;
                            redraw = true;
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    Ok(exit_code.load(Ordering::Relaxed))
}
