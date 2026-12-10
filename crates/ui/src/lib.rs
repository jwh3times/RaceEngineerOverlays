//! reo's drawing layer: the style table that carries a theme, plain geometry
//! in device-independent pixels, and (on Windows) a Direct2D and DirectWrite
//! canvas that widgets draw on, with the [`Widget`] trait they implement.
//!
//! It knows nothing of windows, monitors or sims, so a widget can be drawn
//! offscreen in a test ([`Offscreen`]).

mod geom;
mod style;

pub use geom::{Rect, Size};
pub use style::{Colors, Font, Metrics, RelativeColumn, RelativeStyle, Rgba, Style};

#[cfg(windows)]
mod d2d;

#[cfg(windows)]
pub use d2d::{Align, Canvas, Gpu, Offscreen, Result, Text, Widget};
