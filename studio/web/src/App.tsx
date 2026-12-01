import { useEffect, useState } from "react";
import { api, type Issue } from "./api";
import { ArrangeMenu } from "./ArrangeMenu";
import { Bundle } from "./Bundle";
import { Canvas } from "./Canvas";
import { HardwareToggle } from "./HardwareDialog";
import { ImportDialog } from "./ImportDialog";
import { Inspector } from "./Inspector";
import { LessonsPanel } from "./LessonsPanel";
import { TutorPanel } from "./TutorPanel";
import { LivePanel, LivePlots, LiveStatus } from "./LivePanel";
import { disarmRun, issuesOf, startRun, stopRun } from "./live";
import { Palette } from "./Palette";
import { TemplateDialog } from "./TemplateDialog";
import { RunPanel } from "./RunPanel";
import { say, useStore } from "./store";
import { Toasts } from "./Toasts";

const NEW = "\u0000new";

export function App() {
  const { state, dispatch, open, create, toggleTheme } = useStore();
  const [naming, setNaming] = useState(false);
  const [name, setName] = useState("");
  const [selected, setSelected] = useState<string>();
  const [dragFrom, setDragFrom] = useState<{ block: string; port: string }>();
  const [picked, setPicked] = useState<string[]>([]);
  const [subsystems, setSubsystems] = useState(false);
  const [sim, setSim] = useState(false);
  const [importing, setImporting] = useState(false);
  // Hardware mode is off on every page load, and off again whenever the run ends or another diagram opens
  const [hardware, setHardware] = useState(false);
  useEffect(() => setHardware(false), [state.open?.name, state.run === undefined]);
  const hasHardware = !!state.open?.diagram.blocks.some((b) => state.registry.find((t) => t.name === b.type)?.group === "hardware");
  const [templating, setTemplating] = useState(false);
  const [lessons, setLessons] = useState(false);
  const [tutor, setTutor] = useState(false);
  // a block id means nothing in another diagram, and the simulate drawer belongs to one
  useEffect(() => {
    setSelected(undefined);
    setPicked([]);
    setSim(false);
  }, [state.open?.name]);
  const toast = (text: string) => dispatch({ type: "toast", text });
  const running = state.open?.name;
  // a run-only model has no canvas: it runs, but there is nothing to validate, simulate, arrange or bundle
  const canvas = state.open !== undefined && state.open.model === undefined;
  const go = async () => {
    if (!running) return;
    try {
      dispatch({ type: "run", run: await startRun(running, hardware) });
    } catch (e) {
      // a diagram that does not load: mark where
      const issues = issuesOf(e);
      if (issues.length) dispatch({ type: "issues", name: running, issues });
      toast(issues[0]?.message ?? say(e));
      // a refused start must not leave the mode on for the next Run live: the operator confirms again
      setHardware(false);
    }
  };

  return (
    <>
      <header>
        <h1 className="logo">
          <b>ferro</b>fire studio
        </h1>
        <select
          className="sel"
          aria-label="Diagram"
          value={naming ? NEW : (state.open?.name ?? "")}
          onChange={(e) => {
            if (e.target.value === NEW) setNaming(true);
            else {
              setNaming(false);
              if (e.target.value) void open(e.target.value);
            }
          }}
        >
          <option value="" disabled>
            Choose a diagram
          </option>
          {state.diagrams.map((d) => (
            <option key={d.name} value={d.name}>
              {d.name}
            </option>
          ))}
          <option value={NEW}>New…</option>
        </select>
        {naming && (
          <form
            onSubmit={(e) => {
              e.preventDefault();
              void create(name).then(() => setNaming(false));
              setName("");
            }}
          >
            <input className="sel" autoFocus aria-label="New diagram name" placeholder="name" value={name} onChange={(e) => setName(e.target.value)} />
          </form>
        )}
        {state.open && <span className="sub">rev {state.open.rev}</span>}
        {canvas && <IssuePill issues={state.open!.issues} select={setSelected} />}
        {canvas && (
          <button
            className="btn"
            onClick={() =>
              void api<{ issues: Issue[] }>("POST", `/api/diagrams/${encodeURIComponent(state.open!.name)}/validate`)
                .then((v) => dispatch({ type: "issues", name: state.open!.name, issues: v.issues }))
                .catch((e) => dispatch({ type: "toast", text: say(e) }))
            }
          >
            Validate
          </button>
        )}
        {canvas && (
          <button className="btn" aria-pressed={sim} disabled={!!state.run} onClick={() => setSim(!sim)}>
            Simulate
          </button>
        )}
        {state.open && !state.run && hasHardware && <HardwareToggle name={state.open.name} on={hardware} onChange={setHardware} />}
        {state.open &&
          (state.run ? (
            <button className="btn red" onClick={() => void stopRun(state.open!.name).catch((e) => toast(say(e)))}>
              ■ Stop
            </button>
          ) : (
            <button className="btn pri" onClick={() => void go()}>
              ▶ Run live
            </button>
          ))}
        {canvas && <ArrangeMenu picked={picked} subsystems={subsystems} onSubsystems={setSubsystems} />}
        {canvas && <Bundle key={state.open!.name} />}
        <button className="btn" onClick={() => setTemplating(true)}>
          New from template…
        </button>
        <button className="btn" aria-pressed={lessons} onClick={() => setLessons(!lessons)}>
          Lessons
        </button>
        <button className="btn" aria-pressed={tutor} onClick={() => setTutor(!tutor)}>
          Tutor
        </button>
        <button className="btn" onClick={() => setImporting(true)}>
          Import…
        </button>
        <LiveStatus />
        <button className="theme" title="Dark / light" aria-label="Toggle theme" onClick={toggleTheme}>
          ◐
        </button>
      </header>
      {state.run && state.run.hardware !== "off" && (
        <div className={state.run.hardware === "armed" ? "hwbar" : "hwbar off"} role="status" aria-label="Hardware">
          {state.run.hardware === "armed" ? (
            <>
              <span>HARDWARE LIVE</span>
              <button className="btn" onClick={() => void disarmRun(state.open!.name).catch((e) => toast(say(e)))}>
                Disarm
              </button>
            </>
          ) : (
            <span>
              {state.run.hardware === "disarming"
                ? "Disarming: a device is not answering, it gets its safe values when it is back"
                : "Hardware disarmed: outputs hold their safe values"}
            </span>
          )}
        </div>
      )}
      <main>
        <Palette selected={selected} from={dragFrom} />
        <div className="center">
          <div className="canvas">
            {state.open?.model !== undefined ? (
              <pre className="sub" aria-label="Model text">
                {state.open.model}
              </pre>
            ) : state.open ? (
              <Canvas open={state.open} selected={selected} onSelect={setSelected} onDragFrom={setDragFrom} onPick={setPicked} subsystems={subsystems} />
            ) : (
              <p className="sub empty">Choose or create a diagram.</p>
            )}
          </div>
          {state.open && state.run && <LivePlots key={state.open.name} />}
          {canvas && !state.run && sim && <RunPanel key={state.open!.name} onClose={() => setSim(false)} />}
        </div>
        {tutor ? <TutorPanel onClose={() => setTutor(false)} /> : lessons ? <LessonsPanel onClose={() => setLessons(false)} /> : state.run ? <LivePanel /> : canvas ? <Inspector selected={selected} /> : <aside />}
      </main>
      {importing && <ImportDialog onClose={() => setImporting(false)} />}
      {templating && <TemplateDialog onClose={() => setTemplating(false)} />}
      <Toasts />
    </>
  );
}

function IssuePill({ issues: all, select }: { issues: Issue[]; select(id: string): void }) {
  const issues = all.filter((i) => i.severity !== "warning");
  if (issues.length === 0) return <span className="pill ok">valid</span>;
  const first = issues.find((i) => i.block !== null);
  return (
    <button className="pill warn" title={issues.map((i) => i.message).join("\n")} onClick={() => first?.block && select(first.block)}>
      {issues.length} {issues.length === 1 ? "issue" : "issues"}
      {first?.block ? ` · ${first.block}${first.port ? "." + first.port : ""}` : ""}
    </button>
  );
}
