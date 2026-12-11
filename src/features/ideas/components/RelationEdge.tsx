import {
  BaseEdge,
  EdgeLabelRenderer,
  getSmoothStepPath,
  type Edge,
  type EdgeProps,
} from "@xyflow/react";
import { Check, X } from "lucide-react";
import type { RelationEdgeData } from "../layout";

/**
 * Labelled relation between two lanes. Both ends attach to the lane
 * headers' LEFT handles, so the smoothstep path loops out into the left
 * margin; `data.offset` separates parallel loops. A suggested relation
 * is dotted and carries Confirm / Dismiss in its label pill.
 */
export function RelationEdge({
  id,
  sourceX,
  sourceY,
  targetX,
  targetY,
  sourcePosition,
  targetPosition,
  markerEnd,
  style,
  label,
  data,
}: EdgeProps<Edge<RelationEdgeData, "relation">>) {
  const [path, lx, ly] = getSmoothStepPath({
    sourceX,
    sourceY,
    sourcePosition,
    targetX,
    targetY,
    targetPosition,
    borderRadius: 10,
    offset: data?.offset ?? 20,
  });
  const suggested = data?.relation.review === "suggested";
  const color = (style?.stroke as string | undefined) ?? "#78716C";
  return (
    <>
      <BaseEdge id={id} path={path} markerEnd={markerEnd} style={style} />
      <EdgeLabelRenderer>
        <div
          className="nodrag nopan pointer-events-auto absolute flex items-center gap-1 rounded-md border bg-white px-2 py-0.5 text-[11px] font-medium text-[#444444] shadow-sm"
          style={{
            transform: `translate(-50%, -50%) translate(${lx}px, ${ly}px)`,
            borderColor: color,
            borderStyle: suggested ? "dotted" : "solid",
          }}
        >
          {typeof label === "string" ? label : ""}
          {suggested && data && (
            <>
              <button
                type="button"
                title="Confirm relation"
                onClick={() => data.onConfirm?.(data.relation.id)}
                className="flex h-4 w-4 items-center justify-center rounded text-[#2F7A6F] hover:bg-[#E2F0ED]"
              >
                <Check className="h-3 w-3" strokeWidth={2.5} />
              </button>
              <button
                type="button"
                title="Dismiss relation"
                onClick={() => data.onDismiss?.(data.relation.id)}
                className="flex h-4 w-4 items-center justify-center rounded text-[#6E6D68] hover:bg-[#F5F5F4]"
              >
                <X className="h-3 w-3" strokeWidth={2.5} />
              </button>
            </>
          )}
        </div>
      </EdgeLabelRenderer>
    </>
  );
}
