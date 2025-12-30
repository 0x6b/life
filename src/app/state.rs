use std::{marker::PhantomData, time::Duration};

use bitflags::bitflags;

#[derive(Debug, Clone, Copy)]
pub struct Active;

#[derive(Debug, Clone, Copy)]
pub struct Inactive;

pub trait FocusState: Copy {
    const MULTIPLIER: u64;
}

impl FocusState for Active {
    const MULTIPLIER: u64 = 1;
}

impl FocusState for Inactive {
    const MULTIPLIER: u64 = 5;
}

#[derive(Debug, Clone, Copy)]
pub struct Focus<S: FocusState> {
    base_ms: u64,
    _state: PhantomData<S>,
}

impl<S: FocusState> Focus<S> {
    pub fn delay(&self) -> Duration {
        Duration::from_millis(self.base_ms.saturating_mul(S::MULTIPLIER))
    }
}

impl Focus<Active> {
    pub fn new(base_ms: u64) -> Self {
        Self { base_ms, _state: PhantomData }
    }

    pub fn to_inactive(self) -> Focus<Inactive> {
        Focus { base_ms: self.base_ms, _state: PhantomData }
    }
}

impl Focus<Inactive> {
    pub fn to_active(self) -> Focus<Active> {
        Focus { base_ms: self.base_ms, _state: PhantomData }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum DynFocus {
    Active(Focus<Active>),
    Inactive(Focus<Inactive>),
}

impl DynFocus {
    pub fn active(base_ms: u64) -> Self {
        Self::Active(Focus::new(base_ms))
    }

    pub fn delay(&self) -> Duration {
        match self {
            Self::Active(f) => f.delay(),
            Self::Inactive(f) => f.delay(),
        }
    }

    pub fn set_active(&mut self) {
        *self = match *self {
            Self::Active(f) => Self::Active(f),
            Self::Inactive(f) => Self::Active(f.to_active()),
        };
    }

    pub fn set_inactive(&mut self) {
        *self = match *self {
            Self::Active(f) => Self::Inactive(f.to_inactive()),
            Self::Inactive(f) => Self::Inactive(f),
        };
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

impl DirtyFlags {
    pub fn plan(self, life_dirty: bool) -> DrawPlan {
        let force = self.contains(Self::REDRAW);
        DrawPlan {
            term: force || self.contains(Self::TERM),
            life: force || life_dirty,
            border: self.contains(Self::BORDER),
            force,
        }
    }

    pub fn clear_frame(&mut self) {
        self.remove(Self::REDRAW | Self::TERM);
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DrawPlan {
    pub term: bool,
    pub life: bool,
    pub border: bool,
    pub force: bool,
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
