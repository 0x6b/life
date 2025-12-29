mod args;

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
use crate::args::{parse_args, Args};

const DOTS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
const NEIGHBORS: [(isize, isize); 8] =
    [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];


struct Life {
    w: usize,
    cells: Box<[u8]>,
    buf: Box<[u8]>,
    seed: f64,
}

impl Life {
    fn new(w: usize, h: usize, seed: f64) -> Self {
        Self {
            w,
            cells: Self::random_cells(w * h, seed),
            buf: vec![0; w * h].into(),
            seed,
        }
    }

    fn random_cells(n: usize, seed: f64) -> Box<[u8]> {
        let mut r = rng();
        (0..n).map(|_| rand::Rng::random_bool(&mut r, seed) as u8).collect()
    }

    fn reset(&mut self) {
        self.cells = Self::random_cells(self.cells.len(), self.seed);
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
    let v = if age < 24 { 80 + age * 7 } else { 248 };
    Color::Rgb { r: v, g: v, b: v }
}

fn run(args: Args) -> Result<()> {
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
                (0..tw).try_for_each(|tx| {
                    let age = life.max_age(tx, ty);
                    if age > 0 {
                        queue!(out, SetForegroundColor(color(age)))
                    } else {
                        queue!(out, ResetColor)
                    }?;
                    write!(out, "{}", life.braille(tx, ty))
                })?;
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
            if life.next().unwrap() < args.threshold {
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
    run(parse_args())
}
