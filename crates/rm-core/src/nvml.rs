//! GPU telemetry through NVML (`nvml.dll`, shipped with the NVIDIA driver).
//!
//! Only the calls the dashboard needs: utilisation, temperature, board power,
//! graphics clock, memory use and the marketing name. Non-NVIDIA machines get
//! `None` and the page drops the GPU card.

use std::ffi::{c_char, c_void};
use std::sync::OnceLock;

use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::core::{PCSTR, w};

type Init = unsafe extern "C" fn() -> i32;
type Shutdown = unsafe extern "C" fn() -> i32;
type GetCount = unsafe extern "C" fn(*mut u32) -> i32;
type GetHandle = unsafe extern "C" fn(u32, *mut *mut c_void) -> i32;
type GetUtilization = unsafe extern "C" fn(*mut c_void, *mut Utilization) -> i32;
type GetTemperature = unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32;
type GetPower = unsafe extern "C" fn(*mut c_void, *mut u32) -> i32;
type GetClock = unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32;
type GetName = unsafe extern "C" fn(*mut c_void, *mut c_char, u32) -> i32;
type GetMemory = unsafe extern "C" fn(*mut c_void, *mut Memory) -> i32;

#[repr(C)]
#[derive(Default)]
struct Utilization {
    gpu: u32,
    memory: u32,
}

#[repr(C)]
#[derive(Default)]
struct Memory {
    total: u64,
    free: u64,
    used: u64,
}

const TEMPERATURE_GPU: u32 = 0;
const CLOCK_GRAPHICS: u32 = 0;

struct Nvml {
    shutdown: Shutdown,
    count: GetCount,
    handle: GetHandle,
    utilization: GetUtilization,
    temperature: GetTemperature,
    power: GetPower,
    clock: GetClock,
    name: GetName,
    memory: GetMemory,
}

/// One GPU as the dashboard shows it.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct GpuSample {
    pub name: String,
    pub load: f32,
    pub memory_load: f32,
    pub temperature: Option<f32>,
    pub power: Option<f32>,
    pub clock: Option<u32>,
    pub memory_used: u64,
    pub memory_total: u64,
}

fn symbol(library: windows::Win32::Foundation::HMODULE, name: &str) -> Option<*const c_void> {
    let mut name = name.to_owned();
    name.push('\0');
    unsafe { GetProcAddress(library, PCSTR::from_raw(name.as_ptr())) }.map(|f| f as *const c_void)
}

/// Reinterprets an exported symbol as one of the call signatures above.
unsafe fn cast<T: Copy>(pointer: *const c_void) -> T {
    debug_assert_eq!(
        std::mem::size_of::<T>(),
        std::mem::size_of::<*const c_void>()
    );
    unsafe { std::mem::transmute_copy(&pointer) }
}

fn load() -> Option<Nvml> {
    unsafe {
        let library = LoadLibraryW(w!("nvml.dll")).ok()?;
        let init: Init = cast(symbol(library, "nvmlInit_v2")?);
        if init() != 0 {
            return None;
        }
        Some(Nvml {
            shutdown: cast(symbol(library, "nvmlShutdown")?),
            count: cast(symbol(library, "nvmlDeviceGetCount_v2")?),
            handle: cast(symbol(library, "nvmlDeviceGetHandleByIndex_v2")?),
            utilization: cast(symbol(library, "nvmlDeviceGetUtilizationRates")?),
            temperature: cast(symbol(library, "nvmlDeviceGetTemperature")?),
            power: cast(symbol(library, "nvmlDeviceGetPowerUsage")?),
            clock: cast(symbol(library, "nvmlDeviceGetClockInfo")?),
            name: cast(symbol(library, "nvmlDeviceGetName")?),
            memory: cast(symbol(library, "nvmlDeviceGetMemoryInfo")?),
        })
    }
}

fn nvml() -> Option<&'static Nvml> {
    static NVML: OnceLock<Option<Nvml>> = OnceLock::new();
    NVML.get_or_init(load).as_ref()
}

/// The first GPU, or `None` on a machine without NVIDIA hardware.
pub fn sample() -> Option<GpuSample> {
    let nvml = nvml()?;
    unsafe {
        let mut count = 0u32;
        if (nvml.count)(&mut count) != 0 || count == 0 {
            return None;
        }
        let mut device = std::ptr::null_mut();
        if (nvml.handle)(0, &mut device) != 0 {
            return None;
        }

        let mut name = [0 as c_char; 96];
        let name = if (nvml.name)(device, name.as_mut_ptr(), name.len() as u32) == 0 {
            let bytes: Vec<u8> = name
                .iter()
                .take_while(|&&c| c != 0)
                .map(|&c| c as u8)
                .collect();
            String::from_utf8_lossy(&bytes).trim().to_owned()
        } else {
            String::new()
        };

        let mut utilization = Utilization::default();
        let load = if (nvml.utilization)(device, &mut utilization) == 0 {
            utilization.gpu as f32
        } else {
            0.0
        };
        let memory_load = if (nvml.utilization)(device, &mut utilization) == 0 {
            utilization.memory as f32
        } else {
            0.0
        };

        let mut temperature = 0u32;
        let temperature = ((nvml.temperature)(device, TEMPERATURE_GPU, &mut temperature) == 0
            && temperature > 0
            && temperature < 120)
            .then_some(temperature as f32);

        let mut power = 0u32;
        let power = ((nvml.power)(device, &mut power) == 0).then_some(power as f32 / 1000.0);

        let mut clock = 0u32;
        let clock =
            ((nvml.clock)(device, CLOCK_GRAPHICS, &mut clock) == 0 && clock > 0).then_some(clock);

        let mut memory = Memory::default();
        let (memory_used, memory_total) = if (nvml.memory)(device, &mut memory) == 0 {
            (memory.used, memory.total)
        } else {
            (0, 0)
        };

        let _ = nvml.shutdown;
        Some(GpuSample {
            name,
            load,
            memory_load,
            temperature,
            power,
            clock,
            memory_used,
            memory_total,
        })
    }
}
