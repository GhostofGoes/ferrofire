import { createContext, createElement, useCallback, useContext, useEffect, useReducer, useRef, type Dispatch, type ReactNode } from "react";
import { api, ApiError, type ArrangeReq, type BlockType, type Diagram, type Issue, type Moved, type Op, type Ports, type RunEvent, type Summary, type WsEvent } from "./api";
import { connect } from "./events";
import { undoOps } from "./graph";
import { initTheme, toggleTheme, type Theme } from "./theme";

export interface Open { name: string; rev: number; diagram: Diagram; ports: Ports; issues: Issue[] }
/** What Undo of an arrange needs: the diagram, the arrange's rev (the `base_rev` of the undo) and what moved. */
export interface Undo { name: string; rev: number; ops: Op[] }
export interface Toast { id: number; text: string; undo?: Undo }
export interface State {
  registry: BlockType[];
  diagrams: Summary[];
  open?: Open;
  run?: RunEvent;
  toasts: Toast[];
  theme: Theme;
  /** bumped after an arrange, so the canvas fits the new layout */
  fit: number;
}
export type Action =
  | { type: "loaded"; registry?: BlockType[]; diagrams?: Summary[]; open?: Open | null }
  | { type: "event"; event: WsEvent }
  | { type: "run"; run: RunEvent | undefined }
  | { type: "issues"; name: string; issues: Issue[] }
  | { type: "conflictReloaded"; open: Open }
  | { type: "toast"; text: string }
  | { type: "arranged"; text: string; undo: Undo }
  | { type: "dismiss"; id: number }
  | { type: "dismissUndo"; name: string; rev: number }
  | { type: "theme"; theme: Theme };

export const initial: State = { registry: [], diagrams: [], toasts: [], theme: "light", fit: 0 };

let nextToast = 1;
const withToast = (s: State, text: string): State => ({ ...s, toasts: [...s.toasts, { id: nextToast++, text }] });

/** The summary list after `e`: the diagram's row is replaced or added, or dropped when it was deleted. */
function summaries(list: Summary[], e: WsEvent): Summary[] {
  const rest = list.filter((d) => d.name !== e.name);
  if (e.kind === "deleted") return rest;
  const old = list.find((d) => d.name === e.name);
  const row = { name: e.name, rev: e.rev, blocks: e.diagram?.blocks.length ?? old?.blocks ?? 0 };
  return e.kind === "error" && old ? list : [...rest, row].sort((a, b) => a.name.localeCompare(b.name));
}

function onEvent(s: State, e: WsEvent): State {
  const diagrams = summaries(s.diagrams, e);
  const here = s.open?.name === e.name;
  if (e.kind === "deleted") {
    const next = { ...s, diagrams, open: here ? undefined : s.open, run: here ? undefined : s.run };
    return here ? withToast(next, `"${e.name}" was deleted`) : next;
  }
  if (e.kind === "error") return withToast({ ...s, diagrams }, `${e.name}: ${e.error ?? "error"}`);
  if (here && s.open && e.diagram && e.ports && e.rev > s.open.rev) {
    return { ...s, diagrams, open: { ...s.open, rev: e.rev, diagram: e.diagram, ports: e.ports } };
  }
  return { ...s, diagrams };
}

export function reducer(s: State, a: Action): State {
  switch (a.type) {
    case "loaded":
      return {
        ...s,
        registry: a.registry ?? s.registry,
        diagrams: a.diagrams ?? s.diagrams,
        open: a.open === undefined ? s.open : (a.open ?? undefined),
        // a run belongs to the open diagram
        run: a.open === undefined || s.run?.name === a.open?.name ? s.run : undefined,
      };
    case "event":
      return onEvent(s, a.event);
    case "run": {
      // only the open diagram's run is shown
      if (a.run !== undefined && a.run.name !== s.open?.name) return s;
      // the last event of a run ends the live view, and says why
      if (a.run?.stopped) return withToast({ ...s, run: undefined }, `Run stopped: ${a.run.stopped}`);
      return { ...s, run: a.run };
    }
    case "issues":
      // a validation of a diagram that is no longer the open one is dropped
      return s.open?.name === a.name ? { ...s, open: { ...s.open, issues: a.issues } } : s;
    case "conflictReloaded":
      return withToast({ ...s, open: a.open }, "Changed elsewhere, reloaded");
    case "toast":
      return withToast(s, a.text);
    case "arranged":
      return { ...s, fit: s.fit + 1, toasts: [...s.toasts, { id: nextToast++, text: a.text, undo: a.undo }] };
    case "dismiss":
      return { ...s, toasts: s.toasts.filter((t) => t.id !== a.id) };
    case "dismissUndo":
      return { ...s, toasts: s.toasts.filter((t) => t.undo?.name !== a.name || t.undo.rev !== a.rev) };
    case "theme":
      return { ...s, theme: a.theme };
  }
}

