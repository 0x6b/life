mod cell;
mod grid;
mod step;

use std::mem::swap;

pub use cell::CellAge;
use grid::Grid2D;
use rand::{Rng, rng};
use step::Staleness;
pub use step::{Generation, StepOutcome};

const DOTS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
const NEIGHBORS: [(isize, isize); 8] =
    [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BrailleCell {
    pub ch: char,
    pub age: u8,
}

impl BrailleCell {
    pub fn is_empty(self) -> bool {
        self.age == 0
    }
}

pub struct Life {
    cells: Grid2D,
    buf: Grid2D,
    staleness: Staleness,
    pub generation: Generation,
}

impl Life {
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            cells: Grid2D::new(w, h),
            buf: Grid2D::new(w, h),
            staleness: Staleness::new(),
            generation: Generation::default(),
        }
    }

    pub fn new_randomized(w: usize, h: usize) -> Self {
        let mut life = Self::new(w, h);
        life.randomize();
        life
    }

    pub fn randomize(&mut self) {
        let mut r = rng();
        self.cells
            .cells
            .iter_mut()
            .for_each(|cell| *cell = r.random_bool(0.3).into());
        self.staleness.reset();
        self.generation = Generation::default();
    }

    pub fn braille(&self, tx: usize, ty: usize) -> BrailleCell {
        let (bits, age) = (0..8).fold((0u32, 0u8), |(bits, age), i| {
            let x = tx * 2 + i / 4;
            let y = ty * 4 + i % 4;
            self.cells
                .get(x, y)
                .filter(|c| c.is_alive())
                .map(|cell| (bits + DOTS[i / 4][i % 4], age.max(cell.age())))
                .unwrap_or((bits, age))
        });
        BrailleCell { ch: char::from_u32(0x2800 + bits).unwrap(), age }
    }

    pub fn step(&mut self) -> StepOutcome {
        let (w, h) = (self.cells.w, self.cells.h);
        let mut changed = 0usize;

        for (x, y) in self.cells.iter_coords() {
            let neighbors = NEIGHBORS
                .iter()
                .filter(|&&(dx, dy)| {
                    let nx = x.wrapping_add_signed(dx);
                    let ny = y.wrapping_add_signed(dy);
                    self.cells.get(nx, ny).is_some_and(|c| c.is_alive())
                })
                .count();

            let current = self.cells.get(x, y).unwrap();
            let alive = current.is_alive();
            let survives = neighbors == 3 || (neighbors == 2 && alive);

            let next = if survives { current.increment() } else { CellAge::default() };
            self.buf.set(x, y, next);
            changed += (alive != survives) as usize;
        }

        swap(&mut self.cells, &mut self.buf);
        self.generation.increment();
        self.staleness.update(changed, w * h)
    }
}
