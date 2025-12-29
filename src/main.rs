use std::{
    io::{self, Write},
    mem::swap,
    process::exit,
    time::Duration,
};

use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{self, Event, KeyCode, KeyEventKind},
    execute, queue,
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use event::{poll, read};
use lexopt::Error;
use rand::{Rng, rng};
use terminal::{disable_raw_mode, enable_raw_mode, size};

const BRAILLE_DOTS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];

struct Args {
    seed: f64,
    threshold: f64,
    delay: u64,
}

fn parse_args() -> Result<Args, Error> {
    use lexopt::prelude::*;
    let mut seed = 0.3;
    let mut threshold = 0.05;
    let mut delay = 100;
    let mut parser = lexopt::Parser::from_env();
    while let Some(arg) = parser.next()? {
        match arg {
            Short('s') | Long("seed") => seed = parser.value()?.parse()?,
            Short('t') | Long("threshold") => threshold = parser.value()?.parse()?,
            Short('d') | Long("delay") => delay = parser.value()?.parse()?,
            Short('h') | Long("help") => {
                println!("Usage: life [-s|--seed <0.0-1.0>] [-t|--threshold <0.0-1.0>] [-d|--delay <ms>]");
                exit(0);
            }
            _ => return Err(arg.unexpected()),
        }
    }
    Ok(Args { seed, threshold, delay })
}

struct Life {
    width: usize,
    cells: Vec<bool>,
    buf: Vec<bool>,
    seed: f64,
}

impl Life {
    fn new(width: usize, height: usize, seed: f64) -> Self {
        let n = width * height;
        let mut life = Self {
            width,
            cells: vec![false; n],
            buf: vec![false; n],
            seed,
        };
        life.reset();
        life
    }

    fn reset(&mut self) {
        let mut r = rng();
        self.cells.iter_mut().for_each(|c| *c = r.random_bool(self.seed));
    }

    fn alive_ratio(&self) -> f64 {
        self.cells.iter().filter(|&&c| c).count() as f64 / self.cells.len() as f64
    }

    #[inline]
    fn get(&self, x: usize, y: usize) -> bool {
        *self.cells.get(y * self.width + x).unwrap_or(&false)
    }

    fn step(&mut self) {
        let (w, h) = (self.width, self.cells.len() / self.width);
        for y in 0..h {
            for x in 0..w {
                let n = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)]
                    .iter()
                    .filter(|&&(dx, dy)| {
                        let (nx, ny) = (x.wrapping_add_signed(dx), y.wrapping_add_signed(dy));
                        nx < w && ny < h && self.cells[ny * w + nx]
                    })
                    .count();
                self.buf[y * w + x] = n == 3 || (n == 2 && self.cells[y * w + x]);
            }
        }
        swap(&mut self.cells, &mut self.buf);
    }

    fn braille(&self, tx: usize, ty: usize) -> char {
        let code = BRAILLE_DOTS
            .iter()
            .enumerate()
            .flat_map(|(dx, col)| {
                col.iter()
                    .enumerate()
                    .filter_map(move |(dy, &dot)| self.get(tx * 2 + dx, ty * 4 + dy).then_some(dot))
            })
            .sum::<u32>();
        char::from_u32(0x2800 + code).unwrap()
    }
}

fn main() -> io::Result<()> {
    let args = parse_args().unwrap_or_else(|e| {
        eprintln!("{e}");
        exit(1)
    });
    let (w, h) = size()?;
    let (mut tw, mut th) = (w as usize, h as usize - 1);
    let mut life = Life::new(tw * 2, th * 4, args.seed);
    let mut stdout = io::stdout();

    execute!(stdout, EnterAlternateScreen, Hide)?;
    enable_raw_mode()?;

    let result = (|| {
        loop {
            queue!(stdout, MoveTo(0, 0))?;
            for ty in 0..th {
                for tx in 0..tw {
                    write!(stdout, "{}", life.braille(tx, ty))?;
                }
                if ty < th - 1 {
                    write!(stdout, "\r\n")?;
                }
            }
            stdout.flush()?;

            if poll(Duration::from_millis(args.delay))? {
                match read()? {
                    Event::Key(k)
                        if k.kind == KeyEventKind::Press
                            && matches!(k.code, KeyCode::Char('q') | KeyCode::Esc) =>
                    {
                        break;
                    }
                    Event::Resize(w, h) => {
                        let (w, h) = (w as usize, h as usize - 1);
                        life = Life::new(w * 2, h * 4, args.seed);
                        tw = w;
                        th = h;
                    }
                    _ => {}
                }
            }

            life.step();
            if life.alive_ratio() < args.threshold {
                life.reset();
            }
        }
        Ok(())
    })();

    disable_raw_mode()?;
    execute!(stdout, Show, LeaveAlternateScreen)?;
    result
}
