import { expect, test } from "@playwright/test";
import { closeSync, openSync, readSync, statSync } from "node:fs";
import { copyDiagram, openEditor, pick, removeDiagram } from "./helpers";

test.describe.configure({ mode: "serial" });
test.beforeEach(async ({ request }) => {
  await copyDiagram(request, "ieee9", "bundled9");
});
test.afterEach(async ({ request }) => {
  await removeDiagram(request, "bundled9");
});

const button = (page: import("@playwright/test").Page, text: string) => page.getByRole("button", { name: text, exact: true });

// the studio container is linux/arm64 (PLATFORM in the Makefile), so aarch64 is the architecture it has a base for
test("bundles for the container architecture and the file ends with the bundle trailer", async ({ page }) => {
  await openEditor(page);
  await pick(page, "bundled9");
  await button(page, "Bundle ▾").click();
  await page.getByRole("menuitem", { name: "aarch64" }).click();
  const link = page.getByRole("link", { name: /^Download bundled9-aarch64/ });
  await expect(link).toBeVisible();
  const [download] = await Promise.all([page.waitForEvent("download"), link.click()]);
  const path = await download.path(); // read the bytes only, never run it
  const size = statSync(path).size;
  expect(size).toBeGreaterThan(0);
  const tail = Buffer.alloc(8);
  const fd = openSync(path, "r");
  readSync(fd, tail, 0, 8, size - 8);
  closeSync(fd);
  expect(tail.toString("latin1")).toBe("FFBNDL01"); // src/bundle.rs: payload, u64 len, sha256, magic
});

test("the other architecture is refused and the button recovers", async ({ page }) => {
  await openEditor(page);
  await pick(page, "bundled9");
  await button(page, "Bundle ▾").click();
  await page.getByRole("menuitem", { name: "x86_64" }).click();
  await expect(page.getByText(/no base executable for x86_64/)).toBeVisible();
  await expect(button(page, "Bundle ▾")).toBeEnabled();
  await expect(page.getByRole("link", { name: /^Download/ })).toHaveCount(0);
});
