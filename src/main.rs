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
    style::{Color, ResetColor, SetForegroundColor},
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use event::{poll, read};
use io::{Result, stdout};
use rand::rng;
use terminal::{disable_raw_mode, enable_raw_mode, size};

const DOTS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
const NEIGHBORS: [(isize, isize); 8] =
    [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];

struct Args {
    seed: f64,
    threshold: f64,
    delay: u64,
}

fn parse_args() -> Args {
    use lexopt::prelude::*;
    let (mut seed, mut threshold, mut delay) = (0.3, 0.1, 200);
    let mut p = lexopt::Parser::from_env();
    while let Some(arg) = p.next().unwrap() {
        match arg {
            Short('s') | Long("seed") => seed = p.value().unwrap().parse().unwrap(),
            Short('t') | Long("threshold") => threshold = p.value().unwrap().parse().unwrap(),
            Short('d') | Long("delay") => delay = p.value().unwrap().parse().unwrap(),
            Short('h') | Long("help") => {
                println!("Usage: life [-s <seed>] [-t <threshold>] [-d <delay_ms>]");
                exit(0);
            }
            _ => {}
        }
    }
    Args { seed, threshold, delay }
}

struct Life {
    w: usize,
    cells: Vec<u8>,
    buf: Vec<u8>,
    seed: f64,
}

impl Life {
    fn new(w: usize, h: usize, seed: f64) -> Self {
        let mut l = Self {
            w,
            cells: vec![0; w * h],
            buf: vec![0; w * h],
            seed,
        };
        l.reset();
        l
    }

    fn reset(&mut self) {
        let mut r = rng();
        self.cells
            .iter_mut()
            .for_each(|c| *c = rand::Rng::random_bool(&mut r, self.seed) as u8);
    }

    fn step(&mut self) {
        let (w, h) = (self.w, self.cells.len() / self.w);
        for i in 0..self.cells.len() {
            let (x, y) = (i % w, i / w);
            let n = NEIGHBORS
                .iter()
                .filter(|&&(dx, dy)| {
                    let (nx, ny) = (x.wrapping_add_signed(dx), y.wrapping_add_signed(dy));
                    nx < w && ny < h && self.cells[ny * w + nx] > 0
                })
                .count();
            self.buf[i] = if n == 3 || (n == 2 && self.cells[i] > 0) {
                self.cells[i].saturating_add(1)
            } else {
                0
            };
        }
        swap(&mut self.cells, &mut self.buf);
    }

    fn alive_ratio(&self) -> f64 {
        self.cells.iter().filter(|&&c| c > 0).count() as f64 / self.cells.len() as f64
    }
    fn get(&self, x: usize, y: usize) -> u8 {
        self.cells.get(y * self.w + x).copied().unwrap_or(0)
    }
    fn max_age(&self, tx: usize, ty: usize) -> u8 {
        (0..8)
            .map(|i| self.get(tx * 2 + i / 4, ty * 4 + i % 4))
            .max()
            .unwrap()
    }
    fn braille(&self, tx: usize, ty: usize) -> char {
        let c = (0..8)
            .filter(|&i| self.get(tx * 2 + i / 4, ty * 4 + i % 4) > 0)
            .map(|i| DOTS[i / 4][i % 4])
            .sum::<u32>();
        char::from_u32(0x2800 + c).unwrap()
    }
}

const fn color(age: u8) -> Color {
    let v = if age < 24 { 80 + age * 7 } else { 248 };
    Color::Rgb { r: v, g: v, b: v }
}

fn main() -> Result<()> {
    let args = parse_args();
    let (w, h) = size()?;
    let (mut tw, mut th) = (w as usize, h as usize - 1);
    let mut life = Life::new(tw * 2, th * 4, args.seed);
    let mut out = stdout();

    execute!(out, EnterAlternateScreen, Hide)?;
    enable_raw_mode()?;

    let res = (|| {
        loop {
            queue!(out, MoveTo(0, 0))?;
            for ty in 0..th {
                let mut last = 0u8;
                for tx in 0..tw {
                    let age = life.max_age(tx, ty);
                    if age != last {
                        queue!(
                            out,
                            if age > 0 {
                                SetForegroundColor(color(age))
                            } else {
                                SetForegroundColor(Color::Reset)
                            }
                        )?;
                        last = age;
                    }
                    write!(out, "{}", life.braille(tx, ty))?;
                }
                queue!(out, ResetColor)?;
                if ty < th - 1 {
                    write!(out, "\r\n")?;
                }
            }
            out.flush()?;

            if poll(Duration::from_millis(args.delay))? {
                match read()? {
                    Event::Key(k)
                        if k.kind == KeyEventKind::Press
                            && matches!(k.code, KeyCode::Char('q') | KeyCode::Esc) =>
                    {
                        break;
                    }
                    Event::Resize(w, h) => {
                        (tw, th) = (w as usize, h as usize - 1);
                        life = Life::new(tw * 2, th * 4, args.seed);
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
    execute!(out, Show, LeaveAlternateScreen)?;
    res
}
