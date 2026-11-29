import { describe, expect, it } from "vitest";
import type { Diagram, WsEvent } from "./api";
import { initial, reducer, type Open, type State } from "./store";

const dg = (n: number): Diagram => ({
  version: 2,
  dt: 0.01,
  blocks: Array.from({ length: n }, (_, i) => ({ id: `b${i}`, type: "gain" })),
  wires: [],
});
const open = (rev: number): Open => ({ name: "a", rev, diagram: dg(1), ports: {}, issues: [] });
const issue = { block: "b0", port: null, message: "stale" };
const ev = (over: Partial<WsEvent>): WsEvent => ({
  name: "a",
  rev: 5,
  kind: "changed",
  diagram: dg(2),
  ports: { b0: [] },
  error: null,
  ...over,
});
const st = (over: Partial<State> = {}): State => ({ ...initial, open: open(4), diagrams: [{ name: "a", rev: 4, blocks: 1 }], ...over });

describe("store", () => {
  it("event with a newer rev replaces the open diagram", () => {
    const s = reducer(st({ open: { ...open(4), issues: [issue] } }), { type: "event", event: ev({}) });
    expect(s.open).toMatchObject({ rev: 5, ports: { b0: [] } });
    expect(s.open?.diagram.blocks).toHaveLength(2);
    expect(s.open?.issues).toEqual([issue]); // kept; the provider revalidates after the event
    expect(s.diagrams).toEqual([{ name: "a", rev: 5, blocks: 2 }]);
  });

  it("event with an older or equal rev is ignored", () => {
    for (const rev of [4, 3]) {
      const s = reducer(st(), { type: "event", event: ev({ rev }) });
      expect(s.open).toEqual(open(4));
    }
  });

  it("an event for another diagram updates the list and not the canvas", () => {
    const s = reducer(st(), { type: "event", event: ev({ name: "b", rev: 1 }) });
    expect(s.open).toEqual(open(4));
    expect(s.diagrams.map((d) => d.name)).toEqual(["a", "b"]);
  });

  it("deleted event for the open diagram closes it with a toast", () => {
    const s = reducer(st({ run: { name: "a" } as State["run"] }), { type: "event", event: ev({ kind: "deleted", diagram: null, ports: null }) });
    expect(s.open).toBeUndefined();
    expect(s.run).toBeUndefined();
    expect(s.diagrams).toEqual([]);
    expect(s.toasts.map((t) => t.text)).toEqual(['"a" was deleted']);
  });

  it("deleted event for another diagram only drops it from the list", () => {
    const s = reducer(st({ diagrams: [{ name: "a", rev: 4, blocks: 1 }, { name: "b", rev: 1, blocks: 0 }] }), {
      type: "event",
      event: ev({ name: "b", kind: "deleted", diagram: null }),
    });
    expect(s.open).toEqual(open(4));
    expect(s.diagrams.map((d) => d.name)).toEqual(["a"]);
    expect(s.toasts).toEqual([]);
  });

  it("an error event toasts and keeps the diagram", () => {
    const s = reducer(st(), { type: "event", event: ev({ kind: "error", diagram: null, ports: null, error: "bad yaml" }) });
    expect(s.open).toEqual(open(4));
    expect(s.diagrams).toEqual([{ name: "a", rev: 4, blocks: 1 }]);
    expect(s.toasts.map((t) => t.text)).toEqual(["a: bad yaml"]);
  });

  it("run events show only for the open diagram", () => {
    const r = { name: "a", t: 1 } as NonNullable<State["run"]>;
    expect(reducer(st(), { type: "run", run: r }).run).toBe(r);
    expect(reducer(st(), { type: "run", run: { ...r, name: "b" } }).run).toBeUndefined();
    expect(reducer(st({ run: r }), { type: "run", run: undefined }).run).toBeUndefined();
  });

  it("loaded replaces what it carries; a conflict reload toasts", () => {
    let s = reducer(initial, { type: "loaded", registry: [], diagrams: [{ name: "z", rev: 1, blocks: 0 }] });
    expect(s.diagrams).toHaveLength(1);
    s = reducer(s, { type: "loaded", open: open(9) });
    expect(s.open?.rev).toBe(9);
    expect(s.diagrams).toHaveLength(1);
    s = reducer(s, { type: "loaded", open: null });
    expect(s.open).toBeUndefined();
    s = reducer(s, { type: "conflictReloaded", open: open(10) });
    expect(s.open?.rev).toBe(10);
    expect(s.toasts.map((t) => t.text)).toEqual(["Changed elsewhere, reloaded"]);
  });

  it("issues, toast, dismiss and theme", () => {
    let s = reducer(st(), { type: "issues", name: "a", issues: [{ block: "b0", port: null, message: "x" }] });
    expect(s.open?.issues).toHaveLength(1);
    expect(reducer(initial, { type: "issues", name: "a", issues: [] })).toEqual(initial);
    s = reducer(s, { type: "toast", text: "hi" });
    const id = s.toasts[0]!.id;
    expect(reducer(s, { type: "dismiss", id }).toasts).toEqual([]);
    expect(reducer(s, { type: "theme", theme: "dark" }).theme).toBe("dark");
  });
});
