# Mido Agent SDK

Rust server-core and TypeScript/browser compatibility SDKs for building AI agent applications where the agent loop runs on your server, clients execute local tools, and every run can pause, resume, and be inspected through a stable protocol.

Mido is designed for products that need more control than a single hosted agent call can provide:

- Server-owned agent loops with provider-neutral model adapters.
- Resumable client-side tools for browser, desktop, mobile, or native capabilities.
- Human-in-the-loop approval for interactive and destructive actions.
- MCP integration on either side of the server/client boundary.
- AG-UI adapters, JSON Schemas, and conformance helpers for stable client contracts.
- Durable checkpoints, thread/event stores, tracing, and local run inspection.

Use Mido when your app needs the model to reason on the server while the client keeps ownership of local context, user approvals, credentials, or device-only capabilities.

## What is in this repository

Rust migration work is tracked in [`docs/rust-migration.md`](./docs/rust-migration.md). The Rust workspace provides the protocol, server runtime, stores, MCP, evaluator, toolkit, HTTP transport, and a runnable server binary while the browser and native platform boundaries remain in their platform languages.

- `@mido-agent/protocol-core`
  Shared event types, run request types, tool contracts, JSON Schemas, and schema validation helpers.
- `@mido-agent/protocol-agui`
  Boundary adapter between `CoreEvent` and AG-UI-shaped events.
- `@mido-agent/mcp-core`
  Browser-compatible managed MCP connections and tool mapping for client runtimes.
- `mido-server`
  Rust server-owned agent loop, tool routing, suspend/resume flow, durable stores, tracing, user memory, and provider adapters.
- `@mido-agent/client-core`
  Transport-agnostic client runtime with local tool registry, pending interactive tool state, and automatic resume for `client_auto` tools.
- `@mido-agent/client-web`
  Browser transport, React hooks, browser automation tool definitions, and a minimal reference panel.
- `MidoClient`
  iOS Swift 6 client SDK packaged with Swift Package Manager under `packages/client-ios`.

## Repository map

```text
.
├── docs/
│   ├── README.md
│   ├── roadmap.md
│   ├── architecture.md
│   ├── data-flow.md
│   ├── storage-and-tracing.md
│   ├── agent-skills.md
│   ├── plans/
│   └── archive/
├── crates/
│   ├── mido-client/
│   ├── mido-conformance/
│   ├── mido-evaluator/
│   ├── mido-http/
│   ├── mido-mcp/
│   ├── mido-protocol/
│   ├── mido-server/
│   ├── mido-store/
│   └── mido-toolkit/
├── packages/
│   ├── client-core/
│   ├── client-ios/
│   ├── client-web/
│   ├── mcp-core/
│   ├── protocol-agui/
│   └── protocol-core/
└── tests/
```

## Versioned installation

Use the same Mido SDK version across server and client packages unless the compatibility matrix says otherwise.

```bash
pnpm add @mido-agent/client-core@0.1.0 @mido-agent/client-web@0.1.0
```

For Swift Package Manager, depend on a repository tag:

```swift
.package(url: "https://github.com/kingiol/Mido.git", from: "0.1.0")
```

Use `main` only for local development or testing unreleased changes.

| Mido SDK | Protocol | Rust Server | Web Client | iOS Client |
| --- | --- | --- | --- | --- |
| `0.1.x` | `mido.protocol.v1` | `0.1.x` | `0.1.x` | `0.1.x` |

## Publishing SDKs

SDK publishing is tag-driven through GitHub Actions. Keep the source version in sync first:

```bash
pnpm version:set 0.2.0
pnpm release:check
git commit -am "chore: release SDK 0.2.0"
git push origin main
```

Then push one tag for the SDK you want to publish:

| Tag | Publishes |
| --- | --- |
| `protocol-core-v0.2.0` | `@mido-agent/protocol-core` to npm |
| `protocol-agui-v0.2.0` | `@mido-agent/protocol-agui` to npm |
| `mcp-core-v0.2.0` | `@mido-agent/mcp-core` to npm |
| `client-core-v0.2.0` | `@mido-agent/client-core` to npm |
| `client-web-v0.2.0` | `@mido-agent/client-web` to npm |
| `v0.2.0` | `MidoClient` Swift Package GitHub release |

Example:

