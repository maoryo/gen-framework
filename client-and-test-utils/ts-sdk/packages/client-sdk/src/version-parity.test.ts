import assert from 'node:assert/strict';
import {execFile} from 'node:child_process';
import {resolve} from 'node:path';
import test from 'node:test';
import {fileURLToPath} from 'node:url';
import {promisify} from 'node:util';

import {
  DEFAULT_BIP44_DERIVATION_PATH,
  DEFAULT_EXTERNAL_ACTIVATION_CHAIN_ID,
  DEFAULT_EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION,
  DEFAULT_EXTERNAL_ACTIVATION_VALID_UNTIL_BLOCK,
  DEFAULT_EXTERNAL_ACTIVATION_VERSION,
} from '@gen/signer';
import {
  RPC_PROTOCOL_VERSION,
  RPC_PROTOCOL_VERSION_HEADER_NAME,
} from '@gen/rpc-types';

const execFileAsync = promisify(execFile);
const METACOMPUTER_ROOT = resolve(
  fileURLToPath(new URL('../../../../../../', import.meta.url)),
);

interface VersionParitySnapshot {
  readonly rpc_protocol_version: string;
  readonly rpc_protocol_version_header_name: string;
  readonly default_bip44_derivation_path: string;
  readonly external_activation_version: number;
  readonly default_chain_id: number;
  readonly payload_encoding_version: number;
  readonly default_valid_until_block: string;
}

function buildVersionParitySnapshot(): VersionParitySnapshot {
  return {
    rpc_protocol_version: RPC_PROTOCOL_VERSION,
    rpc_protocol_version_header_name: RPC_PROTOCOL_VERSION_HEADER_NAME,
    default_bip44_derivation_path: DEFAULT_BIP44_DERIVATION_PATH,
    external_activation_version: DEFAULT_EXTERNAL_ACTIVATION_VERSION,
    default_chain_id: DEFAULT_EXTERNAL_ACTIVATION_CHAIN_ID,
    payload_encoding_version:
      DEFAULT_EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION,
    default_valid_until_block:
      DEFAULT_EXTERNAL_ACTIVATION_VALID_UNTIL_BLOCK.toString(),
  };
}

async function runRustVersionParity(): Promise<VersionParitySnapshot> {
  const {stdout} = await execFileAsync(
    'cargo',
    [
      'run',
      '-p',
      'client-sdk',
      '--bin',
      'ts_runtime_defaults_parity',
      '--quiet',
    ],
    {
      cwd: METACOMPUTER_ROOT,
      encoding: 'utf8',
      timeout: 20 * 60 * 1000,
      maxBuffer: 64 * 1024 * 1024,
    },
  );
  return JSON.parse(stdout) as VersionParitySnapshot;
}

void test('Rust and TypeScript keep version-sensitive defaults aligned', async () => {
  const [rust, ts] = await Promise.all([
    runRustVersionParity(),
    Promise.resolve(buildVersionParitySnapshot()),
  ]);
  assert.deepEqual(ts, rust);
});
