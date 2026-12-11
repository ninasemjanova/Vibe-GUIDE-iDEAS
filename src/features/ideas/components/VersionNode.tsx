import { Handle, Position, type Node, type NodeProps } from "@xyflow/react";
import { Check, X } from "lucide-react";
import { CURRENT_COLOR, LEVEL_STYLE } from "../colors";
import { NODE_H, NODE_W, reviewTarget, type VersionNodeData } from "../layout";
import type { VersionKind, VersionStatus } from "../types";

const KIND_LABEL: Record<VersionKind, string> = {
  origin: "Origin",
  refinement: "Refinement",
  pivot: "Pivot",
  fork: "Fork",
  merge: "Merge",
  addendum: "Addendum",
};

const STATUS_LABEL: Record<VersionStatus, string> = {
  current: "current",
  superseded: "superseded",
  rejected: "rejected",
  open: "open",
};

/** `concept@v2` -> `v2`. */
export function versionLabel(id: string): string {
  return id.split("@")[1] ?? id;
}

/**
 * One version of a concept.
 *
 * Visual states (same vocabulary as the architecture diagram's blocks):
 *  - current: level tint, strong border, teal pill, soft shadow
 *  - open fork: white card, level-coloured thin border
 *  - superseded: muted grey, faded
 *  - rejected: dashed grey, reason on hover
 *  - suggested (not yet confirmed): dotted outline + Confirm / Dismiss
 */
export function VersionNode({
  data,
}: NodeProps<Node<VersionNodeData, "version">>) {
  const { version: v, concept, selected } = data;
  const level = LEVEL_STYLE[concept.level];
  const suggested = v.review === "suggested";
  const target = reviewTarget(v);
  const pendingRejection = !suggested && target?.endsWith("#rejection");

  let surface = "bg-white border";
  let borderColor = level.accent;
  let fade = "";
  switch (v.status) {
    case "current":
      surface = "border-2 shadow-md";
      break;
    case "open":
      surface = "bg-white border";
      break;
    case "superseded":
      surface = "bg-[#F5F5F4] border";
      borderColor = "#D4D4D4";
      fade = "opacity-65";
      break;
    case "rejected":
      surface = "bg-[#ECEBE8] border";
      borderColor = "#A8A29E";
      fade = "opacity-75 saturate-0";
      break;
  }
  const lineStyle = suggested
    ? "border-2 border-dotted"
    : v.status === "rejected"
      ? "border-dashed"
      : "";
  const ring = selected ? "ring-2 ring-[#78716C]/50 shadow-xl" : "";

  return (
    <div
      className={`group/idea relative rounded-[5px] px-3 py-2 transition-all ${surface} ${lineStyle} ${fade} ${ring} cursor-pointer`}
      style={{
        width: NODE_W,
        height: NODE_H,
        borderColor,
        backgroundColor: v.status === "current" ? level.tint : undefined,
      }}
    >
      <Handle
        id="l"
        type="target"
        position={Position.Left}
        className="!pointer-events-none !h-1.5 !w-1.5 !border-0 !bg-transparent"
      />
      <Handle
        id="r"
        type="source"
        position={Position.Right}
        className="!pointer-events-none !h-1.5 !w-1.5 !border-0 !bg-transparent"
      />

      <div className="flex items-center justify-between gap-2">
        <div className="min-w-0 truncate text-[13px] font-semibold leading-tight text-[#222222]">
          {versionLabel(v.id)}
          <span className="ml-1.5 text-[10px] font-medium uppercase tracking-wide text-[#8A8276]">
            {KIND_LABEL[v.kind]}
          </span>
        </div>
        <span
          className="shrink-0 rounded-full px-1.5 py-px text-[9px] font-semibold uppercase tracking-wide"
          style={
            v.status === "current"
              ? { backgroundColor: CURRENT_COLOR, color: "#fff" }
              : { backgroundColor: "#E7E5E1", color: "#6E6D68" }
          }
        >
          {STATUS_LABEL[v.status]}
        </span>
      </div>

      <div className="mt-1 line-clamp-3 break-words text-[11px] leading-snug text-[#555555]">
        {v.statement}
      </div>

      <div className="absolute inset-x-3 bottom-1.5 flex h-5 items-center justify-between">
        {target ? (
          <>
            <span className="text-[10px] font-medium uppercase tracking-wide text-[#8A8276]">
              {pendingRejection ? "rejection suggested" : "suggested"}
            </span>
            <span className="nodrag nopan flex gap-1">
              <button
                type="button"
                title={pendingRejection ? "Confirm rejection" : "Confirm"}
                onClick={(e) => {
                  e.stopPropagation();
                  data.onConfirm?.(target);
                }}
                className="flex h-5 items-center gap-0.5 rounded border border-[#2F7A6F]/50 bg-white px-1.5 text-[10px] font-medium text-[#2F7A6F] transition-colors hover:bg-[#E2F0ED]"
              >
                <Check className="h-3 w-3" strokeWidth={2.5} />
                Confirm
              </button>
              <button
                type="button"
                title={pendingRejection ? "Dismiss rejection" : "Dismiss"}
                onClick={(e) => {
                  e.stopPropagation();
                  data.onDismiss?.(target);
                }}
                className="flex h-5 items-center gap-0.5 rounded border border-[#D4D4D4] bg-white px-1.5 text-[10px] font-medium text-[#6E6D68] transition-colors hover:bg-[#F5F5F4]"
              >
                <X className="h-3 w-3" strokeWidth={2.5} />
                Dismiss
              </button>
            </span>
          </>
        ) : (
          <span className="text-[10px] text-[#A8A29E]">
            {v.source ? `turn ${v.source.turn + 1}` : ""}
          </span>
        )}
      </div>

      {v.status === "rejected" && v.rejection && (
        <div className="pointer-events-none absolute left-1/2 top-full z-20 mt-1.5 hidden w-52 -translate-x-1/2 rounded-md border border-[#D4D4D4] bg-white px-2.5 py-1.5 text-[11px] leading-snug text-[#444444] shadow-md group-hover/idea:block">
          <span className="font-semibold">Rejected: </span>
          {v.rejection.reason}
        </div>
      )}
    </div>
  );
}
