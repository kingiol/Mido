export const MIDO_PROTOCOL_VERSION = "mido.protocol.v1";
export const MIDO_SDK_VERSION = "0.1.0";

export type JsonValue = string | number | boolean | null | JsonValue[] | { [key: string]: JsonValue };

export type AgentMessage = {
  content: Array<{
  text: string;
  type: "text";
} | {
  text: string;
  type: "reasoning";
} | {
  args: {
  [key: string]: JsonValue;
};
  executionPolicy: "server" | "client_auto" | "client_interactive";
  modelName?: string;
  toolCallId: string;
  toolId?: string;
  toolName: string;
  type: "tool-call";
} | {
  isError?: boolean;
  output: JsonValue;
  toolCallId: string;
  toolId?: string;
  toolName: string;
  type: "tool-result";
}>;
  createdAt: string;
  id: string;
  role: "system" | "user" | "assistant" | "tool" | "summary";
};

export type CoreEvent = {
  eventId: string;
  messageId: string;
  runId: string;
  sequence: number;
  timestamp: string;
  trace?: {
  attributes?: {
  [key: string]: JsonValue;
};
  durationMs?: number;
  endedAt?: string;
  kind: "run" | "model" | "tool" | "state" | "transport";
  name: string;
  parentSpanId?: string;
  spanId: string;
  startedAt?: string;
  traceId: string;
};
} & {
  threadId?: string;
  type: "RUN_STARTED";
} | {
  eventId: string;
  messageId: string;
  runId: string;
  sequence: number;
  timestamp: string;
  trace?: {
  attributes?: {
  [key: string]: JsonValue;
};
  durationMs?: number;
  endedAt?: string;
  kind: "run" | "model" | "tool" | "state" | "transport";
  name: string;
  parentSpanId?: string;
  spanId: string;
  startedAt?: string;
  traceId: string;
};
} & {
  role: "assistant";
  textId: string;
  type: "TEXT_START";
} | {
  eventId: string;
  messageId: string;
  runId: string;
  sequence: number;
  timestamp: string;
  trace?: {
  attributes?: {
  [key: string]: JsonValue;
};
  durationMs?: number;
  endedAt?: string;
  kind: "run" | "model" | "tool" | "state" | "transport";
  name: string;
  parentSpanId?: string;
  spanId: string;
  startedAt?: string;
  traceId: string;
};
} & {
  delta: string;
  textId: string;
  type: "TEXT_DELTA";
} | {
  eventId: string;
  messageId: string;
  runId: string;
  sequence: number;
  timestamp: string;
  trace?: {
  attributes?: {
  [key: string]: JsonValue;
};
  durationMs?: number;
  endedAt?: string;
  kind: "run" | "model" | "tool" | "state" | "transport";
  name: string;
  parentSpanId?: string;
  spanId: string;
  startedAt?: string;
  traceId: string;
};
} & {
  text: string;
  textId: string;
  type: "TEXT_END";
} | {
  eventId: string;
  messageId: string;
  runId: string;
  sequence: number;
  timestamp: string;
  trace?: {
  attributes?: {
  [key: string]: JsonValue;
};
  durationMs?: number;
  endedAt?: string;
  kind: "run" | "model" | "tool" | "state" | "transport";
  name: string;
  parentSpanId?: string;
  spanId: string;
  startedAt?: string;
  traceId: string;
};
} & {
  delta: string;
  reasoningId: string;
  type: "REASONING_DELTA";
} | {
  eventId: string;
  messageId: string;
  runId: string;
  sequence: number;
  timestamp: string;
  trace?: {
  attributes?: {
  [key: string]: JsonValue;
};
  durationMs?: number;
  endedAt?: string;
  kind: "run" | "model" | "tool" | "state" | "transport";
  name: string;
  parentSpanId?: string;
  spanId: string;
  startedAt?: string;
  traceId: string;
};
} & {
  executionPolicy: "server" | "client_auto" | "client_interactive";
  modelName: string;
  timeoutMs?: number;
  toolCallId: string;
  toolId: string;
  toolName: string;
  toolRuntime: "server" | "client";
  type: "TOOL_CALL_START";
} | {
  eventId: string;
  messageId: string;
  runId: string;
  sequence: number;
  timestamp: string;
  trace?: {
  attributes?: {
  [key: string]: JsonValue;
};
  durationMs?: number;
  endedAt?: string;
  kind: "run" | "model" | "tool" | "state" | "transport";
  name: string;
  parentSpanId?: string;
  spanId: string;
  startedAt?: string;
  traceId: string;
};
} & {
  args?: {
  [key: string]: JsonValue;
};
  delta?: string;
  toolCallId: string;
  toolId?: string;
  type: "TOOL_CALL_ARGS";
} | {
  eventId: string;
  messageId: string;
  runId: string;
  sequence: number;
  timestamp: string;
  trace?: {
  attributes?: {
  [key: string]: JsonValue;
};
  durationMs?: number;
  endedAt?: string;
  kind: "run" | "model" | "tool" | "state" | "transport";
  name: string;
  parentSpanId?: string;
  spanId: string;
  startedAt?: string;
  traceId: string;
};
} & {
  args: {
  [key: string]: JsonValue;
};
  executionPolicy: "server" | "client_auto" | "client_interactive";
  modelName: string;
  timeoutMs?: number;
  toolCallId: string;
  toolId: string;
  toolName: string;
  toolRuntime: "server" | "client";
  type: "TOOL_CALL_END";
} | {
  eventId: string;
  messageId: string;
  runId: string;
  sequence: number;
  timestamp: string;
  trace?: {
  attributes?: {
  [key: string]: JsonValue;
};
  durationMs?: number;
  endedAt?: string;
  kind: "run" | "model" | "tool" | "state" | "transport";
  name: string;
  parentSpanId?: string;
  spanId: string;
  startedAt?: string;
  traceId: string;
};
} & {
  isError?: boolean;
  modelName?: string;
  output: JsonValue;
  toolCallId: string;
  toolId?: string;
  toolName: string;
  toolRuntime?: "server" | "client";
  type: "TOOL_RESULT";
} | {
  eventId: string;
  messageId: string;
  runId: string;
  sequence: number;
  timestamp: string;
  trace?: {
  attributes?: {
  [key: string]: JsonValue;
};
  durationMs?: number;
  endedAt?: string;
  kind: "run" | "model" | "tool" | "state" | "transport";
  name: string;
  parentSpanId?: string;
  spanId: string;
  startedAt?: string;
  traceId: string;
};
} & {
  model?: string;
  modelCallId: string;
  provider?: string;
  type: "MODEL_CALL_START";
} | {
  eventId: string;
  messageId: string;
  runId: string;
  sequence: number;
  timestamp: string;
  trace?: {
  attributes?: {
  [key: string]: JsonValue;
};
  durationMs?: number;
  endedAt?: string;
  kind: "run" | "model" | "tool" | "state" | "transport";
  name: string;
  parentSpanId?: string;
  spanId: string;
  startedAt?: string;
  traceId: string;
};
} & {
  finishReason?: string;
  model?: string;
  modelCallId: string;
  provider?: string;
  providerRequestId?: string;
  status: "running" | "completed" | "error" | "cancelled";
  type: "MODEL_CALL_END";
  usage?: {
  inputTokens?: number;
  outputTokens?: number;
  totalTokens?: number;
};
} | {
  eventId: string;
  messageId: string;
  runId: string;
  sequence: number;
  timestamp: string;
  trace?: {
  attributes?: {
  [key: string]: JsonValue;
};
  durationMs?: number;
  endedAt?: string;
  kind: "run" | "model" | "tool" | "state" | "transport";
  name: string;
  parentSpanId?: string;
  spanId: string;
  startedAt?: string;
  traceId: string;
};
} & {
  delta: {
  [key: string]: JsonValue;
};
  type: "STATE_DELTA";
} | {
  eventId: string;
  messageId: string;
  runId: string;
  sequence: number;
  timestamp: string;
  trace?: {
  attributes?: {
  [key: string]: JsonValue;
};
  durationMs?: number;
  endedAt?: string;
  kind: "run" | "model" | "tool" | "state" | "transport";
  name: string;
  parentSpanId?: string;
  spanId: string;
  startedAt?: string;
  traceId: string;
};
} & {
  finishReason: "completed" | "awaiting_client_tool" | "cancelled";
  pendingToolCallId?: string;
  pendingToolCallIds?: Array<string>;
  type: "RUN_FINISHED";
} | {
  eventId: string;
  messageId: string;
  runId: string;
  sequence: number;
  timestamp: string;
  trace?: {
  attributes?: {
  [key: string]: JsonValue;
};
  durationMs?: number;
  endedAt?: string;
  kind: "run" | "model" | "tool" | "state" | "transport";
  name: string;
  parentSpanId?: string;
  spanId: string;
  startedAt?: string;
  traceId: string;
};
} & {
  error: {
  code: string;
  details?: {
  [key: string]: JsonValue;
};
  message: string;
  retryable?: boolean;
};
  type: "RUN_ERROR";
};

