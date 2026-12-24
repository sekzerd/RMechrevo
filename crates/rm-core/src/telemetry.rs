//! One dashboard sample: CPU load, clock and temperature, memory, GPU, fans,
//! battery and the power limits.

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use rm_types::Telemetry;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhOpenQueryW,
};
use windows::Win32::System::Power::{
    CallNtPowerInformation, PROCESSOR_POWER_INFORMATION, ProcessorInformation,
};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    ALL_PROCESSOR_GROUPS, GetActiveProcessorCount, GetSystemTimes,
};
use windows::core::{PCWSTR, w};

/* ------------------------------------------------------------------ cpu */

#[derive(Clone, Copy, Default)]
struct CpuTimes {
    idle: u64,
    kernel: u64,
    user: u64,
}

fn filetime_ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

fn read_cpu_times() -> Option<CpuTimes> {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).ok()? };
    Some(CpuTimes {
        idle: filetime_ticks(idle),
        // Kernel time includes the idle time.
        kernel: filetime_ticks(kernel),
        user: filetime_ticks(user),
    })
}

fn cpu_load() -> f32 {
    static PREVIOUS: Mutex<Option<CpuTimes>> = Mutex::new(None);
    let Some(now) = read_cpu_times() else {
        return 0.0;
    };
    let mut previous = PREVIOUS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(before) = *previous else {
        *previous = Some(now);
        return 0.0;
    };
    *previous = Some(now);
    drop(previous);

    let idle = now.idle.saturating_sub(before.idle);
    let total = now
        .kernel
        .saturating_sub(before.kernel)
        .saturating_add(now.user.saturating_sub(before.user));
    if total == 0 {
        return 0.0;
    }
    (((total - idle.min(total)) as f64 / total as f64) * 100.0) as f32
}

/// Processor count and the average current clock in MHz.
fn cpu_clock() -> (usize, u32) {
    let cores = unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) } as usize;
    if cores == 0 {
        return (0, 0);
    }
    let mut buffer = vec![PROCESSOR_POWER_INFORMATION::default(); cores];
    let size = (buffer.len() * std::mem::size_of::<PROCESSOR_POWER_INFORMATION>()) as u32;
    let status = unsafe {
        CallNtPowerInformation(
            ProcessorInformation,
            None,
            0,
            Some(buffer.as_mut_ptr() as *mut core::ffi::c_void),
            size,
        )
    };
    if status.is_err() {
        return (cores, 0);
    }
    let total: u32 = buffer.iter().map(|cpu| cpu.CurrentMhz).sum();
    (cores, total / cores as u32)
}

/// The ACPI thermal zone through PDH, which needs no driver and no elevation.
/// The counter reports tenths of a degree Celsius.
fn cpu_temperature() -> Option<f32> {
    // PDH handles are raw pointers, so the cached pair is kept as addresses
    // and rebuilt on each sample; the query itself stays open for the process.
    static QUERY: Mutex<Option<(usize, usize)>> = Mutex::new(None);
    let mut guard = QUERY.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        let mut query = PDH_HQUERY::default();
        if unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) } != 0 {
            return None;
        }
        let mut counter = PDH_HCOUNTER::default();
        let path = w!(r"\Thermal Zone Information(*)\Temperature");
        if unsafe { PdhAddEnglishCounterW(query, path, 0, &mut counter) } != 0 {
            let _ = unsafe { PdhCloseQuery(query) };
            return None;
        }
        *guard = Some((query.0 as usize, counter.0 as usize));
    }
    let &(query, counter) = guard.as_ref()?;
    let query = PDH_HQUERY(query as *mut core::ffi::c_void);
    let counter = PDH_HCOUNTER(counter as *mut core::ffi::c_void);
    unsafe {
        if PdhCollectQueryData(query) != 0 {
            return None;
        }
        let mut size = 0u32;
        let mut items = 0u32;
        let status =
            PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut items, None);
        if status != PDH_MORE_DATA {
            return None;
        }
        let mut buffer = vec![0u8; size as usize];
        let array = buffer.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
        if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut items, Some(array))
            != 0
        {
            return None;
        }
        let items = std::slice::from_raw_parts(array, items as usize);
        let mut hottest: Option<f32> = None;
        for item in items {
            let value = item.FmtValue.Anonymous.doubleValue;
            if value.is_finite() && (1.0..2000.0).contains(&value) {
                let celsius = (value / 10.0) as f32;
                hottest = Some(hottest.map_or(celsius, |hot: f32| hot.max(celsius)));
            }
        }
        hottest.filter(|value| *value > 5.0)
    }
}

pub fn cpu_name() -> String {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(super::machine::cpu_name).clone()
}

/* --------------------------------------------------------------- memory */

fn memory() -> (u64, u64) {
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    if unsafe { GlobalMemoryStatusEx(&mut status) }.is_err() || status.ullTotalPhys == 0 {
        return (0, 0);
    }
    let total = status.ullTotalPhys;
    let used = total.saturating_sub(status.ullAvailPhys);
    (used, total)
}

/* --------------------------------------------------------------- sample */

/// The CPU temperature's refresh interval: PDH samples are cheap but the
/// firmware only updates a thermal zone about once a second.
const TEMPERATURE_INTERVAL: Duration = Duration::from_secs(2);

pub fn sample() -> Telemetry {
    static TEMPERATURE: Mutex<Option<(Instant, Option<f32>)>> = Mutex::new(None);

    let temperature = {
        let mut cache = TEMPERATURE.lock().unwrap_or_else(|e| e.into_inner());
        let fresh = cache
            .as_ref()
            .is_some_and(|(at, _)| at.elapsed() < TEMPERATURE_INTERVAL);
        if !fresh {
            *cache = Some((Instant::now(), cpu_temperature()));
        }
        cache.as_ref().and_then(|(_, value)| *value)
    };
    let (cores, mhz) = cpu_clock();
    let (mem_used, mem_total) = memory();
    let gpu = super::nvml::sample();

    Telemetry {
        cpu_name: cpu_name(),
        cpu_cores: cores,
        cpu_load: cpu_load(),
        cpu_mhz: mhz,
        cpu_temp: temperature,
        gpu_name: gpu.as_ref().map(|gpu| gpu.name.clone()).unwrap_or_default(),
        gpu_load: gpu.as_ref().map(|gpu| gpu.load),
        gpu_mem_load: gpu.as_ref().map(|gpu| gpu.memory_load),
        gpu_temp: gpu.as_ref().and_then(|gpu| gpu.temperature),
        gpu_power: gpu.as_ref().and_then(|gpu| gpu.power),
        gpu_clock: gpu.as_ref().and_then(|gpu| gpu.clock),
        mem_used,
        mem_total,
        fans: super::fans::read(),
        battery: super::battery::read(),
        limits: super::limits::read(),
        keyboard: super::keyboard::state(),
        graphics: super::gpu_mux::state(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_sample_has_a_processor_and_a_load_in_range() {
        let sample = super::sample();
        assert!(!sample.cpu_name.is_empty(), "no CPU name from the registry");
        assert!(sample.cpu_cores > 0);
        assert!((0.0..=100.0).contains(&sample.cpu_load));
        if let Some(temperature) = sample.cpu_temp {
            assert!(
                (5.0..=110.0).contains(&temperature),
                "CPU at {temperature} °C"
            );
        }
    }
}
