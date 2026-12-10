//! reo's widgets, one module each. A widget builds a view of what it will
//! draw from the telemetry service's [`Snapshot`](reo_service::Snapshot), and
//! draws that view with `reo-ui`. It never depends on a sim crate or on the
//! overlay runtime.

pub mod relative;

pub use relative::Relative;
