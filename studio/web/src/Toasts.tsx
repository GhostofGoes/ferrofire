import { useEffect } from "react";
import { useStore, type Toast } from "./store";

/** An arrange's toast, with Undo, goes after 30 seconds. */
const UNDO_MS = 30_000;

function One({ t }: { t: Toast }) {
  const { dispatch, undo } = useStore();
  useEffect(() => {
    if (!t.undo) return;
    const h = setTimeout(() => dispatch({ type: "dismiss", id: t.id }), UNDO_MS);
    return () => clearTimeout(h);
  }, [t, dispatch]);
  return (
    <div className="toast" onClick={() => dispatch({ type: "dismiss", id: t.id })}>
      {t.text}
      {t.undo && (
        <>
          {" "}
          <button
            className="undo"
            onClick={(e) => {
              e.stopPropagation();
              void undo(t.undo!);
            }}
          >
            Undo
          </button>
        </>
      )}
    </div>
  );
}

export function Toasts() {
  const { state } = useStore();
  return (
    <div className="toasts" role="status">
      {state.toasts.map((t) => (
        <One key={t.id} t={t} />
      ))}
    </div>
  );
}
