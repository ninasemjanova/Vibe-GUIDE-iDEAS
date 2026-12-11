# features/ideas/

A mock "Idea Graph" for the thesis on how ideas develop and change during
AI-assisted coding. A second view next to the architecture diagram shows
**ideas and how they evolve**, in the same visual language. The user
changes the graph by chatting with an agent that edits it **through tool
calls**; everything the agent creates is only a *suggestion* until the
user confirms it with one click.

This is a research prototype: it favours something that works end to end
over completeness. Concepts are ported from the Idea Git spec
(`../HandsOnOct22-main/docs/spec.md`, sections 6, 7, 9.3 to 9.4 and 13).
Nothing from the Kotlin code is used.

## How to run

```bash
# 1. Put your key in backend/.env (gitignored). Nothing else is required.
echo 'OPENROUTER_API_KEY=sk-or-...' >> backend/.env

# 2. Backend and frontend, as usual
cd backend && cargo run --bin claude-ui-app     # :8080
bun install && bun run dev                      # :1420

# 3. Open http://localhost:1420/?mode=tool and click the "Ideas" tab
#    next to "Diagram Block".
```

The `?mode=tool` parameter is the study-mode switch the app already
requires. After editing any Rust file, rebuild and restart the backend and
reload the page (see the gotchas in `CLAUDE.md`).

Try the demo scenario, one message at a time:

1. "I want to build a todo app that syncs between devices."
2. "Actually, let's make it offline-first and sync later."
3. "We could use Firebase or a custom server for sync."
4. "Let's drop Firebase, it's too locked in."

Expected result: a vision concept with an origin and a pivot; a new
architecture concept with a neutral origin and two sibling forks, linked
`derived_from` the first; the Firebase fork rejected with the reason; the
custom server current. Everything starts dotted (suggested) until you
click Confirm.

### Environment variables

| Variable                    | Required | Default                       | Meaning |
| --------------------------- | -------- | ----------------------------- | ------- |
| `OPENROUTER_API_KEY`        | yes      | none                          | OpenRouter key. Stays on the backend; never sent to the browser or the `claude` CLI subprocesses. |
| `OPENROUTER_MODEL`          | no       | `anthropic/claude-haiku-5.5`  | The **simple** model: plain additions, small one-shot calls. |
| `OPENROUTER_MODEL_COMPLEX`  | no       | `anthropic/claude-sonnet-5.5` for the idea agent, `anthropic/claude-sonnet-4.6` for the diagram | The **complex** model: structural moves, multi-turn tool use. |
| `APP_DB_PATH`               | no       | `~/.claude-ui-app/app.db`     | The existing SQLite file; the graph table lives in it. |

Model ids come from <https://openrouter.ai/models>. Both defaults were
checked against the OpenRouter models list and a live call.

**Do not set `OPENROUTER_MODEL_COMPLEX` to a `claude-sonnet-5.5` model if
you also use the diagram on OpenRouter.** The diagram loop forces tool use
(`tool_choice: any`), which OpenRouter rejects for that model. The idea
agent is fine with it because it uses `tool_choice: auto`.

### One key for the whole app

`backend/src/core/anthropic.rs` picks the provider for the **diagram**
calls: with `ANTHROPIC_API_KEY` set, nothing changes (Anthropic wins if
both are set); with only `OPENROUTER_API_KEY` set, the same requests go to
OpenRouter's Anthropic-compatible `/api/v1/messages`. The Claude Code chat
still uses the `claude` CLI and its own login. Heads up: if your shell
exports `ANTHROPIC_API_KEY`, unset it for the backend to get the
single-key mode.

### Model routing

The idea agent starts every message on the simple model and uses the
complex one when the message looks structural: it contains a cue such as
"actually", "instead", "drop", "switch", "merge", " or ", "decide", is
longer than 280 characters once a graph exists, or names two or more
existing concepts. If a tool call fails on the simple model (for example an
invariant violation), the rest of that turn is handed to the complex model.
The cue list is `COMPLEX_CUES` in `backend/src/ideas/openrouter.rs`. In the
demo, message 1 runs on Haiku and messages 2 to 4 on Sonnet. The model used
is shown in the chat header.

