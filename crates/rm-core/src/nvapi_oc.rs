//! NVIDIA clock offsets through NVAPI's P-States 20 interface.
//!
//! Port of `NvapiPStates.cs` from the original app: the driver exposes the
//! clock offsets of P0 (`Graphics` and `Memory` domain) as an editable kHz
//! delta with its own range. Reading works for any user; writing needs an
//! elevated process and the driver echoes the value back a moment later, so
//! the write is read back with a few retries and only reported when the
//! driver really holds it.
//!
//! Two things from the original are kept on purpose: the version word is the
//! struct's own size (`size | 1 << 16`, not the usual `0x00010001`), and
//! `NvAPI_Unload` is never called — the vendor wrapper shares the same NVAPI
//! state and crashes after an unload.

#[cfg(windows)]
mod nvapi {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// `nvapi_QueryInterface` ids, the same table the original uses.
    const ID_INITIALIZE: u32 = 0x0150_E828;
    const ID_GET_ERROR_MESSAGE: u32 = 0x6C2D_048C;
    const ID_ENUM_PHYSICAL_GPUS: u32 = 0xE5AC_921F;
    const ID_GPU_GET_PSTATES20: u32 = 0x6FF8_1213;
    const ID_GPU_SET_PSTATES20: u32 = 0x0F4D_AE6B;

