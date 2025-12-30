use alacritty_terminal::vte::ansi::Rgb;

const ANSI16: [Rgb; 16] = [
    Rgb { r: 0, g: 0, b: 0 },
    Rgb { r: 205, g: 0, b: 0 },
    Rgb { r: 0, g: 205, b: 0 },
    Rgb { r: 205, g: 205, b: 0 },
    Rgb { r: 0, g: 0, b: 238 },
    Rgb { r: 205, g: 0, b: 205 },
    Rgb { r: 0, g: 205, b: 205 },
    Rgb { r: 229, g: 229, b: 229 },
    Rgb { r: 127, g: 127, b: 127 },
    Rgb { r: 255, g: 0, b: 0 },
    Rgb { r: 0, g: 255, b: 0 },
    Rgb { r: 255, g: 255, b: 0 },
    Rgb { r: 92, g: 92, b: 255 },
    Rgb { r: 255, g: 0, b: 255 },
    Rgb { r: 0, g: 255, b: 255 },
    Rgb { r: 255, g: 255, b: 255 },
];

pub fn xterm_color(index: u8) -> Rgb {
    match index {
        0..=15 => ANSI16[index as usize],
        16..=231 => cube_color(index - 16),
        232..=255 => grayscale(index - 232),
    }
}

fn cube_color(i: u8) -> Rgb {
    const STEPS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    let r = i / 36;
    let g = (i % 36) / 6;
    let b = i % 6;
    Rgb {
        r: STEPS[r as usize],
        g: STEPS[g as usize],
        b: STEPS[b as usize],
    }
}

fn grayscale(i: u8) -> Rgb {
    let shade = 8 + i * 10;
    Rgb { r: shade, g: shade, b: shade }
}
