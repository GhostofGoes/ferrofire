import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ApiError } from "./api";
import { StoreProvider, useStore, type State } from "./store";
import type { StudioEvent } from "./events";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const h = vi.hoisted(() => ({
  api: vi.fn(),
  onEvent: undefined as undefined | ((e: StudioEvent) => void),
  onReset: undefined as undefined | (() => void),
}));
vi.mock("./api", async (orig) => ({ ...(await orig<typeof import("./api")>()), api: h.api }));
vi.mock("./events", () => ({
  connect: (e: (x: StudioEvent) => void, r: () => void) => {
    h.onEvent = e;
    h.onReset = r;
    return () => {};
  },
}));

const dg = { version: 2, dt: 0.01, blocks: [], wires: [] };
let list: { name: string; rev: number; blocks: number }[];
let issues: unknown[];
const calls = () => h.api.mock.calls.map((c) => `${c[0]} ${c[1]}`);

let store: ReturnType<typeof useStore>;
const Probe = () => {
  store = useStore();
  return null;
};
const state = (): State => store.state;
const flush = () => act(async () => {});

let root: ReturnType<typeof createRoot>;
beforeEach(async () => {
  vi.stubGlobal("matchMedia", () => ({ matches: false, addEventListener() {}, removeEventListener() {} }));
  list = [{ name: "a", rev: 1, blocks: 0 }];
  issues = [];
  h.api.mockReset();
  h.api.mockImplementation(async (m: string, p: string) => {
    if (p === "/api/blocks") return [];
    if (p === "/api/diagrams") return list;
    if (p.endsWith("/validate")) return { issues };
    const name = p.split("/").pop()!;
    if (m === "GET" && list.some((d) => d.name === name)) return { diagram: dg, rev: list.find((d) => d.name === name)!.rev, ports: {} };
    throw new Error("missing");
  });
  root = createRoot(document.createElement("div"));
  await act(async () => root.render(createElement(StoreProvider, null, createElement(Probe))));
  await flush();
});
afterEach(async () => {
  await act(() => root.unmount());
  vi.unstubAllGlobals();
});

describe("StoreProvider", () => {
  it("loads blocks and diagrams when the stream opens, and opens a diagram by name", async () => {
    await act(async () => h.onReset!());
    expect(state().diagrams).toHaveLength(1);
    await act(() => store.open("a"));
    expect(state().open?.name).toBe("a");
  });

  it("a reset re-fetches the list and the open diagram", async () => {
    await act(() => store.open("a"));
    list = [{ name: "a", rev: 7, blocks: 0 }];
    h.api.mockClear();
    await act(async () => h.onReset!());
    expect(state().diagrams[0]!.rev).toBe(7);
    expect(state().open?.rev).toBe(7);
    expect(calls()).toContain("GET /api/diagrams/a");
  });

  it("a reset closes the open diagram when it was deleted meanwhile", async () => {
    await act(() => store.open("a"));
    list = [];
    await act(async () => h.onReset!());
    expect(state().open).toBeUndefined();
    expect(state().toasts.map((t) => t.text)).toEqual(['"a" was deleted']);
  });

  it("the latest open wins over a slower earlier one", async () => {
    list = [{ name: "a", rev: 1, blocks: 0 }, { name: "b", rev: 2, blocks: 0 }];
    const real = h.api.getMockImplementation()!;
    let release!: () => void;
    const gate = new Promise<void>((r) => (release = r));
    h.api.mockImplementation(async (m: string, p: string, b?: unknown) => {
      if (p === "/api/diagrams/a" && m === "GET") await gate;
      return real(m, p, b);
    });
    await act(async () => {
      const a = store.open("a");
      await store.open("b");
      release();
      await a;
    });
    expect(state().open?.name).toBe("b");
  });

  it("a change to the open diagram revalidates it; one to another does not", async () => {
    await act(() => store.open("a"));
    issues = [{ block: "b0", port: null, message: "now bad" }];
    const ev = (name: string) => ({ name, rev: 2, kind: "changed", diagram: dg, ports: {}, error: null }) as never;
    h.api.mockClear();
    await act(async () => h.onEvent!({ type: "change", event: ev("zzz") }));
    expect(calls()).not.toContain("POST /api/diagrams/zzz/validate");
    await act(async () => h.onEvent!({ type: "change", event: ev("a") }));
    expect(state().open?.issues).toHaveLength(1);
  });

  const ev = (rev: number) => ({ name: "a", rev, kind: "changed", diagram: dg, ports: {}, error: null }) as never;

  it("an edit posts ops with base_rev, then picks up the new rev", async () => {
    await act(() => store.open("a"));
    list = [{ name: "a", rev: 2, blocks: 0 }];
    h.api.mockClear();
    const real = h.api.getMockImplementation()!;
    h.api.mockImplementation(async (m: string, p: string, b?: unknown) => (m === "POST" && p.endsWith("/ops") ? { rev: 2 } : real(m, p, b)));
    await act(() => store.edit([{ op: "remove_block", id: "x" }]));
    expect(h.api).toHaveBeenCalledWith("POST", "/api/diagrams/a/ops", { ops: [{ op: "remove_block", id: "x" }], base_rev: 1 });
    expect(state().open?.rev).toBe(2);
    expect(state().toasts).toEqual([]);
  });

  it("a stale edit reloads", async () => {
    await act(() => store.open("a"));
    list = [{ name: "a", rev: 5, blocks: 0 }];
    const real = h.api.getMockImplementation()!;
    h.api.mockImplementation(async (m: string, p: string, b?: unknown) => {
      if (m === "POST" && p.endsWith("/ops")) throw new ApiError(409, "stale revision", 5);
      return real(m, p, b);
    });
    await act(() => store.edit([{ op: "move", id: "x", at: [1, 2] }]));
    expect(state().open?.rev).toBe(5);
    expect(state().toasts.map((t) => t.text)).toEqual(["Changed elsewhere, reloaded"]);
  });

  it("a 400 edit toasts the error and keeps the diagram", async () => {
    await act(() => store.open("a"));
    const before = state().open;
    const real = h.api.getMockImplementation()!;
    h.api.mockImplementation(async (m: string, p: string, b?: unknown) => {
      if (m === "POST" && p.endsWith("/ops")) throw new ApiError(400, "no such block `x`");
      return real(m, p, b);
    });
    await act(() => store.edit([{ op: "remove_block", id: "x" }]));
    expect(state().open).toEqual(before);
    expect(state().toasts.map((t) => t.text)).toEqual(["no such block `x`"]);
  });

  it("a change from elsewhere toasts; the editor's own edit does not", async () => {
    await act(() => store.open("a"));
    await act(async () => h.onEvent!({ type: "change", event: ev(2) }));
    expect(state().open?.rev).toBe(2);
    expect(state().toasts.map((t) => t.text)).toEqual(["Edited elsewhere (rev 2)"]);
    // an event that arrives while the editor's own POST is in flight is its own
    const real = h.api.getMockImplementation()!;
    h.api.mockImplementation(async (m: string, p: string, b?: unknown) => {
      if (m === "POST" && p.endsWith("/ops")) {
        list = [{ name: "a", rev: 3, blocks: 0 }];
        h.onEvent!({ type: "change", event: ev(3) });
        return { rev: 3 };
      }
      return real(m, p, b);
    });
    await act(() => store.edit([{ op: "remove_block", id: "x" }]));
    expect(state().open?.rev).toBe(3);
    expect(state().toasts).toHaveLength(1);
  });

  it("encodes names in paths", async () => {
    await act(() => store.open("a b"));
    expect(calls()).toContain("GET /api/diagrams/a%20b");
  });
});

