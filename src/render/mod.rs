mod cell;
mod life;
mod term;

pub use cell::TermCell;
pub use life::{render_border_footer, render_border_frame, render_life, render_status};
pub use term::{palette_changed, render_term};