export type RunCancelRequest = {
  reason?: string;
  runId: string;
};

export type RunCheckpoint = {
  clientTools?: Array<{
  description: string;
  executionPolicy: "server" | "client_auto" | "client_interactive";
  inputSchema: {
  [key: string]: JsonValue;
};
  metadata?: {
  [key: string]: JsonValue;
};
  modelName?: string;
  name: string;
  resultSchema: {
  [key: string]: JsonValue;
};
  timeoutMs?: number;
  toolId?: string;
} & {
  executionPolicy?: "client_auto" | "client_interactive";
}>;
  contextBudget?: {
  maxInputTokens?: number;
  reserveOutputTokens?: number;
  targetRatio?: number;
  triggerRatio?: number;
};
  messages: Array<{
  content: Array<{
  text: string;
  type: "text";
} | {
  text: string;
  type: "reasoning";
} | {
  args: {
  [key: string]: JsonValue;
};
  executionPolicy: "server" | "client_auto" | "client_interactive";
  modelName?: string;
  toolCallId: string;
  toolId?: string;
  toolName: string;
  type: "tool-call";
} | {
  isError?: boolean;
  output: JsonValue;
  toolCallId: string;
  toolId?: string;
  toolName: string;
  type: "tool-result";
}>;
  createdAt: string;
  id: string;
  role: "system" | "user" | "assistant" | "tool" | "summary";
}>;
  metadata?: {
  [key: string]: JsonValue;
};
  pendingToolCalls: Array<{
  args: {
  [key: string]: JsonValue;
};
  createdAt: string;
  executionPolicy: "server" | "client_auto" | "client_interactive";
  messageId: string;
  modelName: string;
  runId: string;
  timeoutMs?: number;
  toolCallId: string;
  toolId: string;
  toolName: string;
  toolRuntime: "server" | "client";
}>;
  processedToolCallIds: Array<string>;
  runId: string;
  runStartedAt?: string;
  sequence: number;
  sourceMessageIds?: Array<string>;
  state: {
  [key: string]: JsonValue;
};
  submittedToolResults: Array<{
  isError?: boolean;
  messageId: string;
  modelName?: string;
  output: JsonValue;
  runId: string;
  submittedAt: string;
  toolCallId: string;
  toolId?: string;
  toolName: string;
}>;
  threadId?: string;
  updatedAt: string;
};

