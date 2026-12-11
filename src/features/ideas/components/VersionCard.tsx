import { Check, X } from "lucide-react";
import { CURRENT_COLOR, LEVEL_STYLE } from "../colors";
import { reviewTarget } from "../layout";
import type { Concept, Version } from "../types";
import { versionLabel } from "./VersionNode";

/**
 * Side card for the version the user clicked: statement, rationale, the
 * user's own words (source quote), parents, and linked diagram blocks.
 */
export function VersionCard({
  version: v,
  concept,
  onClose,
  onOpenParent,
  onConfirm,
  onDismiss,
}: {
  version: Version;
  concept: Concept;
  onClose: () => void;
  onOpenParent: (id: string) => void;
  onConfirm: (id: string) => void;
  onDismiss: (id: string) => void;
}) {
  const level = LEVEL_STYLE[concept.level];
  const target = reviewTarget(v);
  return (
    <aside className="absolute bottom-3 right-3 top-3 z-10 flex w-[320px] flex-col overflow-hidden rounded-lg border border-[#D4D4D4] bg-white text-[#2B2B29] shadow-lg">
      <header
        className="flex items-start justify-between gap-2 border-b border-[#E4E3E0] px-3 py-2.5"
        style={{ backgroundColor: level.tint }}
      >
        <div className="min-w-0">
          <div className="text-[10px] font-semibold uppercase tracking-wide text-[#8A8276]">
            {level.label} · {concept.title}
          </div>
          <div className="mt-0.5 flex items-center gap-1.5 text-sm font-semibold">
            {versionLabel(v.id)}
            <span className="text-[11px] font-medium uppercase tracking-wide text-[#6E6D68]">
              {v.kind}
            </span>
            <span
              className="rounded-full px-1.5 py-px text-[9px] font-semibold uppercase tracking-wide"
              style={
                v.status === "current"
                  ? { backgroundColor: CURRENT_COLOR, color: "#fff" }
                  : { backgroundColor: "#E7E5E1", color: "#6E6D68" }
              }
            >
              {v.status}
            </span>
          </div>
        </div>
        <button
          type="button"
          onClick={onClose}
          title="Close"
          className="flex h-6 w-6 shrink-0 items-center justify-center rounded text-[#6E6D68] hover:bg-black/[0.06]"
        >
          <X className="h-4 w-4" />
        </button>
      </header>

      <div className="min-h-0 flex-1 space-y-3 overflow-y-auto px-3 py-3 text-[12px] leading-relaxed">
        <Section title="Statement">{v.statement}</Section>
        {v.rationale && <Section title="Rationale">{v.rationale}</Section>}

        {v.rejection && (
          <Section title="Rejected">
            {v.rejection.reason}
            <div className="mt-0.5 text-[10px] text-[#8A8276]">
              {v.rejection.date}
              {v.rejection.review === "suggested" && " · rejection suggested"}
            </div>
          </Section>
        )}

        <Section title="In the user's words">
          {v.source ? (
            <>
              <blockquote className="border-l-2 border-[#D2CABB] pl-2 italic text-[#555555]">
                {v.source.quote}
              </blockquote>
              <div className="mt-0.5 text-[10px] text-[#8A8276]">
                message {v.source.turn + 1}
              </div>
            </>
          ) : (
            <span className="text-[#8A8276]">No source recorded.</span>
          )}
        </Section>

        <Section title="Parents">
          {v.parents.length === 0 ? (
            <span className="text-[#8A8276]">None (origin)</span>
          ) : (
            <div className="flex flex-wrap gap-1">
              {v.parents.map((p) => (
                <button
                  key={p}
                  type="button"
                  onClick={() => onOpenParent(p)}
                  className="rounded border border-[#D4D4D4] bg-[#F5F5F4] px-1.5 py-0.5 text-[11px] hover:bg-[#EBEAE6]"
                >
                  {p}
                </button>
              ))}
            </div>
          )}
        </Section>

        <Section title="Linked blocks">
          {v.blockIds.length === 0 ? (
            <span className="text-[#8A8276]">None yet</span>
          ) : (
            <div className="flex flex-wrap gap-1">
              {v.blockIds.map((b) => (
                <span
                  key={b}
                  className="rounded border border-[#D2CABB] bg-[#F0ECE4] px-1.5 py-0.5 text-[11px]"
                >
                  {b}
                </span>
              ))}
            </div>
          )}
        </Section>

        <div className="text-[10px] text-[#8A8276]">
          {v.review === "confirmed" ? "Confirmed" : "Suggested"} · created by{" "}
          {v.createdBy} · {v.createdAt}
        </div>
      </div>

      {target && (
        <footer className="flex gap-2 border-t border-[#E4E3E0] bg-[#F7F6F4] px-3 py-2">
          <button
            type="button"
            onClick={() => onConfirm(target)}
            className="flex h-7 flex-1 items-center justify-center gap-1 rounded border border-[#2F7A6F]/50 bg-white text-[12px] font-medium text-[#2F7A6F] hover:bg-[#E2F0ED]"
          >
            <Check className="h-3.5 w-3.5" strokeWidth={2.5} />
            {target.endsWith("#rejection") ? "Confirm rejection" : "Confirm"}
          </button>
          <button
            type="button"
            onClick={() => onDismiss(target)}
            className="flex h-7 flex-1 items-center justify-center gap-1 rounded border border-[#D4D4D4] bg-white text-[12px] font-medium text-[#6E6D68] hover:bg-[#F5F5F4]"
          >
            <X className="h-3.5 w-3.5" strokeWidth={2.5} />
            Dismiss
          </button>
        </footer>
      )}
    </aside>
  );
}

function Section({
  title,
  children,
}: {
  title: string;
  children: React.ReactNode;
}) {
  return (
    <section>
      <div className="mb-0.5 text-[10px] font-semibold uppercase tracking-wide text-[#8A8276]">
        {title}
      </div>
      <div>{children}</div>
    </section>
  );
}
