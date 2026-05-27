import assert from 'node:assert/strict';
import {execFile} from 'node:child_process';
import {resolve} from 'node:path';
import {test} from 'node:test';
import {fileURLToPath} from 'node:url';
import {promisify} from 'node:util';

import {GenRpcClient, type JsonRpcTransport} from '@gen/rpc-client';
import type {
  ActivationId,
  ActivationInfo,
  Base64Bytes,
  EntityId,
  GvmAccount,
  GvmComponentId,
  GvmContract,
  GvmContractCodeId,
  H256,
  U64String,
  U128String,
} from '@gen/rpc-types';
import {base64ToBytes, bytesToHex, hexToBytes} from '@gen/signer';

import {
  GenClient,
  GenClientConfig,
  RiscvCodeArtifact,
  buildCreateAccountPayload,
  buildActivationPayload,
  buildDeployPayload,
  buildFaucetTransferPayload,
  buildInstallPayload,
  buildPushPayload,
  faucetEntityId,
  genesisFungibleTokenCodeId,
  genesisFungibleTokenContract,
  genesisFungibleTokenEntityId,
  genesisFungibleTokenHolderComponentId,
} from './index.js';
import {TraceOutcome} from './trace-outcome.js';

interface PayloadParityPayload {
  readonly component_id: string;
  readonly function: string;
  readonly args_hex: string;
}

interface RustPayloadParitySnapshot {
  readonly genesis: {
    readonly faucet_entity_id: string;
    readonly genesis_ft_entity_id: string;
    readonly genesis_ft_contract: string;
    readonly genesis_ft_code_id: string;
    readonly faucet_ft_holder_component_id: string;
  };
  readonly push: {
    readonly pusher_entity_id_hex: string;
    readonly artifacts: readonly {
      readonly name: string;
      readonly elf_hex: string;
      readonly abi: {
        readonly contract_name: string;
        readonly methods: readonly {
          readonly name: string;
          readonly access_modifier:
            | 'public'
            | 'view'
            | 'owner'
            | 'private'
            | 'runtime_only';
          readonly is_async: boolean;
          readonly min_gas?: string | null;
          readonly max_gas?: string | null;
        }[];
      };
    }[];
    readonly payload: PayloadParityPayload;
    readonly expected_artifact_count: number;
    readonly result_component_code_ids_hex: string;
    readonly expected_component_code_ids: readonly string[];
    readonly expected_contract_code_id: string;
  };
  readonly deploy: {
    readonly account: string;
    readonly contract_code_id: string;
    readonly deploy_input_hex: string;
    readonly payload: PayloadParityPayload;
    readonly new_component_hex: string;
    readonly expected_root: string;
    readonly expected_component_id: string;
  };
  readonly install: {
    readonly account: string;
    readonly root: string;
    readonly component_type_index: number;
    readonly install_input_hex: string;
    readonly payload: PayloadParityPayload;
    readonly new_component_hex: string;
    readonly expected_component_id: string;
  };
  readonly create_account: {
    readonly target_account: string;
    readonly payload: PayloadParityPayload;
  };
  readonly activation_call: {
    readonly component_id: string;
    readonly function: string;
    readonly args_hex: string;
    readonly payload: PayloadParityPayload;
  };
  readonly faucet_transfer: {
    readonly recipient_account: string;
    readonly amount: string;
    readonly with_confirmation: boolean;
    readonly tag: number;
    readonly payload: PayloadParityPayload;
  };
  readonly faucet_transfer_with_confirmation: {
    readonly recipient_account: string;
    readonly amount: string;
    readonly with_confirmation: boolean;
    readonly tag: number;
    readonly payload: PayloadParityPayload;
  };
}

class MockTransport implements JsonRpcTransport {
  readonly calls: Array<{readonly method: string; readonly params: unknown[]}> =
    [];

