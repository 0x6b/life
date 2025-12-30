pub struct Layout {
    pub term_w: usize,
    pub term_h: usize,
    pub life_w: usize,
    pub life_h: usize,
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
        Self { term_w, term_h, life_w, life_h, box_h }
    }

    pub fn life_cell_w(&self) -> usize {
        self.life_w * 2
    }

    pub fn life_cell_h(&self) -> usize {
        self.life_h * 4
    }

    pub fn life_x(&self) -> u16 {
        self.term_w as u16 + 1
    }
}
