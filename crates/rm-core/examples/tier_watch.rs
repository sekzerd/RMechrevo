//! Watches the EC window for a while and prints every byte that changes, so a
//! tier switch made by the firmware itself (the machine's own performance key)
//! can be compared with the bytes this app writes. Read-only.
//!
//! Run: `cargo run -p rm-core --example tier_watch -- 40`
//! (argument = seconds to watch; press the machine's mode key during it)

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

fn window() -> Vec<u32> {
    (0x440..=0x48F)
        .chain(0x700..=0x7FF)
        .chain(0xB28..=0xB3F)
        .collect()
}

fn dump() -> BTreeMap<u32, u8> {
    let addresses = window();
    addresses
        .iter()
        .copied()
        .zip(rm_core::ec::read_bytes(&addresses))
        .filter_map(|(address, value)| value.map(|value| (address, value)))
        .collect()
}

fn main() {
    let seconds: u64 = std::env::args()
        .nth(1)
        .and_then(|text| text.parse().ok())
        .unwrap_or(40);
    let mut previous = dump();
    println!(
        "watching {} registers for {seconds}s; decode={:?}",
        previous.len(),
        rm_core::perf::read()
    );
    println!(
        "mode 0x7AB=0x{:02X?} clamp 0x751=0x{:02X?} trigger 0x767=0x{:02X?} ramp 0x787=0x{:02X?}",
        previous.get(&0x7AB),
        previous.get(&0x751),
        previous.get(&0x767),
        previous.get(&0x787)
    );

    let deadline = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(250));
        let current = dump();
        let mut changes: Vec<String> = Vec::new();
        for (address, value) in &current {
            match previous.get(address) {
                Some(before) if before != value => {
                    changes.push(format!("0x{address:03X} 0x{before:02X}->0x{value:02X}"))
                }
                None => changes.push(format!("0x{address:03X} new 0x{value:02X}")),
                _ => {}
            }
        }
        if !changes.is_empty() {
            println!(
                "{:>5.2}s {} decode={:?}",
                seconds as f64
                    - deadline
                        .saturating_duration_since(Instant::now())
                        .as_secs_f64(),
                changes.join(" "),
                rm_core::perf::read()
            );
            previous = current;
        }
    }
    println!("done");
}
