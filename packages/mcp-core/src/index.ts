import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { StreamableHTTPClientTransport, type StreamableHTTPClientTransportOptions } from '@modelcontextprotocol/sdk/client/streamableHttp.js';
import { ElicitRequestSchema, NotificationSchema } from '@modelcontextprotocol/sdk/types.js';
import type {
  ClientCapabilities,
  ElicitRequest,
  ElicitResult,
  Progress,
  Tool as McpTool
} from '@modelcontextprotocol/sdk/types.js';
import type { StdioServerParameters } from '@modelcontextprotocol/sdk/client/stdio.js';
import type { RequestOptions as McpSdkRequestOptions } from '@modelcontextprotocol/sdk/shared/protocol.js';
import { MIDO_SDK_VERSION, nowIso, stableStringify, type JsonObject, type JsonValue, type JSONSchema } from '@mido-agent/protocol-core';

export type { ClientCapabilities, ElicitRequest, ElicitResult, McpTool, Progress, StdioServerParameters };
export { MIDO_PROTOCOL_VERSION, MIDO_SDK_VERSION } from '@mido-agent/protocol-core';

export interface McpHttpClientOptions {
  url: string | URL;
  clientName?: string;
  clientVersion?: string;
  transport?: StreamableHTTPClientTransportOptions;
  capabilities?: ClientCapabilities;
  elicitationHandler?: McpElicitationHandler;
  notificationHandler?: (notification: McpNotification) => void | Promise<void>;
}

export interface McpStdioClientOptions {
  command: string;
  args?: string[];
  env?: Record<string, string>;
  cwd?: string;
  stderr?: StdioServerParameters['stderr'];
  clientName?: string;
  clientVersion?: string;
  capabilities?: ClientCapabilities;
  elicitationHandler?: McpElicitationHandler;
  notificationHandler?: (notification: McpNotification) => void | Promise<void>;
}

export interface McpRequestOptions {
  signal?: AbortSignal;
  timeoutMs?: number;
  maxTotalTimeoutMs?: number;
  onProgress?: (progress: Progress) => void;
}

export type McpElicitationHandler = (request: ElicitRequest['params']) => Promise<ElicitResult>;

export interface McpNotification {
  method: string;
  params?: Record<string, unknown>;
}

export interface McpResource {
  uri: string;
  name: string;
  title?: string;
  description?: string;
  mimeType?: string;
  size?: number;
  annotations?: Record<string, unknown>;
  _meta?: Record<string, unknown>;
}

export interface McpResourceTemplate {
  uriTemplate: string;
  name: string;
  title?: string;
  description?: string;
  mimeType?: string;
  annotations?: Record<string, unknown>;
  _meta?: Record<string, unknown>;
}

export interface McpResourceContents {
  uri: string;
  mimeType?: string;
  text?: string;
  blob?: string;
}

export interface McpPromptArgument {
  name: string;
  description?: string;
  required?: boolean;
}

export interface McpPrompt {
  name: string;
  title?: string;
  description?: string;
  arguments?: McpPromptArgument[];
  _meta?: Record<string, unknown>;
}

export interface McpPromptMessage {
  role: 'user' | 'assistant';
  content: unknown;
}

export interface McpPromptResult {
  description?: string;
  messages: McpPromptMessage[];
}

export type McpTaskStatus = 'working' | 'input_required' | 'completed' | 'failed' | 'cancelled';

export interface McpTask {
  taskId: string;
  status: McpTaskStatus;
  statusMessage?: string;
  pollInterval?: number;
}

export interface McpTaskPage {
  tasks: McpTask[];
  nextCursor?: string;
}

