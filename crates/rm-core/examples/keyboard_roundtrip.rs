//! Drives the keyboard backlight through every step and puts the machine back
//! the way it was found: solid colour, breathing, rainbow, then the original
//! registers. Run it with `cargo run -p rm-core --example keyboard_roundtrip`.
//!
//! Unlike the unit tests this one writes the EC, which is why it is an example
//! and not a test: `cargo test` stays read-only.

use std::time::Duration;

use rm_types::KeyboardEffect;

fn raw() -> Vec<(u32, Option<u8>)> {
    [0x78C, 0x769, 0x76A, 0x76B, 0x7C5, 0x767]
        .into_iter()
        .map(|address| (address, rm_core::ec::read_byte(address)))
        .collect()
}

fn show(label: &str) {
    println!("{label}");
    println!("  state: {:?}", rm_core::keyboard::state());
    for (address, value) in raw() {
        match value {
            Some(value) => println!("  0x{address:03X} = 0x{value:02X}"),
            None => println!("  0x{address:03X} = unreadable"),
        }
    }
}

fn main() {
    if !rm_core::keyboard::available() {
        println!("this machine's EC has no single-zone keyboard channel");
        return;
    }
    let before = raw();
    show("before");

    println!("\n-> solid red at step 2");
    match rm_core::keyboard::apply(true, 2, KeyboardEffect::Solid, (255, 0, 0)) {
        Ok(()) => println!("   accepted"),
        Err(failure) => println!("   failed: {failure:?}"),
    }
    std::thread::sleep(Duration::from_secs(1));
    show("after solid");

    println!("\n-> breathing");
    match rm_core::keyboard::apply(true, 3, KeyboardEffect::Breathing, (0, 0, 255)) {
        Ok(()) => println!("   accepted"),
        Err(failure) => println!("   failed: {failure:?}"),
    }
    std::thread::sleep(Duration::from_secs(1));
    show("after breathing");

    println!("\n-> rainbow");
    match rm_core::keyboard::apply(true, 4, KeyboardEffect::Rainbow, (255, 255, 255)) {
        Ok(()) => println!("   accepted"),
        Err(failure) => println!("   failed: {failure:?}"),
    }
    std::thread::sleep(Duration::from_secs(1));
    show("after rainbow");

    println!("\n-> off");
    match rm_core::keyboard::apply(false, 0, KeyboardEffect::Solid, (255, 255, 255)) {
        Ok(()) => println!("   accepted"),
        Err(failure) => println!("   failed: {failure:?}"),
    }
    std::thread::sleep(Duration::from_secs(1));
    show("after off");

    println!("\n-> carousel at speed 8 for three seconds");
    match rm_core::keyboard::apply(true, 3, KeyboardEffect::Solid, (255, 255, 255)) {
        Ok(()) => println!("   light on"),
        Err(failure) => println!("   failed: {failure:?}"),
    }
    match rm_core::keyboard::start_cycle(&[], 8) {
        Ok(()) => println!("   started: cycling={}", rm_core::keyboard::cycling()),
        Err(failure) => println!("   failed: {failure:?}"),
    }
    for step in 1..=3 {
        std::thread::sleep(Duration::from_secs(1));
        println!(
            "   second {step}: cycling={} colour={:?}",
            rm_core::keyboard::cycling(),
            rm_core::keyboard::state().map(|state| (state.red, state.green, state.blue))
        );
    }
    rm_core::keyboard::stop_cycle();
    std::thread::sleep(Duration::from_millis(1200));
    println!("   stopped: cycling={}", rm_core::keyboard::cycling());

    println!("\n-> restoring the registers the machine started with");
    for (address, value) in before {
        if let Some(value) = value {
            let _ = rm_core::ec::write_byte(address, value);
        }
    }
    std::thread::sleep(Duration::from_millis(300));
    show("restored");
}
