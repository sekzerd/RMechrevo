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
    /// The visual index the EC protocol uses: 0 turbo, 1 balanced, 2 silent,
    /// 3 custom.
    pub fn visual(self) -> u8 {
        match self {
            PerfMode::Turbo => 0,
            PerfMode::Balanced => 1,
            PerfMode::Silent => 2,
            PerfMode::Custom => 3,
        }
    }

    pub fn from_visual(visual: u8) -> Option<Self> {
        Some(match visual {
            0 => PerfMode::Turbo,
            1 => PerfMode::Balanced,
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

/// Maps a decoded visual index onto a mode (turbo for unknown values, which
/// is what the firmware reports when neither clamp nor mode bit is set).
pub fn mode_from_visual(visual: u8) -> PerfMode {
    PerfMode::from_visual(visual).unwrap_or(PerfMode::Turbo)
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
}

/// Both fan tachometers, in RPM.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Fans {
    pub cpu: Option<u32>,
    pub gpu: Option<u32>,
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