export interface McpResourceClient {
  listResources(params?: { cursor?: string }, options?: McpRequestOptions): Promise<{ resources: McpResource[]; nextCursor?: string }>;
  listResourceTemplates(params?: { cursor?: string }, options?: McpRequestOptions): Promise<{ resourceTemplates: McpResourceTemplate[]; nextCursor?: string }>;
  readResource(params: { uri: string }, options?: McpRequestOptions): Promise<{ contents: McpResourceContents[] }>;
  subscribeResource?(params: { uri: string }, options?: McpRequestOptions): Promise<unknown>;
  unsubscribeResource?(params: { uri: string }, options?: McpRequestOptions): Promise<unknown>;
}

export interface McpPromptClient {
  listPrompts(params?: { cursor?: string }, options?: McpRequestOptions): Promise<{ prompts: McpPrompt[]; nextCursor?: string }>;
  getPrompt(params: { name: string; arguments?: Record<string, string> }, options?: McpRequestOptions): Promise<McpPromptResult>;
  complete?(params: { ref: { type: 'ref/prompt'; name: string } | { type: 'ref/resource'; uri: string }; argument: { name: string; value: string } }, options?: McpRequestOptions): Promise<unknown>;
}

export interface McpTaskClient {
  listTasks(params?: { cursor?: string }, options?: McpRequestOptions): Promise<McpTaskPage>;
  getTask(params: { taskId: string }, options?: McpRequestOptions): Promise<McpTask>;
  getTaskResult(params: { taskId: string }, options?: McpRequestOptions): Promise<unknown>;
  cancelTask(params: { taskId: string }, options?: McpRequestOptions): Promise<McpTask>;
}

export type McpClient = McpToolClient & McpResourceClient & McpPromptClient & McpTaskClient;

export interface McpHttpClientConnection {
  client: McpClient;
  rawClient: Client;
  transport: StreamableHTTPClientTransport;
  url: URL;
  close(): Promise<void>;
  terminateSession(): Promise<void>;
}

export interface McpStdioClientConnection {
  client: McpClient;
  rawClient: Client;
  transport: { pid: number | null; stderr: unknown; close(): Promise<void> };
  close(): Promise<void>;
  terminateSession(): Promise<void>;
}

export interface McpToolClient {
  listTools(params?: { cursor?: string }, options?: McpRequestOptions): Promise<{ tools: McpTool[]; nextCursor?: string }>;
  callTool(params: { name: string; arguments?: JsonObject }, options?: McpRequestOptions): Promise<unknown>;
}

export type McpManagedConnectionState = 'idle' | 'connecting' | 'ready' | 'degraded' | 'reconnecting' | 'closed' | 'failed';

export interface McpManagedConnectionStatus {
  state: McpManagedConnectionState;
  updatedAt: string;
  url?: string;
  error?: Error;
  lastConnectedAt?: string;
  lastHealthCheckedAt?: string;
  lastToolRefreshAt?: string;
}

export type McpManagedConnectionStatusListener = (status: McpManagedConnectionStatus) => void;

export interface McpManagedConnectionHandle {
  client: McpToolClient;
  close(): Promise<void>;
  terminateSession(): Promise<void>;
}

export interface McpManagedConnectionOptions<Connection extends McpManagedConnectionHandle = McpManagedConnectionHandle> {
  connect: () => Promise<Connection>;
  url?: string | URL;
  reconnectOnToolCallError?: boolean;
  healthCheck?: (connection: Connection) => Promise<void>;
}

export interface McpToolRefreshResult {
  tools: McpTool[];
  added: McpTool[];
  updated: McpTool[];
  removed: McpTool[];
  unchanged: McpTool[];
}

export interface McpManagedConnection<Connection extends McpManagedConnectionHandle = McpManagedConnectionHandle> extends McpToolClient, McpResourceClient, McpPromptClient, McpTaskClient {
  connect(): Promise<Connection>;
  reconnect(): Promise<Connection>;
  close(): Promise<void>;
  terminateSession(): Promise<void>;
  healthCheck(): Promise<McpManagedConnectionStatus>;
  refreshTools(): Promise<McpToolRefreshResult>;
  getConnection(): Connection | undefined;
  getStatus(): McpManagedConnectionStatus;
  subscribe(listener: McpManagedConnectionStatusListener): () => void;
}

