use alacritty_terminal::vte::ansi::Rgb;

#[derive(Debug, Clone, Copy)]
pub struct ColorDefaults {
    pub fg: Rgb,
    pub bg: Rgb,
    pub cursor: Rgb,
}

impl ColorDefaults {
    pub const fn fallback() -> Self {
        Self {
            fg: Rgb { r: 255, g: 255, b: 255 },
            bg: Rgb { r: 0, g: 0, b: 0 },
            cursor: Rgb { r: 255, g: 255, b: 255 },
        }
    }
}

impl Default for ColorDefaults {
    fn default() -> Self {
        Self::fallback()
    }
}