```bash
git tag client-web-v0.2.0
git push origin client-web-v0.2.0
```

npm publishing requires the repository `NPM_TOKEN` secret unless npm trusted publishing is configured. The publish workflow uses npm provenance and creates a GitHub release for the pushed tag. The iOS SDK intentionally uses `v<semver>` tags because Swift Package Manager resolves package versions from SemVer-compatible Git tags.

## Core design

- The agent loop runs in the Rust server workspace.
- The browser and native clients consume `CoreEvent` streams and execute local tools.
- PC hosts can select a local loopback endpoint or a remote server endpoint without changing the client protocol.
- `client_auto` tools resume automatically. `client_interactive` tools wait for user approval.
- Server-side MCP, skills, memory, toolkit primitives, policies, and provider adapters are Rust capabilities.
- Browser MCP and browser automation remain JavaScript capabilities because they run inside the browser runtime.
- AG-UI is a TypeScript boundary adapter over the shared protocol.

## Low-friction tool policy

Rust tools carry optional policy metadata with risk, effects, and scopes. The Rust server evaluates that metadata at expose, execute, and resume boundaries.

## Server workflows

Rust supports fixed child-agent tools and dependency-aware workflow tools. Workflow validation rejects duplicate agent ids, missing dependencies, excessive agent counts, and dependency cycles before execution.

## Main flow

```text
User Input
   |
   v
Server Agent Runner
   |
   +--> server tool --------> continue loop
   |
   +--> client tool --------> checkpoint + stream tool call
                               |
                               v
                         Client Runtime
                               |
                               +--> auto execute -----> POST resume
                               |
                               +--> user approve/reject -> POST resume
```

See [Docs](./docs/README.md) for the full documentation map and [Roadmap](./docs/roadmap.md) for current priorities.
See [Architecture](./docs/architecture.md) for the package boundaries and [Data Flow](./docs/data-flow.md) for the annotated sequence diagrams.
See [Storage and Tracing](./docs/storage-and-tracing.md) for filesystem persistence, storage interfaces, and run inspector traces.
See [User Memory](./docs/plans/user-memory-design.md) for the cross-session memory design, autonomous write pipeline, and integration architecture.
See [Evaluation](./docs/evaluation.md) for Rust run metrics and deterministic grading.

## MCP tool mapping

MCP is an integration source, not a separate runtime class in Mido.

| MCP connection | Mido tool policy | Tool execution | Model visibility |
| --- | --- | --- | --- |
| Server-side MCP | `server` | Server runner calls the remote MCP server | Registered directly on the server runner |
| Client-side MCP | `client_auto` | Client runtime calls the remote MCP server | Sent with each `RunStartRequest.clientTools` |

Server-side MCP is useful when credentials and network access should stay in the server process. Client-side MCP is useful when the browser or native client owns the capability. In both cases the model only sees normal tool definitions.

## Agent Skills

The Rust server indexes `SKILL.md` packages from `MIDO_SKILL_ROOT`, loads selected instructions and resources, and includes them in the server-owned prompt.

```bash
MIDO_SKILL_ROOT=./apps/web-demo/skills pnpm demo
```

Clients can send preferences without reading skill files:

```ts
await client.sendMessage('Please triage this ticket.', {
  metadata: {
    enabledSkills: ['support-triage']
  }
});
```

Native clients can keep local skill state with `createAgentSkillManager({ store })` and pass it to `createAgentClient({ skillManager })`. The client will include enabled skill refs in `metadata.skills.enabled` for each run.

## iOS Swift Package

The iOS client SDK lives in `packages/client-ios` and is distributed as a Swift Package named `MidoClient`.

```swift
// Package.swift
.package(url: "https://github.com/kingiol/Mido.git", from: "0.1.0")
```

For unreleased development builds, use `branch: "main"` only when you intentionally want the latest repository state instead of a tagged SDK release.

Then add the `MidoClient` product to your app target. The first iOS SDK pass includes Swift 6 Codable protocol models, an `AgentClient` actor, local `client_auto` and `client_interactive` tool handling, and a `URLSessionSSETransport` for the same `SSE down + POST up` contract used by the web client. The agent loop still runs on the server.

Verify the Swift package with:

```bash
swift test --package-path packages/client-ios
```

