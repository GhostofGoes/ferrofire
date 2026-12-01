import "@xyflow/react/dist/style.css";
import {
  applyEdgeChanges,
  applyNodeChanges,
  Background,
  ConnectionMode,
  ReactFlow,
  ReactFlowProvider,
  useNodesInitialized,
  useReactFlow,
  ViewportPortal,
  type Edge,
  type EdgeChange,
  type NodeChange,
} from "@xyflow/react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { BlockNode } from "./BlockNode";
import { addOp, canConnect, connectOp, groupColor, moveOp, portName, removeOps, size, toFlow, type BlockNode as BlockNodeT } from "./graph";
import { DRAG_TYPE } from "./Palette";
import { useStore, type Open } from "./store";

const nodeTypes = { block: BlockNode };
const DELETE = ["Backspace", "Delete"];
const MULTI = ["Shift", "Meta", "Control"];

interface Props {
  open: Open;
  selected?: string;
  onSelect(id: string | undefined): void;
  /** a wire is being dragged from this port, or no longer */
  onDragFrom?(end: { block: string; port: string } | undefined): void;
  /** every selected id, for Arrange selection */
  onPick(ids: string[]): void;
  /** draw a labelled box round each subsystem (a view; nothing is stored) */
  subsystems: boolean;
}

const PAD = 30;

