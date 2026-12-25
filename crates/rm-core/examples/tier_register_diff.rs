//! Switches through the tiers on the EC and dumps a wide register window after
//! each one, so the bytes that differ are visible: what the write touches, and
//! what the firmware itself reacts with (lamp, fan table mirror, tier readback).
//! Restores the tier bytes at the end.
//!
//! Run: `cargo run -p rm-core --example tier_register_diff`.

use std::collections::BTreeMap;
use std::time::Duration;

use rm_types::PerfMode;

/// The EC window the vendor driver maps, plus the low telemetry block.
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
    let original = rm_core::ec::read_bytes(&[0x7AB, 0x767, 0x751, 0x787, 0x45B, 0x706, 0x7A5]);
    let mut states: Vec<(PerfMode, BTreeMap<u32, u8>)> = Vec::new();
    for tier in [PerfMode::Balanced, PerfMode::Turbo, PerfMode::Silent] {
        match rm_core::perf::set(tier) {
            Ok(()) => {}
            Err(failure) => {
                println!("set({tier:?}) failed: {:?}", failure.key);
                continue;
            }
        }
        std::thread::sleep(Duration::from_millis(700));
        states.push((tier, dump()));
    }

    let baseline = &states[0].1;
    for (tier, values) in states.iter().skip(1) {
        let mut changes: Vec<String> = Vec::new();
        for (address, value) in values {
            match baseline.get(address) {
                Some(before) if before != value => {
                    changes.push(format!("0x{address:03X}: 0x{before:02X}->0x{value:02X}"))
                }
                None => changes.push(format!("0x{address:03X}: --->0x{value:02X}")),
                _ => {}
            }
        }
        for (address, value) in baseline {
            if !values.contains_key(address) {
                changes.push(format!("0x{address:03X}: 0x{value:02X}->--"));
            }
        }
        changes.sort();
        println!(
            "{:?} vs {:?}: {}",
            tier,
            states[0].0,
            if changes.is_empty() {
                "(no differences)".to_owned()
            } else {
                changes.join(" ")
            }
        );
    }

    for (address, value) in [0x7AB, 0x767, 0x751, 0x787, 0x45B, 0x706, 0x7A5]
        .iter()
        .zip(original)
    {
        if let Some(value) = value {
            rm_core::ec::write_byte(*address, value);
        }
    }
    println!("restored, decode={:?}", rm_core::perf::read());
}