export type RunResumeRequest = {
  runId: string;
  stateDelta?: {
  [key: string]: JsonValue;
};
  toolResult: {
  isError?: boolean;
  messageId: string;
  modelName?: string;
  output: JsonValue;
  runId: string;
  submittedAt: string;
  toolCallId: string;
  toolId?: string;
  toolName: string;
};
};

export type RunStartRequest = {
  clientTools?: Array<{
  description: string;
  executionPolicy: "server" | "client_auto" | "client_interactive";
  inputSchema: {
  [key: string]: JsonValue;
};
  metadata?: {
  [key: string]: JsonValue;
};
  modelName?: string;
  name: string;
  resultSchema: {
  [key: string]: JsonValue;
};
  timeoutMs?: number;
  toolId?: string;
} & {
  executionPolicy?: "client_auto" | "client_interactive";
}>;
  contextBudget?: {
  maxInputTokens?: number;
  reserveOutputTokens?: number;
  targetRatio?: number;
  triggerRatio?: number;
};
  messages: Array<{
  content: Array<{
  text: string;
  type: "text";
} | {
  text: string;
  type: "reasoning";
} | {
  args: {
  [key: string]: JsonValue;
};
  executionPolicy: "server" | "client_auto" | "client_interactive";
  modelName?: string;
  toolCallId: string;
  toolId?: string;
  toolName: string;
  type: "tool-call";
} | {
  isError?: boolean;
  output: JsonValue;
  toolCallId: string;
  toolId?: string;
  toolName: string;
  type: "tool-result";
}>;
  createdAt: string;
  id: string;
  role: "system" | "user" | "assistant" | "tool" | "summary";
}>;
  metadata?: {
  [key: string]: JsonValue;
};
  runId?: string;
  state?: {
  [key: string]: JsonValue;
};
  threadId?: string;
};

export type ToolCallEnvelope = {
  args: {
  [key: string]: JsonValue;
};
  createdAt: string;
  executionPolicy: "server" | "client_auto" | "client_interactive";
  messageId: string;
  modelName: string;
  runId: string;
  timeoutMs?: number;
  toolCallId: string;
  toolId: string;
  toolName: string;
  toolRuntime: "server" | "client";
};

export type ToolDefinition = {
  description: string;
  executionPolicy: "server" | "client_auto" | "client_interactive";
  inputSchema: {
  [key: string]: JsonValue;
};
  metadata?: {
  [key: string]: JsonValue;
};
  modelName?: string;
  name: string;
  resultSchema: {
  [key: string]: JsonValue;
};
  timeoutMs?: number;
  toolId?: string;
};

export type ToolResultEnvelope = {
  isError?: boolean;
  messageId: string;
  modelName?: string;
  output: JsonValue;
  runId: string;
  submittedAt: string;
  toolCallId: string;
  toolId?: string;
  toolName: string;
};

export type TraceMetadata = {
  attributes?: {
  [key: string]: JsonValue;
};
  durationMs?: number;
  endedAt?: string;
  kind: "run" | "model" | "tool" | "state" | "transport";
  name: string;
  parentSpanId?: string;
  spanId: string;
  startedAt?: string;
  traceId: string;
};
