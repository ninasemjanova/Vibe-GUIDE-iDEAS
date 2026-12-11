import type { Level, RelationKind } from "./types";

/**
 * Colours for the idea graph. The level tints and accents are COPIED from
 * the architecture diagram's category palette (diagram/util/blockCategory.ts)
 * so both panels read as one family. They are duplicated on purpose: this
 * feature must not import from features/diagram.
 */
export const LEVEL_STYLE: Record<
  Level,
  { label: string; tint: string; accent: string }
> = {
  vision: { label: "Vision", tint: "#F1E3DE", accent: "#B17F74" },
  business: { label: "Business", tint: "#E9DFE5", accent: "#90798A" },
  user_story: { label: "User story", tint: "#EAE4DB", accent: "#978B77" },
  architecture: { label: "Architecture", tint: "#DDE4E8", accent: "#67808C" },
  implementation: {
    label: "Implementation",
    tint: "#E4E8DB",
    accent: "#7F8A61",
  },
};

/** The diagram's teal (search order badge), used for "current". */
export const CURRENT_COLOR = "#2F7A6F";
/** Edge greys, as in the diagram's arrows. */
export const EDGE_COLOR = "#666666";
export const EDGE_MUTED = "#A8A29E";

export const RELATION_LABEL: Record<RelationKind, string> = {
  derived_from: "derived from",
  relates_to: "relates to",
  constrains: "constrains",
  contradicts: "contradicts",
};

export const RELATION_COLOR: Record<RelationKind, string> = {
  derived_from: "#78716C",
  relates_to: "#A8A29E",
  constrains: "#67808C",
  contradicts: "#B17F74",
};
