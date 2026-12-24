//! Both fan tachometers (16-bit big-endian words in the EC's H2RAM window) and
//! the duty cycle the EC is driving each fan with.
//!
//! The duty registers are the EC's own reports, not a control: they are the
//! only fan state this machine exposes inside the reachable window (writing
//! them back changes nothing — see `AGENTS.md`).

use rm_types::Fans;

/// CPU fan, high byte then low byte.
const CPU_HIGH: u32 = 0x464;
const CPU_LOW: u32 = 0x465;
/// Second (GPU) fan.
const GPU_HIGH: u32 = 0x46C;
const GPU_LOW: u32 = 0x46B;

/// Duty cycles in the EC's own unit: `0..=200`, two units per percent.
const CPU_DUTY: u32 = 0x75B;
const GPU_DUTY: u32 = 0x75C;
/// Above this the value is padding rather than a duty cycle.
const DUTY_MAX: u8 = 200;

fn duty(value: Option<u8>) -> Option<u32> {
    value
        .filter(|value| *value <= DUTY_MAX)
        .map(|value| u32::from(value) / 2)
}

pub fn read() -> Fans {
    let duties = super::ec::read_bytes(&[CPU_DUTY, GPU_DUTY]);
    Fans {
        cpu: super::ec::read_word(CPU_HIGH, CPU_LOW).map(u32::from),
        gpu: super::ec::read_word(GPU_HIGH, GPU_LOW).map(u32::from),
        cpu_duty: duty(duties[0]),
        gpu_duty: duty(duties[1]),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn both_tachometers_are_plausible() {
        let fans = super::read();
        if fans.cpu.is_none() && fans.gpu.is_none() {
            eprintln!("no tachometer reading; skipping");
            return;
        }
        for rpm in [fans.cpu, fans.gpu].into_iter().flatten() {
            assert!(rpm < 8000, "fan reported {rpm} rpm");
        }
    }

    #[test]
    fn the_duty_is_a_percentage() {
        let fans = super::read();
        if fans.cpu_duty.is_none() && fans.gpu_duty.is_none() {
            eprintln!("no duty reading on this machine; skipping");
            return;
        }
        for percent in [fans.cpu_duty, fans.gpu_duty].into_iter().flatten() {
            assert!(percent <= 100, "duty reported {percent} %");
        }
    }
}
