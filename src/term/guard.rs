use std::io::{Result, stdout};

use crossterm::{
    cursor::Show,
    event::{DisableFocusChange, EnableFocusChange},
    execute,
    terminal::{
        Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode,
        enable_raw_mode,
    },
};

pub struct TermGuard;

impl TermGuard {
    pub fn new() -> Result<Self> {
        execute!(stdout(), EnterAlternateScreen, Clear(ClearType::All), EnableFocusChange)?;
        enable_raw_mode()?;
        Ok(Self)
    }
}

impl Drop for TermGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(stdout(), Show, LeaveAlternateScreen, DisableFocusChange);
    }
}
