use std::{
    io::{BufWriter, Result, Write, stdout},
    mem::swap,
    process::exit,
    thread::sleep,
    time::Duration,
};

use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{Event, KeyCode, KeyEventKind, poll, read},
    execute, queue,
    style::{Color, ResetColor, SetForegroundColor},
    terminal::{
        EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode, size,
    },
};
use rand::rng;

const DOTS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
const NEIGHBORS: [(isize, isize); 8] =
    [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];

struct Life {
    w: usize,
    cells: Box<[u8]>,
    buf: Box<[u8]>,
    seed: f64,
    threshold: f64,
    delay: u64,
}

impl Life {
    fn new(w: usize, h: usize, seed: f64, threshold: f64, delay: u64) -> Self {
        let mut cells = vec![0u8; w * h].into_boxed_slice();
        Self::fill_random(&mut cells, seed);
        Self {
            w,
            cells,
            buf: vec![0; w * h].into(),
            seed,
            threshold,
            delay,
        }
    }

    fn fill_random(cells: &mut [u8], seed: f64) {
        let mut r = rng();
        cells.iter_mut().for_each(|c| *c = rand::Rng::random_bool(&mut r, seed) as u8);
    }

    fn resized(&self, w: usize, h: usize) -> Self {
        Self::new(w, h, self.seed, self.threshold, self.delay)
    }
    fn reset(&mut self) {
        Self::fill_random(&mut self.cells, self.seed);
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
        char::from_u32(
            0x2800
                + (0..8)
                    .filter(|&i| self.get(tx * 2 + i / 4, ty * 4 + i % 4) > 0)
                    .map(|i| DOTS[i / 4][i % 4])
                    .sum::<u32>(),
        )
        .unwrap()
    }

    fn from_args() -> Result<Self> {
        use lexopt::prelude::*;
        let (mut seed, mut threshold, mut delay) = (0.3, 0.05, 100);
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
        let (w, h) = size()?;
        Ok(Self::new(w as usize * 2, (h as usize - 1) * 4, seed, threshold, delay))
    }
}

impl Iterator for Life {
    type Item = f64;
    fn next(&mut self) -> Option<Self::Item> {
        let (w, h) = (self.w, self.cells.len() / self.w);
        self.buf.iter_mut().enumerate().for_each(|(i, cell)| {
            let (x, y) = (i % w, i / w);
            let n = NEIGHBORS
                .iter()
                .filter(|&&(dx, dy)| {
                    let (nx, ny) = (x.wrapping_add_signed(dx), y.wrapping_add_signed(dy));
                    nx < w && ny < h && self.cells[ny * w + nx] > 0
                })
                .count();
            *cell = if n == 3 || (n == 2 && self.cells[i] > 0) {
                self.cells[i].saturating_add(1)
            } else {
                0
            };
        });
        swap(&mut self.cells, &mut self.buf);
        Some(self.alive_ratio())
    }
}

const fn color(age: u8) -> Color {
    let v = if age < 20 { 200 - age * 4 } else { 120 };
    Color::Rgb { r: v, g: v, b: v }
}

fn run(life: &mut Life) -> Result<()> {
    let (mut tw, mut th) = (life.w / 2, life.cells.len() / life.w / 4);
    let mut out = BufWriter::new(stdout());
    let mut prev: Box<[(char, u8)]> = vec![(' ', 0); tw * th].into();

    execute!(out, EnterAlternateScreen, Hide)?;
    enable_raw_mode()?;

    let res = (|| {
        'main: loop {
            for ty in 0..th {
                for tx in 0..tw {
                    let ch = life.braille(tx, ty);
                    let age = life.max_age(tx, ty);
                    let idx = ty * tw + tx;
                    if prev[idx] != (ch, age) {
                        prev[idx] = (ch, age);
                        queue!(out, MoveTo(tx as u16, ty as u16))?;
                        if age > 0 {
                            queue!(out, SetForegroundColor(color(age)))?;
                        } else {
                            queue!(out, ResetColor)?;
                        }
                        write!(out, "{ch}")?;
                    }
                }
            }
            out.flush()?;

            sleep(Duration::from_millis(life.delay));
            while poll(Duration::ZERO)? {
                match read()? {
                    Event::Key(k) if k.kind == KeyEventKind::Press => match k.code {
                        KeyCode::Char('q') | KeyCode::Esc => break 'main,
                        KeyCode::Char('r') => life.reset(),
                        _ => {}
                    },
                    Event::Resize(w, h) => {
                        (tw, th) = (w as usize, h as usize - 1);
                        *life = life.resized(tw * 2, th * 4);
                        prev = vec![(' ', 0); tw * th].into();
                    }
                    _ => {}
                }
            }
            if life.next().unwrap() < life.threshold {
                life.reset();
            }
        }
        Ok(())
    })();

    disable_raw_mode()?;
    execute!(out, Show, LeaveAlternateScreen)?;
    res
}

fn main() -> Result<()> {
    run(&mut Life::from_args()?)
}