describe("edit queue", () => {
  it("edits run one at a time, the second from the first's rev", async () => {
    await act(() => store.open("a"));
    const real = h.api.getMockImplementation()!;
    let rev = 1;
    h.api.mockImplementation(async (m: string, p: string, b?: { base_rev?: number }) => {
      if (m === "POST" && p.endsWith("/ops")) {
        if (b!.base_rev !== rev) throw new ApiError(409, "stale revision", rev);
        return { rev: ++rev };
      }
      return real(m, p, b);
    });
    await act(async () => {
      void store.edit([{ op: "remove_block", id: "x" }]);
      await store.edit([{ op: "remove_block", id: "y" }]);
    });
    expect(rev).toBe(3);
    expect(state().toasts).toEqual([]);
  });

  describe("arrange and undo", () => {
    const two = { ...dg, blocks: [{ id: "p", type: "gain", at: [5, 5] }, { id: "q", type: "gain" }] };
    const moved = [
      { id: "p", from: [5, 5], to: [0, 0] },
      { id: "q", from: null, to: [200, 0] },
    ];
    let reply: (op: unknown) => unknown;
    beforeEach(async () => {
      const real = h.api.getMockImplementation()!;
      h.api.mockImplementation(async (m: string, p: string, b?: unknown) => {
        if (m === "POST" && p.endsWith("/ops")) return reply(b);
        if (m === "GET" && p === "/api/diagrams/a") return { diagram: two, rev: 1, ports: {} };
        return real(m, p, b);
      });
      await act(() => store.open("a"));
    });

    it("undo_replays_moved", async () => {
      reply = () => ({ rev: 2, moved });
      await act(() => store.arrange({ layout: "layered" }));
      expect(h.api).toHaveBeenCalledWith("POST", "/api/diagrams/a/ops", { ops: [{ op: "arrange", layout: "layered" }], base_rev: 1 });
      const t = state().toasts.at(-1)!;
      expect(t.text).toBe("Arranged 2 blocks.");
      expect(t.undo).toBeDefined();
      reply = () => ({ rev: 3 });
      h.api.mockClear();
      await act(() => store.undo(t.undo!));
      expect(h.api).toHaveBeenCalledWith("POST", "/api/diagrams/a/ops", {
        ops: [
          { op: "move", id: "p", at: [5, 5] },
          { op: "move", id: "q", at: [200, 0] }, // had no position: the spot the canvas drew
        ],
        base_rev: 2,
      });
      expect(state().toasts.some((x) => x.id === t.id)).toBe(false);
    });

    it("undo_refuses_after_another_edit", async () => {
      reply = () => ({ rev: 2, moved });
      await act(() => store.arrange({ layout: "layered" }));
      const t = state().toasts.at(-1)!;
      reply = () => {
        throw new ApiError(409, "stale", 3);
      };
      const open = state().open;
      h.api.mockClear();
      await act(() => store.undo(t.undo!));
      expect(state().open).toEqual(open);
      expect(h.api.mock.calls.filter((c) => c[0] === "POST" && String(c[1]).endsWith("/ops"))).toHaveLength(1);
      expect(h.api.mock.calls.filter((c) => c[0] === "GET")).toEqual([]); // no reload
      expect(state().toasts.at(-1)!.text).toBe("Can't undo: the diagram changed since it was arranged");
      expect(h.api).not.toHaveBeenCalledWith("POST", expect.stringContaining("/ops"), expect.objectContaining({ base_rev: 3 }));
    });
  });
});
