# Rust Migration

The repository now contains a Rust workspace under `crates/`.

## Current crates

- `mido-protocol` contains protocol models, camelCase serialization, checked-in schema validation, IDs, stable JSON, and trace summaries.
- `mido-server` contains the server run loop, server and client tool handling, checkpoint resume, cancellation tokens, policy decisions, tool schema validation, provider SSE normalization, and child-agent registration.
- `mido-store` contains scoped in-memory and filesystem session, thread, and event store contracts.
- `mido-http` exposes `/run`, `/resume`, `/cancel`, and `/api/*` compatibility routes using the existing HTTP and SSE contract.
- `mido-mcp` contains a Streamable HTTP JSON-RPC client and MCP-to-Mido tool mapping.
- `mido-evaluator` contains run metrics, expectation grading, stable hashes, and protocol trace summaries.
- `mido-toolkit` contains memory, retrieval, workspace, and command helpers.
- `mido-client` contains the platform-neutral client event state machine and snapshot updates.
- `mido-skills` contains skill indexing, digest calculation, progressive instruction/resource loading, and query selection.
- `mido-conformance` exports protocol versions, shared schemas, round-trip checks, and schema validation helpers.
- `mido-server` also exposes a child-agent tool helper for server-side delegation.
- `mido-server-bin` is a runnable server entry point for OpenAI-compatible providers.

Set `MIDO_SKILL_ROOT` to load up to three skills and `MIDO_STORE_DIR` to enable durable session, thread, and event stores. The binary also registers the demo weather and memory tools.

`pnpm demo` uses the Rust server by default. The legacy TypeScript backend has been removed.

## Run the Rust server

```bash
DEEPSEEK_API_KEY=... cargo run -p mido-server-bin
```

Use `OPENAI_API_KEY`, `OPENAI_MODEL`, and `OPENAI_BASE_URL` for an OpenAI-compatible endpoint. Set `MIDO_STORE_DIR` to enable filesystem checkpoint storage.

## Verification

```bash
cargo test --workspace
cargo check -p mido-server-bin
```

The existing TypeScript browser and React packages still provide the browser UI boundary. They can connect to the Rust server through the same SSE and POST contract.

Run `pnpm generate:bindings` to regenerate `generated/mido-protocol.ts`, `generated/MidoProtocolVersion.swift`, and the schema bundle from the Rust conformance crate.

## Optional follow-up work

- Add richer child-agent lifecycle events and workflow budget telemetry.
- Add Rust service packaging to release workflows.
- Extend generated Swift output from schema constants to full Codable protocol types where a consumer needs generated Codable sources.

The TypeScript server runtime, legacy demo backend, toolkit package, and evaluator package were removed after Rust reached the canonical server boundary. Remaining TypeScript is limited to protocol/npm bindings, browser, React, AG-UI, browser-MCP, and browser automation adapters.
