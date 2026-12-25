// `nsh test` opens the real app headless with the real EC bridge: these tests
// read hardware, never write it — no mode switch, no power limit, no charge
// limit. They prove the Rust side ran by finding live fan speeds.
import { expect, open, test } from "nsh/test";

const window = { width: 1100, height: 760, platform: "windows" as const };

/// Waits until the floating layers have finished fading out: a press then lands
/// on the page, not on a list or a panel that is still disappearing.
async function settled(app: { layout: (selector: string) => unknown }) {
  for (let attempt = 0; attempt < 40; attempt += 1) {
    if (app.layout("id:dropdown-list") === null && app.layout("id:hud-panel") === null) {
      return;
    }
    await new Promise((resolve) => setTimeout(resolve, 25));
  }
}

async function waitForText(app: { texts: () => string[] }, pattern: RegExp) {
  for (let attempt = 0; attempt < 60; attempt += 1) {
    if (app.texts().some((text) => pattern.test(text))) return true;
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
  return false;
}

test("reads both fans and the processor", async () => {
  const app = await open(".", window);
  expect(await waitForText(app, /\d[\d ]* RPM/)).toBe(true);
  const texts = app.texts();
  expect(texts).toContain("Dashboard");
  // The CPU card names the real processor from the registry.
  expect(texts.some((text) => /Core|Ryzen|Xeon/i.test(text))).toBe(true);
  // The title bar pill shows one of the four tiers, read back from the EC.
  expect(
    texts.some((text) => ["Turbo", "Balanced", "Silent", "Custom"].includes(text)),
  ).toBe(true);
});

test("the rail opens every page", async () => {
  const app = await open(".", window);
  await app.press("id:rail-performance");
  expect(app.texts()).toContain("Custom power limits");
  await app.press("id:rail-battery");
  expect(app.texts()).toContain("Charge limit");
  await app.press("id:rail-display");
  expect(app.texts()).toContain("Refresh rate");
  // Navigation only: pressing a control on this page would write the EC, and
  // the suite stays read-only.
  await app.press("id:rail-lighting");
  expect(app.texts()).toContain("Keyboard backlight");
  expect(app.texts()).toContain("Colour");
  await app.press("id:rail-graphics");
  expect(app.texts()).toContain("Graphics mode");
  expect(app.texts()).toContain("Clock offsets");
  await app.press("id:rail-display");
  expect(app.texts()).toContain("Colour preset");
  await app.press("id:rail-settings");
  expect(app.texts()).toContain("Appearance");
  await app.press("id:rail-dashboard");
  expect(app.texts()).toContain("Dashboard");
});

test("the refresh-rate buttons list what the panel supports", async () => {
  const app = await open(".", window);
  await app.press("id:rail-display");
  const texts = app.texts();
  // The active mode is always offered as a button, at least once.
  expect(texts.some((text) => /^\d+ Hz$/.test(text))).toBe(true);
});

test("the accent color is persisted", async () => {
  const app = await open(".", window);
  await app.press("id:rail-settings");
  await app.press("id:accent-blue");
  expect(app.storage()["settings"]).toContain('"themeColor":"blue"');
  // Back to the default accent, so the next run starts from it.
  await app.press("id:accent-orange");
  expect(app.storage()["settings"]).toContain('"themeColor":"orange"');
});

test("the defaults follow Windows with the orange accent, listed first", async () => {
  const app = await open(".", window);
  await app.press("id:rail-settings");
  const raw = app.storage()["settings"] as string | undefined;
  // Nothing has been pressed yet: the saved settings are the defaults.
  expect(raw === undefined || raw.includes('"appearance":"system"')).toBe(true);
  expect(raw === undefined || raw.includes('"themeColor":"orange"')).toBe(true);
  // The orange swatch is the leftmost of the row, teal second.
  const orange = app.layout("id:accent-orange");
  const teal = app.layout("id:accent-teal");
  expect(orange).not.toBeNull();
  expect(teal).not.toBeNull();
  expect((orange as Frame).x).toBeLessThan((teal as Frame).x);
});

test("the chinese locale translates the shell", async () => {
  const app = await open(".", { ...window, locale: "zh-CN" });
  const texts = app.texts();
  expect(texts.some((text) => text.includes("总览"))).toBe(true);
});

test("the HUD icon opens and closes the panel", async () => {
  const app = await open(".", window);
  await app.press("id:hud-toggle");
  expect(app.texts()).toContain("Mode");
  // It floats over the page in the top right corner, 14 px from the edge.
  const panel = app.layout("id:hud-panel");
  expect(panel).not.toBeNull();
  expect((panel?.x ?? 0) + (panel?.width ?? 0)).toBeGreaterThan(window.width - 30);
  expect(panel?.y ?? 999).toBeLessThan(80);
  await app.press("id:hud-panel");
  await settled(app);
  expect(app.texts()).not.toContain("Mode");
});

test("a press outside the HUD puts it away and reaches the page", async () => {
  const app = await open(".", window);
  await app.press("id:hud-toggle");
  expect(app.texts()).toContain("Mode");
  // The backdrop covers the page: a press that misses the panel closes it.
  await app.press("id:hud-backdrop");
  await settled(app);
  expect(app.texts()).not.toContain("Mode");
  await app.press("id:rail-display");
  expect(app.texts()).toContain("Colour preset");
});

test("the title bar switches between the light and the dark theme", async () => {
  const app = await open(".", window);
  const appearance = () => {
    const raw = app.storage()["settings"];
    return (raw ? JSON.parse(raw).appearance : "system") as string;
  };
  await app.press("id:theme-toggle");
  const first = appearance();
  expect(["light", "dark"]).toContain(first);
  await app.press("id:theme-toggle");
  const second = appearance();
  expect(["light", "dark"]).toContain(second);
  expect(second).not.toBe(first);
  // Back to following Windows, so the next run starts from the default.
  await app.press("id:rail-settings");
  await app.press("id:appearance-select");
  await app.press("id:appearance-select-system");
  await settled(app);
  expect(appearance()).toBe("system");
});

test("the settings controls sit against the card's right edge", async () => {
  const app = await open(".", window);
  await app.press("id:rail-settings");
  // 24 px of page padding plus 16 px of card padding from the window's edge.
  const right = window.width - 24 - 16;
  for (const id of [
    "appearance-select",
    "zoom-select",
    "language-select",
    "close-select",
  ]) {
    const frame = app.layout(`id:${id}`);
    expect(frame).not.toBeNull();
    const edge = (frame?.x ?? 0) + (frame?.width ?? 0);
    expect(edge).toBeGreaterThan(right - 4);
    expect(edge).toBeLessThanOrEqual(right + 1);
  }
});

test("the panel brightness is offered as a slider and read", async () => {
  const app = await open(".", window);
  await app.press("id:rail-display");
  const texts = app.texts();
  // The panel's own driver answers on this machine, so the card offers the
  // control instead of saying it is missing.
  expect(texts).not.toContain("This panel does not report a brightness control");
  expect(texts.some((text) => /^\d+ %$/.test(text))).toBe(true);
  // The control is the shared slider row, labelled "Level".
  expect(app.layout("label:Level")).not.toBeNull();
  await app.press("id:rail-dashboard");
  expect(
    await waitForText(app, /^\d+ %$/),
  ).toBe(true);
});

test("the appearance and language pickers are drop-downs", async () => {
  const app = await open(".", window);
  await app.press("id:rail-settings");
  await app.press("id:appearance-select");
  expect(app.texts()).toContain("Dark");
  await app.press("id:appearance-select-dark");
  await settled(app);
  expect(app.storage()["settings"]).toContain('"appearance":"dark"');
  // Put the theme back so the next run starts from the default.
  await app.press("id:appearance-select");
  await app.press("id:appearance-select-system");
  await settled(app);
  expect(app.storage()["settings"]).toContain('"appearance":"system"');
  await app.press("id:language-select");
  expect(app.texts()).toContain("简体中文");
  await app.press("id:language-select-zh-CN");
  await settled(app);
  expect(app.storage()["settings"]).toContain('"language":"zh-CN"');
  await app.press("id:language-select");
  await app.press("id:language-select-system");
  await settled(app);
  expect(app.storage()["settings"]).toContain('"language":null');
});

test("the zoom is picked from a drop-down and defaults to the system scale", async () => {
  const app = await open(".", window);
  await app.press("id:rail-settings");
  expect(app.texts().some((text) => text.startsWith("System ("))).toBe(true);
  await app.press("id:zoom-select");
  await app.waitFor("id:zoom-select-150");
  expect(app.texts()).toContain("200 %");
  await app.press("id:zoom-select-150");
  await settled(app);
  expect(app.storage()["settings"]).toContain('"zoom":"150"');
  // The page still works while zoomed.
  await app.press("id:rail-performance");
  expect(app.texts()).toContain("Performance");
  await app.press("id:rail-settings");
  await app.press("id:zoom-select");
  await app.waitFor("id:zoom-select-system");
  await app.press("id:zoom-select-system");
  await settled(app);
  expect(app.storage()["settings"]).toContain('"zoom":"system"');
});

test("the close button and launch-at-login live in the settings", async () => {
  const app = await open(".", window);
  await app.press("id:rail-settings");
  expect(app.texts()).toContain("Close button");
  expect(app.texts()).toContain("Launch at login");
  await app.press("id:close-select");
  expect(app.texts()).toContain("Minimize to tray");
  await app.press("id:close-select-minimize");
  await settled(app);
  expect(app.storage()["settings"]).toContain('"closeAction":"minimize"');
  // Back to asking, so the next run starts from the default.
  await app.press("id:close-select");
  await app.press("id:close-select-ask");
  await settled(app);
  expect(app.storage()["settings"]).toContain('"closeAction":"ask"');
});

test("the power limits, charge ceiling and clock offsets are sliders", async () => {
  const app = await open(".", window);
  await app.press("id:rail-performance");
  expect(app.texts()).toContain("PL1 (sustained)");
  // Unreadable limits are left out, never announced as unavailable.
  expect(app.texts()).not.toContain("Power limits unavailable");
  // A drag moves the thumb with the pointer and writes the setting once, on
  // the release; the press lands on the thumb and goes to the right.
  const storedPl1 = () => {
    const raw = app.storage()["settings"];
    // Nothing saved yet: the custom tier's default PL1 is 100 W.
    return raw ? Number(JSON.parse(raw).customPl1) : 100;
  };
  const before = storedPl1();
  expect(app.layout("label:PL1 (sustained)")).not.toBeNull();
  await app.drag("label:PL1 (sustained)", { x: 60 });
  const after = storedPl1();
  expect(after).toBeGreaterThan(before);
  expect(after % 5).toBe(0);
  // Under the title: the limits of the tier in force, as the firmware holds
  // them (the EC is readable on this machine; CI runs no TSX tests).
  expect(
    app.texts().some((text) => /^PL1 \d+ W · PL2 \d+ W · PL4 \d+ W$/.test(text)),
  ).toBe(true);
  await app.press("id:rail-battery");
  expect(app.texts()).toContain("Charge limit");
  await app.press("id:rail-graphics");
  expect(app.texts()).toContain("Core offset");
  expect(app.texts()).toContain("Memory offset");
});

test("the settings page shows the version and the update button in the About card", async () => {
  const app = await open(".", window);
  await app.press("id:rail-settings");
  const texts = app.texts();
  expect(texts).toContain("About");
  expect(texts).not.toContain("Updates");
  expect(texts.some((text) => /^RMechrevo \d+\.\d+\.\d+$/.test(text))).toBe(true);
  expect(texts).toContain("Check for updates");
  // The version line and the update button share one row of the About card.
  const version = app.layout("id:app-version");
  expect(version).not.toBeNull();
  const about = app.layout("text:About");
  expect(about).not.toBeNull();
  expect((version as Frame).y).toBeGreaterThan((about as Frame).y);
  const button = app.layout("text:Check for updates");
  expect(button).not.toBeNull();
  expect(Math.abs((version as Frame).y - (button as Frame).y)).toBeLessThanOrEqual(2);
  expect((button as Frame).x).toBeGreaterThan((version as Frame).x + (version as Frame).width);
});

type Frame = { x: number; y: number; width: number; height: number };

function measured(app: { layout: (selector: string) => Frame | null }, id: string): Frame {
  const frame = app.layout(`id:${id}`);
  expect(frame).not.toBeNull();
  return frame as Frame;
}

// The dashboard's three cards per row are one flex share each, so the mode card
// is exactly as wide as a fan card, and a card that stretches to its row is as
// tall as the tallest card beside it.
function expectDashboardRows(app: { layout: (selector: string) => Frame | null }) {
  const mode = measured(app, "card-mode");
  const cpu = measured(app, "card-cpu");
  const gpu = measured(app, "card-gpu");
  const fans = measured(app, "card-fans");
  const memory = measured(app, "card-memory");
  const battery = measured(app, "card-battery");
  expect(Math.abs(mode.width - fans.width)).toBeLessThanOrEqual(1);
  expect(Math.abs(cpu.width - fans.width)).toBeLessThanOrEqual(1);
  // The mode card is as tall as the processor card, the memory card as tall as
  // the fans card.
  expect(Math.abs(mode.height - cpu.height)).toBeLessThanOrEqual(1);
  expect(Math.abs(memory.height - fans.height)).toBeLessThanOrEqual(1);
  expect(Math.abs(gpu.height - cpu.height)).toBeLessThanOrEqual(1);
  expect(Math.abs(battery.height - fans.height)).toBeLessThanOrEqual(1);
  const power = measured(app, "card-power");
  const display = measured(app, "card-display");
  expect(Math.abs(power.height - display.height)).toBeLessThanOrEqual(1);
  return { mode, cpu, fans, memory };
}

test("the dashboard cards are flush in their rows at the default window", async () => {
  const app = await open(".", { width: 1234, height: 844, platform: "windows" });
  const cards = expectDashboardRows(app);
  // The row is laid out from the window, not from a fixed width: the third card
  // ends 24 px from the right edge, the page's padding.
  const battery = measured(app, "card-battery");
  expect(battery.x + battery.width).toBeGreaterThan(1234 - 24 - 80);
  expect(battery.x + battery.width).toBeLessThanOrEqual(1234);
  expect(cards.mode.width).toBeGreaterThan(cards.fans.width * 0.9);
  // The power card carries the current tier's limits: its three rows are there
  // and at least one reads a wattage instead of a dash (the EC is readable on
  // this machine; CI runs no TSX tests).
  expect(app.texts()).toContain("PL1 (sustained)");
  expect(app.texts().some((text) => /^\d+ W$/.test(text))).toBe(true);
  // The mode card's caption carries the limits when they can be read and stays
  // empty otherwise: no "unavailable" text anywhere on the page.
  expect(app.texts()).not.toContain("Power limits unavailable");
  // The tiers are a two-by-two grid: equal cell widths, two rows.
  const silent = measured(app, "Silent");
  const balanced = measured(app, "Balanced");
  const turbo = measured(app, "Turbo");
  const custom = measured(app, "Custom");
  for (const cell of [balanced, turbo, custom]) {
    expect(Math.abs(cell.width - silent.width)).toBeLessThanOrEqual(1);
  }
  expect(Math.abs(balanced.y - silent.y)).toBeLessThanOrEqual(1);
  expect(Math.abs(custom.y - turbo.y)).toBeLessThanOrEqual(1);
  expect(turbo.y).toBeGreaterThanOrEqual(silent.y + silent.height);
});

test("the dashboard rows keep their proportions at the startup window size", async () => {
  // 946.7 x 666.7 pt is the 1420 x 1000 px startup window at 150 % scale: the
  // relations must hold there, not only in a roomy window.
  const app = await open(".", { width: 947, height: 667, platform: "windows" });
  const { mode } = expectDashboardRows(app);
  // Same relations, narrower cards: the share follows the window.
  expect(mode.width).toBeLessThan(300);
  expect(mode.width).toBeGreaterThan(240);
});
