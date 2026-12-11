import { useEffect, useMemo, useRef, useState } from "react";
import {
  Background,
  ConnectionMode,
  Controls,
  ReactFlow,
  ReactFlowProvider,
  useReactFlow,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";
import { logEvent } from "@/core/interactionLog";
import { layoutIdeaGraph } from "../layout";
import type { IdeaGraph } from "../types";
import { LaneBand, LaneNode } from "./LaneNode";
import { RelationEdge } from "./RelationEdge";
import { VersionCard } from "./VersionCard";
import { VersionNode } from "./VersionNode";

// Module-level so React Flow sees stable identities.
const nodeTypes = { version: VersionNode, lane: LaneNode, band: LaneBand };
const edgeTypes = { relation: RelationEdge };

export type IdeaGraphViewProps = {
  graph: IdeaGraph;
  /** Human review. `id` is a version id, a relation id, or `<version>#rejection`. */
  onConfirm: (id: string) => void;
  onDismiss: (id: string) => void;
};

export function IdeaGraphView(props: IdeaGraphViewProps) {
  return (
    <ReactFlowProvider>
      <Inner {...props} />
    </ReactFlowProvider>
  );
}

function Inner({ graph, onConfirm, onDismiss }: IdeaGraphViewProps) {
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const { fitView } = useReactFlow();

  const confirm = (id: string) => {
    logEvent("ideas-confirm", { id });
    onConfirm(id);
  };
  const dismiss = (id: string) => {
    logEvent("ideas-dismiss", { id });
    onDismiss(id);
  };
  const open = (id: string | null) => {
    setSelectedId(id);
    if (id) logEvent("ideas-open-version", { id });
  };

  // Latest handlers via refs so the layout memo depends on the graph and
  // selection only, not on the identity of inline callbacks.
  const handlersRef = useRef({ confirm, dismiss, open });
  handlersRef.current = { confirm, dismiss, open };

  const layout = useMemo(
    () =>
      layoutIdeaGraph(graph, selectedId, {
        onOpen: (id) => handlersRef.current.open(id),
        onConfirm: (id) => handlersRef.current.confirm(id),
        onDismiss: (id) => handlersRef.current.dismiss(id),
      }),
    [graph, selectedId],
  );

  // Refit when the SET of nodes changes (a lane or version appeared or
  // went away), not on every selection or review change.
  const shapeKey = useMemo(
    () =>
      graph.concepts.map((c) => c.id).join("|") +
      "#" +
      graph.versions.map((v) => v.id).join("|"),
    [graph],
  );
  useEffect(() => {
    const t = window.setTimeout(
      () => fitView({ padding: 0.12, maxZoom: 1.1, duration: 250 }),
      60,
    );
    return () => window.clearTimeout(t);
  }, [shapeKey, fitView]);

  const selected = selectedId
    ? graph.versions.find((v) => v.id === selectedId)
    : undefined;
  const selectedConcept = selected
    ? graph.concepts.find((c) => selected.id.startsWith(c.id + "@"))
    : undefined;
  // A dismissed version may disappear while its card is open.
  useEffect(() => {
    if (selectedId && !selected) setSelectedId(null);
  }, [selectedId, selected]);

  return (
    <div className="relative h-full w-full bg-[#F2F1EF]">
      <ReactFlow
        nodes={layout.nodes}
        edges={layout.edges}
        nodeTypes={nodeTypes}
        edgeTypes={edgeTypes}
        onNodeClick={(_, node) => {
          if (node.type === "version") open(node.id);
        }}
        onPaneClick={() => setSelectedId(null)}
        fitView
        fitViewOptions={{ padding: 0.12, maxZoom: 1.1 }}
        proOptions={{ hideAttribution: true }}
        minZoom={0.25}
        maxZoom={1.6}
        nodesDraggable={false}
        nodesConnectable={false}
        elementsSelectable={false}
        connectionMode={ConnectionMode.Loose}
      >
        <Background color="#E4E3E0" gap={16} />
        <Controls
          showInteractive={false}
          position="bottom-right"
          className="!border-[#D4D4D4] !bg-white"
        />
      </ReactFlow>

      {graph.concepts.length === 0 && (
        <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
          <div className="max-w-xs rounded-lg border border-[#D9D7D2] bg-white/90 px-5 py-4 text-center text-sm text-[#6E6D68]">
            No ideas yet. Describe what you want to build in the chat and the
            agent will suggest ideas for you to confirm.
          </div>
        </div>
      )}

      <Legend />

      {selected && selectedConcept && (
        <VersionCard
          version={selected}
          concept={selectedConcept}
          onClose={() => setSelectedId(null)}
          onOpenParent={(id) => open(id)}
          onConfirm={confirm}
          onDismiss={dismiss}
        />
      )}
    </div>
  );
}

function Legend() {
  const item = (cls: string, label: string) => (
    <span className="flex items-center gap-1.5">
      <span className={`inline-block h-3 w-5 rounded-[3px] ${cls}`} />
      {label}
    </span>
  );
  return (
    <div className="pointer-events-none absolute bottom-3 left-3 flex flex-col gap-1 rounded-md border border-[#D9D7D2] bg-white/90 px-2.5 py-2 text-[10px] text-[#6E6D68]">
      {item("border-2 border-[#B17F74] bg-[#F1E3DE]", "current")}
      {item("border border-[#B17F74] bg-white", "open fork")}
      {item("border border-[#D4D4D4] bg-[#F5F5F4] opacity-70", "superseded")}
      {item("border border-dashed border-[#A8A29E] bg-[#ECEBE8]", "rejected")}
      {item("border-2 border-dotted border-[#B17F74] bg-white", "suggested")}
    </div>
  );
}