  request<T>(method: string, params: unknown[]): Promise<T> {
    this.calls.push({method, params});
    return Promise.resolve(`0x${'11'.repeat(64)}` as T);
  }
}

const METACOMPUTER_ROOT = resolve(
  fileURLToPath(new URL('../../../../../../', import.meta.url)),
);
const execFileAsync = promisify(execFile);
let rustPayloadParityPromise: Promise<RustPayloadParitySnapshot> | undefined;

function payloadShape(payload: {
  readonly componentId: string;
  readonly function: string;
  readonly argsBytes: Uint8Array;
}) {
  return {
    componentId: payload.componentId,
    function: payload.function,
    argsHex: bytesToHex(payload.argsBytes),
  };
}

function assertPayloadMatches(
  payload: {
    readonly componentId: string;
    readonly function: string;
    readonly argsBytes: Uint8Array;
  },
  expected: PayloadParityPayload,
): void {
  assert.deepEqual(payloadShape(payload), {
    componentId: expected.component_id,
    function: expected.function,
    argsHex: expected.args_hex,
  });
}

function makeOutcome(resultHex: string): TraceOutcome {
  const terminalInfo: ActivationInfo = {
    activation: {},
    activation_type: 'GVM',
    continuations: [],
    end_block: '1' as U64String,
    events: [],
    from: `0x${'00'.repeat(32)}` as H256,
    gas_used: {
      cpu: '0' as U128String,
      network: '0' as U128String,
      storage_io: '0' as U128String,
    },
    parent_activation: null,
    start_block: '0' as U64String,
    status: 'success',
    to: `0x${'11'.repeat(32)}` as H256,
  };
  return new TraceOutcome(hexToBytes(resultHex), [], terminalInfo);
}

function loadRustPayloadParity(): Promise<RustPayloadParitySnapshot> {
  rustPayloadParityPromise ??= (async () => {
    const {stdout} = await execFileAsync(
      'cargo',
      ['run', '-p', 'client-sdk', '--bin', 'ts_payload_parity', '--quiet'],
      {
        cwd: METACOMPUTER_ROOT,
        encoding: 'utf8',
        timeout: 20 * 60 * 1000,
        maxBuffer: 64 * 1024 * 1024,
      },
    );
    return JSON.parse(stdout) as RustPayloadParitySnapshot;
  })();
  return rustPayloadParityPromise;
}