function Flow({ open, selected, onSelect, onDragFrom, onPick, subsystems }: Props) {
  const { state, edit, dispatch } = useStore();
  const rf = useReactFlow();
  const [nodes, setNodes] = useState<BlockNodeT[]>(() => toFlow(open.diagram, open.ports, open.issues, selected, state.registry, state.marks).nodes);
  const [edges, setEdges] = useState<Edge[]>(() => toFlow(open.diagram, open.ports, open.issues, selected, state.registry, state.marks).edges);
  // fit once the blocks have been measured (the fitView prop ran too early with this many handles)
  const measured = useNodesInitialized();
  useEffect(() => {
    if (measured) void rf.fitView({ padding: 0.15, maxZoom: 1 });
  }, [measured, rf]);
  const sel = useRef(selected);
  sel.current = selected;
  // the diagram (or its issues) is the truth; selection alone must not reset a drag in progress
  const shown = useRef(open);
  const shownReg = useRef(state.registry);
  const shownMarks = useRef(state.marks);
  const dragging = useRef(false);
  useEffect(() => {
    // a drag in progress keeps its block; the move's own reply redraws afterwards
    if ((shown.current === open && shownReg.current === state.registry && shownMarks.current === state.marks) || dragging.current) return;
    shownMarks.current = state.marks;
    shownReg.current = state.registry; // the initial state is this already, and re-setting it would lose the measured sizes
    shown.current = open;
    const f = toFlow(open.diagram, open.ports, open.issues, sel.current, state.registry, state.marks);
    setNodes(f.nodes);
    setEdges(f.edges);
  }, [open, state.registry, state.marks]);
  // an arrange moved everything: fit once the new positions are drawn
  const fit = useRef(state.fit);
  useEffect(() => {
    if (fit.current === state.fit) return;
    fit.current = state.fit;
    const h = setTimeout(() => void rf.fitView({ padding: 0.15, maxZoom: 1 }), 50);
    return () => clearTimeout(h);
  }, [state.fit, rf]);
  // the issue pill selects a block from outside; a click already did this, so it is then a no-op
  useEffect(() => {
    if (selected !== undefined) setNodes((ns) => ns.map((n) => (n.selected === (n.id === selected) ? n : { ...n, selected: n.id === selected })));
  }, [selected]);

  const onNodesChange = useCallback((c: NodeChange<BlockNodeT>[]) => setNodes((ns) => applyNodeChanges(c, ns)), []);
  const onEdgesChange = useCallback((c: EdgeChange[]) => setEdges((es) => applyEdgeChanges(c, es)), []);
  const onSelectionChange = useCallback(
    ({ nodes: ns }: { nodes: { id: string }[] }) => {
      onSelect(ns.length === 1 ? ns[0]!.id : undefined);
      onPick(ns.map((n) => n.id));
    },
    [onSelect, onPick],
  );

  // one box per group present, from where the blocks are now
  const boxes = useMemo(() => {
    if (!subsystems) return [];
    const at = new Map(nodes.map((n) => [n.id, n.position]));
    const by = new Map<string, [number, number, number, number]>();
    for (const b of open.diagram.blocks) {
      const group = state.registry.find((t) => t.name === b.type)?.group ?? "";
      const p = at.get(b.id);
      if (!group || !p) continue;
      const [w, h] = size(open.diagram, b, state.registry);
      const r = by.get(group) ?? [Infinity, Infinity, -Infinity, -Infinity];
      by.set(group, [Math.min(r[0], p.x), Math.min(r[1], p.y), Math.max(r[2], p.x + w), Math.max(r[3], p.y + h)]);
    }
    return [...by].map(([group, r]) => ({ group, x: r[0] - PAD, y: r[1] - PAD, w: r[2] - r[0] + 2 * PAD, h: r[3] - r[1] + 2 * PAD }));
  }, [subsystems, nodes, open.diagram, state.registry]);

  return (
    <ReactFlow
      key={open.name}
      nodes={nodes}
      edges={edges}
      nodeTypes={nodeTypes}
      colorMode={state.theme}
      connectionMode={ConnectionMode.Loose}
      deleteKeyCode={DELETE}
      multiSelectionKeyCode={MULTI}
      onNodesChange={onNodesChange}
      onEdgesChange={onEdgesChange}
      onSelectionChange={onSelectionChange}
      onConnectStart={(_, p) => p.nodeId && p.handleId && onDragFrom?.({ block: p.nodeId, port: portName(p.handleId) })}
      onConnectEnd={() => onDragFrom?.(undefined)}
      onConnect={(c) =>
        canConnect(c, open.ports)
          ? void edit([connectOp(c, open.ports)])
          : dispatch({ type: "toast", text: `${c.source}.${c.sourceHandle} and ${c.target}.${c.targetHandle} carry different kinds of signal` })
      }
      onNodeDragStart={() => (dragging.current = true)}
      onNodeDragStop={(_, __, dragged) => {
        dragging.current = false;
        void edit(dragged.map((n) => moveOp(n.id, [Math.round(n.position.x), Math.round(n.position.y)])));
      }}
      onDelete={({ nodes: ns, edges: es }) => void edit(removeOps(ns, es))}
      onDragOver={(e) => {
        e.preventDefault();
        e.dataTransfer.dropEffect = "copy";
      }}
      onDrop={(e) => {
        const type = e.dataTransfer.getData(DRAG_TYPE);
        if (!type) return;
        e.preventDefault();
        const p = rf.screenToFlowPosition({ x: e.clientX, y: e.clientY });
        void edit([addOp(open.diagram, type, [Math.round(p.x), Math.round(p.y)])]);
      }}
      minZoom={0.1}
      proOptions={{ hideAttribution: true }}
    >
      <Background color="var(--dot)" gap={20} size={1} />
      {boxes.length > 0 && (
        <ViewportPortal>
          {boxes.map((b) => (
            <div
              key={b.group}
              className="subsystem"
              data-group={b.group}
              style={{ transform: `translate(${b.x}px, ${b.y}px)`, width: b.w, height: b.h, "--c": groupColor(b.group) } as React.CSSProperties}
            >
              <span>{b.group}</span>
            </div>
          ))}
        </ViewportPortal>
      )}
    </ReactFlow>
  );
}

export function Canvas(props: Props) {
  return (
    <ReactFlowProvider>
      <Flow {...props} />
    </ReactFlowProvider>
  );
}
