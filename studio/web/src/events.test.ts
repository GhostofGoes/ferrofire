import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { connect, type StudioEvent } from "./events";

class FakeES {
  static all: FakeES[] = [];
  handlers = new Map<string, ((e: Event) => void)[]>();
  closed = false;
  constructor(public url: string) {
    FakeES.all.push(this);
  }
  addEventListener(t: string, h: (e: Event) => void) {
    this.handlers.set(t, [...(this.handlers.get(t) ?? []), h]);
  }
  close() {
    this.closed = true;
  }
  emit(t: string, data?: string) {
    const e = data === undefined ? new Event(t) : new MessageEvent(t, { data });
    this.handlers.get(t)?.forEach((h) => h(e));
  }
}

beforeEach(() => {
  FakeES.all = [];
  sessionStorage.clear();
  vi.stubGlobal("EventSource", FakeES);
});
afterEach(() => vi.unstubAllGlobals());

const ev = { name: "a", rev: 2, kind: "changed", diagram: null, ports: null, error: null };

describe("events", () => {
  it("change, deleted, error and run are dispatched", () => {
    const got: StudioEvent[] = [];
    connect((e) => got.push(e), () => {});
    const es = FakeES.all[0]!;
    es.emit("change", JSON.stringify(ev));
    es.emit("deleted", JSON.stringify({ ...ev, kind: "deleted" }));
    es.emit("error", JSON.stringify({ ...ev, kind: "error", error: "bad" }));
    es.emit("run", JSON.stringify({ name: "a", t: 1 }));
    expect(got.map((g) => g.type)).toEqual(["change", "deleted", "error", "run"]);
    expect(got[0]).toEqual({ type: "change", event: ev });
    expect(got[3]).toEqual({ type: "run", run: { name: "a", t: 1 } });
  });

  it("ignores a connection error, which has no data", () => {
    const got: StudioEvent[] = [];
    connect((e) => got.push(e), () => {});
    FakeES.all[0]!.emit("error");
    expect(got).toEqual([]);
  });

  it("every open reloads", () => {
    const onReset = vi.fn();
    connect(() => {}, onReset);
    const es = FakeES.all[0]!;
    es.emit("open");
    expect(onReset).toHaveBeenCalledTimes(1); // nothing is replayed, so the first open reloads too
    es.emit("open"); // the browser reconnected
    expect(onReset).toHaveBeenCalledTimes(2);
  });

  it("resync reloads", () => {
    const onReset = vi.fn();
    connect(() => {}, onReset);
    FakeES.all[0]!.emit("resync", "");
    expect(onReset).toHaveBeenCalledTimes(1);
  });

  it("opens with the token and closes on request", () => {
    sessionStorage.setItem("ff-token", "t");
    const close = connect(() => {}, () => {});
    expect(FakeES.all[0]!.url).toBe("/api/events?token=t");
    close();
    expect(FakeES.all[0]!.closed).toBe(true);
  });
});

describe("eventsUrl", () => {
  it("encodes the token", () => {
    sessionStorage.setItem("ff-token", "a&b#c+d%");
    connect(() => {}, () => {});
    expect(FakeES.all[0]!.url).toBe("/api/events?token=a%26b%23c%2Bd%25");
  });
});
