# Native Client Contract

This document defines the v1 contract for non-TypeScript clients.

## Required behavior

- Consume `CoreEvent` over an SSE stream.
- Persist `runId` for the lifetime of the run.
- Send serializable registered client tool definitions in `RunStartRequest.clientTools`.
- Execute `client_auto` tools without blocking the UI thread.
- Surface `client_interactive` tools to the UI as pending actions.
- Execute approved `client_interactive` tools, then submit their tool results.
- Do not execute rejected `client_interactive` tools. Submit an error tool result instead.
- Submit tool results back with `RunResumeRequest`.

## Required validation

- Validate outgoing tool results against the exported `resultSchema`.
- Do not include execute handlers or platform objects in `clientTools`.
- Only send `client_auto` and `client_interactive` tools in `clientTools`.
- Preserve `toolCallId`, `messageId`, and `runId` unchanged.
- Treat duplicate tool result submissions with the same payload as idempotent.

## Recommended implementation split

- Transport: `SSE down + POST up`
- State machine: `idle -> running -> awaiting_client_tool -> running -> finished`
- Tool registry: keep the same `name/inputSchema/resultSchema/executionPolicy` contract as the server
- Client-side MCP: register MCP tools as `client_auto`, advertise their definitions in `clientTools`, and execute `callTool` locally when the server streams the tool call.
- MCP Resources and Prompts remain explicit APIs. They are read or expanded by the app when constructing run context.
- MCP elicitation is handled by an app callback. Progress, timeout, and cancellation are request-scoped.
- Node/Rust desktop hosts can use stdio MCP. Browser clients use Streamable HTTP. iOS uses HTTP unless the host supplies a process bridge.
- Local and remote server endpoints use the same `SSE down + POST up` transport contract. Native hosts can select the endpoint before starting a run.

## iOS Swift Package

The first-party iOS SDK is `packages/client-ios`, a Swift Package named `MidoClient`.

It provides Codable protocol models, an `AgentClient` actor, a `URLSessionSSETransport`, and lightweight outgoing tool result validation. It does not run the agent loop on iOS or include SwiftUI UI components.

## Native Skill Manager

Native clients can manage user skills locally, but skill loading and script execution remain server-owned. Native clients send enabled skill references in `RunStartRequest.metadata`. The Rust server re-validates ownership, digest, review status, script eligibility, and policy before using any skill.
