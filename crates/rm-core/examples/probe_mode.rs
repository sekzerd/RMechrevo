//! Read-only dump of the tier registers, the performance key's AP bit, the
//! three per-tier power-limit tables and the live custom slots.

fn main() {
    let registers: [(u32, &str); 16] = [
        (0x7AB, "mode"),
        (0x767, "trigger"),
        (0x751, "clamp"),
        (0x45B, "turbo"),
        (0x787, "ramp"),
        (0x7A5, "quiet"),
        (0x706, "custom"),
        (0x783, "PL1"),
        (0x784, "PL2"),
        (0x785, "PL4"),
        (0x726, "whiteLed"),
        (0x727, "camLed"),
        (0x7C5, "isolation"),
        (0x741, "modeKey"),
        (0x463, "silentPl"),
        (0x7CC, "powerIn"),
    ];
    for (address, name) in registers {
        match rm_core::ec::read_byte(address) {
            Some(value) if address == 0x741 => println!(
                "0x{address:03X} {name:10} = 0x{value:02X} (AP bit {})",
                if value & 0x01 != 0 {
                    "set: the key is handed to software"
                } else {
                    "clear: the firmware owns the key"
                }
            ),
            Some(value) => println!("0x{address:03X} {name:10} = 0x{value:02X} ({value})"),
            None => println!("0x{address:03X} {name:10} = unreadable"),
        }
    }

    // Per-tier EC defaults: PL1, PL2, PL4, then a fourth byte, plus TCC.
    let sets: [(&str, [u32; 4], u32); 3] = [
        ("balanced", [1840, 1841, 1842, 1843], 2008),
        ("silent", [1844, 1845, 1846, 1847], 2009),
        ("turbo", [1959, 1960, 1961, 1962], 2010),
    ];
    for (name, addresses, tcc) in sets {
        let values = rm_core::ec::read_bytes(&addresses);
        let text: Vec<String> = values
            .iter()
            .map(|value| match value {
                Some(byte) => format!("{byte}"),
                None => "--".to_owned(),
            })
            .collect();
        let tcc = rm_core::ec::read_byte(tcc);
        println!("{name:9} defaults = {}  tcc={tcc:02X?}", text.join("/"));
    }

    println!("decode: {:?}", rm_core::perf::read());
    println!("limits: {:?}", rm_core::limits::read());
    println!("machine: {:?}", rm_core::machine::identity());
}
