//! The values the dashboard, the performance page and the battery page read.

/// The performance tier the firmware is running.
///
/// The EC does not store a plain enum: `Silent` is a fan-clamp value, `Turbo`
/// the absence of it and `Custom` a software memory (see `rm_core::perf`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PerfMode {
    /// 兽暴 / render tier: no clamp, no quiet bit.
    Turbo,
    #[default]
    Balanced,
    Silent,
    Custom,
}

impl PerfMode {
    /// The tier index the EC protocol uses: 0 balanced, 1 turbo, 2 silent,
    /// 3 custom. This is the numbering the firmware side uses (and the one
    /// the original console's `visualMode` values are in) — keep it identical,
    /// or the tier tables get read with balanced and turbo swapped.
    pub fn visual(self) -> u8 {
        match self {
            PerfMode::Balanced => 0,
            PerfMode::Turbo => 1,
            PerfMode::Silent => 2,
            PerfMode::Custom => 3,
        }
    }

    pub fn from_visual(visual: u8) -> Option<Self> {
        Some(match visual {
            0 => PerfMode::Balanced,
            1 => PerfMode::Turbo,
            2 => PerfMode::Silent,
            3 => PerfMode::Custom,
            _ => return None,
        })
    }

    /// The stable id used by settings and tests.
    pub fn slug(self) -> &'static str {
        match self {
            PerfMode::Turbo => "turbo",
            PerfMode::Balanced => "balanced",
            PerfMode::Silent => "silent",
            PerfMode::Custom => "custom",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Some(match slug {
            "turbo" => PerfMode::Turbo,
            "balanced" => PerfMode::Balanced,
            "silent" => PerfMode::Silent,
            "custom" => PerfMode::Custom,
            _ => return None,
        })
    }
}

/// Maps a decoded visual index onto a mode. An unknown value falls back to
/// balanced: that is what the original console decodes when neither the
/// clamp nibble nor the mode bit marks a tier.
pub fn mode_from_visual(visual: u8) -> PerfMode {
    PerfMode::from_visual(visual).unwrap_or(PerfMode::Balanced)
}

/// The CPU power limits the EC is running with, in watts. `None` when the
/// register could not be read; the UI then hides that line.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct PowerLimits {
    pub pl1: Option<u8>,
    pub pl2: Option<u8>,
    pub pl4: Option<u8>,
}

/// One telemetry sample.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Telemetry {
    pub cpu_name: String,
    pub cpu_cores: usize,
    /// Total CPU load, 0..100.
    pub cpu_load: f32,
    /// Current average core clock in MHz.
    pub cpu_mhz: u32,
    /// Package temperature in °C, when ACPI reports one.
    pub cpu_temp: Option<f32>,
    pub gpu_name: String,
    pub gpu_load: Option<f32>,
    pub gpu_mem_load: Option<f32>,
    pub gpu_temp: Option<f32>,
    /// GPU board power in W.
    pub gpu_power: Option<f32>,
    pub gpu_clock: Option<u32>,
    pub mem_used: u64,
    pub mem_total: u64,
    pub fans: Fans,
    pub battery: BatteryState,
    pub limits: PowerLimits,
    /// The keyboard backlight, when this machine's EC exposes one.
    pub keyboard: Option<KeyboardState>,
    /// The graphics route and the UEFI byte behind it.
    pub graphics: GpuState,
}

/// Both fan tachometers, in RPM, and the duty cycle the EC is driving them
/// with (it reports half-percent steps, `0..=200`, so 200 is a stopped fan).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Fans {
    pub cpu: Option<u32>,
    pub gpu: Option<u32>,
    /// Duty cycle in percent.
    pub cpu_duty: Option<u32>,
    pub gpu_duty: Option<u32>,
}

/// The battery as the dashboard shows it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct BatteryState {
    /// Windows' charge percentage.
    pub percent: Option<u8>,
    pub ac_online: bool,
    pub charging: bool,
    /// The EC charge ceiling, 100 meaning "no limit".
    pub limit: Option<u8>,
    /// The gate register that unlocks the ceiling write.
    pub gate: Option<u8>,
}

/// The machine's identity, read once at start.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Machine {
    pub manufacturer: String,
    pub model: String,
    pub board: String,
    pub bios: String,
}

