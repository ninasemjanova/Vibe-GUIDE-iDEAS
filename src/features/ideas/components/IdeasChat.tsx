import { useEffect, useRef } from "react";
import { RotateCcw } from "lucide-react";
import { Markdown } from "@/core/components/Markdown";
import { PromptInput } from "@/core/components/PromptInput";
import type { IdeaChatMessage } from "../useIdeaGraph";

/**
 * The ideas panel's own small chat. The agent here edits the idea graph
 * through tool calls; each assistant message lists the calls it made.
 */
export function IdeasChat({
  messages,
  busy,
  error,
  model,
  onSend,
  onCancel,
  onReset,
}: {
  messages: IdeaChatMessage[];
  busy: boolean;
  error: string | null;
  model: string | null;
  onSend: (text: string) => void;
  onCancel: () => void;
  onReset: () => void;
}) {
  const endRef = useRef<HTMLDivElement | null>(null);
  useEffect(() => {
    endRef.current?.scrollIntoView({ block: "end" });
  }, [messages, busy]);

  return (
    <div className="flex h-full min-h-0 flex-col border-t border-[#C9C8C3] bg-[#F2F1EF]">
      <div className="flex h-8 shrink-0 items-center justify-between border-b border-[#DEDCD7] px-3 text-[11px] text-[#6E6D68]">
        <span className="font-medium">
          Idea agent
          {model && (
            <span className="ml-2 font-normal text-[#8A8276]">
              {model.replace("anthropic/", "")}
            </span>
          )}
        </span>
        <button
          type="button"
          title="Start a new idea graph"
          onClick={() => {
            if (
              messages.length === 0 ||
              window.confirm(
                "Start a new idea graph? The current one is kept on the server but will no longer be shown.",
              )
            )
              onReset();
          }}
          className="flex items-center gap-1 rounded px-1.5 py-0.5 hover:bg-black/[0.06]"
        >
          <RotateCcw className="h-3 w-3" strokeWidth={2} />
          New graph
        </button>
      </div>

      <div className="min-h-0 flex-1 space-y-2 overflow-y-auto px-3 py-2">
        {messages.length === 0 && (
          <p className="text-[12px] text-[#8A8276]">
            Tell the agent what you want to build, change your mind, or weigh
            options. It suggests ideas; you confirm or dismiss them in the
            graph.
          </p>
        )}
        {messages.map((m, i) => (
          <Message
            key={m.id}
            m={m}
            pending={busy && i === messages.length - 1}
          />
        ))}
        {error && (
          <p className="rounded border border-[#B17F74]/50 bg-[#F1E3DE] px-2 py-1 text-[12px] text-[#7A4B40]">
            {error}
          </p>
        )}
        <div ref={endRef} />
      </div>

      <PromptInput
        onSubmit={onSend}
        onCancel={onCancel}
        running={busy}
        disabled={busy}
        placeholder="Describe an idea or a change of plan…"
      />
    </div>
  );
}

function Message({ m, pending }: { m: IdeaChatMessage; pending: boolean }) {
  if (m.role === "user") {
    return (
      <div className="flex justify-end">
        <div className="max-w-[85%] whitespace-pre-wrap rounded-lg border border-[#D9D7D2] bg-white px-3 py-1.5 text-[13px] text-[#2E2A25]">
          {m.text}
        </div>
      </div>
    );
  }
  return (
    <div className="space-y-1">
      {m.tools.length > 0 && (
        <div className="flex flex-wrap gap-1">
          {m.tools.map((t, i) => (
            <span
              key={i}
              title={t.error ?? "ok"}
              className={`rounded-full border px-1.5 py-px font-mono text-[10px] ${
                t.error
                  ? "border-[#B17F74]/60 bg-[#F1E3DE] text-[#7A4B40]"
                  : "border-[#D2CABB] bg-[#F0ECE4] text-[#6E6D68]"
              }`}
            >
              {t.name}
              {t.error ? " ✗" : ""}
            </span>
          ))}
        </div>
      )}
      {m.text && (
        <Markdown className="text-[13px] text-[#2E2A25]">{m.text}</Markdown>
      )}
      {pending && !m.text && m.tools.length === 0 && (
        <span className="text-[12px] text-[#8A8276]">Thinking…</span>
      )}
      {m.error && (
        <p className="text-[12px] text-[#7A4B40]">Error: {m.error}</p>
      )}
    </div>
  );
}
