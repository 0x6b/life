use std::borrow::Cow;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

pub fn encode_key(k: &KeyEvent) -> Option<Cow<'static, [u8]>> {
    let alt = k.modifiers.contains(KeyModifiers::ALT);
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
            if k.modifiers.contains(KeyModifiers::CONTROL) {
                let ctrl = (c as u8).wrapping_sub(b'a').wrapping_add(1);
                Some(Cow::Owned(vec![ctrl]))
            } else if c == '\n' || c == '\r' {
                Some(with_alt(b"\r"))
            } else {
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
        }
        KeyCode::Enter => Some(with_alt(b"\r")),
        KeyCode::Backspace => Some(with_alt(b"\x7f")),
        KeyCode::Tab => Some(with_alt(b"\t")),
        KeyCode::BackTab => Some(with_alt(b"\x1b[Z")),
        KeyCode::Esc => Some(Cow::Borrowed(b"\x1b")),
        KeyCode::Up => Some(Cow::Borrowed(b"\x1b[A")),
        KeyCode::Down => Some(Cow::Borrowed(b"\x1b[B")),
        KeyCode::Right => Some(Cow::Borrowed(b"\x1b[C")),
        KeyCode::Left => Some(Cow::Borrowed(b"\x1b[D")),
        KeyCode::Home => Some(Cow::Borrowed(b"\x1b[H")),
        KeyCode::End => Some(Cow::Borrowed(b"\x1b[F")),
        KeyCode::Delete => Some(Cow::Borrowed(b"\x1b[3~")),
        _ => None,
    }
}
