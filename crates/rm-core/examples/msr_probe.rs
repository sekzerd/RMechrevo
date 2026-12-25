//! Reads (and optionally writes) the CPU package power limit through PawnIO.
//!
//! `cargo run -p rm-core --example msr_probe` prints the driver state and the
//! live MSR 0x610; `-- --set 140 140` writes PL1/PL2 in watts.

use rm_core::pawnio;

fn main() {
    println!("pawnio available : {}", pawnio::available());
    match pawnio::read_pkg_power_limit() {
        Some(limit) => println!(
            "MSR 0x610        : PL1={} W PL2={} W locked={} raw=0x{:016X}",
            limit.pl1_w, limit.pl2_w, limit.locked, limit.raw
        ),
        None => println!(
            "MSR 0x610        : unreadable (driver missing, access denied, or module refused)"
        ),
    }

    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some("--set") {
        let pl1 = args.next().and_then(|text| text.parse::<u8>().ok());
        let pl2 = args.next().and_then(|text| text.parse::<u8>().ok());
        match pawnio::set_pkg_power_limit(pl1, pl2) {
            Ok(()) => println!("set PL1={pl1:?} PL2={pl2:?} => ok"),
            Err(failure) => println!("set PL1={pl1:?} PL2={pl2:?} => {:?}", failure.key),
        }
        match pawnio::read_pkg_power_limit() {
            Some(limit) => println!(
                "after            : PL1={} W PL2={} W locked={}",
                limit.pl1_w, limit.pl2_w, limit.locked
            ),
            None => println!("after            : unreadable"),
        }
    }
}
