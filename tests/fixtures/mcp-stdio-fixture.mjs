import readline from 'node:readline';

const input = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
let nextServerRequestId = 100;
const pending = new Map();

function send(message) {
  process.stdout.write(`${JSON.stringify(message)}\n`);
}

function result(id, value) {
  send({ jsonrpc: '2.0', id, result: value });
}

input.on('line', async line => {
  const request = JSON.parse(line);
  if (request.method === 'notifications/initialized' || request.method === 'notifications/cancelled') return;
  if (!request.method) return;
  if (request.id >= 100) {
    pending.set(request.id, request);
    return;
  }
  if (request.method === 'initialize') {
    result(request.id, {
      protocolVersion: '2025-06-18',
      capabilities: { tools: {}, resources: {}, prompts: {}, elicitation: { form: {} } },
      serverInfo: { name: 'stdio-fixture', version: '1.0.0' }
    });
    return;
  }
  if (request.method === 'tools/list') {
    result(request.id, { tools: [{ name: 'lookup', description: 'Lookup', inputSchema: { type: 'object' } }] });
    return;
  }
  if (request.method === 'tools/call') {
    send({ jsonrpc: '2.0', method: 'notifications/progress', params: { progressToken: request.params?._meta?.progressToken ?? request.id, progress: 0.5, total: 1, message: 'halfway' } });
    if (request.params?.arguments?.cancel) return;
    const elicitationId = nextServerRequestId++;
    send({ jsonrpc: '2.0', id: elicitationId, method: 'elicitation/create', params: { message: 'Confirm lookup', requestedSchema: { type: 'object', properties: { answer: { type: 'string' } } } } });
    pending.set(elicitationId, { request, responseId: request.id });
    return;
  }
  if (request.method === 'resources/list') {
    result(request.id, { resources: [{ uri: 'memo://one', name: 'One', mimeType: 'text/plain' }] });
    return;
  }
  if (request.method === 'resources/read') {
    result(request.id, { contents: [{ uri: request.params.uri, mimeType: 'text/plain', text: 'hello' }] });
    return;
  }
  if (request.method === 'prompts/list') {
    result(request.id, { prompts: [{ name: 'greet', arguments: [{ name: 'name', required: true }] }] });
    return;
  }
  if (request.method === 'prompts/get') {
    result(request.id, { description: 'Greeting', messages: [{ role: 'user', content: { type: 'text', text: `Hello ${request.params.arguments?.name ?? 'friend'}` } }] });
    return;
  }
  if (request.method === 'resources/templates/list') {
    result(request.id, { resourceTemplates: [] });
  }
});

input.on('line', line => {
  const response = JSON.parse(line);
  if (!response.id || !response.result) return;
  const pendingRequest = pending.get(response.id);
  if (!pendingRequest) return;
  pending.delete(response.id);
  if (pendingRequest.responseId) {
    result(pendingRequest.responseId, { content: [{ type: 'text', text: response.result.content?.answer ?? 'ok' }] });
  }
});
