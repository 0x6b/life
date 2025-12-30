use super::cell::CellAge;

pub struct Grid2D {
    pub(super) w: usize,
    pub(super) h: usize,
    pub(super) cells: Box<[CellAge]>,
}

impl Grid2D {
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            cells: vec![CellAge::default(); w * h].into(),
        }
    }

    pub fn get(&self, x: usize, y: usize) -> Option<CellAge> {
        if x < self.w && y < self.h { Some(self.cells[y * self.w + x]) } else { None }
    }

    pub fn set(&mut self, x: usize, y: usize, val: CellAge) {
        if x < self.w && y < self.h {
            self.cells[y * self.w + x] = val;
        }
    }

    pub fn iter_coords(&self) -> impl Iterator<Item = (usize, usize)> {
        let (w, h) = (self.w, self.h);
        (0..h).flat_map(move |y| (0..w).map(move |x| (x, y)))
    }
}
