//! The overlay runtime: one click-through window and DirectComposition
//! surface per monitor in use, drawn by one render thread that is paced to
//! each display.
//!
//! The runtime knows nothing of sims or of what widgets show. The app gives
//! it a [`Source`] of the newest data and the widgets that draw from it; the
//! render thread reads the source when it is woken ([`Wake`]), brings every
//! widget up to date, and redraws a surface only when something on it changed
//! and its swap chain can take a frame.
//!
//! Where each widget goes comes from the app's layout, placed on the monitors
//! connected now by [`place::place`], a pure function. A monitor with no
//! widget gets no surface. When the displays change (a monitor added or
//! removed, or a resolution or scaling change), the render thread loads the
//! layout again, places it again and rebuilds its surfaces.
//!
//! [`place`] and [`frames`] build on every platform; the runtime is Windows
//! only.

pub mod frames;
pub mod place;

#[cfg(windows)]
mod render;
#[cfg(windows)]
mod runtime;
#[cfg(windows)]
mod window;

#[cfg(windows)]
pub use runtime::*;