For the diagram on OpenRouter: structure/focus (`/api/diagram`) and
`/api/diagram-search` use the complex tier; block-refresh, function-detail
and connection-detail use the simple tier.

## Where things are

```
backend/src/ideas/
  model.rs        types, review state, validate(), confirm / dismiss
  tools.rs        the 8 tool specs + executors (pure: graph in, graph out)
  similarity.rs   text similarity for find_similar_concepts
  store.rs        SQLite persistence (one JSON document per project)
  openrouter.rs   system prompt, model routing, chat-completions call
  handler.rs      /api/ideas/* endpoints and the tool-calling loop

src/features/ideas/
  types.ts, api.ts, useIdeaGraph.ts     contract, HTTP client, state hook
  layout.ts                             dagre lanes (pure)
  colors.ts                             palette copied from the diagram
  components/                           graph view, nodes, edge, side card, chat
  sampleGraph.ts                        hard-coded demo graph (visual fixture,
                                        not used at runtime)
```

Dependency rule (see `ARCHITECTURE.md`): this feature imports from
`@/core/*` only. It must not import from `@/features/diagram`; the few
colours and the layout idea it shares with the diagram are **copied**.
`@xyflow/react` and `@dagrejs/dagre` are used directly. The one change
outside the feature is the tab pair in `AppShell.tsx`; both views stay
mounted and the inactive one is hidden with `opacity-0` + `inert` (not
`invisible`, which React Flow nodes override).

## HTTP API

| Endpoint                         | Purpose |
| -------------------------------- | ------- |
| `POST /api/ideas/chat`           | `{project_id, messages:[{role,content}]}`; runs the tool loop (max 8 rounds), streams NDJSON |
| `GET  /api/ideas/graph?project_id=` | Current graph (page reload) |
| `POST /api/ideas/review`         | `{project_id, action: "confirm"\|"dismiss", id}`: the human's review |

`/api/ideas/chat` streams one JSON object per line, like `/api/diagram`:

```
{kind:"text", text}
{kind:"tool_call", name, args, error?}
{kind:"graph", graph}          after every change that was committed
{kind:"error", message}
{kind:"done", model}
```

