//! Prints the keyboard backlight registers and the state this app decodes from
//! them. Read-only: no register is written.

fn main() {
    println!(
        "single-zone keyboard channel: {}",
        rm_core::keyboard::available()
    );
    for (name, address) in [
        ("support", 0x766),
        ("power", 0x78C),
        ("red", 0x769),
        ("green", 0x76A),
        ("blue", 0x76B),
        ("control", 0x7C5),
        ("trigger", 0x767),
    ] {
        match rm_core::ec::read_byte(address) {
            Some(value) => println!("0x{address:03X} {name:9} = 0x{value:02X}"),
            None => println!("0x{address:03X} {name:9} = unreadable"),
        }
    }
    match rm_core::keyboard::state() {
        Some(state) => println!("decoded: {state:?}"),
        None => println!("decoded: none"),
    }
}
