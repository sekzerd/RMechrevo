# RMechrevo

A Rust port of the MECHREVO (机械革命) laptop control console

## Screenshots

| Dark | Light |
| ---- | ----- |
| ![Dashboard (dark)](images/dark_1.png) | ![Dashboard (light)](images/light_1.png) |
| ![Lighting (dark)](images/dark_4.png) | ![Performance (light)](images/light_2.png) |

## Layout

```
RMechrevo/
├─ Cargo.toml              workspace (crates/*, ui excluded)
├─ .cargo/config.toml      release size profile (nsh runs cargo at the repo root)
├─ images/                 README screenshots (dark / light)
├─ crates/
│  ├─ rm-types/            data model: Telemetry / PerfMode / PowerLimits / BatteryState / DisplayState
│  └─ rm-core/             Windows backend:
│     ├─ ec.rs               EC access through \\.\ACPIDriver (IOCTL_EC_READ / IOCTL_EC_WRITE)
│     ├─ perf.rs             performance tiers (mode / trigger / clamp / turbo registers)
│     ├─ limits.rs           PL1 / PL2 / PL4
│     ├─ battery.rs          charge ceiling (gate 0x7C3 + ceiling 0x7B9 + resume floor 0x7D0)
│     ├─ fans.rs             both tachometers (0x464/0x465, 0x46C/0x46B) + duty (0x75B/0x75C, read-only)
│     ├─ keyboard.rs         keyboard backlight (single zone: 0x78C switch/level, 0x769~76B RGB, 0x7C5 breathing, 0x767 latch) + software carousel
│     ├─ gpu_mux.rs          graphics route (UEFI variable offset 98, Intel/AMD encodings) + internal-panel adapter
│     ├─ nvapi_oc.rs         NVIDIA clock offsets (NVAPI P-States 20, P0 core/memory)
│     ├─ colour.rs           screen colour (gamma curve + 5×5 colour matrix + ICC association)
│     ├─ display.rs          refresh rate (EnumDisplaySettings/ChangeDisplaySettings) + brightness (video power setting, DDC fallback)
│     ├─ machine.rs          machine identity, elevation, CPU vendor, internal-panel adapter
│     ├─ nvml.rs             GPU telemetry (nvml.dll)
│     └─ telemetry.rs        CPU load/clock/temperature (PDH thermal zones), memory, one sample
└─ ui/                     the nsh app (pure Rust root)
   ├─ nsh.json               name/id/version, rust ".", root "App"
   ├─ locales/               en.json, zh-CN.json (keys are the English originals)
   ├─ icon.svg               app icon (SVG, nsh package embeds it in the exe)
   ├─ App.test.tsx           nsh test: reads hardware, changes no register
   └─ src/                   app/shell/pages/state/theme/ui/i18n/settings
```

## Hardware path

The original talks to the EC through `UWACPIDriver`'s `\\.\ACPIDriver` (the Uniwill H2RAM
window `0x700..=0x7FF`). This project reuses the driver already installed on the machine and
introduces no new kernel component:

- read: `[u32 address]` → `[u32 value]`, `IOCTL_EC_READ = 0x9C40A488`
- write: `[u32 address, u32 value]` → `[u32 value]`, `IOCTL_EC_WRITE = 0x9C40A48C`

On this machine `cargo test -p rm-core` really reads the EC: power limits, both fans, the
charge ceiling, thermal-zone temperatures, NVIDIA telemetry and the display mode; the only
write is a no-op that puts the current value back.

A tier is not one enum but a combination of registers (the table in
`crates/rm-core/src/perf.rs`):

| Tier     | mode 0x7AB | trigger 0x767 | clamp 0x751 | ramp 0x787 | turbo 0x45B |
| -------- | ---------- | ------------- | ----------- | ---------- | ----------- |
| Balanced | 0x00       | 0x20          | 0x20        | 0x83       | 0           |
| Turbo    | 0x10       | 0x20          | 0x30        | 0x00       | 0           |
| Silent   | 0x00       | 0x28          | 0xA0        | 0x83       | 1           |
| Custom   | 0x10       | 0x20          | 0x30        | 0x81       | 0           |

The three `0x751` values are exactly what the firmware writes for itself (`0x30`
performance / `0x20` standard / `0xA0` eco); `0x7AB` bit4 is the mode lamp. Measured under
one elevated 24-thread load: the CPU fan sits at 49 % with `0x20` and 75 % with `0x30` — the
firmware's fan table follows the clamp, but the power limit does not: the CPU power limit
only answers MSR `0x610`.

CPU power limits go through PawnIO: `assets/PawnIO/` holds the PawnIO install script
(download + SHA-256 + signature checks; the driver itself is never bundled) and the
`LMechrevo.IntelMSR.bin` module (LGPL-2.1-or-later, bundled, SHA-256 recorded in its NOTICE).
Both are embedded into the exe at build time; Settings → "CPU power limit driver" shows the
state and installs the driver. ⚠️ The device only opens for Administrators, so reading and
writing the MSR needs this program to run elevated.

