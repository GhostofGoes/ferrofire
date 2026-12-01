import { expect, test } from "@playwright/test";
import { auth, openEditor, removeDiagram } from "./helpers";

// a 3-bus MATPOWER case (the same text as M3 in tests/power.rs)
const CASE3 =
  "function mpc = case3\nmpc.version = '2';\nmpc.baseMVA = 100;\n% bus\nmpc.bus = [\n 1 3 0 0 0 0 1 1 0 13.8 1 1.1 0.9;\n 2 1 0 0 0 0 1 1 0 13.8 1 1.1 0.9;\n 3 1 40 20 0 0 1 1 0 13.8 1 1.1 0.9;\n];\nmpc.gen = [\n 1 0 0 50 -50 1 100 1 50 0;\n];\nmpc.gencost = [ 2 0 0 2 1 0; ];\nmpc.branch = [\n 1 2 0.01 0.05 0 10 10 10 0 0 1 -360 360;\n 2 3 0.02 0.08 0 10 10 10 0 0 1 -360 360;\n];\n";

test.describe.configure({ mode: "serial" });
test.afterEach(async ({ request }) => {
  await removeDiagram(request, "imported-e2e");
  await removeDiagram(request, "imported-bad");
});

const dialog = (page: import("@playwright/test").Page) => page.getByRole("dialog", { name: "Import a case" });
const list = (request: import("@playwright/test").APIRequestContext) =>
  request.get("/api/diagrams", { headers: auth }).then((r) => r.json());

test("imports a 3-bus case from an uploaded file", async ({ page, request }) => {
  await openEditor(page);
  await page.getByRole("button", { name: "Import…" }).click();
  await dialog(page).getByLabel("Diagram name").fill("imported-e2e");
  await dialog(page).getByLabel("Case file").setInputFiles({ name: "imported-e2e.m", mimeType: "text/plain", buffer: Buffer.from(CASE3) });
  await expect(dialog(page).getByLabel("Format")).toHaveValue("m");
  await dialog(page).getByRole("button", { name: "Import", exact: true }).click();
  await expect(dialog(page)).toBeHidden();
  const select = page.getByLabel("Diagram", { exact: true });
  await expect(select).toHaveValue("imported-e2e");
  const r = await request.get("/api/diagrams/imported-e2e", { headers: auth });
  expect(r.ok()).toBeTruthy();
  const { diagram } = await r.json();
  // 3 buses + 1 load (bus 3) + 1 generator + 2 lines + 2 breakers (src/model/diagram/import.rs)
  expect(diagram.blocks).toHaveLength(9);
  await expect(page.locator(".react-flow__node")).toHaveCount(diagram.blocks.length);
});

test("refuses text that is not a case", async ({ page, request }) => {
  const before = await list(request);
  await openEditor(page);
  await page.getByRole("button", { name: "Import…" }).click();
  await dialog(page).getByLabel("Diagram name").fill("imported-bad");
  await dialog(page).getByLabel("Case text").fill("not a case");
  await dialog(page).getByRole("button", { name: "Import", exact: true }).click();
  await expect(dialog(page).locator(".err")).not.toBeEmpty();
  await expect(dialog(page)).toBeVisible();
  expect((await request.get("/api/diagrams/imported-bad", { headers: auth })).status()).toBe(404);
  expect(await list(request)).toEqual(before);
});

test("refuses a name that already exists", async ({ page, request }) => {
  const before = await (await request.get("/api/diagrams/ieee9", { headers: auth })).json();
  const names = await list(request);
  await openEditor(page);
  await page.getByRole("button", { name: "Import…" }).click();
  await dialog(page).getByLabel("Diagram name").fill("ieee9");
  await dialog(page).getByLabel("Format").selectOption("m");
  await dialog(page).getByLabel("Case text").fill(CASE3);
  await dialog(page).getByRole("button", { name: "Import", exact: true }).click();
  await expect(dialog(page).locator(".err")).not.toBeEmpty();
  await expect(dialog(page)).toBeVisible();
  expect(await (await request.get("/api/diagrams/ieee9", { headers: auth })).json()).toEqual(before);
  expect(await list(request)).toEqual(names);
});
