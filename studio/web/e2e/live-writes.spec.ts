import { expect, test } from "@playwright/test";
import { node, openEditor, pick, stopRun } from "./helpers";

test.describe.configure({ mode: "serial" });
test.afterEach(({ request }) => stopRun(request, "lock-and-dam"));

const level = async (page: import("@playwright/test").Page) =>
  Number(/level=([\d.]+)/.exec((await node(page, "chamber").locator(".vals").textContent()) ?? "")?.[1] ?? "NaN");

test("a number control writes, the event log records it and the chamber fills", async ({ page }) => {
  await openEditor(page);
  await pick(page, "lock-and-dam");
  await page.getByRole("button", { name: "▶ Run live" }).click();
  await expect(page.locator(".pill.live")).toBeVisible();
  await page.getByLabel("Filter controls").fill("fill");
  const v0 = await level(page);
  expect(v0).toBeGreaterThan(0);
  // the one deliberate fixed wait in the suite: proving nothing happens has no event to wait for,
  // so the level is sampled across 3 s with no write issued
  await page.waitForTimeout(3000);
  expect(await level(page)).toBeLessThanOrEqual(v0 + 0.01);
  const cmd = page.getByRole("spinbutton", { name: "fill_valve.cmd" });
  await cmd.fill("1");
  await cmd.press("Tab");
  await expect(page.getByLabel("Event log")).toContainText("write fill_valve.cmd = 1");
  await expect.poll(() => level(page), { timeout: 30_000 }).toBeGreaterThan(v0);
});

test("stop returns to the run button", async ({ page }) => {
  await openEditor(page);
  await pick(page, "lock-and-dam");
  await page.getByRole("button", { name: "▶ Run live" }).click();
  await expect(page.locator(".pill.live")).toBeVisible();
  await page.getByRole("button", { name: "■ Stop" }).click();
  await expect(page.locator(".pill.live")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "▶ Run live" })).toBeVisible();
});
