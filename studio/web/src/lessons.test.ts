import { beforeEach, describe, expect, it } from "vitest";
import type { CheckResult, Diagram, ScoreResult } from "./api";
import { loadProgress, markFor, nextHint, pushUndo, saveProgress, scoreLine } from "./lessons";

const dg = (n: number): Diagram => ({ version: 2, dt: 0.1, blocks: [{ id: `b${n}`, type: "gain" }], wires: [] });
const res = (ok: boolean, blocks: string[]): CheckResult => ({ id: "c", text: "t", ok, blocks, detail: "", unverified: false });
const sc = (over: Partial<ScoreResult> = {}): ScoreResult => ({ yours: 1.23456, reference: 2, published: null, beat_reference: false, unverified: false, ...over });

beforeEach(() => localStorage.clear());

describe("lessons", () => {
  it("pushUndo_caps_at_50_and_drops_oldest", () => {
    let s: Diagram[] = [];
    for (let i = 0; i < 52; i++) s = pushUndo(s, dg(i));
    expect(s).toHaveLength(50);
    expect(s[0]!.blocks[0]!.id).toBe("b2");
    expect(s[49]!.blocks[0]!.id).toBe("b51");
    expect(pushUndo([dg(1), dg(2)], dg(3), 2).map((d) => d.blocks[0]!.id)).toEqual(["b2", "b3"]);
  });

  it("nextHint_goes_1_2_3_then_null", () => {
    expect([0, 1, 2, 3, 4].map(nextHint)).toEqual([1, 2, 3, null, null]);
  });

  it("markFor_prefers_fail_over_ok", () => {
    expect(markFor([res(true, ["a", "b"]), res(false, ["b", "c"])])).toEqual({ a: "ok", b: "fail", c: "fail" });
    expect(markFor([res(false, ["b"]), res(true, ["b"])])).toEqual({ b: "fail" });
    expect(markFor([])).toEqual({});
  });

  it("scoreLine_shows_unverified_and_beat_only_when_true", () => {
    expect(scoreLine(sc())).toBe("Yours 1.235; reference 2");
    const pub = { value: 59.66, within: true, source: "ecen667", unverified: true };
    expect(scoreLine(sc({ published: pub }))).toBe("Yours 1.235; reference 2; published 59.66 (ecen667), match [unverified]");
    expect(scoreLine(sc({ published: { ...pub, unverified: false }, unverified: false }))).not.toContain("unverified");
    expect(scoreLine(sc({ published: { ...pub, unverified: false }, unverified: true }))).toContain("[unverified]");
    expect(scoreLine(sc({ published: { ...pub, within: false } }))).toContain("(ecen667), no match");
    expect(scoreLine(sc({ beat_reference: true }))).toContain("you beat the reference");
    expect(scoreLine(sc())).not.toContain("beat");
  });

  it("loadProgress_survives_corrupt_storage", () => {
    const fresh = { step: 0, hintsUsed: [], snapshots: {} };
    expect(loadProgress("x")).toEqual(fresh);
    for (const bad of ["{not json", "null", "[]", '{"step":"1","hintsUsed":[],"snapshots":{}}', '{"step":1}']) {
      localStorage.setItem("ferrofire.lesson.x", bad);
      expect(loadProgress("x")).toEqual(fresh);
    }
    const p = { step: 2, hintsUsed: [1, 3], snapshots: { 2: dg(1) } };
    saveProgress("x", p);
    expect(loadProgress("x")).toEqual(p);
  });
});