export interface McpManagedHttpClientOptions extends McpHttpClientOptions {
  reconnectOnToolCallError?: boolean;
  healthCheck?: (connection: McpHttpClientConnection) => Promise<void>;
}

export interface McpManagedStdioClientOptions extends McpStdioClientOptions {
  reconnectOnToolCallError?: boolean;
  healthCheck?: (connection: McpStdioClientConnection) => Promise<void>;
}

export class McpConnectionUnavailableError extends Error {
  readonly status: McpManagedConnectionStatus;
  readonly cause: unknown;

  constructor(message: string, status: McpManagedConnectionStatus, cause?: unknown) {
    super(message);
    this.name = 'McpConnectionUnavailableError';
    this.status = status;
    this.cause = cause;
  }
}

export interface McpToolMappingOptions {
  namePrefix?: string;
  mapToolName?: (tool: McpTool) => string;
  mapToolModelName?: (tool: McpTool, midoToolName: string) => string;
  mapToolId?: (tool: McpTool, midoToolName: string) => string;
  resultSchema?: JSONSchema;
  timeoutMs?: number;
}

const DEFAULT_CLIENT_NAME = 'mido-mcp-core';
const DEFAULT_CLIENT_VERSION = MIDO_SDK_VERSION;
const DEFAULT_MCP_TOOL_NAME_PREFIX = 'mcp_';
const DEFAULT_MCP_RESULT_SCHEMA: JSONSchema = {
  type: 'object',
  additionalProperties: true
};

export async function connectMcpHttpClient(options: McpHttpClientOptions): Promise<McpHttpClientConnection> {
  const url = options.url instanceof URL ? options.url : new URL(options.url);
  const client = createMcpSdkClient(options);
  const transport = new StreamableHTTPClientTransport(url, options.transport);
  await client.connect(transport);

  return {
    client: createMcpClientAdapter(client),
    rawClient: client,
    transport,
    url,
    close: () => client.close(),
    terminateSession: () => transport.terminateSession()
  };
}

export async function connectMcpStdioClient(options: McpStdioClientOptions): Promise<McpStdioClientConnection> {
  if (typeof process === 'undefined' || !process.versions?.node) {
    throw new Error('MCP stdio transport requires a Node.js runtime');
  }

  const { StdioClientTransport } = await import(/* @vite-ignore */ '@modelcontextprotocol/sdk/client/stdio.js');
  const client = createMcpSdkClient(options);
  const transport = new StdioClientTransport({
    command: options.command,
    args: options.args,
    env: options.env,
    cwd: options.cwd,
    stderr: options.stderr
  });
  await client.connect(transport);

  return {
    client: createMcpClientAdapter(client),
    rawClient: client,
    transport,
    close: () => client.close(),
    terminateSession: () => transport.close()
  };
}

function createMcpClientAdapter(client: Client): McpClient {
  return {
    listTools: (params, options) => client.listTools(params, toSdkRequestOptions(options)),
    callTool: (params, options) => client.callTool(params, undefined, toSdkRequestOptions(options)),
    listResources: (params, options) => client.listResources(params, toSdkRequestOptions(options)) as Promise<{ resources: McpResource[]; nextCursor?: string }>,
    listResourceTemplates: (params, options) => client.listResourceTemplates(params, toSdkRequestOptions(options)) as Promise<{ resourceTemplates: McpResourceTemplate[]; nextCursor?: string }>,
    readResource: (params, options) => client.readResource(params, toSdkRequestOptions(options)) as Promise<{ contents: McpResourceContents[] }>,
    subscribeResource: (params, options) => client.subscribeResource(params, toSdkRequestOptions(options)),
    unsubscribeResource: (params, options) => client.unsubscribeResource(params, toSdkRequestOptions(options)),
    listPrompts: (params, options) => client.listPrompts(params, toSdkRequestOptions(options)) as Promise<{ prompts: McpPrompt[]; nextCursor?: string }>,
    getPrompt: (params, options) => client.getPrompt(params, toSdkRequestOptions(options)) as Promise<McpPromptResult>,
    complete: (params, options) => client.complete(params, toSdkRequestOptions(options)),
    listTasks: (params, options) => client.experimental.tasks.listTasks(params?.cursor, toSdkRequestOptions(options)) as Promise<McpTaskPage>,
    getTask: (params, options) => client.experimental.tasks.getTask(params.taskId, toSdkRequestOptions(options)) as Promise<McpTask>,
    getTaskResult: (params, options) => client.experimental.tasks.getTaskResult(params.taskId, undefined, toSdkRequestOptions(options)),
    cancelTask: (params, options) => client.experimental.tasks.cancelTask(params.taskId, toSdkRequestOptions(options)) as Promise<McpTask>
  };
}

