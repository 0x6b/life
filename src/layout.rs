use std::{
    error::Error,
    fmt,
    fmt::{Display, Formatter},
};

#[derive(Debug, Clone, Copy, Default)]
pub struct Size {
    pub w: usize,
    pub h: usize,
}

#[derive(Debug)]
pub struct TerminalTooSmall {
    pub actual: Size,
    pub minimum: Size,
}

impl Display for TerminalTooSmall {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Terminal too small: need {}x{}, got {}x{}",
            self.minimum.w, self.minimum.h, self.actual.w, self.actual.h
        )
    }
}

impl Error for TerminalTooSmall {}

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
    /// Minimum terminal width: enough for terminal panel + life panel with 1x1 content
    /// term_w = w * 3/4, right_w = w - term_w, life_w = right_w - 3
    /// For life_w >= 1: need right_w >= 4, so w >= 16
    pub const MIN_WIDTH: u16 = 16;

    /// Minimum terminal height: borders (2) + life content (1) + status bar (1) = 4
    pub const MIN_HEIGHT: u16 = 4;

    pub fn from_size(w: u16, h: u16) -> Result<Self, TerminalTooSmall> {
        if w < Self::MIN_WIDTH || h < Self::MIN_HEIGHT {
            return Err(TerminalTooSmall {
                actual: Size::new(w as usize, h as usize),
                minimum: Size::new(Self::MIN_WIDTH as usize, Self::MIN_HEIGHT as usize),
            });
        }

        let term_w = w as usize * 3 / 4;
        let right_w = w as usize - term_w;
        let term_h = h as usize;
        let box_h = term_h - 1;
        let life_w = right_w - 3;
        let life_h = term_h - 3;
        Ok(Self {
            term: Size::new(term_w, term_h),
            life: Size::new(life_w, life_h),
            life_cells: Size::new(life_w * 2, life_h * 4),
            box_h,
        })
    }

    pub fn life_x(&self) -> u16 {
        self.term.w as u16 + 1
    }
}
