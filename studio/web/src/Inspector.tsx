import { useEffect, useState } from "react";
import { api, ApiError, type Block, type Param, type ParamSpec, type TagInfo } from "./api";
import { paramOp } from "./graph";
import { Ladder } from "./LadderDialog";
import { useStore, type Open } from "./store";

const shown = (v: Param | undefined) => (v === undefined ? "" : Array.isArray(v) ? v.join(", ") : String(v));

/** `names`: what an expression may refer to, from /api/suggest; shown as the input's suggestions. */
function ParamRow({ spec, value, commit, o, block }: { spec: ParamSpec; value: Param | undefined; commit(text: string): void; o: Open; block: string }) {
  const [text, setText] = useState(shown(value));
  const [names, setNames] = useState<string[]>([]);
  useEffect(() => {
    let live = true;
    if (spec.kind === "Expr")
      api<{ names: string[] }>("GET", `/api/suggest?kind=param&diagram=${encodeURIComponent(o.name)}&block=${encodeURIComponent(block)}&param=${encodeURIComponent(spec.name)}`)
        .then((r) => live && setNames(r.names))
        .catch(() => live && setNames([]));
    return () => {
      live = false;
    };
  }, [spec.kind, spec.name, o.name, o.rev, block]);
  const done = () => text.trim() !== shown(value) && commit(text);
  return (
    <tr>
      <td>
        {spec.name}
        {spec.required && <span className="sub"> *</span>}
      </td>
      <td>
        <input
          className="in"
          aria-label={spec.name}
          list={names.length ? `names-${block}-${spec.name}` : undefined}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onBlur={done}
          onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
        />
        {names.length > 0 && (
          <datalist id={`names-${block}-${spec.name}`}>
            {names.map((n) => (
              <option key={n} value={n} />
            ))}
          </datalist>
        )}
      </td>
    </tr>
  );
}

function Explain({ o, block }: { o: Open; block: Block }) {
  const [tags, setTags] = useState<TagInfo[]>([]);
  const [shownTag, setShownTag] = useState<string>();
  const [text, setText] = useState<string>();
  useEffect(() => {
    let live = true;
    setText(undefined);
    api<{ tags: TagInfo[] }>("GET", `/api/diagrams/${encodeURIComponent(o.name)}/tags`)
      .then((r) => live && setTags(r.tags))
      .catch(() => live && setTags([])); // a diagram that does not load has no tags; the issues say why
    return () => {
      live = false;
    };
  }, [o.name, o.rev]);
  // an output or input block names its tag in its `tag` parameter; any other tag is named `block.port`
  const mine = tags.filter((t) => t.tag === block.params?.tag || t.tag.startsWith(`${block.id}.`));
  if (mine.length === 0) return null;
  const go = (t: string) =>
    api<{ text: string }>("GET", `/api/diagrams/${encodeURIComponent(o.name)}/explain?tag=${encodeURIComponent(t)}`)
      .then((r) => (setShownTag(t), setText(r.text)))
      .catch((e) => (setShownTag(t), setText(e instanceof ApiError ? e.error : String(e))));
  return (
    <>
      <h4>Explain</h4>
      {mine.map((t) => (
        <button key={t.tag} className="btn" onClick={() => void go(t.tag)}>
          Explain {t.tag}
        </button>
      ))}
      {text !== undefined && <pre className="explain" aria-label={`Explanation of ${shownTag}`}>{text}</pre>}
    </>
  );
}

function BlockInfo({ o, block }: { o: Open; block: Block }) {
  const { state, edit } = useStore();
  const spec = state.registry.find((b) => b.name === block.type);
  const [ladder, setLadder] = useState(false);
  const program = block.params?.program;
  const ports = o.ports[block.id] ?? [];
  const wired = (port: string) => {
    const end = `${block.id}.${port}`;
    return o.diagram.wires.flatMap((w) => (w.from === end ? [`→ ${w.to}`] : w.to === end ? [`← ${w.from}`] : []));
  };
  return (
    <>
      <h3>{block.id}</h3>
      <div className="sub">
        {block.type}
        {spec ? ` · ${spec.group}` : ""}
      </div>
      {spec && <p className="sub">{spec.doc}</p>}
      <h4>Parameters</h4>
      <table>
        <tbody>
          {(spec?.params ?? []).map((p) => (
            <ParamRow
              key={`${block.id}.${p.name}=${shown(block.params?.[p.name])}`}
              spec={p}
              o={o}
              block={block.id}
              value={block.params?.[p.name]}
              commit={(t) => void edit([paramOp(block.id, p.name, t, p.kind === "List")])}
            />
          ))}
        </tbody>
      </table>
      <h4>Ports</h4>
      <table>
        <tbody>
          {ports.map((p) => (
            <tr key={p.name}>
              <td>
                {p.name} · {p.dir.toLowerCase()}
              </td>
              <td className="sub">{wired(p.name).join(", ") || (p.optional ? "optional" : "not wired")}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {block.type === "plc" && typeof program === "string" && (
        <>
          <button className="btn" onClick={() => setLadder(true)}>
            Edit ladder
          </button>
          {ladder && <Ladder key={program} name={program} block={block.id} onClose={() => setLadder(false)} />}
        </>
      )}
      <Explain o={o} block={block} />
    </>
  );
}

function ModelInfo({ o }: { o: Open }) {
  const d = o.diagram;
  return (
    <>
      <h3>{o.name}</h3>
      <div className="sub">{d.blocks.length} blocks · {d.wires.length} wires</div>
      <h4>Model</h4>
      <table>
        <tbody>
          <tr><td>dt (s)</td><td><span className="val">{d.dt}</span></td></tr>
          <tr><td>substeps</td><td><span className="val">{d.substeps ?? "–"}</span></td></tr>
          {Object.entries(d.params ?? {}).map(([k, v]) => (
            <tr key={k}><td>{k}</td><td><span className="val">{v}</span></td></tr>
          ))}
        </tbody>
      </table>
      <h4>Published tags</h4>
      {(d.publish ?? []).length === 0 ? <div className="sub">Every output block.</div> : (d.publish ?? []).map((t) => <div key={t}><span className="tag">{t}</span></div>)}
    </>
  );
}

export function Inspector({ selected }: { selected?: string }) {
  const { state } = useStore();
  const o = state.open;
  if (!o) return <aside className="insp" />;
  const block = o.diagram.blocks.find((b) => b.id === selected);
  return <aside className="insp">{block ? <BlockInfo key={`${o.name}.${block.id}`} o={o} block={block} /> : <ModelInfo o={o} />}</aside>;
}
