import { useIdeaGraph } from "../useIdeaGraph";
import { IdeaGraphView } from "./IdeaGraphView";
import { IdeasChat } from "./IdeasChat";

/**
 * The ideas panel: the idea graph on top, the agent chat below. The
 * graph is whatever the backend last validated; the chat is how the
 * user changes it, and Confirm / Dismiss on the graph are the human's
 * review of what the agent suggested.
 */
export function IdeaGraphPanel() {
  const ideas = useIdeaGraph();
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="relative min-h-0 flex-1">
        <IdeaGraphView
          graph={ideas.graph}
          onConfirm={ideas.confirm}
          onDismiss={ideas.dismiss}
        />
      </div>
      <div className="h-[34%] min-h-[190px] shrink-0">
        <IdeasChat
          messages={ideas.messages}
          busy={ideas.busy}
          error={ideas.error}
          model={ideas.model}
          onSend={(t) => void ideas.send(t)}
          onCancel={ideas.cancel}
          onReset={ideas.reset}
        />
      </div>
    </div>
  );
}
