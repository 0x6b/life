use std::mem::swap;

use rand::{Rng, rng};

const DOTS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
const NEIGHBORS: [(isize, isize); 8] =
    [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];

pub struct Life {
    w: usize,
    h: usize,
    cells: Box<[u8]>,
    buf: Box<[u8]>,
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

    pub fn new_randomized(w: usize, h: usize) -> Self {
        let mut life = Self::new(w, h);
        life.randomize();
        life
    }

    pub fn randomize(&mut self) {
        let mut r = rng();
        for c in &mut *self.cells {
            *c = r.random_bool(0.3) as u8;
        }
        self.stale = 0;
        self.generation = 0;
    }

    pub fn braille(&self, tx: usize, ty: usize) -> (char, u8) {
        let (mut bits, mut age) = (0u32, 0u8);
        for i in 0..8 {
            let idx = (ty * 4 + i % 4) * self.w + tx * 2 + i / 4;
            if let Some(&a) = self.cells.get(idx).filter(|&&a| a > 0) {
                bits += DOTS[i / 4][i % 4];
                age = age.max(a);
            }
        }
        (char::from_u32(0x2800 + bits).unwrap(), age)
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
                self.buf[i] = if live { self.cells[i].saturating_add(1) } else { 0 };
                changed += (alive != live) as usize;
            }
        }
        swap(&mut self.cells, &mut self.buf);
        self.generation += 1;
        self.stale = if changed < self.cells.len() / 33 { self.stale + 1 } else { 0 };
        self.stale > 50
    }
}
