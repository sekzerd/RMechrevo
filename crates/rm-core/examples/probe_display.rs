//! Prints what the display API answers, for debugging enumeration.

use windows::Win32::Graphics::Gdi::{
    DEVMODEW, ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_MODE, EnumDisplaySettingsW,
};

fn main() {
    let mut mode = DEVMODEW {
        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    let ok = unsafe { EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut mode) };
    println!(
        "current ok={} {}x{}@{} fields=0x{:X} dmSize={} size_of={}",
        ok.as_bool(),
        mode.dmPelsWidth,
        mode.dmPelsHeight,
        mode.dmDisplayFrequency,
        mode.dmFields.0,
        mode.dmSize,
        std::mem::size_of::<DEVMODEW>()
    );
    for index in 0..12u32 {
        let mut mode = DEVMODEW {
            dmSize: std::mem::size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        let ok =
            unsafe { EnumDisplaySettingsW(None, ENUM_DISPLAY_SETTINGS_MODE(index), &mut mode) };
        println!(
            "index {index} ok={} {}x{}@{}",
            ok.as_bool(),
            mode.dmPelsWidth,
            mode.dmPelsHeight,
            mode.dmDisplayFrequency
        );
        if !ok.as_bool() {
            break;
        }
    }
}
