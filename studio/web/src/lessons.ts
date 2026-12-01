// Pure state and storage of the Lessons panel. It holds no block semantics: what a check means is the server's.
import type { CheckResult, Diagram, ScoreResult } from "./api";

export interface Progress { step: number; hintsUsed: number[]; snapshots: Record<number, Diagram> }
const key = (name: string) => `ferrofire.lesson.${name}`;
const fresh = (): Progress => ({ step: 0, hintsUsed: [], snapshots: {} });

/** Saved progress; missing, corrupt or wrongly shaped storage is a fresh start. */
export function loadProgress(name: string): Progress {
  try {
    const p = JSON.parse(localStorage.getItem(key(name)) ?? "null") as Partial<Progress> | null;
    if (p && Number.isInteger(p.step) && Array.isArray(p.hintsUsed) && p.snapshots && typeof p.snapshots === "object") return p as Progress;
  } catch {
    // fall through
  }
  return fresh();
}

export function saveProgress(name: string, p: Progress): void {
  try {
    localStorage.setItem(key(name), JSON.stringify(p));
  } catch {
    // storage full or off: progress is a convenience, the diagram is on the server
  }
}

/** The stack with `d` on top, at most `max` deep (the oldest drops). */
export const pushUndo = (stack: Diagram[], d: Diagram, max = 50): Diagram[] => [...stack, d].slice(-max);

/** The next hint level to ask for after `used` hints, or null when all three are out. */
export const nextHint = (used: number): 1 | 2 | 3 | null => (used === 0 ? 1 : used === 1 ? 2 : used === 2 ? 3 : null);

/** Green or red per block; a block in both a passing and a failing check is red. */
export function markFor(results: CheckResult[]): Record<string, "ok" | "fail"> {
  const m: Record<string, "ok" | "fail"> = {};
  for (const r of results) for (const b of r.blocks) if (r.ok ? m[b] === undefined : true) m[b] = r.ok ? "ok" : "fail";
  return m;
}

const num = (x: number) => String(Number(x.toPrecision(4)));

/** One line for the end of a lesson: yours, the reference, the published number with its mark, and a win if earned. */
export function scoreLine(s: ScoreResult): string {
  const pub = s.published ? `; published ${num(s.published.value)} (${s.published.source}), ${s.published.within ? "match" : "no match"}${s.unverified || s.published.unverified ? " [unverified]" : ""}` : "";
  return `Yours ${num(s.yours)}; reference ${num(s.reference)}${pub}${s.beat_reference ? "; you beat the reference" : ""}`;
}

/** The lesson diagram of a lesson (the server's naming). */
export const lessonDiagram = (name: string) => `lesson-${name}`;
