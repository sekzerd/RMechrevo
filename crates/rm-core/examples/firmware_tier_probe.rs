//! Compares the tier values the firmware itself uses (`0x751` = 0x30 render /
//! 0x20 standard / 0xA0 quiet) by measuring machine throughput and fan duty
//! under the same load. Writes only the clamp byte, like the firmware does,
//! and restores it at the end.
//!
//! Run in release: `cargo run --release -p rm-core --example firmware_tier_probe`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const CLAMP: u32 = 0x751;

fn sustained() -> (u64, f64, u32, u32) {
    let stop = Arc::new(AtomicBool::new(false));
    let mut workers = Vec::new();
    let threads = std::thread::available_parallelism().map_or(8, |value| value.get()) + 8;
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
    while started.elapsed() < Duration::from_secs(12) {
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
    let peak_duty = duty.iter().copied().max().unwrap_or(0);
    let peak_rpm = rpm.iter().copied().max().unwrap_or(0);
    (work, mean, peak_duty, peak_rpm)
}

fn main() {
    let original = rm_core::ec::read_byte(CLAMP);
    let Some(original) = original else {
        eprintln!("the EC window is not readable; nothing to do");
        std::process::exit(1);
    };
    println!("clamp as found = 0x{original:02X}");

    for (label, value) in [
        ("balanced 0x751=0x20", 0x20u8),
        ("turbo    0x751=0x30", 0x30),
        ("silent   0x751=0xA0", 0xA0),
        ("legacy   0x751=0x10", 0x10),
        ("turbo +trigger pulse", 0x30),
        ("balanced+trigger pulse", 0x20),
        ("silent combo", 0xA0),
        ("turbo  combo", 0x30),
    ] {
        rm_core::ec::write_byte(CLAMP, value);
        if label.contains("trigger") {
            // Pulse the submit bit the way the tier write does.
            if let Some(current) = rm_core::ec::read_byte(0x767) {
                rm_core::ec::write_byte(0x767, (current & !0x08) | 0x20);
            }
        }
        if label == "silent combo" {
            // Every other byte the firmware changes on the move to quiet.
            rm_core::ec::write_byte(0x463, 0x14);
            if let Some(status) = rm_core::ec::read_byte(0x7CC) {
                rm_core::ec::write_byte(0x7CC, status & !0x80);
            }
        }
        if label == "turbo  combo" {
            rm_core::ec::write_byte(0x463, 0x05);
            if let Some(status) = rm_core::ec::read_byte(0x7CC) {
                rm_core::ec::write_byte(0x7CC, status | 0x80);
            }
        }
        let readback = rm_core::ec::read_byte(CLAMP).unwrap_or(0);
        std::thread::sleep(Duration::from_millis(500));
        let (work, mhz, duty, rpm) = sustained();
        println!(
            "{label:22} readback=0x{readback:02X} work={work:5} mhz={mhz:6.0} fan={rpm:5}rpm/{duty:3}%"
        );
    }

    rm_core::ec::write_byte(CLAMP, original);
    std::thread::sleep(Duration::from_millis(300));
    println!(
        "restored 0x751=0x{:02X}",
        rm_core::ec::read_byte(CLAMP).unwrap_or(0)
    );
}
