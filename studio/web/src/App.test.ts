import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "./App";
import { StoreProvider } from "./store";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const h = vi.hoisted(() => ({ api: vi.fn() }));
vi.mock("./api", async (orig) => ({ ...(await orig<typeof import("./api")>()), api: h.api }));
// the canvas needs a real layout engine; it is covered by the build and the e2e tests
vi.mock("./Canvas", () => ({ Canvas: ({ open }: { open: { name: string; diagram: { blocks: unknown[] } } }) => `${open.name}: ${open.diagram.blocks.length} blocks` }));
vi.mock("./events", () => ({ connect: (_e: unknown, r: () => void) => (queueMicrotask(r), () => {}) }));

const dg = { version: 2, dt: 0.01, blocks: [{ id: "b0", type: "gain" }], wires: [] };
let list: { name: string; rev: number; blocks: number }[];
let host: HTMLElement;
let root: ReturnType<typeof createRoot>;

const change = (el: Element, value: string, proto: unknown) =>
  act(async () => {
    Object.getOwnPropertyDescriptor(proto, "value")!.set!.call(el, value);
    el.dispatchEvent(new Event(el instanceof HTMLSelectElement ? "change" : "input", { bubbles: true }));
  });

beforeEach(async () => {
  vi.stubGlobal("matchMedia", () => ({ matches: false, addEventListener() {}, removeEventListener() {} }));
  list = [{ name: "a", rev: 1, blocks: 1 }];
  h.api.mockReset();
  h.api.mockImplementation(async (m: string, p: string, b?: { name: string }) => {
    if (p === "/api/blocks") return [];
    if (p === "/api/diagrams" && m === "POST") {
      list = [...list, { name: b!.name, rev: 1, blocks: 0 }];
      return { rev: 1 };
    }
    if (p === "/api/diagrams") return list;
    if (p.endsWith("/validate")) return { issues: [] };
    return { diagram: dg, rev: 1, ports: {} };
  });
  host = document.createElement("div");
  root = createRoot(host);
  await act(async () => root.render(createElement(StoreProvider, null, createElement(App))));
});
afterEach(async () => {
  await act(() => root.unmount());
  vi.unstubAllGlobals();
});

describe("App", () => {
  it("choosing a diagram opens it", async () => {
    await change(host.querySelector("select")!, "a", HTMLSelectElement.prototype);
    expect(host.textContent).toContain("a: 1 blocks");
    expect(host.textContent).toContain("rev 1");
  });

  it("New... asks for a name, creates the diagram and opens it", async () => {
    await change(host.querySelector("select")!, "\u0000new", HTMLSelectElement.prototype);
    const input = host.querySelector("input")!;
    await change(input, "fresh", HTMLInputElement.prototype);
    await act(async () => host.querySelector("form")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true })));
    expect(h.api).toHaveBeenCalledWith("POST", "/api/diagrams", { name: "fresh" });
    expect(host.textContent).toContain("fresh: 1 blocks");
    expect(host.querySelector("form")).toBeNull();
  });

  it("a toast shows and a click dismisses it", async () => {
    h.api.mockImplementationOnce(async () => {
      throw new Error("boom");
    });
    await change(host.querySelector("select")!, "\u0000new", HTMLSelectElement.prototype);
    await change(host.querySelector("input")!, "x", HTMLInputElement.prototype);
    await act(async () => host.querySelector("form")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true })));
    const t = host.querySelector(".toast")!;
    expect(t.textContent).toBe("Error: boom");
    await act(async () => t.dispatchEvent(new MouseEvent("click", { bubbles: true })));
    expect(host.querySelector(".toast")).toBeNull();
  });
});
