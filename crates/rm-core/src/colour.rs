//! Screen colour: the software colour presets (gamma ramp plus the
//! Magnification colour matrix) and the ICC profile the internal panel uses.
//!
//! Port of `SoftwareColorEnhancement.cs` and the profile half of
//! `GcuIccProfileAssociator.cs`. The vendor app switches the panel's own
//! calibration through its GCU service, which this app does not talk to; what
//! stays is what Windows itself can do:
//!
//! - a gamma ramp per channel (`SetDeviceGammaRamp`) for the colour
//!   temperature, gain, contrast and gamma of a preset,
//! - a 5×5 colour matrix through the Magnification API for saturation,
//! - the ICC profile associated with the internal panel (`SetICMProfileW`),
//!   read back with `GetICMProfileW`.
//!
//! The gamma ramp can be read back, so a preset is verified: the ramp is
//! compared against the one the preset computes.

use std::sync::Mutex;

use rm_types::{ColourPreset, Failure, Result};

/// The presets the original offers, in its order.
pub const PRESETS: [ColourPreset; 6] = [
    ColourPreset {
        id: "Vibrant",
        colour_temp: 6500,
        gain: (1.0, 1.0, 1.0),
        saturation: 1.5,
        contrast: 1.0,
        gamma: 1.0,
    },
    ColourPreset {
        id: "Internet",
        colour_temp: 6500,
        gain: (98.0 / 128.0, 88.0 / 128.0, 114.0 / 128.0),
        saturation: 1.0,
        contrast: 1.0,
        gamma: 1.0,
    },
    ColourPreset {
        id: "Video",
        colour_temp: 6500,
        gain: (110.0 / 128.0, 119.0 / 128.0, 114.0 / 128.0),
        saturation: 1.0,
        contrast: 1.0,
        gamma: 1.0,
    },
    ColourPreset {
        id: "LowBlue",
        colour_temp: 5000,
        gain: (1.0, 1.0, 1.0),
        saturation: 1.0,
        contrast: 1.0,
        gamma: 1.0,
    },
    ColourPreset {
        id: "Cinema",
        colour_temp: 6000,
        gain: (107.0 / 128.0, 119.0 / 128.0, 116.0 / 128.0),
        saturation: 1.0,
        contrast: 1.0,
        gamma: 1.0,
    },
    ColourPreset {
        id: "Photo",
        colour_temp: 6500,
        gain: (98.0 / 128.0, 129.0 / 128.0, 114.0 / 128.0),
        saturation: 1.0,
        contrast: 1.0,
        gamma: 1.0,
    },
];

/// A preset by its id.
pub fn preset(id: &str) -> Option<ColourPreset> {
    PRESETS
        .iter()
        .find(|preset| preset.id.eq_ignore_ascii_case(id))
        .copied()
}

/// The identity preset the reset writes.
const NEUTRAL: ColourPreset = ColourPreset {
    id: "Off",
    colour_temp: 6500,
    gain: (1.0, 1.0, 1.0),
    saturation: 1.0,
    contrast: 1.0,
    gamma: 1.0,
};

/* ------------------------------------------------------------- the maths */

/// Colour temperature as a gain relative to 6500 K (Tanner Helland's fit, the
/// same one the original uses).
fn kelvin_to_rgb(kelvin: i32) -> (f32, f32, f32) {
    if kelvin == 6500 {
        return (1.0, 1.0, 1.0);
    }
    fn raw(kelvin: i32) -> (f32, f32, f32) {
        let temperature = (kelvin.clamp(1000, 40_000) as f32) / 100.0;
        let red = if temperature <= 66.0 {
            255.0
        } else {
            329.698_73 * (temperature - 60.0).powf(-0.133_204_76)
        };
        let green = if temperature <= 66.0 {
            99.470_8 * temperature.ln() - 161.119_57
        } else {
            288.122_17 * (temperature - 60.0).powf(-0.075_514_85)
        };
        let blue = if temperature >= 66.0 {
            255.0
        } else if temperature <= 19.0 {
            0.0
        } else {
            138.517_73 * (temperature - 10.0).ln() - 305.044_8
        };
        (
            red.clamp(0.0, 255.0),
            green.clamp(0.0, 255.0),
            blue.clamp(0.0, 255.0),
        )
    }
    let reference = raw(6500);
    let target = raw(kelvin);
    (
        (target.0 / reference.0).clamp(0.0, 2.0),
        (target.1 / reference.1).clamp(0.0, 2.0),
        (target.2 / reference.2).clamp(0.0, 2.0),
    )
}

