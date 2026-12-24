// `nsh test` opens the real app headless with the real EC bridge: these tests
// read hardware, never write it — no mode switch, no power limit, no charge
// limit. They prove the Rust side ran by finding live fan speeds.
import { expect, open, test } from "nsh/test";

const window = { width: 1100, height: 760, platform: "windows" as const };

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
});

test("the chinese locale translates the shell", async () => {
  const app = await open(".", { ...window, locale: "zh-CN" });
  const texts = app.texts();
  expect(texts.some((text) => text.includes("总览"))).toBe(true);
});
