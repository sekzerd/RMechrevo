//! Sweeps the three clamp values the firmware itself uses for its tiers and
//! measures machine throughput and fan duty for each, in this (elevated)
//! process — the only context in which a load is not throttled by the job
//! object. Restores the clamp byte at the end.
//!
//! `cargo run --release -p rm-core --example clamp_sweep_probe` (run elevated)

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const CLAMP: u32 = 0x751;
const TRIGGER: u32 = 0x767;

fn sustained(seconds: u64) -> (u64, f64, u32, u32) {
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
    let mut duty = Vec::new();
    let mut rpm = Vec::new();
    while started.elapsed() < Duration::from_secs(seconds) {
        std::thread::sleep(Duration::from_millis(500));
        let sample = rm_core::telemetry::sample();
        mhz.push(sample.cpu_mhz);
        duty.push(sample.fans.cpu_duty.unwrap_or(0));
        rpm.push(sample.fans.cpu.unwrap_or(0));
    }
    stop.store(true, Ordering::Relaxed);
    let mut work = 0u64;
    for worker in workers {
        work += worker.join().unwrap_or(0);
    }
    let mean = mhz.iter().map(|value| *value as f64).sum::<f64>() / mhz.len().max(1) as f64;
    (
        work,
        mean,
        duty.iter().copied().max().unwrap_or(0),
        rpm.iter().copied().max().unwrap_or(0),
    )
}

fn main() {
    let Some(original) = rm_core::ec::read_byte(CLAMP) else {
        eprintln!("the EC window is not readable");
        std::process::exit(1);
    };
    println!(
        "pawnio={:?} clamp as found=0x{original:02X} msr={:?}",
        rm_core::pawnio::state(),
        rm_core::pawnio::read_pkg_power_limit().map(|limit| (limit.pl1_w, limit.pl2_w))
    );

    for (label, clamp) in [
        ("balanced 0x20", 0x20u8),
        ("turbo 0x30", 0x30),
        ("silent 0xA0", 0xA0),
    ] {
        rm_core::ec::write_byte(CLAMP, clamp);
        if let Some(trigger) = rm_core::ec::read_byte(TRIGGER) {
            rm_core::ec::write_byte(TRIGGER, (trigger & !0x08) | 0x20);
        }
        std::thread::sleep(Duration::from_millis(600));
        let (work, mhz, duty, rpm) = sustained(10);
        println!(
            "{label:14} readback=0x{:02X} work={work:6} mhz={mhz:6.0} fan={rpm:5}rpm/{duty:3}% msr={:?}",
            rm_core::ec::read_byte(CLAMP).unwrap_or(0),
            rm_core::pawnio::read_pkg_power_limit().map(|limit| (limit.pl1_w, limit.pl2_w))
        );
    }

    rm_core::ec::write_byte(CLAMP, original);
    println!("restored clamp=0x{original:02X}");
}
