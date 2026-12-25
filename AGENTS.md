# AGENTS.md

Working notes for whoever (agent or human) picks this repository up next. Everything
below was measured on the target machine; unverified guesses are labelled as such.

## The machine and the channels it answers on

- Target: MECHREVO Yaoshi15Pro `GM5IX0A` — i7-14650HX + RTX 4060, BIOS N.1.07MRO15.
- EC access goes through the vendor driver already installed by L-Mechrevo:
  `\\.\ACPIDriver` (`UWACPIDriver.sys`). Only the H2RAM window `0x700..=0x7FF` is
  readable/writable; XMEM addresses (e.g. the EC version at `0x8410`) are not.
- IOCTLs: read `0x9C40A488`, write `0x9C40A48C`, both `[u32 address(, u32 value)]` in,
  `[u32 value]` out.
- A successful IOCTL is not the firmware accepting the value: every write is read back.
- The original console (`E:\Code\CS\L-Mechrevo`) is the only authority for register
  meaning, write order and bit-preservation rules. Never guess an address.
- Keyboard backlight is single-zone RGB (`0x766` bit2 = 1, measured):
  `0x78C` = switch + level (bit1 off, bit4 update, bits5-7 level),
  `0x769..=0x76B` = RGB (`0..=50` per channel), `0x7C5` low 3 bits = breathing code,
  `0x767` bit5 = latch, bit7 = hardware rainbow (bit0, bits1-2 and bit4 belong to the
  shortcut switches / USB charging and are read-modify-write only).
- Fans: tachometers `0x464/0x465` and `0x46C/0x46B` (big-endian 16 bit); duty
  `0x75B/0x75C` (`0..=200`, halve for percent, read-only).
- The EC window has **no** fan curve and no duty write port (see "Fan curve" below).
- Graphics route: UEFI variable `UniWillVariable`
  (`{9F33F85C-13CA-4FD1-9C4A-96217722C593}`) offset 98; reads `2` here (Intel encoding:
  `1` iGPU only / `2` discrete direct / `4` hybrid). The internal panel hangs off the
  NVIDIA adapter (`\\.\DISPLAY1`). Reading/writing it needs **elevation**
  (`SeSystemEnvironmentPrivilege`).
- Two more routes that need no administrator: NVAPI P0 offsets (reads only — writes need
  elevation) and `SetDeviceGammaRamp` / `MagSetFullscreenColorEffect` / `SetICMProfileW`.

## Rules

- Source files are English + emoji only; user-facing text lives in `ui/locales/*.json`
  keyed by the English original.
- Everything that changes hardware lives in `crates/rm-core`; the UI never touches a
  register or Win32 directly.
- Every write is: clamp → write → read back → `Failure` on a mismatch (the UI turns it
  into a toast). Bit-sharing registers (e.g. `0x767`) only change their own bits.
- Before writing a firmware variable, save the raw blob
  (`%LOCALAPPDATA%\RMechrevo\gpu-nvram-*.bin`), change offset 98 only, read back.
- `NvAPI_Initialize` runs once per process and **`NvAPI_Unload` never runs**: the vendor
  wrapper shares state process-wide and crashes with 0xC0000005 after an unload (seen).
- Tests never change hardware state: `cargo test -p rm-core` may read, plus one
  write-the-same-value-back no-op.
- `nsh test ui` is read-only too: navigate anywhere, but never press a control that
  writes hardware or the registry.
- Verification that has to write belongs in `examples/`, and must put the original values
  back at the end (`keyboard_roundtrip.rs`, `graphics_roundtrip.rs`).
- The `cargo` on PATH is a wrapper that silently produces broken artifacts: build with
  `D:\SDK\rust\rustup\toolchains\stable-x86_64-pc-windows-msvc\bin\cargo.exe`.

## Verifying

```bash
nsh check ui
nsh test ui
D:/SDK/rust/rustup/toolchains/stable-x86_64-pc-windows-msvc/bin/cargo.exe test -p rm-core
```

`nsh test ui` reads the real EC (the assertions look for two fan speeds), so it stays out
of CI. CI runs fmt / clippy / cargo test on both workspaces; the hardware tests skip
themselves when the EC is missing.

## UI conventions

- Rail: six page icons, Settings pinned to the bottom (the old EC status dot is gone; EC
  state lives in the "This machine" card on the settings page).
