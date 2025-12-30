mod cell;
mod life;
mod term;

pub use cell::TermCell;
pub use life::{render_border_footer, render_border_frame, render_life, render_status};
pub use term::{palette_changed, render_term};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RenderMode {
    force: bool,
}

impl RenderMode {
    pub const NORMAL: Self = Self { force: false };
    pub const FORCE: Self = Self { force: true };

    pub fn should_render<T: PartialEq>(self, prev: &T, cur: &T) -> bool {
        self.force || prev != cur
    }
}
