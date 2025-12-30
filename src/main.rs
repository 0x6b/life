use std::{
    env::current_dir,
    io::{Result, Write, stdout},
    mem::swap,
    process::exit,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::spawn,
};

use alacritty_terminal::{
    event::{Event, EventListener, WindowSize},
    event_loop::{EventLoop, Msg},
    grid::Dimensions,
    sync::FairMutex,
    term::{Config, Term, cell::Flags, test::TermSize},
    tty,
    vte::ansi::Color as VteColor,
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
use rand::rng;
use tokio::{
    select,
    time::{Duration, interval},
};

const DOTS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
const NEIGHBORS: [(isize, isize); 8] =
    [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];

#[derive(Clone)]
struct Listener {
    exited: Arc<AtomicBool>,
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        if matches!(event, Event::Exit | Event::ChildExit(_)) {
            self.exited.store(true, Ordering::SeqCst);
        }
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
        self.stale_count > 50
    }
}

fn life_color(age: u8) -> Color {
    let v = match age {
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

fn vte_to_crossterm_color(c: VteColor) -> Color {
    match c {
        VteColor::Named(n) => match n {
            alacritty_terminal::vte::ansi::NamedColor::Black => Color::Black,
            alacritty_terminal::vte::ansi::NamedColor::Red => Color::DarkRed,
            alacritty_terminal::vte::ansi::NamedColor::Green => Color::DarkGreen,
            alacritty_terminal::vte::ansi::NamedColor::Yellow => Color::DarkYellow,
            alacritty_terminal::vte::ansi::NamedColor::Blue => Color::DarkBlue,
            alacritty_terminal::vte::ansi::NamedColor::Magenta => Color::DarkMagenta,
            alacritty_terminal::vte::ansi::NamedColor::Cyan => Color::DarkCyan,
            alacritty_terminal::vte::ansi::NamedColor::White => Color::Grey,
            alacritty_terminal::vte::ansi::NamedColor::BrightBlack => Color::DarkGrey,
            alacritty_terminal::vte::ansi::NamedColor::BrightRed => Color::Red,
            alacritty_terminal::vte::ansi::NamedColor::BrightGreen => Color::Green,
            alacritty_terminal::vte::ansi::NamedColor::BrightYellow => Color::Yellow,
            alacritty_terminal::vte::ansi::NamedColor::BrightBlue => Color::Blue,
            alacritty_terminal::vte::ansi::NamedColor::BrightMagenta => Color::Magenta,
            alacritty_terminal::vte::ansi::NamedColor::BrightCyan => Color::Cyan,
            alacritty_terminal::vte::ansi::NamedColor::BrightWhite => Color::White,
            alacritty_terminal::vte::ansi::NamedColor::Foreground => Color::Reset,
            alacritty_terminal::vte::ansi::NamedColor::Background => Color::Reset,
            _ => Color::Reset,
        },
        VteColor::Spec(rgb) => Color::Rgb { r: rgb.r, g: rgb.g, b: rgb.b },
        VteColor::Indexed(i) => Color::AnsiValue(i),
    }
}

fn render_term_panel<W: Write, T: EventListener>(
    out: &mut W,
    term: &Term<T>,
    width: usize,
    height: usize,
) -> Result<()> {
    let grid = term.grid();
    for row in 0..height {
        queue!(out, MoveTo(0, row as u16), SetAttribute(Attribute::Reset), ResetColor)?;
        let line_idx = alacritty_terminal::index::Line(row as i32);
        if line_idx.0 >= grid.screen_lines() as i32 {
            write!(out, "{:width$}", "")?;
            continue;
        }
        let line = &grid[line_idx];
        for col in 0..width {
            let col_idx = alacritty_terminal::index::Column(col);
            if col >= grid.columns() {
                write!(out, " ")?;
                continue;
            }
            let cell = &line[col_idx];

            let fg = vte_to_crossterm_color(cell.fg);
            let bg = vte_to_crossterm_color(cell.bg);
            queue!(out, SetForegroundColor(fg), SetBackgroundColor(bg))?;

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

            let c = if cell.c == '\0' || cell.c == ' ' { ' ' } else { cell.c };
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                continue;
            }
            write!(out, "{}", c)?;

            queue!(out, SetAttribute(Attribute::Reset), ResetColor)?;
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

fn make_window_size(cols: u16, rows: u16) -> WindowSize {
    WindowSize { num_cols: cols, num_lines: rows, cell_width: 1, cell_height: 1 }
}

fn make_term_size(cols: usize, rows: usize) -> TermSize {
    TermSize::new(cols, rows)
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let args = Args::parse()?;

    let (term_w, term_h) = size()?;
    let left_width = term_w as usize * 3 / 4;
    let right_width = term_w as usize - left_width;
    let panel_height = term_h as usize - 1;

    let mut life = Life::new(right_width * 2, panel_height * 4);
    life.randomize();
    let mut life_prev: Box<[(char, u8)]> = vec![(' ', 0); right_width * panel_height].into();

    let mut out = stdout();
    execute!(out, EnterAlternateScreen, Hide, Clear(ClearType::All))?;
    enable_raw_mode()?;

    let window_size = make_window_size(left_width as u16, panel_height as u16);
    let term_size = make_term_size(left_width, panel_height);

    let exited = Arc::new(AtomicBool::new(false));
    let listener = Listener { exited: Arc::clone(&exited) };

    let config = Config::default();
    let term = Arc::new(FairMutex::new(Term::new(config, &term_size, listener.clone())));

    let shell = if args.command.len() == 1 && args.command[0].contains(' ') {
        tty::Shell::new("sh".into(), vec!["-c".into(), args.command[0].clone()])
    } else {
        tty::Shell::new(args.command[0].clone(), args.command[1..].to_vec())
    };

    let pty_config = tty::Options {
        shell: Some(shell),
        working_directory: current_dir().ok(),
        drain_on_exit: false,
        env: [("TERM".into(), "xterm-256color".into())].into_iter().collect(),
    };

    let pty = match tty::new(&pty_config, window_size, 0) {
        Ok(p) => p,
        Err(e) => {
            disable_raw_mode()?;
            execute!(out, LeaveAlternateScreen, Show)?;
            eprintln!("Failed to create pty: {e}");
            exit(1);
        }
    };

    let event_loop =
        EventLoop::new(Arc::clone(&term), listener, pty, pty_config.drain_on_exit, false);
    let event_loop = match event_loop {
        Ok(el) => el,
        Err(e) => {
            disable_raw_mode()?;
            execute!(out, LeaveAlternateScreen, Show)?;
            eprintln!("Failed to create event loop: {e}");
            exit(1);
        }
    };
    let loop_tx = event_loop.channel();
    let _pty_join_handle = spawn(move || event_loop.spawn().join());

    let mut life_interval = interval(Duration::from_millis(args.life_delay));
    let mut term_refresh = interval(Duration::from_millis(16));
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
                _ = term_refresh.tick() => {
                    if exited.load(Ordering::SeqCst) {
                        break;
                    }
                    {
                        let t = term.lock();
                        render_term_panel(&mut out, &t, current_left_width.saturating_sub(1), current_panel_height)?;
                    }
                    out.flush()?;
                }
                event = event_stream.next() => {
                    match event {
                        Some(Ok(CtEvent::Key(k))) if k.kind == KeyEventKind::Press => match k.code {
                            KeyCode::Char('q') | KeyCode::Esc => break,
                            KeyCode::Char('r') => { life.randomize(); force_life_redraw = true; }
                            _ => {}
                        }
                        Some(Ok(CtEvent::Resize(w, h))) => {
                            current_left_width = w as usize * 3 / 4;
                            current_right_width = w as usize - current_left_width;
                            current_panel_height = h as usize - 1;

                            let new_window_size = make_window_size(current_left_width as u16, current_panel_height as u16);
                            let new_term_size = make_term_size(current_left_width, current_panel_height);
                            let _ = loop_tx.send(Msg::Resize(new_window_size));
                            {
                                let mut t = term.lock();
                                t.resize(new_term_size);
                            }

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