/// One channel's gain: the preset's gain times the temperature's.
fn channel_gains(preset: &ColourPreset) -> (f32, f32, f32) {
    let (tr, tg, tb) = kelvin_to_rgb(preset.colour_temp);
    (
        preset.gain.0.clamp(0.0, 2.0) * tr,
        preset.gain.1.clamp(0.0, 2.0) * tg,
        preset.gain.2.clamp(0.0, 2.0) * tb,
    )
}

/// The gamma ramp a preset asks for: `curve(x) = ((x^(1/gamma) - 0.5) * contrast + 0.5) * gain`.
fn ramp_for(preset: &ColourPreset) -> [[u16; 256]; 3] {
    let (red, green, blue) = channel_gains(preset);
    let gamma = preset.gamma.clamp(0.5, 2.0);
    let contrast = preset.contrast.clamp(0.5, 2.0);
    let mut ramp = [[0u16; 256]; 3];
    for (channel, gain) in [red, green, blue].into_iter().enumerate() {
        for (step, slot) in ramp[channel].iter_mut().enumerate() {
            let x = step as f32 / 255.0;
            let curved = x.powf(1.0 / gamma);
            let adjusted = (curved - 0.5) * contrast + 0.5;
            *slot = ((adjusted * gain).clamp(0.0, 1.0) * 65535.0).round() as u16;
        }
    }
    ramp
}

/// The 5×5 colour matrix for a preset: saturation plus the channel gains and
/// the contrast offset, in the layout `MagSetFullscreenColorEffect` takes.
fn matrix_for(preset: &ColourPreset) -> [f32; 25] {
    const WR: f32 = 0.2126;
    const WG: f32 = 0.7152;
    const WB: f32 = 0.0722;
    let saturation = preset.saturation.clamp(0.0, 2.5);
    let (gr, gg, gb) = channel_gains(preset);
    let contrast = preset.contrast.clamp(0.5, 2.0);
    let mut transform = [0.0f32; 25];
    transform[0] = ((1.0 - saturation) * WR + saturation) * gr * contrast;
    transform[5] = ((1.0 - saturation) * WG) * gr * contrast;
    transform[10] = ((1.0 - saturation) * WB) * gr * contrast;
    transform[1] = ((1.0 - saturation) * WR) * gg * contrast;
    transform[6] = ((1.0 - saturation) * WG + saturation) * gg * contrast;
    transform[11] = ((1.0 - saturation) * WB) * gg * contrast;
    transform[2] = ((1.0 - saturation) * WR) * gb * contrast;
    transform[7] = ((1.0 - saturation) * WG) * gb * contrast;
    transform[12] = ((1.0 - saturation) * WB + saturation) * gb * contrast;
    transform[18] = 1.0;
    let offset = 0.5 * (1.0 - contrast);
    transform[20] = offset;
    transform[21] = offset;
    transform[22] = offset;
    transform[24] = 1.0;
    transform
}

/* ---------------------------------------------------------- the platform */

#[cfg(windows)]
mod platform {
    use windows::Win32::Graphics::Gdi::{GetDC, ReleaseDC};
    use windows::Win32::UI::ColorSystem::{GetDeviceGammaRamp, SetDeviceGammaRamp};
    use windows::Win32::UI::Magnification::{
        MAGCOLOREFFECT, MagInitialize, MagSetFullscreenColorEffect,
    };

    fn with_dc<T>(body: impl FnOnce(windows::Win32::Graphics::Gdi::HDC) -> T) -> Option<T> {
        let dc = unsafe { GetDC(None) };
        if dc.is_invalid() {
            return None;
        }
        let result = body(dc);
        let _ = unsafe { ReleaseDC(None, dc) };
        Some(result)
    }

    /// Writes the ramp and reads it back: the driver may round or refuse.
    pub fn write_ramp(ramp: &[[u16; 256]; 3]) -> Option<[[u16; 256]; 3]> {
        let flat: Vec<u16> = ramp.iter().flatten().copied().collect();
        with_dc(|dc| unsafe {
            let written = SetDeviceGammaRamp(dc, flat.as_ptr().cast()).as_bool();
            if !written {
                return None;
            }
            let mut read_back = vec![0u16; 768];
            let ok = GetDeviceGammaRamp(dc, read_back.as_mut_ptr().cast()).as_bool();
            if !ok {
                return None;
            }
            let mut out = [[0u16; 256]; 3];
            for (channel, values) in out.iter_mut().enumerate() {
                values.copy_from_slice(&read_back[channel * 256..(channel + 1) * 256]);
            }
            Some(out)
        })
        .flatten()
    }

