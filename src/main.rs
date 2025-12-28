use std::{
    io::{self, Write},
    mem::swap,
    time::Duration,
};

use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{self, Event, KeyCode, KeyEventKind},
    execute, queue,
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use event::{poll, read};
use io::Result;
use rand::{Rng, thread_rng};
use terminal::{disable_raw_mode, enable_raw_mode, size};

const BRAILLE_DOTS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];

struct Life {
    width: usize,
    cells: Vec<bool>,
    buf: Vec<bool>,
}

impl Life {
    fn new(width: usize, height: usize) -> Self {
        let mut rng = thread_rng();
        let cells: Vec<_> = (0..width * height).map(|_| rng.gen_bool(0.3)).collect();
        Self { width, buf: vec![false; cells.len()], cells }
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

fn main() -> Result<()> {
    let (tw, th) = size()?;
    let (tw, th) = (tw as usize, th as usize - 1);
    let mut life = Life::new(tw * 2, th * 4);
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

            if poll(Duration::from_millis(50))?
                && let Event::Key(k) = read()?
                && k.kind == KeyEventKind::Press
                && matches!(k.code, KeyCode::Char('q') | KeyCode::Esc)
            {
                break;
            }

            life.step();
        }
        Ok(())
    })();

    disable_raw_mode()?;
    execute!(stdout, Show, LeaveAlternateScreen)?;
    result
}
