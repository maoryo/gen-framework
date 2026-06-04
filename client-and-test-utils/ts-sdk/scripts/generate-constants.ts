import {execFile} from 'node:child_process';
import {readFileSync, writeFileSync} from 'node:fs';
import {resolve, dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
import {promisify} from 'node:util';

const execFileAsync = promisify(execFile);
const __dirname = dirname(fileURLToPath(import.meta.url));
const METACOMPUTER_ROOT = resolve(__dirname, '../../../..');

const HEADER =
  '// This file is auto-generated from Rust source-of-truth constants.\n// Regenerate with: yarn generate:constants\n\n';

function tsString(value: string): string {
  const escaped = JSON.stringify(value);
  if (!value.includes("'")) return `'${escaped.slice(1, -1)}'`;
  return escaped;
}

interface RustSnapshot {
  readonly rpc_protocol_version: string;
  readonly rpc_protocol_version_header_name: string;
  readonly default_bip44_derivation_path: string;
  readonly external_activation_version: number;
  readonly default_chain_id: number;
  readonly payload_encoding_version: number;
  readonly default_valid_until_block: string;
  readonly max_validity_window: string;
  readonly gvm_component_id_hrp: string;
  readonly gvm_root_len_in_bytes: number;
  readonly component_type_index_len_in_bytes: number;
  readonly contract_version_latest: number;
  readonly account_component_index: number;
  readonly root_component_type_index: number;
  readonly gen_coin_type: number;
  readonly faucet_seed: string;
  readonly faucet_entity_id: string;
  readonly genesis_ft_entity_id: string;
  readonly genesis_ft_holder_component_type_index: number;
  readonly genesis_ft_push_index: number;
}

async function fetchRustConstants(): Promise<RustSnapshot> {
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
  return JSON.parse(stdout) as RustSnapshot;
}

function generateWireInternalConstants(rust: RustSnapshot): string {
  return (
    HEADER +
    `export const GVM_COMPONENT_ID_HRP = ${tsString(rust.gvm_component_id_hrp)};\n` +
    `export const GVM_ROOT_LEN_IN_BYTES = ${rust.gvm_root_len_in_bytes};\n` +
    `export const COMPONENT_TYPE_INDEX_LEN_IN_BYTES = ${rust.component_type_index_len_in_bytes};\n`
  );
}

function generateRpcTypesConstants(rust: RustSnapshot): string {
  return (
    HEADER +
    `export const RPC_PROTOCOL_VERSION = ${tsString(rust.rpc_protocol_version)};\n` +
    `export const RPC_PROTOCOL_VERSION_HEADER_NAME = ${tsString(rust.rpc_protocol_version_header_name)};\n`
  );
}

function generateSignerConstants(rust: RustSnapshot): string {
  return (
    HEADER +
    `export const DEFAULT_EXTERNAL_ACTIVATION_VERSION = ${rust.external_activation_version};\n` +
    `export const DEFAULT_EXTERNAL_ACTIVATION_CHAIN_ID = ${rust.default_chain_id};\n` +
    `export const DEFAULT_EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION = ${rust.payload_encoding_version};\n` +
    `export const DEFAULT_MAX_EXTERNAL_ACTIVATION_VALIDITY_WINDOW_IN_BLOCKS = ${rust.max_validity_window}n;\n` +
    `export const DEFAULT_EXTERNAL_ACTIVATION_VALID_UNTIL_BLOCK = ${rust.default_valid_until_block}n;\n` +
    `export const DEFAULT_BIP44_DERIVATION_PATH = ${tsString(rust.default_bip44_derivation_path)};\n` +
    `export const GEN_COIN_TYPE = ${rust.gen_coin_type};\n`
  );
}

function generatePayloadsConstants(rust: RustSnapshot): string {
  return (
    HEADER +
    `export const CONTRACT_VERSION_LATEST = ${rust.contract_version_latest};\n` +
    `export const ACCOUNT_COMPONENT_INDEX = ${rust.account_component_index};\n` +
    `export const ROOT_COMPONENT_TYPE_INDEX = ${rust.root_component_type_index};\n`
  );
}

function generateClientSdkConstants(rust: RustSnapshot): string {
  return (
    HEADER +
    `export const FAUCET_SEED = ${tsString(rust.faucet_seed)};\n` +
    `export const FAUCET_ENTITY_ID =\n  ${tsString(rust.faucet_entity_id)};\n` +
    `export const GENESIS_FT_ENTITY_ID =\n  ${tsString(rust.genesis_ft_entity_id)};\n` +
    `export const GENESIS_FT_HOLDER_COMPONENT_TYPE_INDEX = ${rust.genesis_ft_holder_component_type_index};\n` +
    `export const GENESIS_FT_PUSH_INDEX = ${rust.genesis_ft_push_index};\n`
  );
}

interface GeneratedFile {
  path: string;
  content: string;
  label: string;
}

function buildFileList(rust: RustSnapshot): GeneratedFile[] {
  return [
    {
      path: resolve(
        __dirname,
        '../packages/wire-internal/src/generated-constants.ts',
      ),
      content: generateWireInternalConstants(rust),
      label: 'packages/wire-internal/src/generated-constants.ts',
    },
    {
      path: resolve(
        __dirname,
        '../packages/rpc-types/src/generated-constants.ts',
      ),
      content: generateRpcTypesConstants(rust),
      label: 'packages/rpc-types/src/generated-constants.ts',
    },
    {
      path: resolve(__dirname, '../packages/signer/src/generated-constants.ts'),
      content: generateSignerConstants(rust),
      label: 'packages/signer/src/generated-constants.ts',
    },
    {
      path: resolve(
        __dirname,
        '../packages/payloads/src/generated-constants.ts',
      ),
      content: generatePayloadsConstants(rust),
      label: 'packages/payloads/src/generated-constants.ts',
    },
    {
      path: resolve(
        __dirname,
        '../packages/client-sdk/src/generated-constants.ts',
      ),
      content: generateClientSdkConstants(rust),
      label: 'packages/client-sdk/src/generated-constants.ts',
    },
  ];
}

async function main() {
  const isTest = process.argv.includes('--test');

  const rust = await fetchRustConstants();
  const files = buildFileList(rust);

  if (isTest) {
    let failed = false;
    for (const file of files) {
      try {
        const existing = readFileSync(file.path, 'utf-8');
        if (existing !== file.content) {
          console.error(
            `FAIL: ${file.label} is out of date. Run \`yarn generate:constants\` to update.`,
          );
          failed = true;
        }
      } catch {
        console.error(
          `FAIL: ${file.label} does not exist. Run \`yarn generate:constants\` to create it.`,
        );
        failed = true;
      }
    }

    if (failed) process.exit(1);
    console.log('OK: Generated constant files are up to date.');
    return;
  }

  for (const file of files) {
    writeFileSync(file.path, file.content);
    console.log(`  -> ${file.label}`);
  }
  console.log(`Generated ${files.length} constant files from Rust.`);
}

void main().catch((error: unknown) => {
  console.error(error);
  process.exit(1);
});
