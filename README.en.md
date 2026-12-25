# RMechrevo

A Rust MECHREVO (Tongfang) laptop control console, built on
[Native Shell (nsh)](https://nsh.dev): the window and layout are Rust.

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
│     ├─ fans.rs            both tachometers and their duty cycle (0x75B/0x75C)
│     ├─ keyboard.rs        backlight (0x78C switch/step, 0x769..76B RGB, 0x767 latch) + software carousel
│     ├─ gpu_mux.rs         graphics route (UEFI variable offset 98) + internal panel adapter
│     ├─ nvapi_oc.rs        NVIDIA clock offsets through NVAPI P-States 20
│     ├─ colour.rs          gamma ramp + 5x5 colour matrix + ICC association
│     ├─ display.rs         refresh rate + panel brightness
│     ├─ machine.rs         identity, elevation, CPU vendor, panel adapter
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

A tier is not one enum but several registers (the table is in
`crates/rm-core/src/perf.rs`), written in order and read back:

| tier     | mode 0x7AB | trigger 0x767 | clamp 0x751 | ramp 0x787 | turbo 0x45B |
| -------- | ---------- | ------------- | ----------- | ---------- | ----------- |
| balanced | 0x00       | 0x20          | 0x20        | 0x83       | 0           |
| turbo    | 0x10       | 0x20          | 0x30        | 0x00       | 0           |
| silent   | 0x00       | 0x28          | 0xA0        | 0x83       | 1           |
| custom   | 0x10       | 0x20          | 0x30        | 0x81       | 0           |

Those three clamp values are the ones the firmware writes for itself (`0x30`
performance, `0x20` standard, `0xA0` quiet); bit 4 of `0x7AB` is the mode lamp.
Measured with the same 24-thread load on an elevated process: `0x20` runs the
CPU fan at 49 %, `0x30` at 75 % — the firmware's fan table follows the write.
The power limit does not: it is `MSR 0x610`, reachable through PawnIO only.

PawnIO lives in `assets/PawnIO/`: the installer script (download, SHA-256 and
signature check; the GPL-2.0 driver itself is not redistributed) and the
`LMechrevo.IntelMSR.bin` module (LGPL-2.1-or-later, redistributed, SHA-256 in the
NOTICE). Both are embedded into the executable; the settings page shows the
driver state and installs it. The driver's device allows Administrators only, so
MSR access needs the app to run elevated.

Bits the tier does not own (keyboard brightness in `0x7AB`, its enable bit,
the trigger's shortcut bits, strong cooling in the clamp) are preserved.

## Implemented / not yet

Implemented (v1): dashboard (tier, CPU/GPU load, temperature, power, fans with
duty, memory, battery, power limits, panel), tier switching, custom PL1/PL2/PL4
with read-back verification, strong cooling, charge ceiling with automatic gate
restore, refresh-rate switching, panel brightness, keyboard backlight (switch,
four steps, one colour, breathing and rainbow through the single-zone EC
channel, plus a software carousel at eight speeds), graphics page (integrated
only / hybrid / discrete direct through the UEFI variable with a backup and
read-back, NVIDIA core and memory clock offsets with driver range checks),
screen colour (six software presets as gamma ramp plus colour matrix, ICC
profile association with read-back), settings (theme and interface language as
drop-downs — System / Light / Dark and System / English / 简体中文, the system
language by default — accent, animation, sampling interval, what the close
button does — ask once, minimize to tray or quit, the first close press asks —
launch at login (off by default, installed app only), the version and a "Check
for updates" button that asks GitHub for the latest release), interface zoom (System / 50 / 75 / 100 / 150 / 175 / 200 %, System by default) with
a 1420×1000 px default window (946.7×666.7 logical points, since `default_size` is in points), drop-downs drawn inside the scaled stage so they stay
aligned, sliders for the
custom power limits, the charge ceiling and the NVIDIA clock offsets, hover and
gradient transitions on cards, buttons and the page heading, a tray icon that
restores the hidden window, the shell
(Settings pinned to the bottom of the rail, a HUD icon in the title bar that
toggles a compact panel with the tier, CPU, GPU, fans and battery), tiers in
the order Silent, Balanced, Turbo, Custom, bilingual UI through `locales/`.

Not yet: per-key HID RGB (this machine has no `VID_048D` lighting device),
keybar/logo lighting; a fan-curve editor — this machine's EC window holds no
curve table and no duty write port (`0xB20`/`0xC83C` read back `0xFF`), see
`AGENTS.md` for the probe data; the vendor app uses its GCU service here. Also
liquid cooling, the vendor's own hardware colour calibration (GCU), battery
care policies, hotkeys, tray, overlays, auto-start, self-update, community
curves.

## Releasing

`.github/workflows/release.yml` runs on a `v*.*.*` tag (for example `v0.1.0`):

1. `check`: `cargo fmt --check`, `cargo test` and `cargo clippy` on both
   workspaces;
2. `release`: installs nsh, stamps the tag into `ui/nsh.json` and
   `ui/Cargo.toml`, runs `nsh package ui --target windows`, copies
   `.nsh/out/RMechrevo/RMechrevo.exe` to `RMechrevo-<version>.exe` and
   publishes it on a GitHub release with its sha256 in the notes.

`nsh test ui` needs the laptop's EC bridge and is not part of CI.

```bash
git tag -a v0.1.0 -m "RMechrevo 0.1.0"
git push origin main v0.1.0
```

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
