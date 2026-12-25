//! Prints the Intel MSRs that say what the CPU is allowed to do: the platform
//! info ratios, whether turbo is disabled, and the per-core turbo ratio limit.
//! Needs PawnIO and an elevated process.

use rm_core::pawnio;

fn main() {
    println!("pawnio available: {}", pawnio::available());
    if let Some(limit) = pawnio::read_pkg_power_limit() {
        println!(
            "MSR 0x610 PKG_POWER_LIMIT : PL1={} W PL2={} W locked={}",
            limit.pl1_w, limit.pl2_w, limit.locked
        );
    }

    match rm_core::pawnio::debug_read_msr(0xCE) {
        Some(raw) => println!(
            "MSR 0x0CE PLATFORM_INFO    : max_non_turbo={} x100MHz max_eff={} x100MHz ratio_limit={} programmable={}",
            (raw >> 8) & 0xFF,
            (raw >> 40) & 0xFF,
            (raw >> 28) & 0xFF,
            (raw >> 12) & 1
        ),
        None => println!("MSR 0x0CE unreadable"),
    }

    match rm_core::pawnio::debug_read_msr(0x1A0) {
        Some(raw) => println!(
            "MSR 0x1A0 MISC_ENABLE      : turbo_disabled={} (bit 38)",
            (raw >> 38) & 1
        ),
        None => println!("MSR 0x1A0 unreadable"),
    }

    match rm_core::pawnio::debug_read_msr(0x1AD) {
        Some(raw) => {
            let limits: Vec<String> = (0..8)
                .map(|index| format!("{}x", (raw >> (index * 8)) & 0xFF))
                .collect();
            println!(
                "MSR 0x1AD TURBO_RATIO_LIMIT: 1..8 cores = {} · raw=0x{raw:016X}",
                limits.join("/")
            );
        }
        None => println!("MSR 0x1AD unreadable"),
    }

    match rm_core::pawnio::debug_read_msr(0x1B1) {
        Some(raw) => println!(
            "MSR 0x1B1 PACKAGE_TEMPERATURE: target={}C offset={}",
            (raw >> 16) & 0xFF,
            (raw >> 24) & 0x3F
        ),
        None => println!("MSR 0x1B1 unreadable"),
    }

    // Speed Shift: what the hardware says it can do, and what it is being
    // asked to do. A low "max perf" here caps the clock no matter what the
    // package power limit is.
    match rm_core::pawnio::debug_read_msr(0x771) {
        Some(raw) => println!(
            "MSR 0x771 HWP_CAPABILITIES : highest={} guaranteed={} efficient={} lowest={}",
            raw & 0xFF,
            (raw >> 8) & 0xFF,
            (raw >> 16) & 0xFF,
            (raw >> 24) & 0xFF
        ),
        None => println!("MSR 0x771 unreadable"),
    }

    match rm_core::pawnio::debug_read_msr(0x774) {
        Some(raw) => println!(
            "MSR 0x774 HWP_REQUEST      : min={} max={} desired={} epp={}",
            raw & 0xFF,
            (raw >> 8) & 0xFF,
            (raw >> 16) & 0xFF,
            (raw >> 24) & 0xFF
        ),
        None => println!("MSR 0x774 unreadable"),
    }
}
