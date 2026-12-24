//! Runs RMechrevo on the machine's native backend.

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "windows")]
use nsh_platform_windows as platform;

#[cfg(target_os = "windows")]
fn main() -> impl std::process::Termination {
    env_logger::init();
    platform::run_app(
        platform::AppSource::Rust(platform::Root::of::<rmechrevo::App>()),
        platform::AppOptions {
            title: "RMechrevo".to_owned(),
            app_id: "com.sekzerd.rmechrevo".to_owned(),
            size: (1040, 720),
            ..Default::default()
        },
    )
}

#[cfg(not(target_os = "windows"))]
fn main() {
    eprintln!("RMechrevo drives a laptop's embedded controller and only builds on Windows.");
}