    /// The ramp the panel holds right now.
    pub fn read_ramp() -> Option<[[u16; 256]; 3]> {
        with_dc(|dc| unsafe {
            let mut read_back = vec![0u16; 768];
            let ok = GetDeviceGammaRamp(dc, read_back.as_mut_ptr().cast()).as_bool();
            if !ok {
                return None;
            }
            let mut out = [[0u16; 256]; 3];
            for (channel, values) in out.iter_mut().enumerate() {
                values.copy_from_slice(&read_back[channel * 256..(channel + 1) * 256]);
            }
            Some(out)
        })
        .flatten()
    }

    /// The colour matrix; `MagInitialize` is only called once per process.
    pub fn write_matrix(transform: &[f32; 25]) -> bool {
        use std::sync::OnceLock;
        static READY: OnceLock<bool> = OnceLock::new();
        let ready = *READY.get_or_init(|| unsafe { MagInitialize().as_bool() });
        if !ready {
            return false;
        }
        let effect = MAGCOLOREFFECT {
            transform: *transform,
        };
        unsafe { MagSetFullscreenColorEffect(&effect).as_bool() }
    }

    /// The ICC profile Windows has associated with the internal panel.
    pub fn current_profile() -> Option<String> {
        use windows::Win32::UI::ColorSystem::GetICMProfileW;
        with_dc(|dc| unsafe {
            let mut size = 260u32;
            let mut buffer = vec![0u16; size as usize];
            let ok = GetICMProfileW(
                dc,
                &mut size,
                Some(windows::core::PWSTR(buffer.as_mut_ptr())),
            )
            .as_bool();
            if !ok {
                return None;
            }
            let end = buffer
                .iter()
                .position(|unit| *unit == 0)
                .unwrap_or(buffer.len());
            Some(String::from_utf16_lossy(&buffer[..end]))
        })
        .flatten()
    }

    /// Associates a profile with the internal panel.
    pub fn set_profile(path: &str) -> bool {
        use windows::Win32::UI::ColorSystem::SetICMProfileW;
        let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
        with_dc(|dc| unsafe { SetICMProfileW(dc, windows::core::PCWSTR(wide.as_ptr())).as_bool() })
            .unwrap_or(false)
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn write_ramp(_ramp: &[[u16; 256]; 3]) -> Option<[[u16; 256]; 3]> {
        None
    }
    pub fn read_ramp() -> Option<[[u16; 256]; 3]> {
        None
    }
    pub fn write_matrix(_transform: &[f32; 25]) -> bool {
        false
    }
    pub fn current_profile() -> Option<String> {
        None
    }
    pub fn set_profile(_path: &str) -> bool {
        false
    }
}

/* --------------------------------------------------------------- actions */

/// Serialises the presets: the ramp and the matrix are one state.
static GATE: Mutex<()> = Mutex::new(());

/// Applies a preset by id (`PRESETS`), verifying the gamma ramp by reading it
/// back. The matrix is best effort: without the Magnification API the gamma
/// ramp alone still carries temperature, gain and contrast.
pub fn apply(id: &str) -> Result<()> {
    let Some(preset) = preset(id) else {
        return Err(Failure::with_args(
            "Unknown colour preset: %{0}",
            vec![id.to_owned()],
        ));
    };
    apply_preset(&preset)
}

fn apply_preset(preset: &ColourPreset) -> Result<()> {
    let _guard = GATE.lock().unwrap_or_else(|error| error.into_inner());
    let wanted = ramp_for(preset);
    let Some(actual) = platform::write_ramp(&wanted) else {
        return Err(Failure::new("The display driver refused the gamma ramp"));
    };
    // The driver is allowed to quantise a little; a whole step off is a
    // refusal and has to surface.
    for (got, want) in actual.iter().zip(wanted.iter()) {
        for (got, want) in got.iter().zip(want.iter()) {
            if got.abs_diff(*want) > 64 {
                return Err(Failure::new(
                    "The display driver did not take the gamma ramp",
                ));
            }
        }
    }
    let _ = platform::write_matrix(&matrix_for(preset));
    Ok(())
}

/// Puts the gamma ramp and the colour matrix back to neutral.
pub fn reset() -> Result<()> {
    apply_preset(&NEUTRAL)
}

/// Whether the panel's gamma ramp is linear right now. The colour matrix
/// cannot be read back, so saturation-only presets still read as linear here.
pub fn gamma_is_neutral() -> Option<bool> {
    let ramp = platform::read_ramp()?;
    let linear = ramp_for(&NEUTRAL);
    let same = ramp.iter().zip(linear.iter()).all(|(got, want)| {
        got.iter()
            .zip(want.iter())
            .all(|(got, want)| got.abs_diff(*want) <= 64)
    });
    Some(same)
}

/// The gamma ramp the panel holds now, so a caller can put it back.
pub fn save_ramp() -> Option<[[u16; 256]; 3]> {
    platform::read_ramp()
}

/// Writes a ramp captured by [`save_ramp`] straight back.
pub fn load_ramp(ramp: &[[u16; 256]; 3]) -> Result<()> {
    match platform::write_ramp(ramp) {
        Some(_) => Ok(()),
        None => Err(Failure::new("The display driver refused the gamma ramp")),
    }
}

/// The colour profiles Windows knows for displays, by file name.
pub fn profiles() -> Vec<String> {
    let folder = std::path::Path::new(r"C:\Windows\System32\spool\drivers\color");
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let extension = path.extension()?.to_str()?.to_ascii_lowercase();
            if extension != "icm" && extension != "icc" {
                return None;
            }
            path.file_name()?.to_str().map(|name| name.to_owned())
        })
        .collect();
    names.sort_by_key(|name| name.to_ascii_lowercase());
    names
}

