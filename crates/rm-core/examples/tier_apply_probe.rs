//! Applies every tier and shows what each channel ended up with: the EC bytes
//! the firmware mirrors, and the CPU package power limit through PawnIO (which
//! needs an elevated process: the driver allows Administrators only).
//! Restores the tier bytes and the original power limit at the end.
//!
//! `cargo run --release -p rm-core --example tier_apply_probe`

use rm_types::PerfMode;

const BYTES: [u32; 6] = [0x7AB, 0x767, 0x751, 0x787, 0x45B, 0x706];

fn dump() -> String {
    let values = rm_core::ec::read_bytes(&BYTES);
    let hex: Vec<String> = values
        .iter()
        .map(|value| match value {
            Some(byte) => format!("0x{byte:02X}"),
            None => "--".to_owned(),
        })
        .collect();
    let limit = rm_core::pawnio::read_pkg_power_limit();
    format!(
        "mode={} decode={:?} msr={}",
        hex.join(" "),
        rm_core::perf::read(),
        match limit {
            Some(limit) => format!(
                "PL1={} W PL2={} W{}",
                limit.pl1_w,
                limit.pl2_w,
                if limit.locked { " locked" } else { "" }
            ),
            None => "unavailable".to_owned(),
        }
    )
}

fn main() {
    println!("pawnio state : {:?}", rm_core::pawnio::state());
    println!("as found     : {}", dump());
    for tier in [
        PerfMode::Silent,
        PerfMode::Balanced,
        PerfMode::Turbo,
        PerfMode::Custom,
    ] {
        println!("{tier:?} watts : {:?}", rm_core::perf::tier_watts(tier));
    }

    let original_bytes = rm_core::ec::read_bytes(&BYTES);
    let original_limit = rm_core::pawnio::read_pkg_power_limit();

    for tier in [PerfMode::Silent, PerfMode::Balanced, PerfMode::Turbo] {
        match rm_core::perf::set(tier) {
            Ok(()) => println!("set({tier:?}) ok"),
            Err(failure) => println!("set({tier:?}) failed: {:?}", failure.key),
        }
        std::thread::sleep(std::time::Duration::from_millis(400));
        println!("{tier:8?}     : {}", dump());
    }

    for (address, value) in BYTES.iter().zip(original_bytes) {
        if let Some(value) = value {
            rm_core::ec::write_byte(*address, value);
        }
    }
    if let Some(limit) = original_limit {
        let _ = rm_core::pawnio::set_pkg_power_limit(Some(limit.pl1_w), Some(limit.pl2_w));
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    println!("restored     : {}", dump());
}
