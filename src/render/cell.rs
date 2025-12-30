use alacritty_terminal::term::cell::Flags as AlacrittyFlags;
use bitflags::bitflags;
use crossterm::style::{Attribute, Color};

bitflags! {
    #[derive(Clone, Copy, PartialEq, Eq, Default)]
    pub struct CellFlags: u8 {
        const BOLD            = 0b0_0001;
        const DIM             = 0b0_0010;
        const ITALIC          = 0b0_0100;
        const UNDERLINE       = 0b0_1000;
        const WIDE_CHAR_SPACER = 0b1_0000;
    }
}

impl CellFlags {
    const FLAG_ATTRS: [(CellFlags, Attribute); 4] = [
        (CellFlags::BOLD, Attribute::Bold),
        (CellFlags::DIM, Attribute::Dim),
        (CellFlags::ITALIC, Attribute::Italic),
        (CellFlags::UNDERLINE, Attribute::Underlined),
    ];

    pub fn attributes(self) -> impl Iterator<Item = Attribute> {
        Self::FLAG_ATTRS
            .into_iter()
            .filter(move |(flag, _)| self.contains(*flag))
            .map(|(_, attr)| attr)
    }
}

impl From<AlacrittyFlags> for CellFlags {
    fn from(flags: AlacrittyFlags) -> Self {
        let mut result = Self::empty();
        if flags.contains(AlacrittyFlags::BOLD) {
            result |= Self::BOLD;
        }
        if flags.contains(AlacrittyFlags::DIM) {
            result |= Self::DIM;
        }
        if flags.contains(AlacrittyFlags::ITALIC) {
            result |= Self::ITALIC;
        }
        if flags.contains(AlacrittyFlags::UNDERLINE) {
            result |= Self::UNDERLINE;
        }
        result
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
