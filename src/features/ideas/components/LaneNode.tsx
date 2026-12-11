import { Handle, Position, type Node, type NodeProps } from "@xyflow/react";
import { LEVEL_STYLE } from "../colors";
import { LANE_HEAD_W, type LaneBandData, type LaneNodeData } from "../layout";

/** Concept header at the left end of its lane. Relation edges between
 *  lanes attach to its left handle. */
export function LaneNode({ data }: NodeProps<Node<LaneNodeData, "lane">>) {
  const level = LEVEL_STYLE[data.concept.level];
  const inactive = data.concept.status !== "active";
  return (
    <div
      className="relative rounded-[5px] border bg-white px-3 py-2"
      style={{
        width: LANE_HEAD_W,
        height: data.height,
        borderColor: level.accent,
        opacity: inactive ? 0.6 : 1,
      }}
    >
      <Handle
        id="rl"
        type="source"
        position={Position.Left}
        className="!pointer-events-none !h-1.5 !w-1.5 !border-0 !bg-transparent"
      />
      <div
        className="mb-1 inline-block rounded-full px-1.5 py-px text-[9px] font-semibold uppercase tracking-wide"
        style={{ backgroundColor: level.tint, color: level.accent }}
      >
        {level.label}
      </div>
      <div className="line-clamp-2 text-[13px] font-semibold leading-tight text-[#222222]">
        {data.concept.title}
      </div>
      {inactive && (
        <div className="mt-0.5 text-[10px] uppercase tracking-wide text-[#8A8276]">
          {data.concept.status}
        </div>
      )}
    </div>
  );
}

/** Soft horizontal band behind a lane, so lanes read as rows. */
export function LaneBand({ data }: NodeProps<Node<LaneBandData, "band">>) {
  return (
    <div
      className="pointer-events-none rounded-[8px] border border-[#E4E3E0] bg-white/45"
      style={{ width: data.width, height: data.height }}
    />
  );
}
