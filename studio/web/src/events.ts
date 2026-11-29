import { eventsUrl, type RunEvent, type WsEvent } from "./api";

export type StudioEvent =
  | { type: "change" | "deleted" | "error"; event: WsEvent }
  | { type: "run"; run: RunEvent };

/**
 * Listen to `/api/events`. `onReset` fires on `resync` and on every open, the first included: the caller
 * reloads whatever it shows, because events may have been missed. Returns a function that closes the stream.
 */
export function connect(onEvent: (e: StudioEvent) => void, onReset: () => void): () => void {
  const es = new EventSource(eventsUrl());
  // nothing is replayed on connect, so every open (the first too) reloads what the caller shows
  es.addEventListener("open", () => onReset());
  es.addEventListener("resync", () => onReset());
  for (const type of ["change", "deleted", "error"] as const) {
    es.addEventListener(type, (m) => {
      // a connection error is also named "error", but it is a plain Event with no data; the browser reconnects
      const data = (m as MessageEvent).data;
      if (typeof data === "string" && data !== "") onEvent({ type, event: JSON.parse(data) as WsEvent });
    });
  }
  es.addEventListener("run", (m) => onEvent({ type: "run", run: JSON.parse((m as MessageEvent).data) as RunEvent }));
  return () => es.close();
}
