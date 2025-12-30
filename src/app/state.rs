use std::time::Duration;

use bitflags::bitflags;

#[derive(Debug, Clone, Copy)]
pub struct Focus(Duration);

impl Focus {
    pub fn active(base_ms: u64) -> Self {
        Self(Duration::from_millis(base_ms))
    }

    pub fn delay(self) -> Duration {
        self.0
    }

    pub fn set_active(&mut self, base_ms: u64) {
        self.0 = Duration::from_millis(base_ms);
    }

    pub fn set_inactive(&mut self, base_ms: u64) {
        self.0 = Duration::from_millis(base_ms.saturating_mul(5));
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
