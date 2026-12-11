import { useCallback, useState } from "react";
import { SAMPLE_GRAPH } from "../sampleGraph";
import type { IdeaGraph } from "../types";
import { IdeaGraphView } from "./IdeaGraphView";

/**
 * The ideas panel. Step 3: renders the hard-coded sample graph, with
 * confirm / dismiss applied locally so the visual states can be tried.
 * (The chat box and the backend connection are added in step 4.)
 */
export function IdeaGraphPanel() {
  const [graph, setGraph] = useState<IdeaGraph>(SAMPLE_GRAPH);

  const confirm = useCallback((id: string) => {
    setGraph((g) => ({
      ...g,
      versions: g.versions.map((v) => {
        if (id === `${v.id}#rejection` && v.rejection)
          return { ...v, rejection: { ...v.rejection, review: "confirmed" } };
        if (id !== v.id) return v;
        return {
          ...v,
          review: "confirmed",
          ...(v.rejection
            ? { rejection: { ...v.rejection, review: "confirmed" as const } }
            : {}),
        };
      }),
      relations: g.relations.map((r) =>
        r.id === id ? { ...r, review: "confirmed" } : r,
      ),
    }));
  }, []);

  const dismiss = useCallback((id: string) => {
    setGraph((g) => ({
      ...g,
      versions: g.versions.filter((v) => v.id !== id),
      relations: g.relations.filter((r) => r.id !== id),
    }));
  }, []);

  return (
    <div className="relative h-full">
      <IdeaGraphView graph={graph} onConfirm={confirm} onDismiss={dismiss} />
      <span className="pointer-events-none absolute left-3 top-3 rounded-full border border-[#D9D7D2] bg-white/90 px-2 py-0.5 text-[10px] font-medium uppercase tracking-wide text-[#8A8276]">
        sample graph
      </span>
    </div>
  );
}