`id` for review is a version id (`todo-app@v2`), a relation id
(`sync-backend:derived_from:todo-app`) or `<version id>#rejection`.
Graphs are scoped to the guest cookie plus the client's `project_id`
(a random id kept in `localStorage`, so a reload keeps the graph; "New
graph" starts another). Chat turns are rate limited by the existing
per-cookie limiter.

## Agent tools

All run on the server. Each returns the updated slice of the graph (the
concept, its versions, its relations) or a clear error the model can act
on. Every change runs through `validate()` first; a violation discards the
change and comes back as a tool error.

| Tool | Does |
| ---- | ---- |
| `get_graph` | Whole graph, or one concept's slice |
| `find_similar_concepts` | Text similarity of an idea against existing concepts. The prompt requires calling it before `create_concept` |
| `create_concept` | New concept plus its `origin` version (suggested). Warns about similar existing concepts |
| `add_version` | `refinement`, `pivot`, `fork` or `merge` with parent ids (parent defaults to current). Refinement/pivot/merge take over as current; a fork stays `open` |
| `reject_version` | Marks a version rejected; reason required. The current version cannot be rejected |
| `set_current_version` | Makes a version current; the previous one becomes superseded |
| `relate_concepts` | `derived_from`, `relates_to`, `constrains` or `contradicts` between concepts |
| `link_version_to_blocks` | Attaches architecture-diagram block ids to a version |

`create_concept` and `add_version` require `quote`, and the server checks
that it is a verbatim substring (whitespace and case normalised) of the
**user's** message at that turn. The model cannot invent a quote or credit
an idea to an assistant turn: the human gets the credit, as in Idea Git.

The system prompt teaches the vocabulary of moves (propose, refine,
challenge, decide, reject, question), says to look for an existing concept
before creating one, and tells the model to make the origin of a concept
with competing options a neutral question, with each option a sibling fork.

## Invariants

One function, `validate(graph, previous)` in `model.rs`, run after every
agent change and every review action:

1. An active concept has exactly one current version (and its `current`
   pointer matches).
2. A rejected version has a non-empty rejection reason.
3. Version parents never form a cycle.
4. Confirmed versions are never edited or removed. A change creates a new
   version. Status, rejection and block links count as metadata and may
   change; statement, rationale, parents, kind, source and timestamps may
   not.

It also rejects dangling parents and relation endpoints, duplicate ids,
and an empty statement. Unit tests cover each rule
(`cargo test --bin claude-ui-app ideas`).

## How it maps to Idea Git

| Here | Idea Git spec | Notes |
| ---- | ------------- | ----- |
| Concept (`id` slug, `title`, `level`, `status`, `current`) | 6, 7.1 Concept | Same levels and statuses. No owners or aliases |
| Version (`concept@label`, `parents`, `kind`, `status`, `statement`, `rationale`) | 6, 7.1 Version | Same kinds. `addendum` exists in the model but no tool creates it |
| Rejected fork (`status: rejected` + `rejection`) | 6 Rejected fork | Kept, never deleted, with reason and date |
| `source {turn, quote}` | 6 Anchor | Chat turn index plus a verbatim quote, checked against the user's message |
| `review: suggested \| confirmed` | 7.1 contribution states, 10, 13 | On every version and relation. The rejection has its own review state |
| Relations `derived_from`, `relates_to`, `constrains`, `contradicts` | 7.2 | `contradicts` is concept-level here, version-level in the spec |
| `blockIds` | 11 Code and artifact linkage | Links to diagram blocks instead of code anchors |
| `validate()` | 7.4 invariants 4 to 6 | Plus review-state handling; anchors checked at creation time |
| `find_similar_concepts` | 9.4 Matching | Set-cosine on words instead of embeddings + LLM choice. The LLM makes the final choice in the loop |
| System prompt moves | 9.3 Moves | propose, refine, challenge, decide, reject, question |
| Agent suggests, human confirms | 13 | The agent has no tool that writes a confirmed item |
| Confirm / Dismiss in the UI | 10 Triage | One click. A dismissed suggested version is removed and the lifecycle repaired (the parent becomes current again) |

## Known limitations

- **`set_current_version` applies immediately.** Only versions and
  rejections carry a review state, so the agent's choice of a current
  version is not itself something the user confirms. It is visible in the
  chat as a tool call and as the teal "current" pill.
- **Agent rejections of confirmed versions** are applied but flagged
  "rejection suggested", with their own Confirm / Dismiss.
- **Matching is lexical.** `find_similar_concepts` misses paraphrases with
  no shared words. The model's own judgement covers part of that.
- **Quote check is per message.** A quote must come from one user message;
  quotes spanning two messages are refused.
- **The relation loops** between lanes avoid each other only through a
  small per-edge offset; many relations between distant lanes can overlap.
- **Non-streaming rounds.** Each model round is a single call, so text
  arrives per round rather than token by token.
- **No dependence on the uploaded project.** The graph is scoped to a
  browser-local id, not to the uploaded files; a new upload keeps the
  same graph.
- **Prompt-dependent structure.** Whether the model builds sibling forks
  or a chain is steered by the prompt, not enforced by the invariants. It
  took three prompt revisions to get the demo right; other phrasings can
  still produce odd lineage.
- **Single user per cookie, no authentication** beyond the guest cookie;
  the graph of a project is not shared between people.
- **Idea Git Markdown is not read or written.** The graph lives only in
  SQLite.

## Next steps (out of scope for now)

- **Capture ideas automatically** from the existing diagram events: the
  intent survey, option cards and the interaction tracker, so ideas appear
  without chatting with the idea agent.
- **Export to Idea Git's `.ideagit/` Markdown format** (concept files,
  versions, relations with anchors) so the graph can be reviewed in a repo.
- **Timeline replay** of how the graph evolved, using the stored turn
  indices and creation times.
- Smaller ones: review state for `set_current_version`, embeddings for
  matching, an `addendum` tool for correcting confirmed versions, and
  linking versions to diagram blocks from the diagram side.