function createMcpSdkClient(options: {
  clientName?: string;
  clientVersion?: string;
  capabilities?: ClientCapabilities;
  elicitationHandler?: McpElicitationHandler;
  notificationHandler?: (notification: McpNotification) => void | Promise<void>;
}): Client {
  const client = new Client(
    {
      name: options.clientName ?? DEFAULT_CLIENT_NAME,
      version: options.clientVersion ?? DEFAULT_CLIENT_VERSION
    },
    {
      capabilities: options.capabilities ?? (options.elicitationHandler ? { elicitation: { form: {} } } : undefined)
    }
  );

  if (options.elicitationHandler) {
    client.setRequestHandler(ElicitRequestSchema, request => options.elicitationHandler!(request.params));
  }
  if (options.notificationHandler) {
    client.setNotificationHandler(NotificationSchema, notification => options.notificationHandler!({
      method: notification.method,
      params: notification.params as Record<string, unknown> | undefined
    }));
  }

  return client;
}

export function createManagedMcpHttpConnection(options: McpManagedHttpClientOptions): McpManagedConnection<McpHttpClientConnection> {
  const { reconnectOnToolCallError, healthCheck, ...connectionOptions } = options;

  return createManagedMcpConnection({
    url: options.url,
    reconnectOnToolCallError,
    healthCheck,
    connect: () => connectMcpHttpClient(connectionOptions)
  });
}

export function createManagedMcpStdioConnection(options: McpManagedStdioClientOptions): McpManagedConnection<McpStdioClientConnection> {
  const { reconnectOnToolCallError, healthCheck, ...connectionOptions } = options;

  return createManagedMcpConnection({
    url: `stdio://${options.command}`,
    reconnectOnToolCallError,
    healthCheck,
    connect: () => connectMcpStdioClient(connectionOptions)
  });
}

export function createManagedMcpConnection<Connection extends McpManagedConnectionHandle>(
  options: McpManagedConnectionOptions<Connection>
): McpManagedConnection<Connection> {
  return new ManagedMcpConnection(options);
}

export async function listAllMcpTools(client: McpToolClient): Promise<McpTool[]> {
  const tools: McpTool[] = [];
  let cursor: string | undefined;

  do {
    const page = await client.listTools(cursor ? { cursor } : undefined);
    tools.push(...page.tools);
    cursor = page.nextCursor;
  } while (cursor);

  return tools;
}

export async function listAllMcpResources(client: McpResourceClient, options?: McpRequestOptions): Promise<McpResource[]> {
  const resources: McpResource[] = [];
  let cursor: string | undefined;

  do {
    const page = await client.listResources(cursor ? { cursor } : undefined, options);
    resources.push(...page.resources);
    cursor = page.nextCursor;
  } while (cursor);

  return resources;
}

