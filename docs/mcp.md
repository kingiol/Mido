# MCP capabilities

Mido exposes MCP as an explicit capability source for server and client runtimes.

## Transports

- TypeScript Node hosts can use `connectMcpStdioClient` or `createManagedMcpStdioConnection` with the official MCP `StdioClientTransport`.
- Rust server and desktop hosts can use `StdioMcpClient`. It starts the child process, frames JSON-RPC messages one per line, drains stderr, and closes pending work when the child exits.
- `mido-server-bin` can register a local stdio MCP server with `MIDO_SERVER_MCP_COMMAND`, optional JSON-array or whitespace-separated `MIDO_SERVER_MCP_ARGS`, and optional `MIDO_SERVER_MCP_CWD`.
- Local stdio startup validates a non-empty command, limits the argument count, checks the working directory, and optionally enforces `MIDO_SERVER_MCP_ALLOWED_COMMANDS`.
- Rust Streamable HTTP now records the server capability snapshot during initialization, dispatches progress while the response stream is being read, handles HTTP elicitation requests through the configured callback, and sends cancellation notifications when a request token is cancelled.
- Streamable HTTP remains available through the existing managed HTTP clients. Browser clients should use HTTP because browser JavaScript cannot launch arbitrary local MCP processes.
- The Swift package currently provides the HTTP adapter. An iOS app needs a host-provided process bridge before it can use stdio.

## Resources

Resources, resource templates, and resource contents are available through explicit APIs such as `listResources`, `listResourceTemplates`, `readResource`, `subscribeResource`, `unsubscribeResource`, and their Rust and Swift equivalents. Resource data is not converted into a Mido tool automatically. Applications decide when to read a resource and where to add its contents to a run context.

## Prompts

Prompts are available through `listPrompts`, `getPrompt`, and `complete` where the server advertises completion support. Prompt messages remain structured MCP data. Applications decide whether to render them, append them to a conversation, or use them as run input.

Task-capable servers expose task listing, status, result, and cancellation APIs. The client checks the negotiated `tasks` capability before using them.

## Elicitation

MCP server-to-client elicitation requests are handled by an application callback. TypeScript registers `McpElicitationHandler` before connecting. Rust stdio accepts the handler through `StdioMcpClient::with_options`. Swift exposes the handler on `ManagedMcpHttpClient` for host UI integration. Handlers must return `accept`, `decline`, or `cancel` with optional form content.

## Progress and cancellation

MCP requests accept request-scoped options.

- TypeScript uses `signal`, `timeoutMs`, `maxTotalTimeoutMs`, and `onProgress`.
- Rust uses `CancellationToken`, `Duration`, and a progress callback in `McpRequestOptions`.
- Swift uses structured task cancellation, an optional request timeout, and an `onProgress` callback.

Cancellation is scoped to the current MCP request. Tool, resource, and prompt operations do not inherit cancellation state from unrelated runs unless the application passes the signal or token explicitly.

Rust stdio uses a concurrent pending-request router. Responses are matched by JSON-RPC request ID, notifications are dispatched separately, and child exit rejects all pending requests. Transport metrics expose sent request count, received notification count, the last request ID, and child-exit diagnostics.