/** Load a diagram with its ports and validation issues. */
export async function loadOpen(name: string): Promise<Open> {
  const d = await api<{ diagram: Diagram; rev: number; ports: Ports }>("GET", `/api/diagrams/${enc(name)}`);
  const v = await api<{ issues: Issue[] }>("POST", `/api/diagrams/${enc(name)}/validate`);
  return { name, rev: d.rev, diagram: d.diagram, ports: d.ports, issues: v.issues };
}

/** The reply of `ops`; `moved` only when an arrange ran. */
interface Edited { rev: number; moved?: Moved[] }

interface Store {
  state: State;
  dispatch: Dispatch<Action>;
  open(name: string): Promise<void>;
  create(name: string): Promise<void>;
  /** One `ops` POST with the open diagram's rev as `base_rev`. */
  edit(ops: Op[]): Promise<void>;
  /** Arrange the open diagram; the toast it leaves carries the Undo. */
  arrange(req: ArrangeReq): Promise<void>;
  /** Put an arrange back, if nothing else has been edited since. */
  undo(u: Undo): Promise<void>;
  toggleTheme(): void;
}

const enc = encodeURIComponent;

const Ctx = createContext<Store | null>(null);

export function useStore(): Store {
  const s = useContext(Ctx);
  if (!s) throw new Error("useStore outside StoreProvider");
  return s;
}

export const say = (e: unknown) => (e instanceof ApiError ? e.error : String(e));

