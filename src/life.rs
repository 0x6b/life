use std::mem::swap;

use rand::{Rng, rng};

const DOTS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
const NEIGHBORS: [(isize, isize); 8] =
    [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct CellAge(u8);

impl CellAge {
    pub fn is_alive(self) -> bool {
        self.0 > 0
    }

    pub fn age(self) -> u8 {
        self.0
    }

    fn increment(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

pub struct Grid2D {
    w: usize,
    h: usize,
    cells: Box<[CellAge]>,
}

impl Grid2D {
    fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            cells: vec![CellAge::default(); w * h].into(),
        }
    }

    fn get(&self, x: usize, y: usize) -> Option<CellAge> {
        if x < self.w && y < self.h { Some(self.cells[y * self.w + x]) } else { None }
    }

    fn set(&mut self, x: usize, y: usize, val: CellAge) {
        if x < self.w && y < self.h {
            self.cells[y * self.w + x] = val;
        }
    }

    fn iter_coords(&self) -> impl Iterator<Item = (usize, usize)> {
        let w = self.w;
        let h = self.h;
        (0..h).flat_map(move |y| (0..w).map(move |x| (x, y)))
    }
}

pub enum StepOutcome {
    Normal,
    Stale,
}

struct Staleness(usize);

impl Staleness {
    const THRESHOLD: usize = 50;
    const CHANGE_RATIO: usize = 33;

    fn new() -> Self {
        Self(0)
    }

    fn update(&mut self, changed: usize, total: usize) -> StepOutcome {
        if changed < total / Self::CHANGE_RATIO {
            self.0 += 1;
        } else {
            self.0 = 0;
        }
        if self.0 > Self::THRESHOLD { StepOutcome::Stale } else { StepOutcome::Normal }
    }

    fn reset(&mut self) {
        self.0 = 0;
    }
}

pub struct Life {
    cells: Grid2D,
    buf: Grid2D,
    staleness: Staleness,
    pub generation: usize,
}

impl Life {
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            cells: Grid2D::new(w, h),
            buf: Grid2D::new(w, h),
            staleness: Staleness::new(),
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
        for cell in &mut *self.cells.cells {
            *cell = CellAge(r.random_bool(0.3) as u8);
        }
        self.staleness.reset();
        self.generation = 0;
    }

    pub fn braille(&self, tx: usize, ty: usize) -> (char, u8) {
        let (mut bits, mut age) = (0u32, 0u8);
        for i in 0..8 {
            let x = tx * 2 + i / 4;
            let y = ty * 4 + i % 4;
            if let Some(cell) = self.cells.get(x, y)
                && cell.is_alive()
            {
                bits += DOTS[i / 4][i % 4];
                age = age.max(cell.age());
            }
        }
        (char::from_u32(0x2800 + bits).unwrap(), age)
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
        self.generation += 1;
        self.staleness.update(changed, w * h)
    }
}
