import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { StoreProvider, useStore } from "./store";
import { Toasts } from "./Toasts";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
vi.mock("./events", () => ({ connect: () => () => {} }));

let host: HTMLElement;
let root: ReturnType<typeof createRoot>;
let store: ReturnType<typeof useStore>;
const Probe = () => ((store = useStore()), createElement(Toasts));

beforeEach(async () => {
  vi.useFakeTimers();
  vi.stubGlobal("matchMedia", () => ({ matches: false, addEventListener() {}, removeEventListener() {} }));
  vi.stubGlobal("fetch", async () => new Response("[]"));
  host = document.createElement("div");
  root = createRoot(host);
  await act(async () => root.render(createElement(StoreProvider, null, createElement(Probe))));
});
afterEach(async () => {
  await act(() => root.unmount());
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it("an arrange toast with Undo goes after 30 seconds, a plain one stays", async () => {
  await act(async () => {
    store.dispatch({ type: "arranged", text: "Arranged 2 blocks.", undo: { name: "a", rev: 2, ops: [{ op: "move", id: "p", at: [0, 0] }] } });
    store.dispatch({ type: "toast", text: "plain" });
  });
  expect(host.querySelectorAll(".toast")).toHaveLength(2);
  await act(async () => void vi.advanceTimersByTime(29_999));
  expect(host.querySelectorAll(".toast")).toHaveLength(2);
  await act(async () => void vi.advanceTimersByTime(1));
  expect([...host.querySelectorAll(".toast")].map((t) => t.textContent)).toEqual(["plain"]);
});
