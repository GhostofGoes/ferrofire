import { expect, test } from "@playwright/test";
import { auth, handle, json, node, openEditor, pick } from "./helpers";

// the four specs build on one diagram, in order
test.describe.configure({ mode: "serial" });

test("build a diagram by hand", async ({ page, request }) => {
  await request.delete("/api/diagrams/e2e1", { headers: json }); // a rerun against a live studio starts clean
  await openEditor(page);
  await page.getByLabel("Diagram", { exact: true }).selectOption({ label: "New…" });
  await page.getByLabel("New diagram name").fill("e2e1");
  await page.getByLabel("New diagram name").press("Enter");
  await expect(page.getByLabel("Diagram", { exact: true })).toHaveValue("e2e1");
  await expect(page.locator(".react-flow__renderer")).toBeVisible();

  const pane = page.locator(".react-flow__pane");
  const box = (await pane.boundingBox())!;
  const chip = (name: string) => page.locator("button.chip", { hasText: new RegExp(`^${name}$`) });
  await chip("constant").dragTo(pane, { targetPosition: { x: 120, y: 120 } });
  await chip("output").dragTo(pane, { targetPosition: { x: Math.min(520, box.width - 200), y: 220 } });
  await expect(node(page, "constant_1")).toBeVisible();
  await expect(node(page, "output_1")).toBeVisible();

  await handle(page, "constant_1", "out").dragTo(handle(page, "output_1", "in"));
  await expect(page.locator(".react-flow__edge")).toHaveCount(1);

  await node(page, "constant_1").click();
  await page.getByLabel("value", { exact: true }).fill("3");
  await page.getByLabel("value", { exact: true }).press("Enter");
  await node(page, "output_1").click();
  await page.getByLabel("tag", { exact: true }).fill("y");
  await page.getByLabel("tag", { exact: true }).press("Enter");

  await page.getByRole("button", { name: "Validate" }).click();
  await expect(page.locator(".pill.ok")).toHaveText("valid");

  await page.getByRole("button", { name: "Simulate" }).click();
  await page.getByLabel("Seconds").fill("1");
  await page.getByRole("button", { name: "Run", exact: true }).click();
  await expect(page.getByRole("img", { name: "Analog tags" })).toBeVisible();
  await expect(page.getByLabel("Refused writes")).toHaveCount(0);
});

test("agent edit appears live", async ({ page, request }) => {
  await openEditor(page);
  await pick(page, "e2e1");
  const before = await node(page, "constant_1").evaluate((n) => (n as HTMLElement).style.transform);
  await page.evaluate(() => ((window as unknown as { kept: number }).kept = 1)); // a reload would lose this
  const { rev } = await (await request.get("/api/diagrams/e2e1", { headers: auth })).json();
  const r = await request.post("/api/diagrams/e2e1/ops", {
    headers: auth,
    data: { ops: [{ op: "move", id: "constant_1", at: [400, 40] }], base_rev: rev },
  });
  expect(r.ok()).toBeTruthy();
  await expect(page.locator(".toast", { hasText: "Edited elsewhere" })).toBeVisible();
  await expect.poll(() => node(page, "constant_1").evaluate((n) => (n as HTMLElement).style.transform)).not.toBe(before);
  expect(await page.evaluate(() => (window as unknown as { kept: number }).kept)).toBe(1);
});

test("issues show on the block", async ({ page }) => {
  await openEditor(page);
  await pick(page, "e2e1");
  await page.locator(".react-flow__edge").first().click({ force: true });
  await page.keyboard.press("Backspace");
  await expect(page.locator(".react-flow__edge")).toHaveCount(0);
  await page.getByRole("button", { name: "Validate" }).click();
  await expect(node(page, "output_1").locator(".node")).toHaveClass(/bad/);
  const outline = await node(page, "output_1").locator(".node").evaluate((n) => getComputedStyle(n).borderTopColor);
  const [r, g, b] = outline.match(/\d+/g)!.map(Number) as [number, number, number];
  expect(r).toBeGreaterThan(g + 60);
  expect(r).toBeGreaterThan(b + 60);
});

const lightness = (css: string) => {
  const [r, g, b] = css.match(/\d+/g)!.map(Number) as [number, number, number];
  return (r + g + b) / 3;
};
const background = (page: import("@playwright/test").Page) => page.evaluate(() => getComputedStyle(document.body).backgroundColor);

test.describe("dark mode", () => {
  test.use({ colorScheme: "dark" });
  test("follows the system, and the toggle overrides it and survives a reload", async ({ page }) => {
    await openEditor(page);
    expect(lightness(await background(page))).toBeLessThan(80);
    await page.getByLabel("Toggle theme").click();
    expect(lightness(await background(page))).toBeGreaterThan(180);
    await page.reload();
    await expect(page.getByLabel("Diagram", { exact: true })).toBeVisible();
    expect(lightness(await background(page))).toBeGreaterThan(180);
  });
});
