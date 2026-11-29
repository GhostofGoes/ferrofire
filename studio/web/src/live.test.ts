import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { RunEvent, TagInfo } from "./api";
import type { StudioEvent } from "./events";
import { blockLabel, controls, push, window as within } from "./live";
import { LivePanel } from "./LivePanel";
import { StoreProvider, useStore, type State } from "./store";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const h = vi.hoisted(() => ({ api: vi.fn(), onEvent: undefined as undefined | ((e: StudioEvent) => void) }));
vi.mock("./api", async (orig) => ({ ...(await orig<typeof import("./api")>()), api: h.api }));
vi.mock("./events", () => ({
  connect: (e: (x: StudioEvent) => void) => {
    h.onEvent = e;
    return () => {};
  },
}));

const tag = (o: Partial<TagInfo>): TagInfo => ({ tag: "x", kind: "analog", writable: true, min: null, max: null, refused: null, ...o });

describe("controls", () => {
  it("controls: binary switch, bounded analog, read-only skipped", () => {
    const cs = controls([
      tag({ tag: "brk", kind: "binary" }),
      tag({ tag: "load", min: 0, max: 100 }),
      tag({ tag: "free" }),
      tag({ tag: "ro", writable: false, refused: "wired" }),
    ]);
    expect(cs).toEqual([
      { tag: "brk", kind: "switch" },
      { tag: "load", kind: "number", min: 0, max: 100 },
      { tag: "free", kind: "number", min: null, max: null },
    ]);
  });
});

describe("blockLabel", () => {
  it("blockLabel picks the block's own ports, two at most", () => {
    const ports = { "a.x": 1.23456, "a.y": 2, "a.z": 3, "ab.x": 9, "b.x": 7 };
    expect(blockLabel(ports, "a")).toEqual(["x=1.235", "y=2"]);
    expect(blockLabel(ports, "b")).toEqual(["x=7"]);
    expect(blockLabel(ports, "none")).toEqual([]);
    expect(blockLabel({ "a.p": 59.99747 }, "a")).toEqual(["p=60"]);
  });
  it("blockLabel follows the block's port order, not the wire's alphabetical one", () => {
    const ports = { "sf.df_hz": 0, "sf.dw": 1, "sf.h": 2, "sf.hz": 60 };
    expect(blockLabel(ports, "sf", ["dw", "hz", "df_hz", "h"])).toEqual(["dw=1", "hz=60"]);
    expect(blockLabel(ports, "sf", ["hz"])).toEqual(["hz=60", "df_hz=0"]);
  });
});

const ev = (o: Partial<RunEvent> = {}): RunEvent => ({ name: "a", rev: 1, t: 0, step_ms: 0.1, overruns: 0, values: {}, ports: {}, hardware: "off", stopped: null, ...o });

describe("window", () => {
  it("window keeps 120 s", () => {
    const h = Array.from({ length: 301 }, (_, t) => ({ t, v: {} }));
    const w = within(h, 300);
    expect(w[0]!.t).toBe(180);
    expect(w).toHaveLength(121);
    expect(within(h, 300, 10)).toHaveLength(11);
  });

  it("push appends, trims, and starts over when the run restarts", () => {
    let hist = push([], ev({ t: 1, values: { f: 60 } }));
    hist = push(hist, ev({ t: 2 }));
    hist = push(hist, ev({ t: 2 })); // a repeat of the same instant adds nothing
    expect(hist.map((s) => s.t)).toEqual([1, 2]);
    expect(push(hist, ev({ t: 0.1 })).map((s) => s.t)).toEqual([0.1]);
    expect(push(hist, ev({ t: 200 })).map((s) => s.t)).toEqual([200]);
  });
});

let list: { name: string; rev: number; blocks: number }[];
let running: string[];
let diagramRev: number;
let store: ReturnType<typeof useStore>;
const Probe = () => {
  store = useStore();
  return null;
};
const state = (): State => store.state;
let host: HTMLElement;
let root: ReturnType<typeof createRoot>;
const dg = { version: 2, dt: 0.1, blocks: [], wires: [] };

beforeEach(async () => {
  vi.stubGlobal("matchMedia", () => ({ matches: false, addEventListener() {}, removeEventListener() {} }));
  list = [{ name: "a", rev: 3, blocks: 0 }];
  running = [];
  diagramRev = 3;
  h.api.mockReset();
  h.api.mockImplementation(async (m: string, p: string) => {
    if (p === "/api/blocks") return [];
    if (p === "/api/diagrams") return list;
    if (p === "/api/runs") return running;
    if (p.endsWith("/validate")) return { issues: [] };
    if (p.endsWith("/tags")) return { tags: [tag({ tag: "brk", kind: "binary" })] };
    if (p.endsWith("/run") && m === "GET") return ev({ rev: 3, t: 5, values: { brk: 1 } });
    if (m === "GET") return { diagram: dg, rev: diagramRev, ports: {} };
    throw new Error("missing " + p);
  });
  host = document.createElement("div");
  root = createRoot(host);
  await act(async () => root.render(createElement(StoreProvider, null, createElement(Probe), createElement(LivePanel))));
});
afterEach(async () => {
  await act(() => root.unmount());
  vi.unstubAllGlobals();
});

describe("live view", () => {
  it("attaches to a running run on load", async () => {
    running = ["a"];
    await act(() => store.open("a"));
    expect(state().run?.name).toBe("a");
    expect(state().run?.t).toBe(5);
  });

  it("does not attach when the diagram is not running, and drops a run that ended while away", async () => {
    await act(() => store.open("a"));
    expect(state().run).toBeUndefined();
    running = ["a"];
    await act(() => store.open("a"));
    expect(state().run).toBeDefined();
    running = [];
    await act(() => store.open("a"));
    expect(state().run).toBeUndefined();
  });

  it("run stopped event leaves live view", async () => {
    running = ["a"];
    await act(() => store.open("a"));
    await act(async () => h.onEvent!({ type: "run", run: ev({ rev: 3, t: 9, stopped: "error: `f` is not finite at t=9" }) }));
    expect(state().run).toBeUndefined();
    expect(state().toasts.map((t) => t.text).join()).toContain("not finite");
  });

  it("rev above run rev shows the restart banner", async () => {
    running = ["a"];
    diagramRev = 4;
    await act(() => store.open("a"));
    expect(host.textContent).toContain("Diagram changed since start: restart to apply");
    expect(host.textContent).toContain("brk"); // the control for the writable tag
    diagramRev = 3;
    await act(() => store.open("a"));
    // the diagram is back at the run's rev: no banner
    expect(host.textContent).not.toContain("restart to apply");
  });
});
