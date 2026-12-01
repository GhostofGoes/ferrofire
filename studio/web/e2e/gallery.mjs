// Sharp screenshots of every main studio view: 2x PNGs, dark and light, plus element crops.
// usage: node e2e/gallery.mjs <url-with-token> <outdir>   (make gallery runs it against the e2e studio)
import { chromium, expect } from "@playwright/test";
import { cleanup, views } from "./views.mjs";

const [base, out] = process.argv.slice(2);
if (!base || !out) throw new Error("usage: node gallery.mjs <url-with-token> <outdir>");

const browser = await chromium.launch({ channel: "chrome" });
let failed = 0;
for (const theme of ["dark", "light"]) {
  const ctx = await browser.newContext({ viewport: { width: 1600, height: 1000 }, deviceScaleFactor: 2, colorScheme: "dark" });
  const page = await ctx.newPage();
  await page.goto(base);
  await expect(page.getByLabel("Diagram", { exact: true })).toBeVisible();
  // the page follows the OS scheme until the button is pressed: press until the attribute is the wanted one, then check the paint
  if ((await page.evaluate(() => document.documentElement.dataset.theme)) !== theme) await page.getByRole("button", { name: "Toggle theme" }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", theme);
  await expect
    .poll(() => page.evaluate(() => getComputedStyle(document.body).backgroundColor.match(/\d+/g).slice(0, 3).map(Number).reduce((a, b) => a + b, 0)))
    [theme === "light" ? "toBeGreaterThan" : "toBeLessThan"](384);
  for (const [i, v] of views.entries()) {
    const n = i + 1;
    try {
      await v.open(page);
      await page.screenshot({ path: `${out}/${n}-${v.id}-${theme}.png` });
      for (const c of v.crops) await c.locator(page).first().screenshot({ path: `${out}/${n}b-${v.id}-${c.name}-${theme}.png` });
      console.log("ok", theme, v.name);
    } catch (e) {
      failed++;
      console.log("FAIL", theme, v.name, String(e.message).split("\n")[0]);
      await page.screenshot({ path: `${out}/fail-${n}-${v.id}-${theme}.png` }).catch(() => {});
    }
    await cleanup(page); // stop a live run before leaving the view
  }
  await ctx.close();
}
await browser.close();
process.exit(failed ? 1 : 0);
