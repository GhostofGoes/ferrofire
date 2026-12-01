import { expect, test } from "@playwright/test";
import { openEditor } from "./helpers";

const attr = (page: import("@playwright/test").Page) => page.evaluate(() => document.documentElement.dataset.theme);

for (const [scheme, other] of [["light", "dark"], ["dark", "light"]] as const) {
  test.describe(`system ${scheme}`, () => {
    test.use({ colorScheme: scheme });
    test(`first load is ${scheme}; the toggle flips to ${other} and the choice survives a reload`, async ({ page }) => {
      await openEditor(page);
      expect(await attr(page)).toBe(scheme);
      await page.getByLabel("Toggle theme").click();
      expect(await attr(page)).toBe(other);
      await page.reload();
      await expect(page.getByLabel("Diagram", { exact: true })).toBeVisible();
      expect(await attr(page)).toBe(other);
    });
  });
}
