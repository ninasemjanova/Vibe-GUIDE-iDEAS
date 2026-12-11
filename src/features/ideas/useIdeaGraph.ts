import { useCallback, useEffect, useRef, useState } from "react";
import { logEvent } from "@/core/interactionLog";
import {
  fetchGraph,
  reviewItem,
  streamChat,
  type ChatEvent,
  type ChatTurn,
} from "./api";
import { EMPTY_GRAPH, type IdeaGraph } from "./types";

export type ToolNote = { name: string; error?: string };

export type IdeaChatMessage = {
  id: string;
  role: "user" | "assistant";
  text: string;
  /** Tool calls the agent made while producing this message. */
  tools: ToolNote[];
  error?: string;
};

const PROJECT_KEY = "ideas-project-id";
const CHAT_KEY_PREFIX = "ideas-chat:";
const MAX_STORED = 100;

/** Browser storage can be blocked (private mode); never let it throw. */
function storageGet(key: string): string | null {
  try {
    return window.localStorage.getItem(key);
  } catch {
    return null;
  }
}
function storageSet(key: string, value: string) {
  try {
    window.localStorage.setItem(key, value);
  } catch {
    /* ignore */
  }
}

const newId = () =>
  typeof crypto !== "undefined" && "randomUUID" in crypto
    ? crypto.randomUUID()
    : `p${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`;

function loadProjectId(): string {
  const existing = storageGet(PROJECT_KEY);
  if (existing) return existing;
  const fresh = newId();
  storageSet(PROJECT_KEY, fresh);
  return fresh;
}

function loadMessages(projectId: string): IdeaChatMessage[] {
  const raw = storageGet(CHAT_KEY_PREFIX + projectId);
  if (!raw) return [];
  try {
    const parsed = JSON.parse(raw) as IdeaChatMessage[];
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

/**
 * State for the ideas panel: the graph (source of truth is the backend),
 * the chat transcript, and the actions. The graph is only ever replaced
 * by what the server sends back, so the client cannot drift from the
 * validated state.
 *
 * The project id is a random id kept in localStorage: graphs are scoped
 * to it (and to the guest cookie) on the server. The transcript is kept
 * too, because the agent verifies quotes against the user's earlier
 * messages by their position (`turn`); losing it would shift the turn
 * numbering.
 */
export function useIdeaGraph() {
  const [projectId, setProjectId] = useState(loadProjectId);
  const [graph, setGraph] = useState<IdeaGraph>(EMPTY_GRAPH);
  const [messages, setMessages] = useState<IdeaChatMessage[]>(() =>
    loadMessages(projectId),
  );
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [model, setModel] = useState<string | null>(null);
  const abortRef = useRef<AbortController | null>(null);
  const messagesRef = useRef(messages);
  messagesRef.current = messages;

  // Load the saved graph for this project (page reload, project switch).
  useEffect(() => {
    let live = true;
    setError(null);
    fetchGraph(projectId)
      .then((g) => live && setGraph(g))
      .catch((e: Error) => live && setError(`Could not load ideas: ${e.message}`));
    return () => {
      live = false;
    };
  }, [projectId]);

  // Persist the transcript, but not on every streamed chunk.
  useEffect(() => {
    if (busy) return;
    storageSet(
      CHAT_KEY_PREFIX + projectId,
      JSON.stringify(messages.slice(-MAX_STORED)),
    );
  }, [messages, busy, projectId]);

  const send = useCallback(
    async (text: string) => {
      if (busy) return;
      const userMsg: IdeaChatMessage = {
        id: newId(),
        role: "user",
        text,
        tools: [],
      };
      const replyId = newId();
      const history: ChatTurn[] = [...messagesRef.current, userMsg].map((m) => ({
        role: m.role,
        // An assistant turn that only changed the graph has no text; the
        // API wants non-empty content.
        content: m.text || "(updated the idea graph)",
      }));
      setMessages((ms) => [
        ...ms,
        userMsg,
        { id: replyId, role: "assistant", text: "", tools: [] },
      ]);
      setBusy(true);
      setError(null);
      logEvent("ideas-chat-send", { length: text.length });

      const patch = (f: (m: IdeaChatMessage) => IdeaChatMessage) =>
        setMessages((ms) => ms.map((m) => (m.id === replyId ? f(m) : m)));
      const onEvent = (e: ChatEvent) => {
        switch (e.kind) {
          case "text":
            patch((m) => ({
              ...m,
              text: m.text ? `${m.text}\n\n${e.text}` : e.text,
            }));
            break;
          case "tool_call":
            logEvent(
              "ideas-agent-tool",
              { name: e.name, ok: !e.error },
              "agent",
            );
            patch((m) => ({
              ...m,
              tools: [
                ...m.tools,
                e.error ? { name: e.name, error: e.error } : { name: e.name },
              ],
            }));
            break;
          case "graph":
            setGraph(e.graph);
            break;
          case "error":
            patch((m) => ({ ...m, error: e.message }));
            break;
          case "done":
            if (e.model) setModel(e.model);
            break;
        }
      };

      const ctrl = new AbortController();
      abortRef.current = ctrl;
      try {
        await streamChat(projectId, history, onEvent, ctrl.signal);
      } catch (err) {
        if (!ctrl.signal.aborted) {
          patch((m) => ({
            ...m,
            error: err instanceof Error ? err.message : String(err),
          }));
        }
      } finally {
        abortRef.current = null;
        setBusy(false);
        // The stream may have been cut mid-turn; re-sync from the server.
        fetchGraph(projectId).then(setGraph).catch(() => {});
      }
    },
    [busy, projectId],
  );

  const cancel = useCallback(() => abortRef.current?.abort(), []);

  const review = useCallback(
    async (action: "confirm" | "dismiss", id: string) => {
      setError(null);
      try {
        setGraph(await reviewItem(projectId, action, id));
      } catch (e) {
        setError(e instanceof Error ? e.message : String(e));
      }
    },
    [projectId],
  );

  const confirm = useCallback((id: string) => void review("confirm", id), [review]);
  const dismiss = useCallback((id: string) => void review("dismiss", id), [review]);

  /** Start a fresh graph and transcript (the old one stays on the server). */
  const reset = useCallback(() => {
    abortRef.current?.abort();
    const fresh = newId();
    storageSet(PROJECT_KEY, fresh);
    setMessages([]);
    setGraph(EMPTY_GRAPH);
    setModel(null);
    setProjectId(fresh);
  }, []);

  return {
    graph,
    messages,
    busy,
    error,
    model,
    send,
    cancel,
    confirm,
    dismiss,
    reset,
  };
}