export async function listAllMcpResourceTemplates(client: McpResourceClient, options?: McpRequestOptions): Promise<McpResourceTemplate[]> {
  const templates: McpResourceTemplate[] = [];
  let cursor: string | undefined;

  do {
    const page = await client.listResourceTemplates(cursor ? { cursor } : undefined, options);
    templates.push(...page.resourceTemplates);
    cursor = page.nextCursor;
  } while (cursor);

  return templates;
}

export async function listAllMcpPrompts(client: McpPromptClient, options?: McpRequestOptions): Promise<McpPrompt[]> {
  const prompts: McpPrompt[] = [];
  let cursor: string | undefined;

  do {
    const page = await client.listPrompts(cursor ? { cursor } : undefined, options);
    prompts.push(...page.prompts);
    cursor = page.nextCursor;
  } while (cursor);

  return prompts;
}

class ManagedMcpConnection<Connection extends McpManagedConnectionHandle> implements McpManagedConnection<Connection> {
  private readonly listeners = new Set<McpManagedConnectionStatusListener>();
  private readonly reconnectOnToolCallError: boolean;
  private connection?: Connection;
  private connectPromise?: Promise<Connection>;
  private toolCache = new Map<string, { tool: McpTool; fingerprint: string }>();
  private status: McpManagedConnectionStatus;

  constructor(private readonly options: McpManagedConnectionOptions<Connection>) {
    this.reconnectOnToolCallError = options.reconnectOnToolCallError ?? true;
    this.status = {
      state: 'idle',
      updatedAt: nowIso(),
      url: options.url?.toString()
    };
  }

  async connect(): Promise<Connection> {
    if (this.connection && this.status.state === 'ready') {
      return this.connection;
    }

    return this.open('connecting');
  }

  async reconnect(): Promise<Connection> {
    const previous = this.connection;
    this.connection = undefined;

    if (previous) {
      await ignoreCloseError(previous.close());
    }

    return this.open('reconnecting');
  }

  async close(): Promise<void> {
    const current = this.connection;
    this.connection = undefined;
    this.toolCache = new Map();

    if (current) {
      await current.close();
    }

    this.setStatus({
      state: 'closed',
      error: undefined
    });
  }

  async terminateSession(): Promise<void> {
    const current = this.connection;
    if (current) {
      await current.terminateSession();
    }

    await this.close();
  }

  async healthCheck(): Promise<McpManagedConnectionStatus> {
    const connection = await this.ensureConnection();

    try {
      await this.runHealthCheck(connection);
      const lastHealthCheckedAt = nowIso();
      this.setStatus({
        state: 'ready',
        error: undefined,
        lastHealthCheckedAt
      });
      return this.getStatus();
    } catch (error) {
      this.setStatus({
        state: 'degraded',
        error: toError(error)
      });
      throw this.unavailable('MCP health check failed', error);
    }
  }

  async refreshTools(): Promise<McpToolRefreshResult> {
    const tools = await listAllMcpTools(this);
    const nextCache = new Map<string, { tool: McpTool; fingerprint: string }>();
    const added: McpTool[] = [];
    const updated: McpTool[] = [];
    const unchanged: McpTool[] = [];

    for (const tool of tools) {
      const fingerprint = stableStringify(tool);
      const previous = this.toolCache.get(tool.name);
      nextCache.set(tool.name, {
        tool,
        fingerprint
      });

      if (!previous) {
        added.push(tool);
      } else if (previous.fingerprint === fingerprint) {
        unchanged.push(tool);
      } else {
        updated.push(tool);
      }
    }

    const removed = [...this.toolCache.entries()]
      .filter(([name]) => !nextCache.has(name))
      .map(([, entry]) => entry.tool);

    this.toolCache = nextCache;
    this.setStatus({
      state: 'ready',
      error: undefined,
      lastToolRefreshAt: nowIso()
    });

    return {
      tools,
      added,
      updated,
      removed,
      unchanged
    };
  }

  async listTools(params?: { cursor?: string }, options?: McpRequestOptions): Promise<{ tools: McpTool[]; nextCursor?: string }> {
    return this.withReconnect(() => this.requireConnection().client.listTools(params, options), 'MCP listTools failed');
  }

