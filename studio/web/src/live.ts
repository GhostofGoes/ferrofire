// The pure parts of the live run view, and the three calls the view makes.
import { useEffect, useState } from "react";
import { api, ApiError, type HwCheck, type Issue, type RunEvent, type TagInfo } from "./api";

export type Control =
  | { tag: string; kind: "switch" }
  | { tag: string; kind: "number"; min: number | null; max: number | null };

/** A writable binary tag gets a switch, a writable analog tag a number input; a read-only tag gets nothing. */
export const controls = (tags: TagInfo[]): Control[] =>
  tags
    .filter((t) => t.writable)
    .map((t): Control => (t.kind === "binary" ? { tag: t.tag, kind: "switch" } : { tag: t.tag, kind: "number", min: t.min, max: t.max }));

export const sig = (v: number, digits = 4) => String(Number(v.toPrecision(digits)));

/** At most two `port=value` lines for the block's own `id.*` entries, in port order. */
export function blockLabel(ports: Record<string, number>, id: string, order: string[] = []): string[] {
  const own = `${id}.`;
  // the wire lists ports alphabetically; the block's own order puts its main outputs first
  const rank = (k: string) => (order.includes(k.slice(own.length)) ? order.indexOf(k.slice(own.length)) : order.length);
  return Object.entries(ports)
    .filter(([k]) => k.startsWith(own))
    .sort(([a], [b]) => rank(a) - rank(b))
    .slice(0, 2)
    .map(([k, v]) => `${k.slice(own.length)}=${sig(v)}`);
}

export interface Sample { t: number; v: Record<string, number> }

/** The samples of the last `seconds` up to `t`. */
export const window = (h: Sample[], t: number, seconds = 120): Sample[] => h.filter((s) => s.t >= t - seconds);

/** `e` added to the history. A run that starts over (time went back) starts the history over. */
export function push(h: Sample[], e: RunEvent): Sample[] {
  const last = h[h.length - 1];
  if (last && e.t === last.t) return h;
  const base = last && e.t < last.t ? [] : h;
  return window([...base, { t: e.t, v: e.values }], e.t);
}

/** The tags of the open diagram. A diagram that does not load has none; its issues say why. */
export function useTags(name: string, rev: number): TagInfo[] {
  const [tags, setTags] = useState<TagInfo[]>([]);
  useEffect(() => {
    let live = true;
    api<{ tags: TagInfo[] }>("GET", `/api/diagrams/${encodeURIComponent(name)}/tags`)
      .then((r) => live && setTags(r.tags))
      .catch(() => live && setTags([]));
    return () => {
      live = false;
    };
  }, [name, rev]);
  return tags;
}

/** The issues a 422 carries. */
export const issuesOf = (e: unknown): Issue[] => {
  const body = e instanceof ApiError ? (e.body as { issues?: Issue[] } | null) : null;
  return Array.isArray(body?.issues) ? body.issues : [];
};

const base = (name: string) => `/api/diagrams/${encodeURIComponent(name)}`;

/** Start a run and fetch its first event, so the live view opens at once. `hardware` drives the diagram's devices. */
export async function startRun(name: string, hardware = false): Promise<RunEvent | undefined> {
  await api("POST", `${base(name)}/run`, hardware ? { hardware } : {});
  return api<RunEvent>("GET", `${base(name)}/run`).catch(() => undefined);
}
export const stopRun = (name: string) => api("DELETE", `${base(name)}/run`);
export const writeTags = (name: string, writes: { tag: string; value: number | boolean }[]) =>
  api<{ refused: { tag: string; reason: string }[] }>("POST", `${base(name)}/run/writes`, { writes });
/** Connect to the diagram's hardware and poll it once; nothing is written. */
export const checkHardware = (name: string) => api<HwCheck>("POST", `${base(name)}/hardware/check`, {});
/** Write every output its safe value and stop writing; the run goes on. */
export const disarmRun = (name: string) => api("POST", `${base(name)}/run/disarm`, {});
