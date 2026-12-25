//! Machine throughput under a fixed all-core load: the only sensor here that
//! moves with a power limit (the ACPI temperature is frozen on this board).
//!
//! `cargo run --release -p rm-core --example throughput_probe -- 12`
//! (argument = seconds of load after a 4 s settle)

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

fn main() {
    let seconds: u64 = std::env::args()
        .nth(1)
        .and_then(|text| text.parse().ok())
        .unwrap_or(12);
    let stop = Arc::new(AtomicBool::new(false));
    let threads = std::thread::available_parallelism().map_or(8, |value| value.get()) + 8;
    let mut workers = Vec::new();
    for _ in 0..threads {
        let stop = Arc::clone(&stop);
        workers.push(std::thread::spawn(move || {
            let mut acc: u64 = 0x9E37_79B9_7F4A_7C15;
            let mut rounds = 0u64;
            while !stop.load(Ordering::Relaxed) {
                for _ in 0..5_000_000u64 {
                    acc = acc
                        .wrapping_mul(6_364_136_223_846_793_005)
                        .wrapping_add(1_442_695_040_888_963_407);
                }
                rounds += 1;
                std::hint::black_box(acc);
            }
            rounds
        }));
    }
    std::thread::sleep(Duration::from_secs(4));
    let started = Instant::now();
    let mut mhz = Vec::new();
    while started.elapsed() < Duration::from_secs(seconds) {
        std::thread::sleep(Duration::from_millis(500));
        mhz.push(rm_core::telemetry::sample().cpu_mhz);
    }
    stop.store(true, Ordering::Relaxed);
    let mut work = 0u64;
    for worker in workers {
        work += worker.join().unwrap_or(0);
    }
    let sample = rm_core::telemetry::sample();
    let mean = mhz.iter().map(|value| *value as f64).sum::<f64>() / mhz.len().max(1) as f64;
    let limit = rm_core::pawnio::read_pkg_power_limit();
    println!(
        "{threads} threads · work={work} · mhz={mean:.0} · fan={:?}/{:?} rpm · MSR PL={:?}",
        sample.fans.cpu,
        sample.fans.gpu,
        limit.map(|limit| (limit.pl1_w, limit.pl2_w))
    );
}