- Title bar, top right: the HUD icon, and to its right the theme switch (one press flips
  dark/light; the glyph names the theme it goes *to*). While the HUD is open a backdrop
  (`id:hud-backdrop`) covers the page: a press anywhere outside the panel closes it.
- Settings rows go through `row()`: label fixed at 140 pt on the left, control against the
  card's right edge (`flex_1` in between), so no blank strip is left beside the controls.
- Screen brightness is the **video power setting** (`SUB_VIDEO` /
  `VIDEONORMALLEVEL` — `PowerReadACValueIndex` / `PowerWriteACValueIndex` +
  `PowerSetActiveScheme`, i.e. the `powercfg` one), the same value the Windows slider
  shows. The legacy `\\.\LCD` brightness IOCTLs answer `ERROR_NOT_SUPPORTED` here; DDC is
  only the fallback for an external panel. Writes are read back, and `poll_once` syncs the
  value every sample so the dashboard follows the Windows slider and the brightness keys.
- Dashboard cards: three equal columns per row (wrapper `view().flex_1().min_w(px(0.0))`,
  card built with `ui::card_fill(id, …)` so it fills the row's height). Heights therefore
  line up and widths follow the window. The performance-mode card's four tiers are a 2×2
  grid of `flex_1` cells — it never wraps or clips at any window width. Regression
  assertions live in the two dashboard tests in `ui/App.test.tsx` (`id:card-*` and the
  four tier cells by x/y/w/h).
- Power limits, who shows what: the dashboard's 功耗墙 card shows the **current tier's**
  PL1/PL2/PL4 (built-in tiers read their own EC table through `perf::tier_limits`, the
  custom tier reads the settings, and a slider drag is followed live), with the tier's
  name on the right of the title. The performance page's subtitle shows the **current
  tier's** limits as the firmware holds them (nothing when unreadable); the
  performance-mode card has no subtitle.
- Tier order is **Silent → Balanced → Turbo → Custom** everywhere.
- Sliders always go through `ui::slider_row(id, …)`: a drag only writes the preview in
  `state::drag_slider` (the row's value and the thumb follow the pointer) and the real
  write happens once, on release / key step end (`on_change_end` → `on_commit`), so one
  drag changes one setting and saves once. The row's reading is
  `state::slider_value(id, applied)`.
- Theme and language pickers use `nsh_base::select`'s `combo()` (`ui/src/ui.rs`): values
  are slugs (`system` / `light` / `dark`; `system` / `en` / `zh-CN`), and language
  `system` is stored as `None`. Drop-down styling is drawn by `render_item` +
  `popup_style`; the theme tokens do not cover it.
- Drop-downs are drawn by hand (`ui::combo` + `ui::dropdown_layer`) and must not use
  `nsh_base::select`'s popup: that one is an anchored overlay positioned in untransformed
  coordinates, so it drifts as soon as the interface is zoomed. Opening a drop-down
  measures the trigger with `element_ref().measure()`, stores stage coordinates in a
  global, and the layer on the stage root draws a full-screen close catcher plus the list
  (height `rows * 33 + 8`, flipped above the trigger when it does not fit below).
  Options / current value / persistence all live in `state::ComboKind` +
  `combo_options` / `combo_value` / `combo_pick`.
- Close behaviour: `settings.close_action` = `ask` (default: the first press on × shows
  `close-dialog` once and stores the answer) / `minimize` (hide + tray icon) / `quit`.
  The window uses `WindowAttributes::close_on_press = Some(false)` plus
  `.on_close_press(...)`. Hiding and restoring must use the `current_window()` captured
  during render (kept in a `state` thread-local) — `main_window()` is the hidden host ref
  whose `show()` / `focus()` return without doing anything.
- Tray: `state::show_tray()` calls
  `set_tray(Some(tray().menu([show, quit]).on_click(restore)))` at start-up, and
  `capabilities.application` in `ui/nsh.json` must stay true (tray, quit and
  launch-at-login all need it).
- Launch at login: `launch_at_login()` only reads, `set_launch_at_login(bool)` only writes
  on a user toggle. Under `nsh run` the platform answers `Unavailable`, which toasts "only
  works in the installed app" and rolls the setting back.
- App icon: `ui/icon.svg` (a gauge with a needle on the dark tile, orange accent), named by
  `nsh.json` `"icon": "icon.svg"`. `nsh package --target windows` rasterises it into the
  exe's icon resource and writes `nsh/icon.ico`, which the runner also uses for the window,
  tray and notifications — no workflow change needed, the release job already runs
  `nsh package ui --target windows`.
- Motion: card hover transitions its border/background (`.motion(220.0)` + `wash`); the
  primary button and the heading's accent bar use `bg_linear_*` + `gradient_*`, and the
  bar's moving highlight is driven by `state::phase()` (one frame per 250 ms, stopped when
  animations are off). Do not shorten that phase loop to tens of milliseconds — `nsh test`
  then never sees an idle frame and slows to a crawl.
- Gauges (`ui::bar`, and `ui::gauge` through it): the fill is full width and scaled from
  its left edge (`origin_left()` + `bind_transform(TransformKind::ScaleX, &value)`), driven
  by an `animated_value` that an `effect` moves with `timing(.., BAR_EASE_MS, EaseOut)` — a
  new ratio eases in instead of jumping; `set` at once when animations are off or
  `reduce_motion()`. Width itself is not a transitionable/animatable property, hence the
  transform.
- Interface zoom: `settings.zoom` = `system` (default, 1.0, nsh already follows the
  Windows DPI) or `50`/`75`/`100`/`150`/`175`/`200`. The root view in `app.rs` is
  `.relative().overflow_hidden()` and records the viewport through `.on_layout` into
  `state::set_viewport`; the stage inside is absolutely positioned at viewport/zoom with
  `.origin_top_left().scale(zoom)`, and everything else is drawn inside it.
- Settings page "About" card (was "Updates"; the page's bottom footer is gone): the app name
  and version (`app_info().version`, stamped from the tag by the release workflow) and
  "Check for updates" share one row (version left, button right), with the caption line
  under it; the button `fetch`es
  `api.github.com/repos/sekzerd/RMechrevo/releases/latest` (needs
  `capabilities.network.hosts` and `openUrl.schemes`) and opens the release page — it
  never downloads or installs by itself.

## Releasing

`.github/workflows/release.yml` fires on a `v*.*.*` tag. `check` runs fmt / clippy / tests;
`release` installs nsh, stamps the tag's version into `ui/nsh.json` and `ui/Cargo.toml`,
runs `nsh package ui --target windows`, copies `.nsh/out/RMechrevo/RMechrevo.exe` to
`RMechrevo-<tag>.exe` (the tag's own spelling, so `RMechrevo-v0.2.0.exe`) and publishes it
as a GitHub release with a sha256 note.

Locally, before tagging: run `cargo fmt --check` and `clippy` in both workspaces, and bump
`ui/nsh.json`, `ui/Cargo.toml`, `crates/*/Cargo.toml` and both `Cargo.lock` files together
(`Cargo.toml` holds the workspace version).

The git on PATH has its credential helper disabled; pushing works through
`D:\SDK\Git\bin\git.exe` (Git Credential Manager), which is where the stored credentials
live.

## Examples (`crates/rm-core/examples/`)

Read-only probes:

- `probe_sample.rs` — one real telemetry sample.
- `probe_display.rs` — display enumeration; `probe_keyboard.rs` — backlight registers and
  their decoding; `probe_graphics.rs` — graphics route, offset ranges, gamma state, ICC
  profiles.
- `probe_mode.rs` — tier registers (`0x7AB/0x767/0x751/0x787/0x45B/0x706/0x7A5/0x741/0x463`),
  the three per-tier power tables and the decode.
- `tier_watch.rs` — watches the whole EC window for changes (argument = seconds); use it to
  capture the firmware's own encoding when the chassis performance key is pressed.

Writers that restore what they changed:

- `mode_roundtrip.rs` — balanced → turbo → write the original bytes back.
- `firmware_tier_probe.rs` — loads each firmware clamp value (`0x30/0x20/0xA0`) in turn and
  measures throughput and fans, proving that writing these bytes does not switch tiers.
- `tier_register_diff.rs` — steps every tier and diffs the window, to see whether the
  firmware reacts to the bytes we write.
- `tier_apply_probe.rs` — applies each tier and prints the decode plus the MSR limits.
- `keyboard_roundtrip.rs` — solid / breathing / rainbow / off / carousel, then the original
  registers back.
- `graphics_roundtrip.rs` — graphics route back to its value, clock offsets +50/+100 then
  zero, colour preset restored (needs elevation: `elevate.py cmd.exe "/c <bat>"`).

## Keyboard backlight (done)

`crates/rm-core/src/keyboard.rs` + `ui/src/pages/lighting.rs`, the single-zone part of the
original `EcKeyboardLight.cs` / `NucKeyboardLighting.cs`:

- Capability bit `0x766` bit2. Without it the page says the backlight is unavailable and
  writes fail instead of being attempted blind.
- Switch and level: `0x78C` needs bit4 set in the same write as the level, otherwise the
  firmware accepts it and the lamp does not move; switching on also clears bit1 (power
  disable) and bit0 (single-colour white), otherwise "off once" means "never lights again".
- Effects: solid = clear bit7 → clear the low 3 bits of `0x7C5` → write RGB → latch bit5;
  breathing = write the nearest colour code to `0x7C5` → latch bit5 and clear bit7;
  rainbow = clear breathing → write the seed colour `50/40/40` → latch bit5 | bit7.
- Software carousel: RGB + latch each frame, eight speeds at
  `1421/1267/1112/958/804/649/495/341 ms`. It stops itself when the lamp is switched off
  (level 0 twice in a row) or the capability bit disappears; a generation counter keeps an
  old thread from clearing a newer carousel's state.
- Read-back: switch/level, RGB and breathing code are compared; the latch is a pulse the
  firmware clears itself, so it is not checked.
- Not done: per-key RGB (HID). This machine has no ITE lighting device at all
  (`HID\VID_048D*` is absent), so the original `KeyboardRgb.cs` cannot apply here;
  light bar / logo lighting has no hardware either.

## Graphics route, clock offsets and screen colour (done)

- Graphics route: `crates/rm-core/src/gpu_mux.rs`. Read: UEFI offset 98 plus the internal
  panel's adapter (`EnumDisplayDevicesW` on `\\.\DISPLAY1`, NVIDIA in DeviceString). Write:
  elevated, backup → change offset 98 → read back (6 retries). Unelevated reads report
  `readable=false` and the UI asks for an administrator. Only the UEFI variable changes, so
  nothing applies until a restart — `graphics_roundtrip` writes the original value straight
  back.
- Clock offsets: `crates/rm-core/src/nvapi_oc.rs` through `nvapi_QueryInterface`
  (`GetPstates20 0x6FF81213`, `SetPstates20 0x0F4DAE6B`, `EnumPhysicalGPUs 0xE5AC921F`),
  version word `size | 1<<16` = `0x00011C94`; only P0's `freq_delta.value` changes and
  every other field is carried back untouched; the read-back is retried at 80/250 ms.
  Measured ranges here: core `-1000..1000`, memory `-1000..3000` MHz, currently 0/0.
- Screen colour: `crates/rm-core/src/colour.rs`. Six software presets (vivid / internet /
  video / low blue / cinema / photo) write a gamma curve (verified point by point, tolerance
  64) plus a 5×5 Magnification colour matrix; "off" writes the linear ramp back. ICC only
  changes the association (`SetICMProfileW`, verified with `GetICMProfileW`); the spool has
  three profiles here: `BOE0C8E_B025AA6E8639.icm` (the internal panel's), `RSWOP.icm` and
  `sRGB Color Space Profile.icm`. The vendor's hardware calibration switch goes through GCU
  and is not wired up — the page says so.
- Measured caveat: this machine's gamma arrives already non-linear (set by vendor/driver).
  `graphics_roundtrip` saves the original ramp and restores it; `reset()` means "write the
  linear ramp", not "restore the vendor ramp".

## Fan curve: this EC has no write port (measured — do not retry the old claim)

An earlier version of this file claimed a five-point table at `0x743..0x747`. It is wrong:

- `0x743` is the dynamic-acceleration control byte (`EcGpuPower.AddrDbCtrl` = 1859 in the
  original) and reads `0x05`. `EcFanFivePoint` also defaults to base 1859, but this machine
  declares no `fanCurve.fivePoint`; `0x743..0x747` reads `05 00 00 19 00`, not a duty
  sequence.
- The 16-point table (`0xF00` temperature axis / `0xF20` main duty / `0xF50` second fan's 13
  slots / `0xF5D..0xF5F` thresholds) is outside the window and reads back as zeros. `0xB20`
  (manual takeover), `0xC83C/0xC83D` (target) and `0xC834/0xC835` read `0xFF`.
- `0x730..0x737` is writable but it is the mode preset table (`PlDefaults.GamingAddresses`
  = 1840..1843 in the original, values `75/75/100/1` and `45/45/100/1`): rewriting it
  changes neither `0x75B` duty nor PL1/PL2.
- Writing `0x80` to `0x76D/0x76E` or `0xB4` to `0x75B/0x75C` moves neither duty nor speed,
  so neither is a control port.
- Only the tier byte combination (`0x751` clamp, `0x7AB`, `0x767`, `0x45B` — implemented)
  and `0x751` bit6 strong cooling actually move the fans.
- On this model the original console uses its `gcu:FanCurve` channel and never the EC.

So a fan-curve editor needs either the vendor GCU service (TCP 13688) or a channel that can
write `0xB20`/`0xC83C` (PawnIO port I/O). ⛔ Never blind-write duty values to `0xF00` or
`0x743..` on this machine.

## Tiers (direct EC writes / owned by the firmware)

`crates/rm-core/src/perf.rs`, mirroring the original `GcuEcExperimental.TryApplyMode`
(`MechrevoService.SwitchMode` falls back to it when GCU is absent). A tier is a handful of
bytes:

| Tier     | mode `0x7AB` | trigger `0x767` | clamp `0x751` | ramp `0x787` | turbo `0x45B` |
| -------- | ------------ | --------------- | ------------- | ------------ | ------------- |
| Balanced | `0x00`       | `0x20`          | `0x20`        | `0x83`       | `0`           |
| Turbo    | `0x10`       | `0x20`          | `0x30`        | `0x00`       | `0`           |
| Silent   | `0x00`       | `0x28`          | `0xA0`        | `0x83`       | `1`           |
| Custom   | `0x10`       | `0x20`          | `0x30`        | `0x81`       | `0`           |

- **The clamp values come from the firmware itself**: pressing the chassis performance/fan
  key makes it write `0x751` = `0x30` (performance) / `0x20` (standard) / `0xA0` (eco), and
  the eco tier also moves `0x463` (`0x05` → `0x14`) and `0x7CC` bit7 (`0x81` → `0x01`).
  **The firmware never touches `0x7AB`/`0x767`/`0x787`** — `0x7AB` bit4 is only the mode
  lamp. (The original C# writes `0x10`/`0x00`/`0xA0`, which is not this board's encoding;
  see the next point.)
- ⛔ **Writing these bytes does not switch tiers.** Measured with
  `examples/firmware_tier_probe.rs`: the firmware's own three clamp values, with or without
  the trigger pulse, plus `0x463`/`0x7CC` copied along, all land in the same band
  (throughput 6241–6442, fans 25–41 %), and so does writing 45 vs 140 W to the power slots
  `0x783..0x785`. `0x751` is a **mirror** the firmware maintains for the OS: writing it at
  most moves the mode lamp. The real tier is internal.
- ✅ **Only the chassis performance key changes the real tier.** `0x741` (1857) bit0 is the
  AP-present bit: while it is set the firmware stops consuming the key and only reports an
  ACPI event, so with no listener the key is dead (this machine was in that state).
  `perf::release_mode_key()` clears it at start-up, handing the key back to the firmware —
  the only way that actually switches tiers here. Counterpart of the original
  `GcuEcExperimental.RestoreApBit`.
- Decode the tier from the whole clamp byte (`0x30`/`0x20`/`0xA0`), never from its high
  nibble: `0x30` and `0x20` share it, and nibble decoding reads standard as performance.
  The mode bit4 is only the fallback.
- `0x7AB`'s high three bits (keyboard/logo level) and bit0 (logo enable) are preserved;
  clamp bit6 is strong cooling and is preserved with a read-modify-write.
- Built-in tiers never write the power slots (`0x783..0x785` belong to the custom tier);
  their wattage is the firmware's business.
- The original writes `0x706 = 0x41` **after** the trigger when entering custom; ours
  writes it once before. If custom misbehaves, check that order first.
- Changing the limits from software needs either PawnIO + `LMechrevo.IntelMSR.bin` writing
  MSR `0x610` (the original's `PawnIO/IntelMsrPowerLimit.cs`; PawnIO is not installed here,
  which is where the original's "PL1/PL2 not adjustable on this machine" log line comes
  from) or an EC command port (`0x6C`/`0x68` or an ACPI method) that has not been found yet.

## PawnIO / CPU power limits (MSR 0x610)

The assets live in `assets/PawnIO/` and are embedded into the exe with
`include_bytes!`/`include_str!` (single-file publishing is unaffected):

- `LMechrevo.IntelMSR.bin` — the IntelMSR module from PawnIO.Modules (LGPL-2.1-or-later,
  redistributable); its SHA-256 and upstream tag 0.2.11 are recorded in
  `LMechrevo.IntelMSR.bin.NOTICE.txt` next to it. It exports only `ioctl_read_msr` /
  `ioctl_write_msr` against a short whitelist: `0x610`, `0xCE` and `0x1AD` read,
  `0x1A0`/`0x771`/`0x774` (HWP/boost bits) **cannot be read**.
- `Install-PawnIO.ps1` — our own script: downloads the pinned 2.2.0 build from
  `namazso/PawnIO.Setup`, checks SHA-256 (`1F519A22…3032`) and the Authenticode signature,
  then runs `-install -silent`. **The driver itself is GPL-2.0 and is never bundled**, as in
  the original. The script is pure ASCII (PowerShell 5.1 reads BOM-less UTF-8 as ANSI).

`crates/rm-core/src/pawnio.rs` implements the original `PawnIOWrapper` protocol: open
`\\?\GLOBALROOT\Device\PawnIO` → IOCTL `0x9C40…` (Load = 2712805508, Execute = 2712805636)
→ 32-byte ASCII function name + u64 arguments. `set_pkg_power_limit` changes PL1/PL2 only,
keeps the time window and other bits, and reads back (±1 W).

⚠️ **Needs an administrator**: the driver's INF security descriptor is
`D:P(A;;GA;;;SY)(A;;GA;;;BA)`, so only SYSTEM and Administrators can open it; a normal
`CreateFile` gets access denied (`PawnIoState::AccessDenied`). Settings → "CPU power limit
driver" shows the state and offers the install button (`ShellExecuteW runas`, UAC).

How tiers and wattages relate: `perf::tier_watts()` takes them from the firmware's own table
(balanced `1840/1841`, silent `1844/1845`, turbo `1959/1960` — 75/75, 45/45 and 140/140 W
here). After writing the EC bytes `perf::set()` hands that pair to the MSR (skipped when
PawnIO is unavailable, so a tier switch never fails because of it); `limits::read()` prefers
the MSR when PawnIO answers, and PL4 always comes from the EC slot.

Measured here (elevated, `examples/tier_apply_probe.rs`):

```
Silent   : mode=0x00 0x08 0xA0 0x83 0x01 0x40 decode=Silent   msr=PL1=45 W PL2=45 W
Balanced : mode=0x00 0x00 0x20 0x83 0x00 0x40 decode=Balanced msr=PL1=75 W PL2=75 W
Turbo    : mode=0x10 0x20 0x30 0x00 0x00 0x40 decode=Turbo    msr=PL1=140 W PL2=140 W
```

⚠️ Known boundary: the MSR write does land (read-back matches, fans go 2715 → 3899 rpm with
PL), but **whole-machine throughput barely moves between PL1 = 45/140/160 W** — all cores sit
at ~2.0 GHz while `0x1AD` reports turbo ratios of 5.2/4.8x and the PL is not locked. So
something above (the EC, or Intel DTT/DPTF — the `dptftcs` service is running) is capping
frequency, and the MSRs that would show it (`0x1A0`/`0x771`/`0x774`) are outside this signed
module. ⛔ Do not widen the whitelist or switch to an unsigned driver because of that; first
find out who owns this ceiling.

⚠️ Throughput has to be measured from an **elevated process outside the agent's job object**
(`elevate.py` starts a bat that runs the exe): a load started from this terminal only gets
about 1/8 of the CPU (12 %, EcoQoS / job limits), and half of the earlier "tiers do not
affect performance" conclusion was that artifact.

## Not implemented (port order)

1. Liquid cooling (BLE cooler, `WaterCoolerBle.cs`) — external hardware, never attached here.
2. Everything else the original has: shortcuts and tray extras, floating window,
   community curves, battery care policy.
