#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct CellAge(u8);

impl CellAge {
    pub fn is_alive(self) -> bool {
        self.0 > 0
    }

    pub fn age(self) -> u8 {
        self.0
    }

    pub fn increment(self) -> Self {
        Self(self.0.saturating_add(1))
    }

    pub fn from_bool(alive: bool) -> Self {
        Self(alive as u8)
    }
}