Every write is read back byte by byte; `0x7AB`'s high three bits (keyboard level), its enable
bit, the trigger's shortcut bits and the clamp's strong-cooling bit are preserved with
read-modify-writes.

## Implemented / not implemented

Implemented (v1):

- Dashboard: tier switch, CPU load/clock/temperature, GPU load/temperature/power/clock, both
  fans, memory, battery and charge ceiling, power limits, panel information
- Performance page: the four tiers, custom PL1/PL2/PL4 (step + apply + read-back), strong
  cooling switch
- Battery page: charge ceiling (40–100 %, 100 = no limit) with the gate restored after the
  write
- Display page: the refresh rates the panel offers, brightness (through the video power
  setting, DDC for an external panel), six software colour presets plus off, ICC profile
  association (read back)
- Lighting page: backlight switch, four levels, solid colour, breathing / rainbow, software
  carousel (eight speeds)
- Graphics page: iGPU only / hybrid / discrete direct (UEFI variable, needs a restart,
  backup before the write and read-back after), NVIDIA core/memory clock offsets (driver
  range checks + read-back)
- Settings: theme (system / light / dark, drop-down), accent colour, interface language
  (system / English / 简体中文, drop-down, system by default), animations, sampling interval,
  what the close button does (ask once / minimize to tray / quit — the first × shows a
  dialog), launch at login (written into the user's `Run` key, so a portable copy works too;
autostart carries `--tray` and lands in the tray), the version and "Check for
  updates" (asks GitHub for the latest release, opens the download page)
- Interface zoom: system / 50 / 75 / 100 / 150 / 175 / 200 %, system by default; the window
  starts at 1420×1000 px (`default_size` is in points, so 946.7×666.7 at 150 % scaling)
- Sliders for the custom PL1/PL2/PL4, the charge ceiling, the panel brightness and the
  NVIDIA clock offsets (they follow the pointer and write once, on release)
- The four tiers carry hand-drawn SVG icons on the dashboard and the performance page, and
  the floating layers (drop-downs, HUD) fade in and out
- Panel brightness goes through the Windows video power setting — the same number as the
  Windows slider — and the dashboard follows it
- Motion: card hover transitions, primary-button gradient, a moving highlight along the
  heading's accent bar (it stops when animations are off)
- Tray: a click on the icon restores the hidden window, its menu has show / quit
- Shell: Settings pinned to the bottom of the rail (instead of the old EC status dot), a HUD
  icon in the top right that opens a panel with the tier, CPU, GPU, fans and battery
- Tiers in the order Silent → Balanced → Turbo → Custom (dashboard and performance page)
- i18n through `locales/`

Not implemented (the original has them):

- Per-key RGB (HID — this machine has no `VID_048D` lighting device), light bar / logo lights
- Fan-curve editor: this EC window holds no curve table and no duty write port (`0xB20` /
  `0xC83C` read back `0xFF`); the data and the reasoning are in `AGENTS.md`, and the original
  uses the vendor GCU service on this model
- Liquid cooling (external cooler), the vendor's hardware colour calibration (GCU), battery
  care policy
- The floating window, community curves

## Building and running

Needs nsh (https://nsh.dev)

```bash
nsh check ui                 # Rust + TSX type checks
nsh test ui                  # headless tests (hardware reads only)
nsh run ui                   # a real window
nsh package ui --target windows
```

Building with cargo directly:

```bash
cargo run --manifest-path ui/Cargo.toml
```

Note: the `cargo` on PATH is a wrapper; build the backend crates with the rustup toolchain's
cargo instead.

## Releasing

`.github/workflows/release.yml` fires when a `v*.*.*` tag is pushed (e.g. `v0.1.0`):

1. `check`: `cargo fmt --check`, `cargo test` and `cargo clippy` in both workspaces;
2. `release`: install nsh, stamp the tag's version into `ui/nsh.json` and `ui/Cargo.toml`,
   run `nsh package ui --target windows`, copy `.nsh/out/RMechrevo/RMechrevo.exe` to
   `RMechrevo-<tag>.exe` (so `RMechrevo-v0.2.0.exe`), and publish it as a GitHub release with
   a sha256 note.

`nsh test ui` needs the machine's EC bridge, so it never runs in CI.

```bash
git tag -a v0.2.0 -m "RMechrevo 0.2.0"
git push origin main v0.2.0
```

## Drivers it needs

`\\.\ACPIDriver` comes from `UWACPIDriver.sys`, which ships with L-Mechrevo / the MECHREVO
control centre. Without it the app says the EC channel is unavailable, and telemetry
(CPU/GPU/memory/battery) still works.

CPU temperature comes from PDH's `\Thermal Zone Information(*)\Temperature` (no elevation
needed); GPU temperature and power come from the `nvml.dll` the NVIDIA driver installs.
