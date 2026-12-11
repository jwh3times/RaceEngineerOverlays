//! The overlay runtime: one click-through window and DirectComposition
//! surface per monitor in use, drawn by one render thread that is paced to
//! each display.
//!
//! The runtime knows nothing of sims or of what widgets show. The app gives
//! [`spawn`] a [`Source`] of the newest data and a loader of the
//! [`Settings`]: the widgets that draw from the source, with their places,
//! and the theme they draw in. The render thread reads the source when it is woken
//! ([`Wake`]), brings every widget up to date, and redraws a surface only
//! when something on it changed and its swap chain can take a frame.
//!
//! The render thread calls the loader at start, on [`Running::reload`], and
//! when the displays change (a monitor added or removed, or a resolution or
//! scaling change). Each time it places the widgets on the monitors connected
//! then with [`place::place`], a pure function, and rebuilds its surfaces. A
//! monitor with no widget gets no surface.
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
