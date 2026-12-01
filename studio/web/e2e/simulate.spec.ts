import { expect, test, type Page } from "@playwright/test";
import { openEditor, pick } from "./helpers";

test.describe.configure({ mode: "serial" });

const LOAD = "bus-5.load_mw";

/** Open Simulate on ieee9, plot only freq.hz over `seconds`, with the given timed writes. */
async function simulate(page: Page, seconds: string, writes: { t: string; tag: string; value: string }[]) {
  await openEditor(page);
  await pick(page, "ieee9");
  await page.getByRole("button", { name: "Simulate" }).click();
  await page.getByLabel("Seconds", { exact: true }).fill(seconds);
  await page.getByText("Tags (", { exact: false }).click();
  await page.getByRole("checkbox", { name: "freq.df_hz" }).uncheck();
  for (const w of writes) {
    await page.getByRole("button", { name: "+ write" }).click();
    const i = (await page.getByLabel("Write time").count()) - 1;
    await page.getByLabel("Write time").nth(i).fill(w.t);
    await page.getByLabel("Write tag").nth(i).selectOption(w.tag);
    await page.getByLabel("Write value").nth(i).fill(w.value);
  }
  await page.getByRole("button", { name: "Run", exact: true }).click();
}

/** The y of every point of the first plotted line, from its path. */
async function ys(page: Page): Promise<number[]> {
  const d = await page.getByRole("img", { name: "Analog tags" }).locator("path[stroke]").first().getAttribute("d");
  return [...(d ?? "").matchAll(/[ML]\s*[-\d.]+[ ,]+([-\d.]+)/g)].map((m) => Number(m[1]));
}

test("load step shows in the plot", async ({ page }) => {
  await simulate(page, "30", [{ t: "5", tag: LOAD, value: "175" }]);
  const plot = page.getByRole("img", { name: "Analog tags" });
  await expect(plot).toBeVisible();
  await expect.poll(async () => (await ys(page)).length).toBeGreaterThan(10);
  const stepped = await ys(page);
  // SVG y grows downward: the frequency dips below where it started
  expect(Math.max(...stepped)).toBeGreaterThan(stepped[0]! + 5);
  // the same run with no write stays flat and never dips as far
  await page.getByRole("button", { name: "Run", exact: true }).click();
  await page.getByLabel("Remove write").click();
  await page.getByRole("button", { name: "Run", exact: true }).click();
  await expect
    .poll(async () => {
      const b = await ys(page);
      return b.length > 10 && Math.max(...b) - Math.min(...b) < 2 && Math.max(...b) < Math.max(...stepped);
    })
    .toBe(true);
});

test("a write can be removed before the run", async ({ page }) => {
  await openEditor(page);
  await pick(page, "ieee9");
  await page.getByRole("button", { name: "Simulate" }).click();
  await page.getByRole("button", { name: "+ write" }).click();
  await expect(page.getByLabel("Write time")).toHaveCount(1);
  await page.getByLabel("Remove write").click();
  await expect(page.getByLabel("Write time")).toHaveCount(0);
});

test("a refused write is listed and the plot still draws", async ({ page }) => {
  // an analog tag given true: the run refuses it
  await simulate(page, "10", [{ t: "2", tag: LOAD, value: "true" }]);
  await expect(page.getByLabel("Refused writes")).toContainText(`Tag '${LOAD}' is analog`);
  await expect(page.getByRole("img", { name: "Analog tags" })).toBeVisible();
  await expect.poll(async () => (await ys(page)).length).toBeGreaterThan(10);
});
