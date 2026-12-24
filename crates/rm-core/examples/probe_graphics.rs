//! Read-only look at the graphics route, the NVIDIA clock offsets and the
//! screen colour state. Nothing here writes.

fn main() {
    println!("cpu is amd: {}", rm_core::machine::cpu_is_amd());
    println!(
        "panel adapter is nvidia: {:?}",
        rm_core::machine::adapter_is_nvidia()
    );
    println!("elevated: {}", rm_core::machine::is_elevated());
    println!("graphics: {:?}", rm_core::gpu_mux::state());
    match rm_core::nvapi_oc::state() {
        Ok(overclock) => println!("overclock: {overclock:?}"),
        Err(failure) => println!("overclock unavailable: {failure:?}"),
    }
    println!("gamma neutral: {:?}", rm_core::colour::gamma_is_neutral());
    println!("colour profiles: {:?}", rm_core::colour::profiles());
    println!("current profile: {:?}", rm_core::colour::current_profile());
    println!("cycling: {}", rm_core::keyboard::cycling());
}
