import { expect, type APIRequestContext, type Page } from "@playwright/test";

export const TOKEN = "e2e";
export const auth = { Authorization: `Bearer ${TOKEN}` };
// the server wants a JSON content type even on a DELETE with no body
export const json = { ...auth, "Content-Type": "application/json" };

/** The editor with the token in the address bar, as a person opens it; waits for the diagram list. */
export async function openEditor(page: Page) {
  await page.goto(`/?token=${TOKEN}`);
  await expect(page.getByLabel("Diagram", { exact: true })).toBeVisible();
  await expect(page.getByLabel("Diagram", { exact: true }).locator("option", { hasText: "ieee9" })).toHaveCount(1);
}

export async function pick(page: Page, name: string) {
  await page.getByLabel("Diagram", { exact: true }).selectOption(name);
  await expect(page.locator(".react-flow__renderer")).toBeVisible();
}

export const node = (page: Page, id: string) => page.locator(`.react-flow__node[data-id="${id}"]`);
export const handle = (page: Page, id: string, port: string) => node(page, id).locator(`.react-flow__handle[data-handleid="${port}"]`);

/** Stop a run if one goes, so one spec's run never leaks into the next. */
export async function stopRun(request: APIRequestContext, name: string) {
  await request.delete(`/api/diagrams/${name}/run`, { headers: json });
}

/** Delete a diagram through the API (no error if it is not there). */
export async function removeDiagram(request: APIRequestContext, name: string) {
  await request.delete(`/api/diagrams/${name}`, { headers: json });
}

export type Diagram = { blocks: { id: string; type: string }[]; wires: { from: string; to: string }[] };

/** Copy diagram `from` to a fresh `to` through the API (any old `to` is deleted first) and return it. */
export async function copyDiagram(request: APIRequestContext, from: string, to: string): Promise<Diagram> {
  await removeDiagram(request, to);
  const { diagram } = await (await request.get(`/api/diagrams/${from}`, { headers: auth })).json();
  expect((await request.post("/api/diagrams", { headers: json, data: { name: to, diagram } })).ok()).toBeTruthy();
  return diagram as Diagram;
}

/** Every node's rectangle on screen, by id. */
export const rects = (page: Page) =>
  page.evaluate(() =>
    Object.fromEntries(
      [...document.querySelectorAll<HTMLElement>(".react-flow__node")].map((n) => {
        const r = n.getBoundingClientRect();
        return [n.dataset.id!, [r.left, r.top, r.right, r.bottom]];
      }),
    ),
  );

/** Every node's CSS transform, by id. */
export const transforms = (page: Page): Promise<Record<string, string>> =>
  page.evaluate(() => Object.fromEntries([...document.querySelectorAll<HTMLElement>(".react-flow__node")].map((n) => [n.dataset.id!, n.style.transform])));

/** Wait (bounded) until the canvas stops moving: `sel` (default every node) has the same transforms on two reads in a row. */
export async function settled(page: Page, sel = ".react-flow__node") {
  const read = () =>
    page.evaluate((s) => JSON.stringify([...document.querySelectorAll<HTMLElement>(s)].map((n) => [n.dataset.id, n.style.transform])), sel);
  let last = "";
  await expect
    .poll(async () => {
      const now = await read();
      const same = now === last;
      last = now;
      return same;
    })
    .toBe(true);
}
