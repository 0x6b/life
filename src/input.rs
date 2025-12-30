use std::borrow::Cow;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

pub fn encode_key(k: &KeyEvent) -> Option<Cow<'static, [u8]>> {
    let alt = k.modifiers.contains(KeyModifiers::ALT);
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);

    let with_alt = |bytes: &'static [u8]| -> Cow<'static, [u8]> {
        if alt {
            let mut out = Vec::with_capacity(bytes.len() + 1);
            out.push(0x1b);
            out.extend_from_slice(bytes);
            Cow::Owned(out)
        } else {
            Cow::Borrowed(bytes)
        }
    };

    match k.code {
        KeyCode::Char(c) => {
            if ctrl {
                // Normalize to lowercase for Ctrl+Shift handling
                let lower = c.to_ascii_lowercase();
                if lower.is_ascii_lowercase() {
                    // ASCII letter: compute control code
                    let ctrl_byte = (lower as u8) - b'a' + 1;
                    Some(if alt {
                        Cow::Owned(vec![0x1b, ctrl_byte])
                    } else {
                        Cow::Owned(vec![ctrl_byte])
                    })
                } else {
                    // Non-ASCII or non-letter with Ctrl: passthrough raw
                    encode_char(c, alt)
                }
            } else if c == '\n' || c == '\r' {
                Some(with_alt(b"\r"))
            } else {
                encode_char(c, alt)
            }
        }
        KeyCode::Enter => Some(with_alt(b"\r")),
        KeyCode::Backspace => Some(with_alt(b"\x7f")),
        KeyCode::Tab => Some(with_alt(b"\t")),
        KeyCode::BackTab => Some(with_alt(b"\x1b[Z")),
        KeyCode::Esc => Some(Cow::Borrowed(b"\x1b")),
        KeyCode::Up => Some(with_alt(b"\x1b[A")),
        KeyCode::Down => Some(with_alt(b"\x1b[B")),
        KeyCode::Right => Some(with_alt(b"\x1b[C")),
        KeyCode::Left => Some(with_alt(b"\x1b[D")),
        KeyCode::Home => Some(with_alt(b"\x1b[H")),
        KeyCode::End => Some(with_alt(b"\x1b[F")),
        KeyCode::Delete => Some(with_alt(b"\x1b[3~")),
        KeyCode::PageUp => Some(with_alt(b"\x1b[5~")),
        KeyCode::PageDown => Some(with_alt(b"\x1b[6~")),
        KeyCode::Insert => Some(with_alt(b"\x1b[2~")),
        KeyCode::F(n) => encode_function_key(n, alt),
        _ => None,
    }
}

fn encode_char(c: char, alt: bool) -> Option<Cow<'static, [u8]>> {
    let mut buf = [0u8; 4];
    let bytes = c.encode_utf8(&mut buf).as_bytes().to_vec();
    Some(if alt {
        let mut out = Vec::with_capacity(bytes.len() + 1);
        out.push(0x1b);
        out.extend_from_slice(&bytes);
        Cow::Owned(out)
    } else {
        Cow::Owned(bytes)
    })
}

fn encode_function_key(n: u8, alt: bool) -> Option<Cow<'static, [u8]>> {
    let seq: &'static [u8] = match n {
        1 => b"\x1bOP",
        2 => b"\x1bOQ",
        3 => b"\x1bOR",
        4 => b"\x1bOS",
        5 => b"\x1b[15~",
        6 => b"\x1b[17~",
        7 => b"\x1b[18~",
        8 => b"\x1b[19~",
        9 => b"\x1b[20~",
        10 => b"\x1b[21~",
        11 => b"\x1b[23~",
        12 => b"\x1b[24~",
        _ => return None,
    };
    Some(if alt {
        let mut out = Vec::with_capacity(seq.len() + 1);
        out.push(0x1b);
        out.extend_from_slice(seq);
        Cow::Owned(out)
    } else {
        Cow::Borrowed(seq)
    })
}