  async callTool(params: { name: string; arguments?: JsonObject }, options?: McpRequestOptions): Promise<unknown> {
    return this.withReconnect(() => this.requireConnection().client.callTool(params, options), `MCP tool "${params.name}" failed`);
  }

  async listResources(params?: { cursor?: string }, options?: McpRequestOptions): Promise<{ resources: McpResource[]; nextCursor?: string }> {
    return this.withReconnect(() => this.resourceClient().listResources(params, options), 'MCP listResources failed');
  }

  async listResourceTemplates(params?: { cursor?: string }, options?: McpRequestOptions): Promise<{ resourceTemplates: McpResourceTemplate[]; nextCursor?: string }> {
    return this.withReconnect(() => this.resourceClient().listResourceTemplates(params, options), 'MCP listResourceTemplates failed');
  }

  async readResource(params: { uri: string }, options?: McpRequestOptions): Promise<{ contents: McpResourceContents[] }> {
    return this.withReconnect(() => this.resourceClient().readResource(params, options), `MCP resource "${params.uri}" failed`);
  }

  async subscribeResource(params: { uri: string }, options?: McpRequestOptions): Promise<unknown> {
    const client = this.resourceClient();
    if (!client.subscribeResource) {
      throw new Error('MCP resource subscriptions are not supported by this connection');
    }
    return this.withReconnect(() => client.subscribeResource!(params, options), `MCP subscribeResource "${params.uri}" failed`);
  }

  async unsubscribeResource(params: { uri: string }, options?: McpRequestOptions): Promise<unknown> {
    const client = this.resourceClient();
    if (!client.unsubscribeResource) {
      throw new Error('MCP resource subscriptions are not supported by this connection');
    }
    return this.withReconnect(() => client.unsubscribeResource!(params, options), `MCP unsubscribeResource "${params.uri}" failed`);
  }

  async listPrompts(params?: { cursor?: string }, options?: McpRequestOptions): Promise<{ prompts: McpPrompt[]; nextCursor?: string }> {
    return this.withReconnect(() => this.promptClient().listPrompts(params, options), 'MCP listPrompts failed');
  }

  async getPrompt(params: { name: string; arguments?: Record<string, string> }, options?: McpRequestOptions): Promise<McpPromptResult> {
    return this.withReconnect(() => this.promptClient().getPrompt(params, options), `MCP prompt "${params.name}" failed`);
  }

  async complete(params: { ref: { type: 'ref/prompt'; name: string } | { type: 'ref/resource'; uri: string }; argument: { name: string; value: string } }, options?: McpRequestOptions): Promise<unknown> {
    const client = this.promptClient();
    if (!client.complete) {
      throw new Error('MCP prompt completion is not supported by this connection');
    }
    return this.withReconnect(() => client.complete!(params, options), 'MCP prompt completion failed');
  }

  async listTasks(params?: { cursor?: string }, options?: McpRequestOptions): Promise<McpTaskPage> {
    return this.withReconnect(() => this.taskClient().listTasks(params, options), 'MCP listTasks failed');
  }

  async getTask(params: { taskId: string }, options?: McpRequestOptions): Promise<McpTask> {
    return this.withReconnect(() => this.taskClient().getTask(params, options), `MCP task "${params.taskId}" failed`);
  }

  async getTaskResult(params: { taskId: string }, options?: McpRequestOptions): Promise<unknown> {
    return this.withReconnect(() => this.taskClient().getTaskResult(params, options), `MCP task result "${params.taskId}" failed`);
  }

  async cancelTask(params: { taskId: string }, options?: McpRequestOptions): Promise<McpTask> {
    return this.withReconnect(() => this.taskClient().cancelTask(params, options), `MCP task cancellation "${params.taskId}" failed`);
  }

  getConnection(): Connection | undefined {
    return this.connection;
  }

