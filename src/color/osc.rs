use alacritty_terminal::vte::ansi::Rgb;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OscColorKind {
    Foreground,
    Background,
    Cursor,
}

impl OscColorKind {
    pub fn from_code(code: u8) -> Option<Self> {
        match code {
            10 => Some(Self::Foreground),
            11 => Some(Self::Background),
            12 => Some(Self::Cursor),
            _ => None,
        }
    }
}

pub struct OscColorResponse {
    pub kind: OscColorKind,
    pub rgb: Option<Rgb>,
}

impl OscColorResponse {
    pub fn parse(content: &[u8], rgb_parser: impl Fn(&str) -> Option<Rgb>) -> Option<Self> {
        let text = std::str::from_utf8(content).ok()?;
        let (code, rest) = text.split_once(';')?;
        let code: u8 = code.parse().ok()?;
        let kind = OscColorKind::from_code(code)?;
        Some(Self { kind, rgb: rgb_parser(rest) })
    }
}

pub fn parse_osc_rgb(content: &str) -> Option<Rgb> {
    let value = content.strip_prefix("rgb:")?;
    let mut parts = value.split('/');
    let r = parse_rgb_component(parts.next()?)?;
    let g = parse_rgb_component(parts.next()?)?;
    let b = parse_rgb_component(parts.next()?)?;
    Some(Rgb { r, g, b })
}

fn parse_rgb_component(value: &str) -> Option<u8> {
    let len = value.len();
    if len == 0 || len > 4 {
        return None;
    }
    let max = match len {
        1 => 0xF,
        2 => 0xFF,
        3 => 0xFFF,
        4 => 0xFFFF,
        _ => return None,
    };
    let raw = u32::from_str_radix(value, 16).ok()?;
    let scaled = (raw * 255 + (max / 2)) / max;
    Some(scaled as u8)
}