/// The profile the internal panel is associated with right now.
pub fn current_profile() -> Option<String> {
    platform::current_profile()
}

/// Associates one of the installed profiles with the internal panel and reads
/// the association back.
pub fn associate_profile(name: &str) -> Result<()> {
    let _guard = GATE.lock().unwrap_or_else(|error| error.into_inner());
    if !profiles().iter().any(|installed| installed == name) {
        return Err(Failure::with_args(
            "The colour profile %{0} is not installed",
            vec![name.to_owned()],
        ));
    }
    let path = format!(r"C:\Windows\System32\spool\drivers\color\{name}");
    if !platform::set_profile(&path) {
        return Err(Failure::new("Associating the colour profile failed"));
    }
    let now = platform::current_profile().unwrap_or_default();
    if !now.eq_ignore_ascii_case(&path) {
        return Err(Failure::with_args(
            "The display kept the profile %{0}",
            vec![now],
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_neutral_preset_is_the_identity_ramp() {
        let ramp = ramp_for(&NEUTRAL);
        for (channel, values) in ramp.iter().enumerate() {
            for (step, value) in values.iter().enumerate() {
                let expected = (step as f32 / 255.0 * 65535.0).round() as u16;
                assert!(
                    value.abs_diff(expected) <= 1,
                    "step {step} channel {channel}: {value} vs {expected}"
                );
            }
        }
        let matrix = matrix_for(&NEUTRAL);
        assert!((matrix[0] - 1.0).abs() < 1e-5);
        assert!((matrix[6] - 1.0).abs() < 1e-5);
        assert!((matrix[12] - 1.0).abs() < 1e-5);
        assert!((matrix[18] - 1.0).abs() < 1e-5);
        assert!((matrix[24] - 1.0).abs() < 1e-5);
        assert!(matrix[1].abs() < 1e-5);
    }

    #[test]
    fn a_warm_preset_dims_blue_and_keeps_red() {
        let (red, _green, blue) = channel_gains(&preset("LowBlue").unwrap());
        assert!(red > blue, "red {red} should exceed blue {blue} at 5000 K");
        assert!((red - 1.0).abs() < 0.02);
    }

    #[test]
    fn saturation_changes_the_matrix_only() {
        let vibrant = matrix_for(&preset("Vibrant").unwrap());
        let neutral = matrix_for(&NEUTRAL);
        // Above 1.0 the diagonal grows and the cross terms go negative: that is
        // how a saturation matrix pulls colours apart.
        assert!(vibrant[0] > neutral[0]);
        assert!(vibrant[5] < neutral[5]);
        assert!(vibrant[5] < 0.0);
        // The ramp of that preset is the identity: only the matrix differs.
        assert_eq!(ramp_for(&preset("Vibrant").unwrap()), ramp_for(&NEUTRAL));
    }

    #[test]
    fn the_live_ramp_reads_without_writing() {
        match gamma_is_neutral() {
            Some(neutral) => eprintln!("gamma ramp neutral: {neutral}"),
            None => eprintln!("the display driver does not expose a gamma ramp here"),
        }
    }
}
