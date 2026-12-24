# RMechrevo

A Rust rewrite of the MECHREVO (Tongfang) laptop control console, built on
[Native Shell (nsh)](https://nsh.dev): the window and layout are Rust, the
hardware access lives in `crates/rm-core`.

Original project: [L-Mechrevo](../../CS/L-Mechrevo) (C# / WPF, 57k lines).

## Layout

```
RMechrevo/
├─ Cargo.toml              workspace (crates/*, excludes ui)
├─ .cargo/config.toml      release size profile (nsh runs cargo from the repo root)
├─ crates/
│  ├─ rm-types/            Telemetry / PerfMode / PowerLimits / BatteryState / DisplayState
│  └─ rm-core/             the Windows backend
│     ├─ ec.rs              \\.\ACPIDriver EC reads and writes
│     ├─ perf.rs            performance tiers (mode / trigger / clamp / turbo)
│     ├─ limits.rs          PL1 / PL2 / PL4
│     ├─ battery.rs         charge ceiling (gate 0x7C3, ceiling 0x7B9, floor 0x7D0)
│     ├─ fans.rs            both tachometers
│     ├─ display.rs         refresh rate + panel brightness
│     ├─ machine.rs         identity, elevation
│     ├─ nvml.rs            GPU telemetry through nvml.dll
│     └─ telemetry.rs       CPU load/clock/temperature (PDH), memory, one sample
└─ ui/                     the nsh app (pure Rust root)
```

## The hardware path

The original app talks to the EC through `UWACPIDriver`'s `\\.\ACPIDriver`
(the Tongfang H2RAM window at `0x700..=0x7FF`). This port reuses that installed
driver instead of shipping a kernel component:

- read: `[u32 address]` -> `[u32 value]`, `IOCTL_EC_READ = 0x9C40A488`
- write: `[u32 address, u32 value]` -> `[u32 value]`, `IOCTL_EC_WRITE = 0x9C40A48C`

`cargo test -p rm-core` exercises the real EC on this machine (power limits,
both fans, charge ceiling, thermal zone, NVIDIA telemetry, display modes); the
only write is a no-op write of the current value.

A tier is not one enum but four registers (the table is in
`crates/rm-core/src/perf.rs`), written in order and read back:

| tier | mode 0x7AB | trigger 0x767 | fan clamp 0x751 | turbo 0x45B |
|---|---|---|---|---|
| silent | 0x00 | 0x28 | 0xA0 | 1 |
| balanced | 0x10 | 0x20 | 0x10 | 0 |
| turbo | 0x00 | 0x20 | 0x00 | 0 |
| custom | 0x10 | 0x20 | 0x10 | 0 |

Bits the tier does not own (keyboard brightness in `0x7AB`, its enable bit,
the trigger's shortcut bits, strong cooling in the clamp) are preserved.

## Implemented / not yet

Implemented (v1): dashboard (tier, CPU/GPU load, temperature, power, fans,
memory, battery, power limits, panel), tier switching, custom PL1/PL2/PL4 with
read-back verification, strong cooling, charge ceiling with automatic gate
restore, refresh-rate switching, panel brightness, appearance/accent/language/
animation/interval settings, bilingual UI through `locales/`.

Not yet: keyboard/keybar/logo lighting, fan-curve editor, liquid cooling, GPU
mux switching, colour calibration, hotkeys, tray, overlays, auto-start,
self-update, community curves.

## Build and run

```bash
nsh check ui
nsh test ui                  # headless; reads hardware, writes none
nsh run ui
nsh package ui --target windows
```

The `\\.\ACPIDriver` device comes from `UWACPIDriver.sys`, normally installed by
L-Mechrevo or the vendor control center. Without it the app reports the EC
bridge as unavailable and still shows CPU/GPU/memory/battery telemetry.
