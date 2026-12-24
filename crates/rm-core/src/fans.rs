//! Both fan tachometers: 16-bit big-endian words in the EC's H2RAM window.

use rm_types::Fans;

/// CPU fan, high byte then low byte.
const CPU_HIGH: u32 = 0x464;
const CPU_LOW: u32 = 0x465;
/// Second (GPU) fan.
const GPU_HIGH: u32 = 0x46C;
const GPU_LOW: u32 = 0x46B;

pub fn read() -> Fans {
    Fans {
        cpu: super::ec::read_word(CPU_HIGH, CPU_LOW).map(u32::from),
        gpu: super::ec::read_word(GPU_HIGH, GPU_LOW).map(u32::from),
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
}
