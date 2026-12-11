/**
 * Client for the idea graph endpoints (backend/src/ideas/handler.rs).
 * The browser never sees the OpenRouter key; it only talks to the
 * app's own backend.
 */

import type { IdeaGraph } from "./types";

type ApiResponse<T> = { success: boolean; data: T | null; error: string | null };

export type ChatTurn = { role: "user" | "assistant"; content: string };

/** One NDJSON line from POST /api/ideas/chat. */
export type ChatEvent =
  | { kind: "text"; text: string }
  | { kind: "tool_call"; name: string; args: unknown; error?: string }
  | { kind: "graph"; graph: IdeaGraph }
  | { kind: "error"; message: string }
  | { kind: "done"; model?: string };

async function unwrap<T>(res: Response): Promise<T> {
  if (!res.ok) throw new Error(`request failed (${res.status})`);
  const body = (await res.json()) as ApiResponse<T>;
  if (!body.success || body.data === null)
    throw new Error(body.error ?? "request failed");
  return body.data;
}

export async function fetchGraph(projectId: string): Promise<IdeaGraph> {
  const res = await fetch(
    `/api/ideas/graph?project_id=${encodeURIComponent(projectId)}`,
  );
  return unwrap<IdeaGraph>(res);
}

/** The human's one-click review. `id` may be a version id, a relation id
 *  or `<version id>#rejection`. Resolves to the updated graph. */
export async function reviewItem(
  projectId: string,
  action: "confirm" | "dismiss",
  id: string,
): Promise<IdeaGraph> {
  const res = await fetch("/api/ideas/review", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ project_id: projectId, action, id }),
  });
  return unwrap<IdeaGraph>(res);
}

/** Run one chat turn, calling `onEvent` for every streamed line. */
export async function streamChat(
  projectId: string,
  messages: ChatTurn[],
  onEvent: (e: ChatEvent) => void,
  signal: AbortSignal,
): Promise<void> {
  const res = await fetch("/api/ideas/chat", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ project_id: projectId, messages }),
    signal,
  });
  if (!res.ok || !res.body) throw new Error(`request failed (${res.status})`);
  const reader = res.body.getReader();
  const decoder = new TextDecoder();
  let buf = "";
  const flushLine = (line: string) => {
    if (!line.trim()) return;
    try {
      onEvent(JSON.parse(line) as ChatEvent);
    } catch {
      // A malformed line must not kill the stream.
      console.warn("[ideas] bad stream line", line.slice(0, 120));
    }
  };
  for (;;) {
    const { value, done } = await reader.read();
    if (done) break;
    buf += decoder.decode(value, { stream: true });
    let nl: number;
    while ((nl = buf.indexOf("\n")) >= 0) {
      flushLine(buf.slice(0, nl));
      buf = buf.slice(nl + 1);
    }
  }
  flushLine(buf);
}