export function StoreProvider({ children }: { children: ReactNode }) {
  const [state, dispatch] = useReducer(reducer, initial);
  const fail = useCallback((e: unknown) => dispatch({ type: "toast", text: say(e) }), []);

  const latest = useRef(state);
  latest.current = state;
  // only the latest open() shows: a slower earlier one (or a reload racing a pick) is dropped
  const seq = useRef(0);
  // a run outlives the page: when the diagram is running, pick it up; when it is not, drop one that ended meanwhile
  const attach = useCallback(async (name: string, mine: number) => {
    try {
      const running = await api<string[]>("GET", "/api/runs");
      if (mine !== seq.current) return;
      if (running.includes(name)) {
        const run = await api<RunEvent>("GET", `/api/diagrams/${enc(name)}/run`);
        if (mine === seq.current) dispatch({ type: "run", run });
      } else if (latest.current.run?.name === name) dispatch({ type: "run", run: undefined });
    } catch {
      // not running any more, or the server is away; the next event or reload says
    }
  }, []);

  const open = useCallback(
    async (name: string) => {
      const mine = ++seq.current;
      try {
        const o = await loadOpen(name);
        if (mine === seq.current) {
          dispatch({ type: "loaded", open: o });
          void attach(name, mine);
        }
      } catch (e) {
        if (mine === seq.current) fail(e);
      }
    },
    [fail, attach],
  );
  const create = useCallback(
    async (name: string) => {
      try {
        await api("POST", "/api/diagrams", { name });
        dispatch({ type: "loaded", diagrams: await api<Summary[]>("GET", "/api/diagrams") });
        await open(name);
      } catch (e) {
        fail(e);
      }
    },
    [fail, open],
  );

  // what edit() and the event handler need to know without re-subscribing the stream
  const inflight = useRef(0);
  const own = useRef(new Set<number>());
  // edits run one at a time, each from the rev the last reply gave, so a user's own edits never conflict
  const queue = useRef<Promise<void>>(Promise.resolve());
  const known = useRef<{ name: string; rev: number } | undefined>(undefined);
  const run = useCallback(
    async (ops: Op[], opts: { base?: number; conflict?: string; done?(r: Edited, o: Open): void } = {}) => {
      const o = latest.current.open;
      if (!o) return;
      const here = () => latest.current.open?.name === o.name;
      const base = opts.base ?? (known.current?.name === o.name ? Math.max(known.current.rev, o.rev) : o.rev);
      try {
        const r = await api<Edited>("POST", `/api/diagrams/${enc(o.name)}/ops`, { ops, base_rev: base });
        known.current = { name: o.name, rev: r.rev };
        own.current = new Set([...own.current].filter((x) => x >= r.rev - 20)).add(r.rev);
        // normally the change event has brought the canvas to r.rev already; if not, fetch it
        if (here() && (latest.current.open?.rev ?? 0) < r.rev) await open(o.name);
        opts.done?.(r, o);
        const v = await api<{ issues: Issue[] }>("POST", `/api/diagrams/${enc(o.name)}/validate`);
        dispatch({ type: "issues", name: o.name, issues: v.issues });
      } catch (e) {
        if (e instanceof ApiError && e.status === 409 && opts.conflict) {
          known.current = undefined;
          fail(new ApiError(409, opts.conflict));
        } else if (e instanceof ApiError && e.status === 409) {
          known.current = undefined;
          const fresh = await loadOpen(o.name).catch(fail);
          if (fresh && here()) dispatch({ type: "conflictReloaded", open: fresh });
        } else {
          fail(e);
          // a new identity makes the canvas redraw from the diagram, undoing a drag or a delete that was refused
          if (here()) dispatch({ type: "loaded", open: { ...latest.current.open! } });
        }
      }
    },
    [fail, open],
  );
  const enqueue = useCallback(
    (ops: Op[], opts?: Parameters<typeof run>[1]) => {
      inflight.current++;
      const p = queue.current.then(() => run(ops, opts)).finally(() => void inflight.current--);
      queue.current = p;
      return p;
    },
    [run],
  );
  const edit = useCallback((ops: Op[]) => (ops.length === 0 ? Promise.resolve() : enqueue(ops)), [enqueue]);
  const arrange = useCallback(
    (req: ArrangeReq) =>
      enqueue([{ op: "arrange", ...req }], {
        done: (r, o) => {
          const moved = r.moved ?? [];
          const n = moved.length;
          // the undo is worked out now, from the diagram as it was drawn before the arrange
          if (n === 0) return dispatch({ type: "toast", text: "Already arranged." });
          const ops = undoOps(o.diagram, moved);
          dispatch({ type: "arranged", text: `Arranged ${n} ${n === 1 ? "block" : "blocks"}.`, undo: { name: o.name, rev: r.rev, ops } });
        },
      }),
    [enqueue],
  );
  const undo = useCallback(
    (u: Undo) =>
      latest.current.open?.name !== u.name || u.ops.length === 0
        ? Promise.resolve(dispatch({ type: "dismissUndo", rev: u.rev, name: u.name }))
        : enqueue(u.ops, {
            base: u.rev,
            conflict: "Can't undo: the diagram changed since it was arranged",
            done: () => dispatch({ type: "dismissUndo", rev: u.rev, name: u.name }),
          }),
    [enqueue],
  );

  // the whole picture again: on first load, after a resync and after a reconnect
  const reload = useCallback(
    async (name?: string) => {
      try {
        const [registry, diagrams] = await Promise.all([
          api<BlockType[]>("GET", "/api/blocks"),
          api<Summary[]>("GET", "/api/diagrams"),
        ]);
        dispatch({ type: "loaded", registry, diagrams });
        if (!name) return;
        if (diagrams.some((d) => d.name === name)) await open(name);
        else {
          // deleted while the stream was down
          seq.current++;
          dispatch({ type: "loaded", open: null });
          dispatch({ type: "toast", text: `"${name}" was deleted` });
        }
      } catch (e) {
        fail(e);
      }
    },
    [fail, open],
  );

  // the stream outlives the open diagram, so its reset handler reads the current one from a ref
  const current = useRef<string | undefined>(undefined);
  current.current = state.open?.name;
  useEffect(() => {
    dispatch({ type: "theme", theme: initTheme() });
  }, []);
  useEffect(
    () =>
      connect(
        (e) => {
          if (e.type === "run") return dispatch({ type: "run", run: e.run });
          const ev = e.event;
          // a change above the editor's own rev that the editor did not make itself
          if (e.type === "change" && ev.name === current.current && ev.rev > (latest.current.open?.rev ?? Infinity) && inflight.current === 0 && !own.current.has(ev.rev)) {
            dispatch({ type: "toast", text: `Edited elsewhere (rev ${ev.rev})` });
          }
          dispatch({ type: "event", event: ev });
          // the change may have come from elsewhere, so the shown issues are stale
          const name = e.event.name;
          if (e.type === "change" && name === current.current) {
            api<{ issues: Issue[] }>("POST", `/api/diagrams/${enc(name)}/validate`)
              .then((v) => name === current.current && dispatch({ type: "issues", name, issues: v.issues }))
              .catch(fail);
          }
        },
        () => void reload(current.current),
      ),
    [reload, fail],
  );

  const value: Store = {
    state,
    dispatch,
    open,
    create,
    edit,
    arrange,
    undo,
    toggleTheme: () => dispatch({ type: "theme", theme: toggleTheme() }),
  };
  return createElement(Ctx.Provider, { value }, children);
}
