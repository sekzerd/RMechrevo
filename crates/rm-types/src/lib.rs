//! The data RMechrevo passes between its Windows backend and its UI.
//!
//! Nothing here touches the system: the models are plain values with
//! `PartialEq`, so the UI's signals can compare two samples and the backend
//! can build them on a worker thread.

mod error;
mod model;

pub use error::{Failure, Result};
pub use model::{
    BatteryState, ClockOffset, ColourPreset, DisplayState, Fans, GpuRoute, GpuState,
    KEYBOARD_MAX_CHANNEL, KEYBOARD_MAX_LEVEL, KeyboardEffect, KeyboardState, Machine, Overclock,
    PerfMode, PowerLimits, Telemetry, mode_from_visual,
};
