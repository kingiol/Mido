# Architecture

This document explains the v1 package boundaries, ownership model, and runtime responsibilities.

The Rust workspace under `crates/` is the canonical implementation for the protocol, agent runtime, stores, provider adapters, MCP, evaluator, toolkit, skills, and HTTP transport. TypeScript remains at browser, React, AG-UI, and browser-MCP boundaries.

## Design goals

- Keep the agent loop in one place: the server.
- Let clients expose local capabilities without moving agent state to the client.
- Keep the internal protocol independent from any single frontend protocol or model provider.
- Make native clients possible with JSON Schema and conformance tests before shipping full native SDKs.

## Non-goals

- Running a full agent loop on iOS, Android, or desktop clients.
- Using MCP as the primary app client transport.
- Binding the runtime to one provider SDK or one web framework.

## Package layout

```mermaid
flowchart LR
  A["@mido-agent/protocol-core"] --> B["@mido-agent/protocol-agui"]
  A --> C["mido-server"]
  A --> D["@mido-agent/client-core"]
  A --> E["@mido-agent/client-web"]
  A --> G["MidoClient (Swift Package)"]
  D --> E
```

## Responsibility split

### `@mido-agent/protocol-core`

- Defines `CoreEvent`, `RunStartRequest`, `RunResumeRequest`, `RunCheckpoint`, and tool envelopes.
- Exports runtime validators and JSON Schema documents.
- Acts as the single source of truth for all SDKs.

### `@mido-agent/protocol-agui`

- Maps `CoreEvent` into AG-UI-shaped events.
- Maps AG-UI events back into `CoreEvent`.
- Uses a custom namespace for capabilities that do not map cleanly.

### `mido-server`

- Owns the only agent loop.
- Calls the model adapter.
- Executes `server` tools inline.
- Suspends on `client_auto` and `client_interactive` tools.
- Merges run-scoped client tool definitions from `RunStartRequest.clientTools` into the model-visible tool list.
- Selects no-script Agent Skills and composes their instructions into the server-owned system prompt.
- Stores checkpoints and resumes from tool results.
- Optionally persists thread snapshots and event logs through `ThreadStore` and `EventStore`.
- Supports server-side multi-agent orchestration through fixed child agent tools and dynamic workflow tools.

### Server multi-agent orchestration

Mido's first multi-agent primitives are `supervisor + sub-agents as server tools`.
The root `AgentRunner` remains the user-visible loop owner. A specialist agent can
be wrapped with `create_agent_tool(...)` and registered as a normal `server` tool.
For dynamic task decomposition, `create_agent_workflow_tool(...)` lets the root
model submit a workflow spec with multiple agents and `dependsOn` edges.

Each child agent runs as a separate server run with its own `runId`, optional
`threadId`, model adapter, system prompt, tool registry, policy, skills, and
stores. Child runs do not stream directly to the client. The parent receives
compact tool results containing child run ids, status, output text, and counters.

Workflow agents can be created from pre-registered templates or, when explicitly
enabled, from an ad-hoc server factory. Templates are preferred because the
server controls the model, prompt, tools, and policy. Ad-hoc agents never inherit
the parent runner's tools automatically.

V1 intentionally does not implement handoff, swarm, or a first-class graph
handoff or swarm. Those patterns require explicit protocol and UI state for
active agents, context visibility, permission inheritance, and resumable child
client tools.

### `@mido-agent/client-core`

- Consumes the event stream.
- Tracks local shared state and tool call status.
- Sends registered client tool definitions with new runs.
- Auto-executes `client_auto` tools.
- Exposes pending `client_interactive` tools to the UI.
- Executes approved `client_interactive` tools and submits rejection results for rejected ones.
- Submits `RunResumeRequest` when a tool result is ready.

### `@mido-agent/client-web`

- Implements `SSE down + POST up`.
- Exposes `AgentEndpoint` and a switchable transport for local loopback or remote server endpoints.
- Exposes `useAgentRun`, `useToolCalls`, and `usePendingInteractiveTools`.
- Provides `HttpAgentInvoker` and an allowlisted `remote_agent` client tool for delegated runs.
- Keeps browser automation tool definitions beside the browser adapter boundary.
- Provides a minimal reference panel for demo and integration debugging.

### `MidoClient` Swift Package

- Provides Swift 6 Codable protocol models for iOS clients.
- Implements the native client runtime as an `AgentClient` actor.
- Executes registered `client_auto` tools locally and resumes the server run.
- Surfaces `client_interactive` tool calls as pending snapshot state for app UI approval.
- Implements `URLSessionSSETransport` for the same `SSE down + POST up` HTTP contract as the web client.
- Provides `AgentEndpoint`, `ManagedMcpHttpClient`, and MCP-to-client-tool mapping helpers.

### `mido-conformance`

- Exports the schema bundle and generated bindings for non-TypeScript clients.
- Documents native client rules and event ordering.
- Provides round-trip checks for AG-UI compatibility.

## Runtime layers

```text
Layer 1: Provider Adapter
  Converts provider stream parts into model-neutral events.

Layer 2: Server Runtime
  Decides whether a tool runs on the server or must suspend for the client.
  Selects no-script Agent Skills before model invocation.

Layer 3: Wire Protocol
  Streams `CoreEvent` over SSE and accepts `RunResumeRequest` over HTTP POST.

Layer 4: Client Runtime
  Tracks run state, executes local tools, and submits tool results.

Layer 5: UI Layer
  Renders text, tool state, and interactive actions.
```

## Checkpoint contents