  getStatus(): McpManagedConnectionStatus {
    return {
      ...this.status
    };
  }

  subscribe(listener: McpManagedConnectionStatusListener): () => void {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }

  private async ensureConnection(): Promise<Connection> {
    if (this.connection && this.status.state === 'ready') {
      return this.connection;
    }

    return this.open(this.status.state === 'idle' ? 'connecting' : 'reconnecting');
  }

  private requireConnection(): Connection {
    if (!this.connection) {
      throw this.unavailable('MCP connection is not available');
    }

    return this.connection;
  }

  private resourceClient(): McpResourceClient {
    const client = this.requireConnection().client as unknown as McpResourceClient;
    if (typeof client.listResources !== 'function' || typeof client.listResourceTemplates !== 'function' || typeof client.readResource !== 'function') {
      throw new Error('MCP resources are not supported by this connection');
    }
    return client;
  }

  private promptClient(): McpPromptClient {
    const client = this.requireConnection().client as unknown as McpPromptClient;
    if (typeof client.listPrompts !== 'function' || typeof client.getPrompt !== 'function') {
      throw new Error('MCP prompts are not supported by this connection');
    }
    return client;
  }

  private taskClient(): McpTaskClient {
    const client = this.requireConnection().client as unknown as McpTaskClient;
    if (typeof client.listTasks !== 'function' || typeof client.getTask !== 'function' || typeof client.getTaskResult !== 'function' || typeof client.cancelTask !== 'function') {
      throw new Error('MCP tasks are not supported by this connection');
    }
    return client;
  }

  private async withReconnect<T>(operation: () => Promise<T>, message: string): Promise<T> {
    await this.ensureConnection();

    try {
      return await operation();
    } catch (error) {
      if (!this.reconnectOnToolCallError) {
        this.setStatus({
          state: 'degraded',
          error: toError(error)
        });
        throw error;
      }

      const shouldReconnect = await this.shouldReconnectAfterOperationError(error);
      if (!shouldReconnect) {
        throw error;
      }

      await this.reconnect();

      try {
        return await operation();
      } catch (retryError) {
        this.setStatus({
          state: 'failed',
          error: toError(retryError)
        });
        throw this.unavailable(message, retryError);
      }
    }
  }

  private open(nextState: 'connecting' | 'reconnecting'): Promise<Connection> {
    if (this.connectPromise) {
      return this.connectPromise;
    }

    this.setStatus({
      state: nextState,
      error: undefined
    });

    this.connectPromise = this.options.connect()
      .then(connection => {
        this.connection = connection;
        this.setStatus({
          state: 'ready',
          error: undefined,
          lastConnectedAt: nowIso()
        });
        return connection;
      })
      .catch(error => {
        this.connection = undefined;
        this.setStatus({
          state: 'failed',
          error: toError(error)
        });
        throw this.unavailable('MCP connection failed', error);
      })
      .finally(() => {
        this.connectPromise = undefined;
      });

    return this.connectPromise;
  }

  private async shouldReconnectAfterOperationError(error: unknown): Promise<boolean> {
    const current = this.connection;
    if (!current) {
      this.setStatus({
        state: 'degraded',
        error: toError(error)
      });
      return true;
    }

    try {
      await this.runHealthCheck(current);
      this.setStatus({
        state: 'ready',
        error: undefined,
        lastHealthCheckedAt: nowIso()
      });
      return false;
    } catch {
      this.setStatus({
        state: 'degraded',
        error: toError(error)
      });
      return true;
    }
  }

  private async runHealthCheck(connection: Connection): Promise<void> {
    if (this.options.healthCheck) {
      await this.options.healthCheck(connection);
      return;
    }

    await defaultMcpHealthCheck(connection);
  }

  private setStatus(patch: Partial<McpManagedConnectionStatus> & { state: McpManagedConnectionState }): void {
    this.status = {
      ...this.status,
      ...patch,
      updatedAt: nowIso()
    };

    const snapshot = this.getStatus();
    for (const listener of this.listeners) {
      listener(snapshot);
    }
  }

