use std::io::Result;

use alacritty_terminal::{event::WindowSize, event_loop::Msg, term::test::TermSize};
use crossterm::{
    event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute,
    terminal::{Clear, ClearType},
};

use super::{App, state::DirtyFlags};
use crate::{
    input::encode_key,
    layout::Layout,
    life::{BrailleCell, Life},
    render::TermCell,
};

impl App {
    pub fn on_event(&mut self, ev: Event) -> Result<bool> {
        match ev {
            Event::Key(k) if k.kind == KeyEventKind::Press => self.on_key(k),
            Event::Resize(w, h) => {
                self.on_resize(w, h)?;
                Ok(false)
            }
            Event::FocusGained => {
                self.focus.set_active();
                self.dirty |= DirtyFlags::REDRAW;
                Ok(false)
            }
            Event::FocusLost => {
                self.focus.set_inactive();
                Ok(false)
            }
            _ => Ok(false),
        }
    }

    fn on_key(&mut self, k: KeyEvent) -> Result<bool> {
        match k.code {
            KeyCode::Char('q') if k.modifiers.contains(KeyModifiers::CONTROL) => Ok(true),
            KeyCode::F(5) => {
                self.life.randomize();
                self.dirty |= DirtyFlags::REDRAW;
                Ok(false)
            }
            _ => {
                if let Some(bytes) = encode_key(&k) {
                    let _ = self.tx.send(Msg::Input(bytes.into_owned().into()));
                }
                Ok(false)
            }
        }
    }

    fn on_resize(&mut self, w: u16, h: u16) -> Result<()> {
        self.layout = Layout::from_size(w, h)
            .map_err(|e| std::io::Error::other(e.to_string()))?;

        let win = WindowSize {
            num_cols: self.layout.term.w as u16,
            num_lines: self.layout.term.h as u16,
            cell_width: 1,
            cell_height: 1,
        };
        let _ = self.tx.send(Msg::Resize(win));
        self.term
            .lock()
            .resize(TermSize::new(self.layout.term.w, self.layout.term.h));

        self.life = Life::new_randomized(self.layout.life_cells.w, self.layout.life_cells.h);
        self.life_prev = vec![BrailleCell::default(); self.layout.life.area()].into();
        self.term_prev = vec![TermCell::default(); self.layout.term.area()].into();

        execute!(self.out, Clear(ClearType::All))?;
        self.dirty = DirtyFlags::REDRAW | DirtyFlags::BORDER;
        Ok(())
    }
}
