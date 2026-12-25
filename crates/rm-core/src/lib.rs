//! The Windows side of RMechrevo.
//!
//! The control path is the EC the vendor firmware exposes through the ACPI
//! driver (`\\.\ACPIDriver`, the `UWACPIDriver` package L-Mechrevo installs):
//! one address in, one byte out, no kernel component of our own. Everything
//! that changes hardware lives behind a small, explicit function so the UI
//! never guesses a register.

pub mod autostart;
pub mod battery;
pub mod colour;
pub mod display;
pub mod ec;
pub mod fans;
pub mod gpu_mux;
pub mod keyboard;
pub mod limits;
pub mod machine;
pub mod nvapi_oc;
pub mod pawnio;
pub mod perf;
pub mod telemetry;

#[cfg(windows)]
mod nvml;
