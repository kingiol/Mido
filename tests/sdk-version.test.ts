import { readFileSync } from 'node:fs';
import { join } from 'node:path';

import {
  MIDO_PROTOCOL_VERSION as aguiProtocolVersion,
  MIDO_SDK_VERSION as aguiSdkVersion
} from '@mido-agent/protocol-agui';
import {
  MIDO_PROTOCOL_VERSION as clientCoreProtocolVersion,
  MIDO_SDK_VERSION as clientCoreSdkVersion
} from '@mido-agent/client-core';
import {
  MIDO_PROTOCOL_VERSION as clientWebProtocolVersion,
  MIDO_SDK_VERSION as clientWebSdkVersion
} from '@mido-agent/client-web';
import {
  MIDO_PROTOCOL_VERSION as mcpProtocolVersion,
  MIDO_SDK_VERSION as mcpSdkVersion
} from '@mido-agent/mcp-core';
import {
  MIDO_PROTOCOL_VERSION,
  MIDO_SDK_VERSION
} from '@mido-agent/protocol-core';

const repoRoot = process.cwd();
const rootPackageJson = JSON.parse(readFileSync(join(repoRoot, 'package.json'), 'utf8')) as { version: string };

describe('SDK version exports', () => {
  it('exports the root SDK version from every public TypeScript package', () => {
    expect([
      MIDO_SDK_VERSION,
      aguiSdkVersion,
      clientCoreSdkVersion,
      clientWebSdkVersion,
      mcpSdkVersion,
    ]).toEqual(Array(5).fill(rootPackageJson.version));
  });

  it('exports the stable protocol version from every public TypeScript package', () => {
    expect([
      MIDO_PROTOCOL_VERSION,
      aguiProtocolVersion,
      clientCoreProtocolVersion,
      clientWebProtocolVersion,
      mcpProtocolVersion,
    ]).toEqual(Array(5).fill('mido.protocol.v1'));
  });
});
