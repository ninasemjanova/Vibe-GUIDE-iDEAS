/**
 * Pure layout for the idea graph: left to right, one horizontal lane per
 * concept, versions as nodes along the lane, edges from parents to
 * children, and labelled relation edges between lanes.
 *
 * Each concept's versions are laid out by their OWN dagre run (rankdir
 * LR), so forks stack vertically inside their lane and merges fan in;
 * the lanes are then stacked top to bottom in concept order. Dagre is
 * used directly here (not shared with the architecture diagram's layout).
 */

import dagre from "@dagrejs/dagre";
import { MarkerType, type Edge, type Node } from "@xyflow/react";
import { EDGE_COLOR, EDGE_MUTED, RELATION_COLOR, RELATION_LABEL } from "./colors";
import {
  conceptOf,
  type Concept,
  type IdeaGraph,
  type Relation,
  type Version,
} from "./types";

export const NODE_W = 232;
export const NODE_H = 112;
export const LANE_HEAD_W = 168;
/** Left margin inside a lane band; relation loops are drawn here. */
export const LANE_PAD_LEFT = 120;
const LANE_PAD_Y = 14;
const LANE_GAP = 22;
const HEAD_GAP = 36;

export type VersionNodeData = {
  version: Version;
  concept: Concept;
  selected: boolean;
  onOpen?: (id: string) => void;
  /** Review actions, given the id the backend should act on. */
  onConfirm?: (id: string) => void;
  onDismiss?: (id: string) => void;
};

export type LaneNodeData = {
  concept: Concept;
  versionCount: number;
  suggestedCount: number;
  height: number;
};

export type LaneBandData = { width: number; height: number };

export type RelationEdgeData = {
  relation: Relation;
  offset: number;
  onConfirm?: (id: string) => void;
  onDismiss?: (id: string) => void;
};

export type IdeaNode =
  | Node<VersionNodeData, "version">
  | Node<LaneNodeData, "lane">
  | Node<LaneBandData, "band">;

export type IdeaLayout = {
  nodes: IdeaNode[];
  edges: Edge[];
  width: number;
  height: number;
};

type Handlers = Pick<VersionNodeData, "onOpen" | "onConfirm" | "onDismiss">;

/** What a click on Confirm / Dismiss should address for a version:
 *  the version itself while it is suggested, else its pending rejection. */
export function reviewTarget(v: Version): string | null {
  if (v.review === "suggested") return v.id;
  if (v.rejection && v.rejection.review === "suggested")
    return `${v.id}#rejection`;
  return null;
}

export function layoutIdeaGraph(
  graph: IdeaGraph,
  selectedId: string | null,
  handlers: Handlers = {},
): IdeaLayout {
  const nodes: IdeaNode[] = [];
  const edges: Edge[] = [];

  // First pass: per-concept dagre, remembering each lane's local layout.
  type Lane = {
    concept: Concept;
    versions: Version[];
    pos: Map<string, { x: number; y: number }>;
    w: number;
    h: number;
  };
  const lanes: Lane[] = graph.concepts.map((concept) => {
    const versions = graph.versions.filter(
      (v) => conceptOf(v.id) === concept.id,
    );
    const g = new dagre.graphlib.Graph();
    g.setGraph({
      rankdir: "LR",
      nodesep: 18,
      ranksep: 56,
      marginx: 0,
      marginy: 0,
    });
    g.setDefaultEdgeLabel(() => ({}));
    for (const v of versions) g.setNode(v.id, { width: NODE_W, height: NODE_H });
    for (const v of versions)
      for (const p of v.parents)
        if (g.hasNode(p)) g.setEdge(p, v.id);
    dagre.layout(g);
    const pos = new Map<string, { x: number; y: number }>();
    for (const v of versions) {
      const n = g.node(v.id);
      pos.set(v.id, { x: n.x - NODE_W / 2, y: n.y - NODE_H / 2 });
    }
    const dims = g.graph();
    return {
      concept,
      versions,
      pos,
      w: versions.length ? (dims.width ?? NODE_W) : NODE_W,
      h: versions.length ? (dims.height ?? NODE_H) : NODE_H,
    };
  });

  const bandW =
    LANE_PAD_LEFT +
    LANE_HEAD_W +
    HEAD_GAP +
    Math.max(NODE_W, ...lanes.map((l) => l.w)) +
    LANE_PAD_LEFT / 2;

  // Second pass: stack lanes, emit nodes + parent edges.
  let y = 0;
  const headId = (c: string) => `lane:${c}`;
  for (const lane of lanes) {
    const laneH = lane.h + LANE_PAD_Y * 2;
    nodes.push({
      id: `band:${lane.concept.id}`,
      type: "band",
      position: { x: 0, y },
      data: { width: bandW, height: laneH },
      draggable: false,
      selectable: false,
      zIndex: -1,
    });
    nodes.push({
      id: headId(lane.concept.id),
      type: "lane",
      position: { x: LANE_PAD_LEFT, y: y + laneH / 2 - 36 },
      data: {
        concept: lane.concept,
        versionCount: lane.versions.length,
        suggestedCount: lane.versions.filter((v) => v.review === "suggested")
          .length,
        height: 72,
      },
      draggable: false,
      selectable: false,
    });
    const x0 = LANE_PAD_LEFT + LANE_HEAD_W + HEAD_GAP;
    for (const v of lane.versions) {
      const p = lane.pos.get(v.id)!;
      nodes.push({
        id: v.id,
        type: "version",
        position: { x: x0 + p.x, y: y + LANE_PAD_Y + p.y },
        data: {
          version: v,
          concept: lane.concept,
          selected: v.id === selectedId,
          ...handlers,
        },
        draggable: false,
      });
      for (const parent of v.parents) {
        if (!lane.pos.has(parent)) continue;
        const rejected = v.status === "rejected";
        const suggested = v.review === "suggested";
        const color = rejected ? EDGE_MUTED : EDGE_COLOR;
        edges.push({
          id: `e:${parent}->${v.id}`,
          source: parent,
          sourceHandle: "r",
          target: v.id,
          targetHandle: "l",
          type: "smoothstep",
          markerEnd: { type: MarkerType.ArrowClosed, color },
          style: {
            stroke: color,
            strokeWidth: 1.5,
            strokeDasharray: rejected ? "6 5" : suggested ? "2 4" : undefined,
          },
        });
      }
    }
    y += laneH + LANE_GAP;
  }

  // Relations connect the lane headers, looping out on the left margin;
  // each gets its own offset so parallel loops do not coincide.
  const laneOf = new Map(lanes.map((l, i) => [l.concept.id, i]));
  graph.relations.forEach((r, i) => {
    if (!laneOf.has(r.from) || !laneOf.has(r.to)) return;
    const color = RELATION_COLOR[r.kind];
    const data: RelationEdgeData = {
      relation: r,
      offset: 18 + (i % 4) * 14,
      ...(handlers.onConfirm ? { onConfirm: handlers.onConfirm } : {}),
      ...(handlers.onDismiss ? { onDismiss: handlers.onDismiss } : {}),
    };
    edges.push({
      id: `rel:${r.id}`,
      source: headId(r.from),
      sourceHandle: "rl",
      target: headId(r.to),
      targetHandle: "rl",
      type: "relation",
      label: RELATION_LABEL[r.kind],
      markerEnd: { type: MarkerType.ArrowClosed, color },
      style: {
        stroke: color,
        strokeWidth: 1.75,
        strokeDasharray: r.review === "suggested" ? "2 4" : undefined,
      },
      data,
    });
  });

  return { nodes, edges, width: bandW, height: Math.max(0, y - LANE_GAP) };
}
