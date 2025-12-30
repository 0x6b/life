#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub enum StepOutcome {
    Normal,
    Stale,
}

impl StepOutcome {
    pub fn is_stale(self) -> bool {
        matches!(self, Self::Stale)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Generation(pub usize);

impl Generation {
    pub fn increment(&mut self) {
        self.0 += 1;
    }
}

pub(super) struct Staleness(usize);

impl Staleness {
    const THRESHOLD: usize = 50;
    const CHANGE_RATIO: usize = 33;

    pub fn new() -> Self {
        Self(0)
    }

    pub fn update(&mut self, changed: usize, total: usize) -> StepOutcome {
        if changed < total / Self::CHANGE_RATIO {
            self.0 += 1;
        } else {
            self.0 = 0;
        }
        if self.0 > Self::THRESHOLD { StepOutcome::Stale } else { StepOutcome::Normal }
    }

    pub fn reset(&mut self) {
        self.0 = 0;
    }
}
