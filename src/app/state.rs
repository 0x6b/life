use std::time::Duration;

use bitflags::bitflags;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Active,
    Inactive,
}

impl Focus {
    pub fn delay(self, delays: &FocusDelays) -> Duration {
        match self {
            Focus::Active => delays.active,
            Focus::Inactive => delays.inactive,
        }
    }
}

pub struct FocusDelays {
    active: Duration,
    inactive: Duration,
}

impl FocusDelays {
    pub fn new(base_ms: u64) -> Self {
        Self {
            active: Duration::from_millis(base_ms),
            inactive: Duration::from_millis(base_ms.saturating_mul(5)),
        }
    }
}

bitflags! {
    #[derive(Clone, Copy, PartialEq, Eq, Default)]
    pub struct DirtyFlags: u8 {
        const REDRAW = 0b001;
        const BORDER = 0b010;
        const TERM   = 0b100;
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct LifeStepper(u8);

impl LifeStepper {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn tick(&mut self) -> bool {
        self.0 = self.0.wrapping_add(1);
        self.0.is_multiple_of(3)
    }
}
