mod life;
mod term;

pub use life::{render_border_footer, render_border_frame, render_life, render_status};
pub use term::{TermCell, palette_changed, render_term};
