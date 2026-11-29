import { useEffect, useRef, useState } from "react";
import type { TagInfo } from "./api";
import { sig } from "./live";
import { MARGIN, path, scale } from "./plot";

export interface Line { name: string; y: number[] }
/** One colour per series, from the theme variables --s0 .. --s5. */
export const seriesColor = (i: number) => `var(--s${i % 6})`;

/** A responsive SVG line plot of `lines` against `t`. `range` fixes the time axis. */
export function Plot({ title, t, lines, range, height = 190 }: { title: string; t: number[]; lines: Line[]; range?: [number, number]; height?: number }) {
  const ref = useRef<HTMLDivElement>(null);
  const [w, setW] = useState(480);
  useEffect(() => {
    const el = ref.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(([e]) => e && setW(Math.max(200, Math.floor(e.contentRect.width))));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  const s = scale(t, lines.map((l) => l.y), w, height, range);
  return (
    <div className="plot" ref={ref}>
      <div className="pt">
        {title} <span className="sub">vs time (s)</span>
      </div>
      <div className="sub legend">
        {lines.map((l, i) => (
          <span key={l.name}>
            <span style={{ color: seriesColor(i) }}>━</span> {l.name}
          </span>
        ))}
      </div>
      <svg width={w} height={height} role="img" aria-label={title}>
        {s.ticks.y.map((v) => (
          <g key={v}>
            <line x1={MARGIN.l} x2={w - MARGIN.r} y1={s.y(v)} y2={s.y(v)} className="grid" />
            <text x={MARGIN.l - 6} y={s.y(v) + 4} textAnchor="end" className="axis">
              {sig(v)}
            </text>
          </g>
        ))}
        {s.ticks.t.map((v) => (
          <text key={v} x={s.x(v)} y={height - 8} textAnchor="middle" className="axis">
            {v}
          </text>
        ))}
        {lines.map((l, i) => (
          <path key={l.name} d={path(t, l.y, s.x, s.y)} fill="none" stroke={seriesColor(i)} strokeWidth={2} />
        ))}
      </svg>
    </div>
  );
}

/** The first two analog tags, which is what a plot shows until the person picks. */
export const defaultTags = (tags: TagInfo[]): string[] => tags.filter((t) => t.kind === "analog").slice(0, 2).map((t) => t.tag);

/** Toggle chips for the tags to plot. */
export function TagPicker({ tags, picked, onChange }: { tags: TagInfo[]; picked: string[]; onChange(next: string[]): void }) {
  return (
    <details className="picker">
      <summary>Tags ({picked.length})</summary>
      <div className="chips">
        {tags.map((t) => (
          <label key={t.tag} className="tag">
            <input
              type="checkbox"
              checked={picked.includes(t.tag)}
              onChange={(e) => onChange(e.target.checked ? [...picked, t.tag] : picked.filter((x) => x !== t.tag))}
            />{" "}
            {t.tag}
          </label>
        ))}
      </div>
    </details>
  );
}
