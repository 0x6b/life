use bitflags::bitflags;
use crossterm::style::Color;

bitflags! {
    #[derive(Clone, Copy, PartialEq, Eq, Default)]
    pub struct CellFlags: u8 {
        const BOLD      = 0b0001;
        const DIM       = 0b0010;
        const ITALIC    = 0b0100;
        const UNDERLINE = 0b1000;
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CellStyle {
    pub fg: Color,
    pub bg: Color,
    pub flags: CellFlags,
}

impl Default for CellStyle {
    fn default() -> Self {
        Self {
            fg: Color::Reset,
            bg: Color::Reset,
            flags: CellFlags::empty(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct TermCell {
    pub ch: char,
    pub style: CellStyle,
}

impl Default for TermCell {
    fn default() -> Self {
        Self { ch: ' ', style: CellStyle::default() }
    }
}
