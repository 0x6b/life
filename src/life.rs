use std::mem::swap;

use rand::{Rng, rng};

const DOTS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
const NEIGHBORS: [(isize, isize); 8] =
    [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];

const DYING_START: i8 = -1;
const DYING_END: i8 = -5;

pub struct Life {
    w: usize,
    h: usize,
    cells: Box<[i8]>,
    buf: Box<[i8]>,
    stale: usize,
    pub generation: usize,
}

impl Life {
    pub fn new(w: usize, h: usize) -> Self {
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

    pub fn randomize(&mut self) {
        let mut r = rng();
        for c in &mut *self.cells {
            *c = r.random_bool(0.3) as i8;
        }
        self.stale = 0;
        self.generation = 0;
    }

    pub fn braille(&self, tx: usize, ty: usize) -> (char, i8) {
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

    pub fn step(&mut self) -> bool {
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
