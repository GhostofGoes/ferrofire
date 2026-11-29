import { expect, test } from "@playwright/test";
import { auth, node, openEditor, pick, stopRun } from "./helpers";

test.describe.configure({ mode: "serial" });
test.afterEach(({ request }) => stopRun(request, "ieee9"));

const BREAKER = "branch-1_3-6.active";

test("trip a breaker live on ieee9", async ({ page }) => {
  await openEditor(page);
  await pick(page, "ieee9");
  await page.getByRole("button", { name: "▶ Run live" }).click();
  await expect(page.locator(".pill.live")).toBeVisible();
  const sw = page.getByRole("switch", { name: BREAKER });
  await expect(sw).toHaveAttribute("aria-checked", "true");
  await sw.click();
  await expect(sw).toHaveAttribute("aria-checked", "false");
  await expect(page.getByLabel("Event log")).toContainText(`write ${BREAKER} = false`);
  await expect
    .poll(async () => Number(/hz=([\d.]+)/.exec((await node(page, "sf").locator(".vals").textContent()) ?? "")?.[1] ?? "NaN"), { timeout: 5000 })
    .toBeLessThan(59.9);
  await page.getByRole("button", { name: "■ Stop" }).click();
  await expect(page.locator(".pill.live")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "▶ Run live" })).toBeVisible();
});

test("reattach after reload", async ({ page }) => {
  await openEditor(page);
  await pick(page, "ieee9");
  await page.getByRole("button", { name: "▶ Run live" }).click();
  await expect(page.locator(".pill.live")).toBeVisible();
  await page.reload();
  await expect(page.getByLabel("Diagram", { exact: true })).toBeVisible();
  await pick(page, "ieee9");
  await expect(page.locator(".pill.live")).toBeVisible();
  await page.getByRole("button", { name: "■ Stop" }).click();
  await expect(page.locator(".pill.live")).toHaveCount(0);
});

test("refused write is logged", async ({ request }) => {
  expect((await request.post("/api/diagrams/ieee9/run", { headers: auth, data: {} })).ok()).toBeTruthy();
  const t = async () => (await (await request.get("/api/diagrams/ieee9/run", { headers: auth })).json()).t as number;
  const t0 = await t();
  const w = await request.post("/api/diagrams/ieee9/run/writes", {
    headers: auth,
    data: { writes: [{ tag: "generator-1_bus-2.mw", value: 50 }] },
  });
  expect(w.ok()).toBeTruthy();
  const { refused } = await w.json();
  expect(refused).toHaveLength(1);
  expect(refused[0].tag).toBe("generator-1_bus-2.mw");
  expect(refused[0].reason).toBeTruthy();
  await expect.poll(t).toBeGreaterThan(t0); // still stepping
});