The server checkpoint is the minimum state needed to resume a run deterministically.

- `runId`
- `threadId`
- `sequence`
- `messages`
- `clientTools`
- `state`
- `metadata`
- `pendingToolCalls`
- `submittedToolResults`
- `processedToolCallIds`
- `updatedAt`

Durable thread history and event logs are intentionally separate from checkpoints. `SessionStore` can use a short TTL for resumability, while `ThreadStore` and `EventStore` can use longer-lived deployment storage. In multi-user or multi-tenant deployments, callers should pass a storage scope resolved by their own server context; Mido uses that scope only as a persistence namespace and does not perform authentication itself.

## Tool policy matrix

| Execution policy | Executed by | Requires checkpoint | Requires UI |
| --- | --- | --- | --- |
| `server` | Server runtime | No | No |
| `client_auto` | Client runtime | Yes | No |
| `client_interactive` | Client runtime after UI approval | Yes | Yes |

Risk policy is a separate, opt-in server SDK layer. Without `toolPolicy`, tool metadata is only descriptive and existing execution behavior does not change. With `createDefaultToolPolicy()`, the runner hides destructive non-interactive tools from model input and blocks them if a model still asks for them. Destructive `client_interactive` tools remain visible because they already use the approval flow.

## MCP mapping

MCP tools reuse the normal tool policy matrix.

| MCP connection | Mido tool policy | Registered by | Executed by |
| --- | --- | --- | --- |
| Server-side Streamable HTTP MCP | `server` | Server runtime | Server runtime |
| Client-side Streamable HTTP MCP | `client_auto` | Client runtime | Client runtime |

For client-side MCP, the client keeps the execute handler locally but sends the serializable tool definition to the server in `RunStartRequest.clientTools`. The server advertises those tools to the model for that run, then checkpoints when the model calls one. The client receives the tool call, executes the local MCP client, and resumes with a normal `RunResumeRequest`.

## Delegated remote agents

The web client can register a `remote_agent` client tool backed by `HttpAgentInvoker`. The parent run pauses on that client tool. The invoker starts a child run on the remote endpoint, forwards only an explicit allowlist of `client_auto` definitions, executes child client tool calls locally, and resumes the child run with the resulting tool output. The remote server owns the child checkpoint and run id. The parent server never receives executable client handlers.

## Agent Skills mapping

Agent Skills are instruction/resource packages, not a separate runtime.

| Skill part | Phase 1 behavior | Owner |
| --- | --- | --- |
| `SKILL.md` frontmatter | Indexed at startup | Server |
| `SKILL.md` body | Loaded only after skill selection | Server |
| `references/` | Read on demand through the skill registry | Server |
| `assets/` | Read on demand through the skill registry | Server |
| `scripts/` | Rejected unless `scriptSandbox` is configured; executed through `skill_run_script` | Server sandbox |

Clients can pass `metadata.enabledSkills` as a preference. The server still selects the final skill set and records audit events.

Managed browser MCP connections live in `@mido-agent/mcp-core`. Server-side MCP connections use the Rust `mido-mcp` crate and register mapped tools with `mido-server`.

MCP Resources and Prompts remain explicit client APIs. TypeScript Node and Rust desktop/server hosts support stdio transport. Browser clients use Streamable HTTP, and the Swift package uses Streamable HTTP unless its host supplies a process bridge. Elicitation is routed to an application callback. Progress, timeout, cancellation, subscriptions, completions, and task polling are request-scoped capabilities negotiated during MCP initialization.

## Transport contract

### Downstream

- Server streams `CoreEvent` over SSE.
- A stream ends on:
  - `RUN_FINISHED` with `completed`
  - `RUN_FINISHED` with `awaiting_client_tool`
  - `RUN_ERROR`

### Upstream

- Client sends `RunStartRequest` over HTTP POST.
- The payload may include `clientTools` for local or client-side MCP tools.
- Client sends `RunResumeRequest` over HTTP POST.
- Local and remote endpoints use the same transport contract. A local PC endpoint is a loopback `mido-server-bin` process.
- The payload includes:
  - `runId`
  - `toolResult.runId`
  - `toolResult.messageId`
  - `toolResult.toolCallId`
  - `toolResult.toolName`
  - `toolResult.output`
  - `toolResult.submittedAt`
- Rejected interactive tools submit `toolResult.isError: true` and do not execute the local handler.

## Failure handling

- Unknown tool name becomes `RUN_ERROR`.
- Invalid tool input or output schema becomes `RUN_ERROR`.
- Missing checkpoint becomes `RUN_ERROR`.
- Re-submitting the same tool result with the same payload is idempotent.
- Re-submitting the same tool result with a different payload becomes `tool_result_conflict`.

## Storage and tracing

- `ThreadStore` persists the latest snapshot for a `threadId`.
- `EventStore` appends `CoreEvent` records for a `runId`.
- Filesystem implementations are available for local development and simple deployments.
- `CoreEvent.trace` carries optional structured trace metadata.
- `buildRunTrace(events)` turns stored events into an inspector-friendly run summary.

## Native client boundary

Native clients should reuse the same protocol shape, not the web implementation details.

- Use `packages/client-ios` when building an iOS app with Swift Package Manager.
- Read JSON Schemas from `crates/mido-protocol/schemas` or `generated/schemas` when implementing another native SDK.
- Follow the native client contract documented in this repository's protocol and Swift client tests.
- Keep local transport, tool bridge, and UI platform-specific.
- Keep run state, event ordering, and tool IDs protocol-compatible.
