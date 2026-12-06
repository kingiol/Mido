# Event Sequence

## Text-only run

`RUN_STARTED -> TEXT_START -> TEXT_DELTA* -> TEXT_END -> RUN_FINISHED`

## Server tool run

`RUN_STARTED -> TOOL_CALL_START -> TOOL_CALL_ARGS -> TOOL_CALL_END -> TOOL_RESULT -> RUN_FINISHED`

## Client tool run

`RUN_STARTED -> TOOL_CALL_START -> TOOL_CALL_ARGS -> TOOL_CALL_END -> RUN_FINISHED(awaiting_client_tool)`

The client submits `RunResumeRequest`, then receives `TOOL_RESULT` followed by more text or tool events and a final `RUN_FINISHED`.

The same sequence applies to client-side MCP tools. The MCP connection is local to the client runtime, while the server advertises the tool through `RunStartRequest.clientTools` and pauses on the streamed tool call.
