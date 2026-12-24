//! Number formatting for the cards.

/// Bytes as gigabytes, one decimal below 10 GB.
pub fn bytes(value: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let gb = value as f64 / GB;
    if gb >= 10.0 {
        format!("{gb:.0} GB")
    } else {
        format!("{gb:.1} GB")
    }
}

/// Thousands separated by spaces, so fan speeds stay readable.
pub fn number(value: u32) -> String {
    let text = value.to_string();
    let mut out = String::new();
    for (index, ch) in text.chars().rev().enumerate() {
        if index > 0 && index % 3 == 0 {
            out.push(' ');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

/// Megahertz as GHz once it crosses 1000 MHz.
pub fn clock(mhz: u32) -> String {
    if mhz >= 1000 {
        format!("{:.2} GHz", mhz as f64 / 1000.0)
    } else if mhz > 0 {
        format!("{mhz} MHz")
    } else {
        String::new()
    }
}

pub fn temperature(value: Option<f32>) -> String {
    value
        .map(|value| format!("{value:.0} °C"))
        .unwrap_or_else(|| "—".to_owned())
}

/// The duty cycle the EC is driving a fan with, in percent.
pub fn duty(value: Option<u32>) -> String {
    value
        .map(|value| format!("{value} %"))
        .unwrap_or_else(|| "—".to_owned())
}

pub fn rpm(value: Option<u32>) -> String {
    value
        .map(|value| format!("{} RPM", number(value)))
        .unwrap_or_else(|| "—".to_owned())
}

pub fn watts(value: Option<f32>) -> String {
    value
        .map(|value| format!("{value:.0} W"))
        .unwrap_or_else(|| "—".to_owned())
}
