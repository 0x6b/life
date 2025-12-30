use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

pub fn encode_key(k: &KeyEvent) -> Option<Vec<u8>> {
    let alt = k.modifiers.contains(KeyModifiers::ALT);
    let with_alt = |mut bytes: Vec<u8>| {
        if alt {
            let mut out = Vec::with_capacity(bytes.len() + 1);
            out.push(0x1b);
            out.append(&mut bytes);
            out
        } else {
            bytes
        }
    };

    match k.code {
        KeyCode::Char(c) => {
            if k.modifiers.contains(KeyModifiers::CONTROL) {
                let ctrl = (c as u8).wrapping_sub(b'a').wrapping_add(1);
                Some(vec![ctrl])
            } else if c == '\n' || c == '\r' {
                Some(with_alt(vec![b'\r']))
            } else {
                let mut buf = [0u8; 4];
                Some(with_alt(c.encode_utf8(&mut buf).as_bytes().to_vec()))
            }
        }
        KeyCode::Enter => Some(with_alt(vec![b'\r'])),
        KeyCode::Backspace => Some(with_alt(vec![0x7f])),
        KeyCode::Tab => Some(with_alt(vec![b'\t'])),
        KeyCode::BackTab => Some(with_alt(b"\x1b[Z".to_vec())),
        KeyCode::Esc => Some(vec![0x1b]),
        KeyCode::Up => Some(b"\x1b[A".to_vec()),
        KeyCode::Down => Some(b"\x1b[B".to_vec()),
        KeyCode::Right => Some(b"\x1b[C".to_vec()),
        KeyCode::Left => Some(b"\x1b[D".to_vec()),
        KeyCode::Home => Some(b"\x1b[H".to_vec()),
        KeyCode::End => Some(b"\x1b[F".to_vec()),
        KeyCode::Delete => Some(b"\x1b[3~".to_vec()),
        _ => None,
    }
}
