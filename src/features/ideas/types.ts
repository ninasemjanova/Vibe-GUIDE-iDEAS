/**
 * Idea graph types. These mirror the JSON the backend serves (see
 * backend/src/ideas/model.rs): camelCase fields, snake_case enums.
 * Ported from Idea Git's spec sections 6 and 7, simplified.
 */

export type Level =
  | "vision"
  | "business"
  | "user_story"
  | "architecture"
  | "implementation";

export type ConceptStatus = "active" | "parked" | "abandoned" | "merged";
export type VersionKind =
  | "origin"
  | "refinement"
  | "pivot"
  | "fork"
  | "merge"
  | "addendum";
export type VersionStatus = "current" | "superseded" | "rejected" | "open";
export type RelationKind =
  | "derived_from"
  | "relates_to"
  | "constrains"
  | "contradicts";
/** The agent only ever creates `suggested`; the human confirms. */
export type Review = "suggested" | "confirmed";
export type Author = "user" | "agent";

export type Rejection = {
  reason: string;
  date: string;
  review: Review;
};

export type Source = {
  /** Index among the user's messages (0-based). */
  turn: number;
  /** Short verbatim quote from that user message. */
  quote: string;
};

export type Concept = {
  id: string;
  title: string;
  level: Level;
  status: ConceptStatus;
  current: string | null;
};

export type Version = {
  /** `concept@label` */
  id: string;
  parents: string[];
  kind: VersionKind;
  status: VersionStatus;
  statement: string;
  rationale: string;
  rejection?: Rejection;
  source?: Source;
  /** Links to blocks of the architecture diagram. */
  blockIds: string[];
  createdBy: Author;
  createdAt: string;
  review: Review;
};

export type Relation = {
  id: string;
  from: string;
  to: string;
  kind: RelationKind;
  review: Review;
  createdBy: Author;
  createdAt: string;
};

export type IdeaGraph = {
  concepts: Concept[];
  versions: Version[];
  relations: Relation[];
};

export const EMPTY_GRAPH: IdeaGraph = {
  concepts: [],
  versions: [],
  relations: [],
};

/** Suffix that addresses a version's rejection in confirm / dismiss. */
export const REJECTION_SUFFIX = "#rejection";

export function conceptOf(versionId: string): string {
  return versionId.split("@")[0] ?? versionId;
}