impl Machine {
    /// Whether this is a Tongfang-built chassis whose EC layout we know.
    pub fn is_tongfang(&self) -> bool {
        let text = format!("{} {} {}", self.manufacturer, self.model, self.board).to_uppercase();
        text.contains("MECHREVO")
            || text.contains("机械革命")
            || text.contains("TONGFANG")
            || text.contains("GM5")
            || text.contains("GM6")
            || text.contains("GM7")
    }
}

/// The active display mode and what it can switch to.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct DisplayState {
    pub width: u32,
    pub height: u32,
    pub rate: u32,
    /// Every refresh rate the current resolution supports, ascending.
    pub rates: Vec<u32>,
    /// Panel brightness 0..100, when Windows exposes it.
    pub brightness: Option<u32>,
}

/// The effects the keyboard's own firmware can run. Everything else would be
/// the software driving one frame at a time, which this app does not do.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum KeyboardEffect {
    /// One fixed colour.
    #[default]
    Solid,
    /// The firmware cycles one of its seven colours.
    Breathing,
    /// The firmware's own rainbow.
    Rainbow,
}

impl KeyboardEffect {
    pub fn slug(self) -> &'static str {
        match self {
            KeyboardEffect::Solid => "solid",
            KeyboardEffect::Breathing => "breathing",
            KeyboardEffect::Rainbow => "rainbow",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Some(match slug {
            "solid" => KeyboardEffect::Solid,
            "breathing" => KeyboardEffect::Breathing,
            "rainbow" => KeyboardEffect::Rainbow,
            _ => return None,
        })
    }
}

/// The keyboard backlight as the EC holds it: the switch, one of four
/// brightness steps, the fixed colour (`0..=50` per channel, the EC's range)
/// and which effect is running.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct KeyboardState {
    pub on: bool,
    /// `0` is off, `1..=MAX_LEVEL` are the steps the firmware has.
    pub level: u8,
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub effect: KeyboardEffect,
}

/// The steps the firmware offers, brightest last.
pub const KEYBOARD_MAX_LEVEL: u8 = 4;

/// The colour a channel holds at full brightness.
pub const KEYBOARD_MAX_CHANNEL: u8 = 50;

/// Which adapter is driving the internal panel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GpuRoute {
    /// The integrated adapter drives the panel and the discrete one is off.
    IgpuOnly,
    /// The integrated adapter drives the panel, the discrete one is present.
    Hybrid,
    /// The discrete adapter drives the panel directly.
    Direct,
}

impl GpuRoute {
    pub fn slug(self) -> &'static str {
        match self {
            GpuRoute::IgpuOnly => "igpu",
            GpuRoute::Hybrid => "hybrid",
            GpuRoute::Direct => "direct",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Some(match slug {
            "igpu" => GpuRoute::IgpuOnly,
            "hybrid" => GpuRoute::Hybrid,
            "direct" => GpuRoute::Direct,
            _ => return None,
        })
    }
}

/// The graphics route as the machine reports it: the adapter the internal
/// panel hangs off, and the UEFI byte that decides it at the next boot.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct GpuState {
    pub route: Option<GpuRoute>,
    /// The byte at offset 98 of the UEFI variable, when it could be read.
    pub raw: Option<u8>,
    /// Name of the UEFI variable that carries it.
    pub variable: Option<String>,
    /// False while the process may not read firmware variables (not elevated).
    pub readable: bool,
}

/// A clock offset the display driver accepts, with the range it gives and the
/// value it holds now, in MHz.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ClockOffset {
    pub minimum: i32,
    pub maximum: i32,
    pub current: i32,
}

impl ClockOffset {
    pub fn contains(&self, value: i32) -> bool {
        value >= self.minimum && value <= self.maximum
    }
}

/// The two offsets the NVIDIA driver exposes on P0.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Overclock {
    pub core: Option<ClockOffset>,
    pub memory: Option<ClockOffset>,
}

/// One of the software colour presets the display page offers.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ColourPreset {
    pub id: &'static str,
    pub colour_temp: i32,
    pub gain: (f32, f32, f32),
    pub saturation: f32,
    pub contrast: f32,
    pub gamma: f32,
}
