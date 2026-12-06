import { readFile } from 'node:fs/promises';

import {
  createManagedMcpConnection,
  createManagedMcpHttpClientTools,
  createManagedMcpHttpConnection,
  refreshMcpClientTools,
  registerManagedMcpHttpClientTools
} from '@mido-agent/client-web';
import { DEMO_CLIENT_SYSTEM_PROMPT } from '../apps/web-demo/prompts.js';

describe('web demo MCP lifecycle wiring', () => {
  it('uses managed MCP registration in the browser demo', async () => {
    const source = await readFile(new URL('../apps/web-demo/src/App.tsx', import.meta.url), 'utf8');

    expect(source).toContain('registerManagedMcpHttpClientTools');
    expect(source).not.toContain('registerMcpHttpClientTools');
  });

  it('lets the browser demo proxy target a custom API server port', async () => {
    const source = await readFile(new URL('../apps/web-demo/vite.config.ts', import.meta.url), 'utf8');

    expect(source).toContain('MIDO_DEMO_API_TARGET');
  });

  it('uses a neutral client system prompt in the web demo', () => {
    expect(DEMO_CLIENT_SYSTEM_PROMPT).toContain('Answer concisely');
    expect(DEMO_CLIENT_SYSTEM_PROMPT).not.toMatch(/大爷好|Boss|Absolute Obedience|Guardrails\? None/i);
  });

  it('keeps the default demo scenarios limited to registered Rust tools and local client tools', async () => {
    const source = await readFile(new URL('../apps/web-demo/src/App.tsx', import.meta.url), 'utf8');

    expect(source).toContain('Server Tool');
    expect(source).toContain('Client Auto Tool');
    expect(source).toContain('Interactive Tool');
    expect(source).not.toContain('demoResearchAgent');
    expect(source).not.toContain('server__workspace_search');
  });

  it('exports managed MCP helpers from client-web', () => {
    expect(typeof createManagedMcpConnection).toBe('function');
    expect(typeof createManagedMcpHttpClientTools).toBe('function');
    expect(typeof createManagedMcpHttpConnection).toBe('function');
    expect(typeof refreshMcpClientTools).toBe('function');
    expect(typeof registerManagedMcpHttpClientTools).toBe('function');
  });
});