void test('Rust payload parity covers lifecycle, account, and faucet helpers', async () => {
  const vectors = await loadRustPayloadParity();

  assert.equal(faucetEntityId(), vectors.genesis.faucet_entity_id);
  assert.equal(
    genesisFungibleTokenEntityId(),
    vectors.genesis.genesis_ft_entity_id,
  );
  assert.equal(
    genesisFungibleTokenContract(),
    vectors.genesis.genesis_ft_contract,
  );
  assert.equal(
    genesisFungibleTokenCodeId(),
    vectors.genesis.genesis_ft_code_id,
  );
  assert.equal(
    genesisFungibleTokenHolderComponentId(
      vectors.genesis.faucet_entity_id as EntityId,
    ),
    vectors.genesis.faucet_ft_holder_component_id,
  );

  const pushPayload = buildPushPayload(
    vectors.push.pusher_entity_id_hex as EntityId,
    vectors.push.artifacts.map(artifact =>
      RiscvCodeArtifact.fromElfAndAbi(
        hexToBytes(artifact.elf_hex),
        artifact.abi,
      ),
    ),
  );
  assertPayloadMatches(pushPayload.activation, vectors.push.payload);
  const pushDecoded = pushPayload.decode(
    makeOutcome(vectors.push.result_component_code_ids_hex),
  );
  assert.equal(
    pushDecoded.contractCodeId,
    vectors.push.expected_contract_code_id,
  );
  assert.deepEqual(
    pushDecoded.componentCodeIds,
    vectors.push.expected_component_code_ids,
  );

  const deployPayload = buildDeployPayload(
    vectors.deploy.account as GvmAccount,
    vectors.deploy.contract_code_id as GvmContractCodeId,
    hexToBytes(vectors.deploy.deploy_input_hex),
  );
  assertPayloadMatches(deployPayload.activation, vectors.deploy.payload);
  const deployDecoded = deployPayload.decode(
    makeOutcome(vectors.deploy.new_component_hex),
  );
  assert.equal(deployDecoded.root, vectors.deploy.expected_root);
  assert.equal(deployDecoded.componentId, vectors.deploy.expected_component_id);

  const installPayload = buildInstallPayload(
    vectors.install.account as GvmAccount,
    vectors.install.root as GvmContract,
    vectors.install.component_type_index,
    hexToBytes(vectors.install.install_input_hex),
  );
  assertPayloadMatches(installPayload.activation, vectors.install.payload);
  const installDecoded = installPayload.decode(
    makeOutcome(vectors.install.new_component_hex),
  );
  assert.equal(
    installDecoded.componentId,
    vectors.install.expected_component_id,
  );

  const activationCallPayload = buildActivationPayload(
    vectors.activation_call.component_id as unknown as GvmComponentId,
    vectors.activation_call.function,
    hexToBytes(vectors.activation_call.args_hex),
  );
  assertPayloadMatches(activationCallPayload, vectors.activation_call.payload);

  const createAccountPayload = buildCreateAccountPayload(
    vectors.create_account.target_account as GvmAccount,
  );
  assertPayloadMatches(createAccountPayload, vectors.create_account.payload);

  const faucetTransferPayload = buildFaucetTransferPayload(
    vectors.faucet_transfer.recipient_account as GvmAccount,
    BigInt(vectors.faucet_transfer.amount),
  );
  assertPayloadMatches(faucetTransferPayload, vectors.faucet_transfer.payload);

  const faucetTransferWithConfirmationPayload = buildFaucetTransferPayload(
    vectors.faucet_transfer_with_confirmation.recipient_account as GvmAccount,
    BigInt(vectors.faucet_transfer_with_confirmation.amount),
    {
      withConfirmation:
        vectors.faucet_transfer_with_confirmation.with_confirmation,
    },
  );
  assertPayloadMatches(
    faucetTransferWithConfirmationPayload,
    vectors.faucet_transfer_with_confirmation.payload,
  );
});

void test('client createAccount and faucet convenience methods submit signed activations', async () => {
  const vectors = await loadRustPayloadParity();
  const transport = new MockTransport();
  const client = new GenClient(
    new GenRpcClient(transport),
    new GenClientConfig({pollIntervalMs: 0}),
  );

  const createAccountActivationId = await client.createAccount(
    vectors.create_account.target_account as GvmAccount,
  );
  const faucetActivationId = await client.faucet(
    vectors.faucet_transfer_with_confirmation.recipient_account as GvmAccount,
    BigInt(vectors.faucet_transfer_with_confirmation.amount),
    {
      withConfirmation: true,
      tag: vectors.faucet_transfer_with_confirmation.tag,
    },
  );

  assert.equal(
    createAccountActivationId,
    `0x${'11'.repeat(64)}` as ActivationId,
  );
  assert.equal(faucetActivationId, `0x${'11'.repeat(64)}` as ActivationId);
  assert.equal(transport.calls.length, 2);
  assert.equal(transport.calls[0]?.method, 'gen_submitActivation');
  assert.equal(transport.calls[1]?.method, 'gen_submitActivation');

  const firstPayload = (transport.calls[0]?.params[0] as {payload: Base64Bytes})
    .payload;
  const secondPayload = (
    transport.calls[1]?.params[0] as {payload: Base64Bytes}
  ).payload;
  assert.notEqual(bytesToHex(base64ToBytes(firstPayload)), '');
  assert.notEqual(bytesToHex(base64ToBytes(secondPayload)), '');
});
