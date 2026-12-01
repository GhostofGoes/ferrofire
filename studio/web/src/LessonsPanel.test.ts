import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LessonsPanel } from "./LessonsPanel";
import { StoreProvider } from "./store";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const h = vi.hoisted(() => ({ api: vi.fn() }));
vi.mock("./api", async (orig) => ({ ...(await orig<typeof import("./api")>()), api: h.api }));
vi.mock("./events", () => ({ connect: (_e: unknown, r: () => void) => (queueMicrotask(r), () => {}) }));

const summary = { name: "reactor", title: "Reactor", goal: "g", steps: 1, kind: "run_only", unverified: false };
const view = {
  ...summary,
  sources: {},
  steps: [{ title: "Steady", say: "Run it", kind: "observe", checks: [{ text: "f4 is 100" }], hints: 3, learn: "l" }],
};
let list: unknown[];
let host: HTMLElement;
let root: ReturnType<typeof createRoot>;

const click = (text: string) =>
  act(async () => {
    [...host.querySelectorAll("button")].find((b) => b.textContent?.startsWith(text))!.dispatchEvent(new MouseEvent("click", { bubbles: true }));
  });
const buttons = () => [...host.querySelectorAll("button")].map((b) => b.textContent);

beforeEach(async () => {
  vi.stubGlobal("matchMedia", () => ({ matches: false, addEventListener() {}, removeEventListener() {} }));
  localStorage.clear();
  list = [];
  h.api.mockReset();
  h.api.mockImplementation(async (m: string, p: string) => {
    if (p === "/api/lessons") return [summary];
    if (p === "/api/lessons/reactor") return view;
    if (p === "/api/lessons/reactor/start") {
      list = [{ name: "lesson-reactor", rev: 1, blocks: 0, kind: "model" }];
      return { diagram: "lesson-reactor", rev: 1 };
    }
    if (p === "/api/blocks") return [];
    if (p === "/api/diagrams" && m === "GET") return list;
    if (p === "/api/diagrams/lesson-reactor") return { kind: "model", rev: 1, text: "version: 1\n" };
    throw new Error(`unexpected ${m} ${p}`);
  });
  host = document.createElement("div");
  root = createRoot(host);
  await act(async () => root.render(createElement(StoreProvider, null, createElement(LessonsPanel, { onClose() {} }))));
});
afterEach(async () => {
  await act(() => root.unmount());
  vi.unstubAllGlobals();
});

describe("LessonsPanel", () => {
  it("a run-only lesson starts, lists its checks and offers Check but no canvas edits", async () => {
    await click("Reactor");
    expect(buttons()).toContain("Start");
    await click("Start");
    expect(h.api).toHaveBeenCalledWith("POST", "/api/lessons/reactor/start", {});
    expect(host.textContent).toContain("f4 is 100");
    expect(buttons()).toContain("Check");
    for (const gone of ["Show me", "Undo", "Reset to step start"]) expect(buttons()).not.toContain(gone);
  });
});