    const MAX_PSTATES: usize = 16;
    const MAX_CLOCKS: usize = 8;
    const MAX_BASE_VOLTAGES: usize = 4;
    const DOMAIN_GRAPHICS: u32 = 0;
    const DOMAIN_MEMORY: u32 = 4;
    const PSTATE_P0: u32 = 0;
    const MAX_PHYSICAL_GPUS: usize = 64;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct ParamDelta {
        value: i32,
        minimum: i32,
        maximum: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct ClockEntry {
        domain_id: u32,
        clock_type: u32,
        is_editable: u32,
        freq_delta: ParamDelta,
        data: [u32; 5],
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct BaseVoltageEntry {
        domain_id: u32,
        is_editable: u32,
        value: u32,
        value_delta: ParamDelta,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Pstate {
        pstate_id: u32,
        is_editable: u32,
        clocks: [ClockEntry; MAX_CLOCKS],
        base_voltages: [BaseVoltageEntry; MAX_BASE_VOLTAGES],
    }

    impl Default for Pstate {
        fn default() -> Self {
            unsafe { std::mem::zeroed() }
        }
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct PstatesInfo {
        version: u32,
        is_editable: u32,
        num_pstates: u32,
        num_clocks: u32,
        num_base_voltages: u32,
        pstates: [Pstate; MAX_PSTATES],
    }

    impl Default for PstatesInfo {
        fn default() -> Self {
            unsafe { std::mem::zeroed() }
        }
    }

    impl PstatesInfo {
        /// The version word: the struct's size with version 1 in the high half.
        fn new() -> Self {
            Self {
                version: (size_of::<PstatesInfo>() as u32) | (1 << 16),
                ..Default::default()
            }
        }
    }

    type InitializeFn = unsafe extern "C" fn() -> i32;
    type ErrorMessageFn = unsafe extern "C" fn(i32, *mut u8) -> i32;
    type EnumPhysicalGpusFn = unsafe extern "C" fn(*mut *mut c_void, *mut u32) -> i32;
    type GetPstates20Fn = unsafe extern "C" fn(*mut c_void, *mut PstatesInfo) -> i32;
    type SetPstates20Fn = unsafe extern "C" fn(*mut c_void, *const PstatesInfo) -> i32;
    type QueryInterfaceFn = unsafe extern "C" fn(u32) -> *const c_void;

    struct Api {
        initialize: InitializeFn,
        error_message: ErrorMessageFn,
        enum_physical_gpus: EnumPhysicalGpusFn,
        get_pstates20: GetPstates20Fn,
        set_pstates20: SetPstates20Fn,
    }

    static INITIALIZED: AtomicBool = AtomicBool::new(false);

    fn lookup(query: QueryInterfaceFn, id: u32) -> Option<*const c_void> {
        let pointer = unsafe { query(id) };
        if pointer.is_null() {
            None
        } else {
            Some(pointer)
        }
    }

    fn load() -> Option<Api> {
        use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        use windows::core::PCWSTR;

        let name: Vec<u16> = "nvapi64.dll"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let module = unsafe { LoadLibraryW(PCWSTR(name.as_ptr())) }.ok()?;
        let symbol = unsafe { GetProcAddress(module, windows::core::s!("nvapi_QueryInterface")) }?;
        let query: QueryInterfaceFn = unsafe { std::mem::transmute(symbol) };
        // SAFETY: every pointer comes from `nvapi_QueryInterface` itself and is
        // only called with the signature that NVAPI's own headers declare.
        unsafe {
            Some(Api {
                initialize: std::mem::transmute::<*const c_void, InitializeFn>(lookup(
                    query,
                    ID_INITIALIZE,
                )?),
                error_message: std::mem::transmute::<*const c_void, ErrorMessageFn>(lookup(
                    query,
                    ID_GET_ERROR_MESSAGE,
                )?),
                enum_physical_gpus: std::mem::transmute::<*const c_void, EnumPhysicalGpusFn>(
                    lookup(query, ID_ENUM_PHYSICAL_GPUS)?,
                ),
                get_pstates20: std::mem::transmute::<*const c_void, GetPstates20Fn>(lookup(
                    query,
                    ID_GPU_GET_PSTATES20,
                )?),
                set_pstates20: std::mem::transmute::<*const c_void, SetPstates20Fn>(lookup(
                    query,
                    ID_GPU_SET_PSTATES20,
                )?),
            })
        }
    }

    /// The message NVAPI gives a status code, for the failure text.
    fn describe(api: &Api, status: i32) -> String {
        let mut buffer = [0u8; 128];
        let ok = unsafe { (api.error_message)(status, buffer.as_mut_ptr()) } == 0;
        let text = String::from_utf8_lossy(&buffer)
            .trim_end_matches('\0')
            .trim()
            .to_owned();
        if ok && !text.is_empty() {
            format!("{text} (0x{:08X})", status as u32)
        } else {
            format!("0x{:08X}", status as u32)
        }
    }

    /// Same as the original: initialise once per process, never unload.
    fn ensure_initialized(api: &Api) -> Result<(), String> {
        if INITIALIZED.load(Ordering::SeqCst) {
            return Ok(());
        }
        let status = unsafe { (api.initialize)() };
        if status != 0 {
            return Err(format!(
                "NvAPI_Initialize returned {}",
                describe(api, status)
            ));
        }
        INITIALIZED.store(true, Ordering::SeqCst);
        Ok(())
    }

    fn first_gpu(api: &Api) -> Result<*mut c_void, String> {
        let mut handles = [std::ptr::null_mut::<c_void>(); MAX_PHYSICAL_GPUS];
        let mut count = 0u32;
        let status = unsafe { (api.enum_physical_gpus)(handles.as_mut_ptr(), &mut count) };
        if status != 0 {
            return Err(format!(
                "NvAPI_EnumPhysicalGPUs returned {}",
                describe(api, status)
            ));
        }
        if count == 0 || handles[0].is_null() {
            return Err("NVAPI enumerated no physical GPU".to_owned());
        }
        Ok(handles[0])
    }

    /// The P0 entry with its graphics and memory clock entries.
    struct P0 {
        info: PstatesInfo,
        core: usize,
        memory: usize,
    }

    fn read_p0(api: &Api, gpu: *mut c_void) -> Result<P0, String> {
        let mut info = PstatesInfo::new();
        let status = unsafe { (api.get_pstates20)(gpu, &mut info) };
        if status != 0 {
            return Err(format!(
                "NvAPI_GPU_GetPstates20 returned {}",
                describe(api, status)
            ));
        }
        let pstate_count = (info.num_pstates as usize).min(MAX_PSTATES);
        let clock_count = (info.num_clocks as usize).min(MAX_CLOCKS);
        for index in 0..pstate_count {
            if info.pstates[index].pstate_id != PSTATE_P0 {
                continue;
            }
            let mut core = None;
            let mut memory = None;
            for (clock, entry) in info.pstates[index]
                .clocks
                .iter()
                .take(clock_count)
                .enumerate()
            {
                match entry.domain_id {
                    DOMAIN_GRAPHICS => core = Some(clock),
                    DOMAIN_MEMORY => memory = Some(clock),
                    _ => {}
                }
            }
            let (Some(core), Some(memory)) = (core, memory) else {
                return Err(format!(
                    "P0 clock domains incomplete: numClocks={} core={core:?} memory={memory:?}",
                    info.num_clocks
                ));
            };
            return Ok(P0 { info, core, memory });
        }
        Err(format!(
            "NVAPI returned no P0 (numPstates={})",
            info.num_pstates
        ))
    }

    pub(super) fn read() -> Result<rm_types::Overclock, String> {
        let api = load().ok_or_else(|| "nvapi64.dll is not available".to_owned())?;
        ensure_initialized(&api)?;
        let gpu = first_gpu(&api)?;
        let p0 = read_p0(&api, gpu)?;
        let pstate = p0.info.pstates.iter().find(|p| p.pstate_id == PSTATE_P0);
        let Some(pstate) = pstate else {
            return Err("NVAPI returned no P0".to_owned());
        };
        // Only domains the driver marks editable can be changed at all.
        let offset = |entry: &ClockEntry| -> Option<rm_types::ClockOffset> {
            if entry.is_editable == 0 {
                return None;
            }
            let minimum = ceiling_mhz(entry.freq_delta.minimum);
            let maximum = floor_mhz(entry.freq_delta.maximum);
            if maximum <= minimum {
                return None;
            }
            Some(rm_types::ClockOffset {
                minimum,
                maximum,
                current: round_mhz(entry.freq_delta.value),
            })
        };
        Ok(rm_types::Overclock {
            core: offset(&pstate.clocks[p0.core]),
            memory: offset(&pstate.clocks[p0.memory]),
        })
    }

    pub(super) fn write(core_mhz: i32, memory_mhz: i32) -> Result<(i32, i32), String> {
        let api = load().ok_or_else(|| "nvapi64.dll is not available".to_owned())?;
        ensure_initialized(&api)?;
        let gpu = first_gpu(&api)?;
        let p0 = read_p0(&api, gpu)?;
        let index = p0
            .info
            .pstates
            .iter()
            .position(|pstate| pstate.pstate_id == PSTATE_P0)
            .ok_or_else(|| "NVAPI returned no P0".to_owned())?;
        let existing = &p0.info.pstates[index];
        let core_entry = existing.clocks[p0.core];
        let memory_entry = existing.clocks[p0.memory];
        let applied_core = round_mhz(core_entry.freq_delta.value);
        let applied_memory = round_mhz(memory_entry.freq_delta.value);
        if existing.is_editable == 0 || core_entry.is_editable == 0 || memory_entry.is_editable == 0
        {
            return Err("P0 is not editable".to_owned());
        }
        check_range("core", core_mhz, &core_entry.freq_delta)?;
        check_range("memory", memory_mhz, &memory_entry.freq_delta)?;
        if core_mhz == applied_core && memory_mhz == applied_memory {
            return Ok((applied_core, applied_memory));
        }
        let mut request = PstatesInfo::new();
        request.is_editable = p0.info.is_editable;
        request.num_pstates = 1;
        request.num_clocks = 2;
        request.num_base_voltages = 0;
        request.pstates[0].pstate_id = PSTATE_P0;
        request.pstates[0].is_editable = existing.is_editable;
        // Only the delta changes; type, fixed frequency and the editable bits
        // travel back the way the driver handed them over.
        let mut core_out = core_entry;
        core_out.freq_delta.value = core_mhz * 1000;
        let mut memory_out = memory_entry;
        memory_out.freq_delta.value = memory_mhz * 1000;
        request.pstates[0].clocks[0] = core_out;
        request.pstates[0].clocks[1] = memory_out;
        let status = unsafe { (api.set_pstates20)(gpu, &request) };
        if status != 0 {
            return Err(format!(
                "NvAPI_GPU_SetPstates20 returned {}",
                describe(&api, status)
            ));
        }
        // The driver takes a moment to report the new value.
        let mut last = (applied_core, applied_memory);
        for attempt in 0..6 {
            std::thread::sleep(std::time::Duration::from_millis(if attempt == 0 {
                80
            } else {
                250
            }));
            if let Ok(read_back) = read() {
                let core_now = read_back.core.map(|offset| offset.current).unwrap_or(0);
                let memory_now = read_back.memory.map(|offset| offset.current).unwrap_or(0);
                last = (core_now, memory_now);
                if core_now == core_mhz && memory_now == memory_mhz {
                    return Ok(last);
                }
            }
        }
        Err(format!(
            "The driver accepted the write but reports core={} memory={} MHz",
            last.0, last.1
        ))
    }

    fn check_range(label: &str, mhz: i32, delta: &ParamDelta) -> Result<(), String> {
        // Zero always means "no offset", so it is allowed even when the
        // driver gives no usable range.
        if mhz == 0 {
            return Ok(());
        }
        let minimum = ceiling_mhz(delta.minimum);
        let maximum = floor_mhz(delta.maximum);
        if maximum <= minimum {
            return Err(format!(
                "{label} offset range unavailable (driver reports {}..{} kHz)",
                delta.minimum, delta.maximum
            ));
        }
        if mhz < minimum || mhz > maximum {
            return Err(format!(
                "{label} offset {mhz} MHz is outside the driver range {minimum}..{maximum} MHz"
            ));
        }
        Ok(())
    }

    fn round_mhz(khz: i32) -> i32 {
        (khz as f64 / 1000.0).round() as i32
    }

    fn floor_mhz(khz: i32) -> i32 {
        (khz as f64 / 1000.0).floor() as i32
    }

    fn ceiling_mhz(khz: i32) -> i32 {
        (khz as f64 / 1000.0).ceil() as i32
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_struct_sizes_match_the_driver() {
            // 0x1C94 is the version word the original computes from the same
            // three array sizes; a layout change breaks the driver contract.
            assert_eq!(size_of::<ClockEntry>(), 44);
            assert_eq!(size_of::<Pstate>(), 456);
            assert_eq!(size_of::<PstatesInfo>(), 7316);
            assert_eq!(PstatesInfo::new().version, 0x0001_1C94);
        }
    }
}

use rm_types::{Failure, Overclock, Result};

/// Turns the driver's own message into a translatable failure: the common
/// cases get their own line, anything else carries the driver text as an
/// argument so the page can still show what went wrong.
#[cfg(windows)]
fn to_failure(message: String) -> Failure {
    if message.contains("nvapi64")
        || message.contains("no physical GPU")
        || message.contains("Initialize")
    {
        return Failure::new("The NVIDIA driver is not available");
    }
    if message.contains("INVALID_USER_PRIVILEGE") {
        return Failure::new("Changing the clock offset needs an elevated process");
    }
    if message.contains("outside the driver range") || message.contains("range unavailable") {
        return Failure::with_args(
            "The clock offset is outside the driver range",
            vec![message],
        );
    }
    Failure::with_args(
        "The graphics driver refused the clock offset",
        vec![message],
    )
}

/// The offsets and ranges the driver reports for P0.
#[cfg(windows)]
pub fn state() -> Result<Overclock> {
    nvapi::read().map_err(to_failure)
}

/// Applies both offsets and reports what the driver holds afterwards.
#[cfg(windows)]
pub fn set(core_mhz: i32, memory_mhz: i32) -> Result<(i32, i32)> {
    nvapi::write(core_mhz, memory_mhz).map_err(to_failure)
}

#[cfg(not(windows))]
pub fn state() -> Result<Overclock> {
    Err(Failure::new("NVAPI is only available on Windows"))
}

#[cfg(not(windows))]
pub fn set(_core_mhz: i32, _memory_mhz: i32) -> Result<(i32, i32)> {
    Err(Failure::new("NVAPI is only available on Windows"))
}