Skill scripts remain disabled unless an explicit Rust sandbox integration is configured. See [Agent Skills](./docs/agent-skills.md) for the resource and sandbox contract.

MCP connections are wrapped with managed helpers in the web and native clients. Streamable HTTP remains the browser transport. Node hosts can use `connectMcpStdioClient` or `createManagedMcpStdioConnection` for local MCP processes. Resources, resource templates, Prompts, prompt completion, elicitation callbacks, progress callbacks, request timeouts, and cancellation are explicit APIs. They are not automatically converted into Mido tools. See [MCP capabilities](./docs/mcp.md) for the runtime matrix.

## Provider adapters

Mido keeps provider behavior behind `ModelAdapter`. Adapters can also expose `ModelAdapterCapabilities`, so the runner can fail early when a run asks for capabilities the model does not support.

The Rust server includes DeepSeek, OpenAI-compatible Chat Completions, and OpenAI Responses stream adapters. Provider normalization and capability checks live under `crates/mido-server/src/adapters`.

OpenAI-compatible defaults are intentionally conservative. Pass explicit `capabilities` for production provider checks because compatible endpoints vary in tool calling, usage, request id, and streaming behavior.

## Local commands

```bash
pnpm install
pnpm lint
pnpm test
pnpm run generate:bindings
pnpm build
```

## Demo environment

Run the full local demo:

```bash
pnpm demo
```

That starts:

- API server on `http://localhost:3030`
- Web client on `http://localhost:5173`

Configure the DeepSeek provider before running the demo:

```bash
cp apps/web-demo/.env.example apps/web-demo/.env
```

Then set:

```bash
DEEPSEEK_API_KEY=your_key
DEEPSEEK_MODEL=deepseek-v4-flash
DEEPSEEK_BASE_URL=https://api.deepseek.com
VITE_TENCENT_MAP_MCP_KEY=your_tencent_map_key
VITE_MIDO_REMOTE_BASE_URL=https://agent.example.com
VITE_MIDO_DELEGATE_AGENT_BASE_URL=https://agent.example.com
VITE_MIDO_DELEGATE_TOOL_ALLOWLIST=client:getLocation
```

The web demo exposes an Agent endpoint selector. `pnpm demo:local` binds the Rust server to `127.0.0.1` for a local PC loop. Set `VITE_MIDO_REMOTE_BASE_URL` to enable the remote endpoint. Set `VITE_MIDO_DELEGATE_AGENT_BASE_URL` to register the `remote_agent` client tool. Its allowlist controls which local `client_auto` tools or MCP tools can be forwarded to the delegated run.

The Rust server accepts `MIDO_BIND_HOST` for loopback binding, `MIDO_SERVER_MCP_URL` for remote startup registration, and `MIDO_SERVER_MCP_COMMAND` with `MIDO_SERVER_MCP_ARGS`, `MIDO_SERVER_MCP_CWD`, and optional `MIDO_SERVER_MCP_ALLOWED_COMMANDS` for local stdio MCP tools.

The demo server reads env files in both locations:

- `apps/web-demo/.env`
- `.env`

`apps/web-demo/.env` has higher priority and is the recommended place for demo-only keys.

Try these prompts in the demo UI:

- `weather in shanghai`
- `weather here`
- `delete draft`
- `search nearby coffee shops around Hangzhou West Lake`

The web demo registers Tencent Map MCP as client-side MCP. It uses the Vite dev proxy at `/mcp/tencent-map` because the Tencent MCP endpoint does not allow direct browser CORS preflight.

Current provider notes:

- The web demo still uses DeepSeek by default.
- DeepSeek V4 flash mode declares tool resume support.
- DeepSeek V4 thinking mode is explicitly marked as not supporting Mido tool resume yet through adapter capabilities.

## Current status

- Core packages compile and build.
- JSON Schemas are stored under `crates/mido-protocol/schemas` and generated client copies are written under `generated/schemas`.
- The test suite covers text-only runs, server tools, client auto tools, client interactive tools, AG-UI round trips, duplicate submission idempotency, and the browser SSE transport.
- Filesystem thread/event stores and `CoreEvent.trace` support provide a local durable storage path for run inspection.
- Provider adapter capabilities, preflight checks, OpenAI-compatible, and OpenAI Responses adapters are covered by focused tests.
