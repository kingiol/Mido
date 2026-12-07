// @vitest-environment jsdom

import { act, renderHook, waitFor } from '@testing-library/react';

import { createAgentClient, type AgentTransport } from '@mido-agent/client-core';
import {
  createBrowserAutomationTools,
  createAgentEndpointTransport,
  createBrowserSseTransport,
  usePendingInteractiveTools
} from '@mido-agent/client-web';
import type { CoreEvent, RunResumeRequest, RunStartRequest } from '@mido-agent/protocol-core';

const approvalSchema = {
  type: 'object',
  additionalProperties: false,
  properties: {
    approved: { type: 'boolean' }
  },
  required: ['approved']
} as const;

describe('client-web', () => {
  it('exposes pending interactive tools through hooks', async () => {
    const resumeRequests: RunResumeRequest[] = [];
    const transport: AgentTransport = {
      async startRun(_request: RunStartRequest) {
        return streamOf([
          createEvent('RUN_STARTED', {}),
          createEvent('TOOL_CALL_END', {
            toolCallId: 'tool-1',
            toolId: 'client:confirm',
            toolName: 'confirm',
            modelName: 'client__confirm',
            toolRuntime: 'client',
            executionPolicy: 'client_interactive',
            args: { approved: false }
          }),
          createEvent('RUN_FINISHED', {
            finishReason: 'awaiting_client_tool',
            pendingToolCallId: 'tool-1',
            pendingToolCallIds: ['tool-1']
          })
        ]);
      },
      async resume(request: RunResumeRequest) {
        resumeRequests.push(request);
        return streamOf([
          createEvent('TOOL_RESULT', {
            toolCallId: 'tool-1',
            toolName: 'confirm',
            output: request.toolResult.output
          }),
          createEvent('RUN_FINISHED', {
            finishReason: 'completed'
          })
        ]);
      }
    };

    const client = createAgentClient({ transport });
    client.registerClientTool({
      name: 'confirm',
      description: 'User confirmation',
      executionPolicy: 'client_interactive',
      inputSchema: approvalSchema,
      resultSchema: approvalSchema,
      execute: async () => ({ approved: true })
    });

    const { result } = renderHook(() => usePendingInteractiveTools(client));

    await act(async () => {
      await client.startRun({ messages: [] });
    });

    await waitFor(() => {
      expect(result.current).toHaveLength(1);
    });

    await act(async () => {
      await client.approveToolCall('tool-1');
    });

    await waitFor(() => {
      expect(result.current).toHaveLength(0);
    });
    expect(resumeRequests).toHaveLength(1);
  });

  it('parses SSE event streams over fetch transport', async () => {
    const transport = createBrowserSseTransport({
      runUrl: '/run',
      resumeUrl: '/resume',
      fetch: async () =>
        new Response(
          toReadableStream(
            [
              `data: ${JSON.stringify(createEvent('RUN_STARTED', {}))}\n\n`,
              `data: ${JSON.stringify(createEvent('RUN_FINISHED', { finishReason: 'completed' }))}\n\n`
            ].join('')
          ),
          {
            status: 200,
            headers: { 'content-type': 'text/event-stream' }
          }
        )
    });

    const events = await collect(await transport.startRun({ messages: [] }));
    expect(events.map(event => event.type)).toEqual(['RUN_STARTED', 'RUN_FINISHED']);
  });

  it('uses the selected local or remote endpoint with the same transport contract', async () => {
    const requests: string[] = [];
    const transport = createAgentEndpointTransport({
      endpoint: { id: 'local', kind: 'local', baseUrl: 'http://127.0.0.1:3030' },
      fetch: async (input) => {
        requests.push(String(input));
        return new Response(
          toReadableStream(`data: ${JSON.stringify(createEvent('RUN_FINISHED', { finishReason: 'completed' }))}\n\n`),
          { status: 200, headers: { 'content-type': 'text/event-stream' } }
        );
      }
    });

    await collect(await transport.startRun({ messages: [] }));
    transport.setEndpoint({ id: 'remote', kind: 'remote', baseUrl: 'https://agent.example.com/' });
    await collect(await transport.startRun({ messages: [] }));

    expect(requests).toEqual([
      'http://127.0.0.1:3030/api/run',
      'https://agent.example.com/api/run'
    ]);
    expect(transport.getEndpoint().kind).toBe('remote');
  });

  it('keeps browser automation tools in the browser package', async () => {
    const calls: string[] = [];
    const tools = createBrowserAutomationTools({
      open: async ({ url }) => {
        calls.push(`open:${url}`);
        return { pageId: 'page-1', url };
      },
      snapshot: async () => ({ pageId: 'page-1' }),
      click: async ({ target }) => {
        calls.push(`click:${target}`);
        return { clicked: true };
      },
      type: async () => ({ typed: true }),
      wait: async () => ({ waited: true }),
      screenshot: async () => ({ mimeType: 'image/png' }),
      extract: async () => ({ data: {} })
    });

    const open = tools.find(tool => tool.name === 'browser_open');
    const click = tools.find(tool => tool.name === 'browser_click');
    await expect(open?.execute?.({ url: 'https://example.com' })).resolves.toMatchObject({ pageId: 'page-1' });
    await expect(click?.execute?.({ target: 'button[name=save]' })).resolves.toEqual({ clicked: true });
    expect(click?.executionPolicy).toBe('client_interactive');
    expect(calls).toEqual(['open:https://example.com', 'click:button[name=save]']);
  });
});

function createEvent<T extends CoreEvent['type']>(type: T, payload: Omit<Extract<CoreEvent, { type: T }>, 'type' | 'eventId' | 'runId' | 'messageId' | 'sequence' | 'timestamp'>): CoreEvent {
  return {
    type,
    eventId: `evt-${Math.random()}`,
    runId: 'run-1',
    messageId: 'msg-1',
    sequence: 1,
    timestamp: new Date().toISOString(),
    ...payload
  } as CoreEvent;
}

function streamOf(events: CoreEvent[]): AsyncIterable<CoreEvent> {
  return {
    async *[Symbol.asyncIterator]() {
      for (const event of events) {
        yield event;
      }
    }
  };
}

async function collect<T>(stream: AsyncIterable<T>): Promise<T[]> {
  const items: T[] = [];
  for await (const item of stream) {
    items.push(item);
  }
  return items;
}

function toReadableStream(text: string) {
  return new ReadableStream<Uint8Array>({
    start(controller) {
      controller.enqueue(new TextEncoder().encode(text));
      controller.close();
    }
  });
}
