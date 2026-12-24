//! Prints one telemetry sample and the display state, as the dashboard sees
//! them. Useful when a card shows a dash and the source needs checking.

fn main() {
    let machine = rm_core::machine::identity();
    println!("machine: {machine:?}");
    let sample = rm_core::telemetry::sample();
    println!("{sample:#?}");
    println!("display: {:#?}", rm_core::display::state());
    println!("mode: {:?}", rm_core::perf::read());
    println!("modes: {:?}", rm_core::perf::registers());
    println!("limits: {:?}", rm_core::limits::read());
}