  private unavailable(message: string, cause?: unknown): McpConnectionUnavailableError {
    return new McpConnectionUnavailableError(message, this.getStatus(), cause);
  }
}

export function mapMcpToolBase(tool: McpTool, runtime: 'server' | 'client', options: McpToolMappingOptions = {}) {
  const name = options.mapToolName?.(tool) ?? `${options.namePrefix ?? DEFAULT_MCP_TOOL_NAME_PREFIX}${tool.name}`;

  return {
    toolId: options.mapToolId?.(tool, name) ?? `${runtime}:${name}`,
    modelName: options.mapToolModelName?.(tool, name) ?? createToolModelName(runtime, name),
    name,
    description: tool.description ?? `Remote MCP tool "${tool.name}"`,
    inputSchema: toJsonSchema(tool.inputSchema),
    resultSchema: options.resultSchema ?? DEFAULT_MCP_RESULT_SCHEMA,
    timeoutMs: options.timeoutMs,
    metadata: {
      mcp: {
        toolName: tool.name
      }
    }
  };
}

export function toJsonSchema(schema: unknown): JSONSchema {
  if (schema && typeof schema === 'object' && !Array.isArray(schema)) {
    return schema as JSONSchema;
  }

  return {
    type: 'object',
    additionalProperties: true
  };
}

export function toJsonValue(value: unknown): JsonValue {
  if (value === null || typeof value === 'string' || typeof value === 'boolean') {
    return value;
  }

  if (typeof value === 'number') {
    if (!Number.isFinite(value)) {
      throw new Error('MCP tool result contains a non-finite number');
    }

    return value;
  }

  if (Array.isArray(value)) {
    return value.map(item => toJsonValue(item));
  }

  if (value && typeof value === 'object') {
    return Object.entries(value as Record<string, unknown>).reduce<JsonObject>((result, [key, item]) => {
      if (item !== undefined) {
        result[key] = toJsonValue(item);
      }
      return result;
    }, {});
  }

  throw new Error(`MCP tool result is not JSON serializable: ${typeof value}`);
}

export function createToolModelName(runtime: 'server' | 'client', name: string): string {
  const base = `${runtime}__${sanitizeModelName(name)}`;
  if (base.length <= 64) {
    return base;
  }

  const hash = hashString(name);
  return `${base.slice(0, 63 - hash.length)}_${hash}`;
}

function sanitizeModelName(name: string): string {
  const sanitized = name.replace(/[^a-zA-Z0-9_-]/g, '_').replace(/_+/g, '_').replace(/^_+|_+$/g, '');
  return sanitized || 'tool';
}

function hashString(value: string): string {
  let hash = 0;
  for (let index = 0; index < value.length; index += 1) {
    hash = (Math.imul(31, hash) + value.charCodeAt(index)) | 0;
  }

  return Math.abs(hash).toString(36);
}

async function defaultMcpHealthCheck(connection: McpManagedConnectionHandle): Promise<void> {
  const client = connection.client as McpToolClient & { ping?: () => Promise<unknown> };
  if (typeof client.ping === 'function') {
    await client.ping();
    return;
  }

  await client.listTools();
}

function toSdkRequestOptions(options?: McpRequestOptions): McpSdkRequestOptions | undefined {
  if (!options) {
    return undefined;
  }

  return {
    signal: options.signal,
    timeout: options.timeoutMs,
    maxTotalTimeout: options.maxTotalTimeoutMs,
    onprogress: options.onProgress
  };
}

async function ignoreCloseError(closePromise: Promise<void>): Promise<void> {
  try {
    await closePromise;
  } catch {
    // Reconnect should not be blocked by cleanup failures from a stale transport.
  }
}

function toError(error: unknown): Error {
  if (error instanceof Error) {
    return error;
  }

  return new Error(String(error));
}
