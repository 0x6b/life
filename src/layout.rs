#[derive(Debug, Clone, Copy, Default)]
pub struct Size {
    pub w: usize,
    pub h: usize,
}

impl Size {
    pub const fn new(w: usize, h: usize) -> Self {
        Self { w, h }
    }

    pub fn area(self) -> usize {
        self.w * self.h
    }
}

pub struct Layout {
    pub term: Size,
    pub life: Size,
    pub life_cells: Size,
    pub box_h: usize,
}

impl Layout {
    pub fn from_size(w: u16, h: u16) -> Self {
        let term_w = w as usize * 3 / 4;
        let right_w = w as usize - term_w;
        let term_h = h as usize;
        let box_h = term_h.saturating_sub(1);
        let life_w = right_w.saturating_sub(3);
        let life_h = term_h.saturating_sub(3);
        Self {
            term: Size::new(term_w, term_h),
            life: Size::new(life_w, life_h),
            life_cells: Size::new(life_w * 2, life_h * 4),
            box_h,
        }
    }

    pub fn life_x(&self) -> u16 {
        self.term.w as u16 + 1
    }
}
