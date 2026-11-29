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
