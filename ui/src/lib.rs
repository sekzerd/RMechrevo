//! RMechrevo: a Rust control console for MECHREVO / Tongfang laptops on
//! Native Shell.
//!
//! The UI is this crate; everything that touches hardware is in `rm-core`
//! (the ACPI EC bridge, power modes, the battery ceiling, fans, the panel and
//! telemetry). The original C# app this ports is `E:\Code\CS\L-Mechrevo`.

#![allow(clippy::field_reassign_with_default)]

mod app;
mod format;
mod i18n;
mod nav;
mod pages;
mod settings;
mod shell;
mod state;
mod theme;
mod ui;

use nsh_core::prelude::*;

/// The crate's UI set (`nsh.json` `"rust"`): the root the window mounts.
#[native_module("rmechrevo/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

/// The application's root component: the window and its pages.
pub use app::App;
