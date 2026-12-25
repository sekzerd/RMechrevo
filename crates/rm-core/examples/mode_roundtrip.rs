//! Switches Balanced then Turbo over the EC, prints every register the tier
//! touches, and puts the original bytes back at the end.
//!
//! Writes hardware, so it lives here rather than in a test: run it by hand and
//! watch the machine's mode lamp change (turbo should light on `Turbo`,
//! balanced on `Balanced`).

use rm_types::PerfMode;

const WATCHED: [(u32, &str); 7] = [
    (0x7AB, "mode"),
    (0x767, "trigger"),
    (0x751, "clamp"),
    (0x787, "ramp"),
    (0x45B, "turbo"),
    (0x706, "custom"),
    (0x7A5, "led"),
];

fn snapshot(label: &str) {
    let values = rm_core::ec::read_bytes(&WATCHED.map(|(address, _)| address));
    let mut line = format!("{label:9}");
    for ((_, name), value) in WATCHED.iter().zip(values) {
        match value {
            Some(byte) => line.push_str(&format!(" {name}=0x{byte:02X}")),
            None => line.push_str(&format!(" {name}=--")),
        }
    }
    line.push_str(&format!("  decode={:?}", rm_core::perf::read()));
    println!("{line}");
}

fn main() {
    let original = rm_core::ec::read_bytes(&WATCHED.map(|(address, _)| address));
    if original.iter().any(Option::is_none) {
        eprintln!("the EC window is not readable; nothing to do");
        std::process::exit(1);
    }
    snapshot("before");

    for tier in [PerfMode::Balanced, PerfMode::Turbo] {
        match rm_core::perf::set(tier) {
            Ok(()) => println!("set({tier:?}) ok"),
            Err(failure) => println!("set({tier:?}) failed: {:?}", failure.key),
        }
        std::thread::sleep(std::time::Duration::from_millis(400));
        snapshot(tier.slug());
    }

    // Put every byte back the way it was found.
    let mut restored = true;
    for ((address, name), value) in WATCHED.iter().zip(original) {
        let Some(value) = value else { continue };
        if rm_core::ec::read_byte(*address) == Some(value) {
            continue;
        }
        let wrote = rm_core::ec::write_byte(*address, value)
            && rm_core::ec::read_byte(*address) == Some(value);
        if !wrote {
            println!("restoring {name} (0x{address:03X}) to 0x{value:02X} failed");
            restored = false;
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(400));
    snapshot("restored");
    if !restored {
        std::process::exit(1);
    }
}
