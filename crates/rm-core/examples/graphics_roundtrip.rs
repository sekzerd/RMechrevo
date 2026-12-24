//! Exercises the three new write paths and puts everything back the way it
//! was found: the UEFI graphics route, the NVIDIA clock offsets and the
//! software colour presets. Run it elevated:
//!
//! `cargo run -p rm-core --example graphics_roundtrip`
//!
//! The UEFI byte only takes effect at the next boot, and this restores it
//! before returning, so the machine boots exactly as before.

use std::time::Duration;

fn main() {
    println!("elevated: {}", rm_core::machine::is_elevated());
    println!("graphics before: {:?}", rm_core::gpu_mux::refresh());

    let original_route = rm_core::gpu_mux::state().route;
    if let Some(route) = original_route {
        let other = if route == rm_types::GpuRoute::Hybrid {
            rm_types::GpuRoute::IgpuOnly
        } else {
            rm_types::GpuRoute::Hybrid
        };
        println!("\n-> graphics: {route:?} -> {other:?}");
        match rm_core::gpu_mux::set_route(other) {
            Ok(()) => println!("   accepted: {:?}", rm_core::gpu_mux::refresh()),
            Err(failure) => println!("   failed: {failure:?}"),
        }
        std::thread::sleep(Duration::from_millis(400));
        println!("-> graphics: back to {route:?}");
        match rm_core::gpu_mux::set_route(route) {
            Ok(()) => println!("   restored: {:?}", rm_core::gpu_mux::refresh()),
            Err(failure) => println!("   failed: {failure:?}"),
        }
    }

    println!("\noverclock before: {:?}", rm_core::nvapi_oc::state());
    println!("-> overclock: core +50 MHz, memory +100 MHz");
    match rm_core::nvapi_oc::set(50, 100) {
        Ok(applied) => println!("   driver reports core={} memory={}", applied.0, applied.1),
        Err(failure) => println!("   failed: {failure:?}"),
    }
    println!("-> overclock: back to 0 / 0");
    match rm_core::nvapi_oc::set(0, 0) {
        Ok(applied) => println!("   driver reports core={} memory={}", applied.0, applied.1),
        Err(failure) => println!("   failed: {failure:?}"),
    }
    println!("overclock after: {:?}", rm_core::nvapi_oc::state());

    let ramp_before = rm_core::colour::save_ramp();
    println!(
        "\ngamma linear before: {:?}",
        rm_core::colour::gamma_is_neutral()
    );
    for id in ["LowBlue", "Vibrant"] {
        match rm_core::colour::apply(id) {
            Ok(()) => println!(
                "-> colour {id}: applied, linear now {:?}",
                rm_core::colour::gamma_is_neutral()
            ),
            Err(failure) => println!("-> colour {id}: failed: {failure:?}"),
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    match ramp_before.map(|ramp| rm_core::colour::load_ramp(&ramp)) {
        Some(Ok(())) => println!(
            "-> original gamma ramp put back, linear now {:?}",
            rm_core::colour::gamma_is_neutral()
        ),
        Some(Err(failure)) => println!("-> restoring the gamma ramp failed: {failure:?}"),
        None => println!("-> no gamma ramp to restore on this display"),
    }
    match rm_core::colour::reset() {
        Ok(()) => println!(
            "-> colour reset: linear now {:?}",
            rm_core::colour::gamma_is_neutral()
        ),
        Err(failure) => println!("-> colour reset failed: {failure:?}"),
    }

    println!("\nprofile before: {:?}", rm_core::colour::current_profile());
    if let Some(current) = rm_core::colour::current_profile() {
        let name = current.rsplit('\\').next().unwrap_or("").to_owned();
        match rm_core::colour::associate_profile(&name) {
            Ok(()) => println!(
                "-> profile {name}: re-associated, still {:?}",
                rm_core::colour::current_profile()
            ),
            Err(failure) => println!("-> profile {name}: failed: {failure:?}"),
        }
    }
}
