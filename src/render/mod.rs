mod cell;
mod life;
mod term;

use std::marker::PhantomData;

pub use cell::TermCell;
pub use life::{render_border_footer, render_border_frame, render_life, render_status};
pub use term::{palette_changed, render_term};

#[derive(Debug, Clone, Copy)]
pub struct Normal;

#[derive(Debug, Clone, Copy)]
pub struct Force;

pub trait RenderStrategy: Copy {
    fn should_render<T: PartialEq>(prev: &T, cur: &T) -> bool;
}

impl RenderStrategy for Normal {
    #[inline]
    fn should_render<T: PartialEq>(prev: &T, cur: &T) -> bool {
        prev != cur
    }
}

impl RenderStrategy for Force {
    #[inline]
    fn should_render<T: PartialEq>(_prev: &T, _cur: &T) -> bool {
        true
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RenderMode<S: RenderStrategy = Normal>(PhantomData<S>);

impl RenderMode<Normal> {
    pub const NORMAL: Self = Self(PhantomData);
}

impl RenderMode<Force> {
    pub const FORCE: Self = Self(PhantomData);
}

impl<S: RenderStrategy> RenderMode<S> {
    #[inline]
    pub fn should_render<T: PartialEq>(self, prev: &T, cur: &T) -> bool {
        S::should_render(prev, cur)
    }
}

#[derive(Debug, Clone, Copy)]
pub enum DynRenderMode {
    Normal,
    Force,
}

impl DynRenderMode {
    #[inline]
    pub fn apply<R>(self, f: impl Renderer<R>) -> R {
        match self {
            Self::Normal => f.render(RenderMode::NORMAL),
            Self::Force => f.render(RenderMode::FORCE),
        }
    }
}

pub trait Renderer<R> {
    fn render<S: RenderStrategy>(self, mode: RenderMode<S>) -> R;
}
