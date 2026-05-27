import {readFileSync} from 'node:fs';
import {test} from 'node:test';

import {GenRpcClient, type JsonRpcTransport} from '@gen/rpc-client';
import type {
  ActivationId,
  ActivationInfo,
  ActivationStatus,
  Base64Bytes,
  Event,
  H256,
  SimulateActivationResponse,
  U64String,
  U128String,
} from '@gen/rpc-types';
import {GvmEventPayload, GvmErrorDetails} from '@gen/schemas';
import {
  type EddsaSigner,
  GenSigner,
  base64ToBytes,
  bytesToHex,
  hexToBytes,
} from '@gen/signer';
import assert from 'node:assert/strict';

import {
  ActivationPayload,
  ActivationOptions,
  ActivationPollingError,
  accountFromEntityId,
  GenClient,
  GenClientConfig,
  TracePollingError,
  ViewPayload,
} from './index.js';

type VectorFixture = {
  readonly payload: {
    readonly component_id: string;
    readonly function: string;
    readonly args_hex: string;
  };
  readonly view: {
    readonly sender_entity_id_hex: string;
    readonly read_only_activation_hex: string;
  };
  readonly private_key: {
    readonly private_key_hex: string;
    readonly signed_activation_hex: string;
    readonly simulation_activation_hex: string;
  };
};

class MockTransport implements JsonRpcTransport {
  readonly calls: Array<{readonly method: string; readonly params: unknown[]}> =
    [];
  private readonly responses = new Map<string, unknown[]>();

  pushResponse(method: string, response: unknown): void {
    const existing = this.responses.get(method) ?? [];
    existing.push(response);
    this.responses.set(method, existing);
  }

  request<T>(method: string, params: unknown[]): Promise<T> {
    this.calls.push({method, params});
    const queue = this.responses.get(method) ?? [];
    if (queue.length === 0) {
      throw new Error(`no mock response queued for ${method}`);
    }
    const response = queue.shift();
    if (response instanceof Error) {
      throw response;
    }
    return Promise.resolve(response as T);
  }

  takeCall(method: string): {
    readonly method: string;
    readonly params: unknown[];
  } {
    const index = this.calls.findIndex(call => call.method === method);
    if (index === -1) {
      throw new Error(`no call recorded for ${method}`);
    }
    return this.calls.splice(index, 1)[0];
  }
}

const fixture = JSON.parse(
  readFileSync(
    new URL(
      '../../../../test-vectors/gen_signer_vectors.json',
      import.meta.url,
    ),
    'utf8',
  ),
) as VectorFixture;

function prefixed(hex: string): string {
  return hex.startsWith('0x') ? hex : `0x${hex}`;
}

function prefixedH256(hex: string): H256 {
  return prefixed(hex) as H256;
}

function makeClient(
  transport: MockTransport,
  config: GenClientConfig = new GenClientConfig({pollIntervalMs: 0}),
): GenClient {
  return new GenClient(new GenRpcClient(transport), config);
}

function makeResultEvent(okBytes: Uint8Array): Event {
  const payload = GvmEventPayload.serialize({
    KernelEvent: {
      AsyncEntrypointCallResult: {
        executionId: new Uint8Array(32),
        callResult: {Ok: okBytes},
      },
    },
  });

  return {
    version: 1,
    event_type: 'GvmKernel',
    event_name: 'AsyncEntrypointCallResult',
    operation_index: 0,
    payload: Buffer.from(payload).toString('base64') as Base64Bytes,
    timestamp: new Date('2026-03-24T00:00:00.000Z').toISOString(),
  };
}

function makeErrorResultEvent(error: GvmErrorDetails): Event {
  const payload = GvmEventPayload.serialize({
    KernelEvent: {
      AsyncEntrypointCallResult: {
        executionId: new Uint8Array(32),
        callResult: {Err: {ExecutionError: error}},
      },
    },
  });

  return {
    version: 1,
    event_type: 'GvmKernel',
    event_name: 'AsyncEntrypointCallResult',
    operation_index: 0,
    payload: Buffer.from(payload).toString('base64') as Base64Bytes,
    timestamp: new Date('2026-03-24T00:00:00.000Z').toISOString(),
  };
}

function activationInfo(
  status: ActivationStatus,
  continuations: ActivationId[] = [],
  events: Event[] = [],
): ActivationInfo {
  return {
    activation: {},
    activation_type: 'GVM',
    continuations,
    end_block: '1' as U64String,
    events,
    from: prefixedH256('11'.repeat(32)),
    gas_used: {
      cpu: '0' as U128String,
      network: '0' as U128String,
      storage_io: '0' as U128String,
    },
    parent_activation: null,
    start_block: '0' as U64String,
    status,
    to: prefixedH256('22'.repeat(32)),
  };
}

function activationResponse(
  status: ActivationStatus,
  continuations: ActivationId[] = [],
  events: Event[] = [],
): {readonly activation: ActivationInfo} {
  return {
    activation: activationInfo(status, continuations, events),
  };
}

void test('payload classes preserve raw fields exactly', () => {
  const argsBytes = hexToBytes(fixture.payload.args_hex);
  const activationPayload = new ActivationPayload({
    componentId: fixture.payload.component_id,
    function: fixture.payload.function,
    argsBytes,
  });
  const viewPayload = new ViewPayload({
    componentId: fixture.payload.component_id,
    function: fixture.payload.function,
    argsBytes,
    senderAccount: accountFromEntityId(
      prefixedH256(fixture.view.sender_entity_id_hex),
    ),
  });

  assert.equal(activationPayload.componentId, fixture.payload.component_id);
  assert.equal(activationPayload.function, fixture.payload.function);
  assert.deepEqual(activationPayload.argsBytes, argsBytes);
  assert.notEqual(activationPayload.argsBytes, argsBytes);

  assert.equal(viewPayload.componentId, fixture.payload.component_id);
  assert.equal(viewPayload.function, fixture.payload.function);
  assert.deepEqual(viewPayload.argsBytes, argsBytes);
  assert.notEqual(viewPayload.argsBytes, argsBytes);
  assert.equal(
    viewPayload.senderAccount,
    accountFromEntityId(prefixedH256(fixture.view.sender_entity_id_hex)),
  );
});

void test('client emits canonical signed, simulation, and read-only payload bytes', async () => {
  const transport = new MockTransport();
  const client = makeClient(transport);
  const signer = GenSigner.fromPrivateKeyHex(
    fixture.private_key.private_key_hex,
  );
  const argsBytes = hexToBytes(fixture.payload.args_hex);
  const activationPayload = new ActivationPayload({
    componentId: fixture.payload.component_id,
    function: fixture.payload.function,
    argsBytes,
  });
  const viewPayload = new ViewPayload({
    componentId: fixture.payload.component_id,
    function: fixture.payload.function,
    argsBytes,
    senderAccount: accountFromEntityId(
      prefixedH256(fixture.view.sender_entity_id_hex),
    ),
  });

  transport.pushResponse('gen_submitActivation', prefixed('33'.repeat(64)));
  transport.pushResponse('gen_simulateActivation', {
    activation_results: [],
  } satisfies SimulateActivationResponse);
  transport.pushResponse('gen_view', {
    bytes: Buffer.from('feed', 'hex').toString('base64') as Base64Bytes,
  });

  const signable = client.buildSignableActivation(
    signer.publicKey(),
    activationPayload,
  );
  await client.submitActivation(signer.sign(signable));
  await client.simulateActivation(activationPayload, signer.publicKey(), 77);
  const viewBytes = await client.view(viewPayload);

  assert.equal(bytesToHex(viewBytes), 'feed');

  const submitCall = transport.takeCall('gen_submitActivation');
  const submitPayload = (submitCall.params[0] as {payload: Base64Bytes})
    .payload;
  assert.equal(
    bytesToHex(base64ToBytes(submitPayload)),
    fixture.private_key.signed_activation_hex,
  );

  const simulateCall = transport.takeCall('gen_simulateActivation');
  const simulatePayload = (simulateCall.params[0] as {payload: Base64Bytes})
    .payload;
  assert.equal(
    bytesToHex(base64ToBytes(simulatePayload)),
    fixture.private_key.simulation_activation_hex,
  );

  const viewCall = transport.takeCall('gen_view');
  const viewPayloadBase64 = (viewCall.params[0] as {payload: Base64Bytes})
    .payload;
  assert.equal(
    bytesToHex(base64ToBytes(viewPayloadBase64)),
    fixture.view.read_only_activation_hex,
  );
});

void test('client accepts async custom EddsaSigner implementations', async () => {
  const transport = new MockTransport();
  const client = makeClient(transport);
  const signer = GenSigner.fromPrivateKeyHex(
    fixture.private_key.private_key_hex,
  );
  const payload = new ActivationPayload({
    componentId: fixture.payload.component_id,
    function: fixture.payload.function,
    argsBytes: hexToBytes(fixture.payload.args_hex),
  });
  const seenSignerHexes: string[] = [];
  const externalSigner: EddsaSigner = {
    publicKey: () => signer.publicKey(),
    signBytes(message) {
      const signable = client.buildSignableActivation(
        signer.publicKey(),
        payload,
      );
      assert.deepEqual(message, signable.signableBuffer());
      seenSignerHexes.push(signable.signer().toHex());
      return Promise.resolve(signer.signBytes(message));
    },
  };

  transport.pushResponse('gen_submitActivation', prefixed('44'.repeat(64)));

  const activationId = await client.signAndSubmitActivation(
    externalSigner,
    payload,
  );

  assert.equal(activationId, prefixed('44'.repeat(64)));
  assert.deepEqual(seenSignerHexes, [signer.publicKey().toHex()]);

  const submitCall = transport.takeCall('gen_submitActivation');
  const submitPayload = (submitCall.params[0] as {payload: Base64Bytes})
    .payload;
  assert.equal(
    bytesToHex(base64ToBytes(submitPayload)),
    fixture.private_key.signed_activation_hex,
  );
});

void test('client uses signer-provided signActivation when available', async () => {
  const transport = new MockTransport();
  const client = makeClient(transport);
  const signer = GenSigner.fromPrivateKeyHex(
    fixture.private_key.private_key_hex,
  );
  const payload = new ActivationPayload({
    componentId: fixture.payload.component_id,
    function: fixture.payload.function,
    argsBytes: hexToBytes(fixture.payload.args_hex),
  });
  let signBytesCalls = 0;
  let signActivationCalls = 0;
  const externalSigner: EddsaSigner = {
    publicKey: () => signer.publicKey(),
    signBytes() {
      signBytesCalls += 1;
      return signer.signBytes(new Uint8Array());
    },
    signActivation(activation) {
      signActivationCalls += 1;
      return Promise.resolve(signer.sign(activation));
    },
  };

  transport.pushResponse('gen_submitActivation', prefixed('66'.repeat(64)));

  await client.signAndSubmitActivation(externalSigner, payload);

  assert.equal(signActivationCalls, 1);
  assert.equal(signBytesCalls, 0);
});

void test('activation options override valid-until-block and tag across build, submit, and simulate', async () => {
  const transport = new MockTransport();
  const client = makeClient(transport);
  const signer = GenSigner.fromPrivateKeyHex(
    fixture.private_key.private_key_hex,
  );
  const payload = new ActivationPayload({
    componentId: fixture.payload.component_id,
    function: fixture.payload.function,
    argsBytes: hexToBytes(fixture.payload.args_hex),
  });
  const options = new ActivationOptions({validUntilBlock: 777n, tag: 9});
  const signable = client.buildSignableActivationWithOptions(
    signer.publicKey(),
    payload,
    options,
  );

  assert.equal(signable.header().validUntilBlock(), 777n);
  assert.equal(signable.tag(), 9);
  assert.equal(
    client.config().externalActivationHeader(options).validUntilBlock(),
    777n,
  );

  transport.pushResponse('gen_submitActivation', prefixed('55'.repeat(64)));
  transport.pushResponse('gen_simulateActivation', {
    activation_results: [],
  } satisfies SimulateActivationResponse);

  await client.signAndSubmitActivationWithOptions(signer, payload, options);
  await client.simulateActivationWithOptions(
    payload,
    signer.publicKey(),
    77,
    options,
  );

  const submitCall = transport.takeCall('gen_submitActivation');
  const submitPayload = (submitCall.params[0] as {payload: Base64Bytes})
    .payload;
  const submittedActivationBytes = bytesToHex(base64ToBytes(submitPayload));
  assert.equal(
    submittedActivationBytes,
    bytesToHex(signer.sign(signable).toBytes()),
  );

  const simulateCall = transport.takeCall('gen_simulateActivation');
  const simulatePayload = (simulateCall.params[0] as {payload: Base64Bytes})
    .payload;
  assert.equal(
    bytesToHex(base64ToBytes(simulatePayload)),
    bytesToHex(signable.toSimulationActivation().toBytes()),
  );
});

void test('wait returns raw result bytes, terminal activation, and full trace', async () => {
  const transport = new MockTransport();
  const client = makeClient(
    transport,
    new GenClientConfig({pollIntervalMs: 0, maxAttempts: 2}),
  );
  const rootActivationId = prefixed('aa'.repeat(64)) as ActivationId;
  const continuationId = prefixed('bb'.repeat(64)) as ActivationId;
  const resultBytes = hexToBytes('cafe');

  transport.pushResponse(
    'gen_getActivation',
    activationResponse('success', [continuationId], []),
  );
  transport.pushResponse(
    'gen_getActivation',
    activationResponse('success', [], [makeResultEvent(resultBytes)]),
  );

  const outcome = await client.wait(rootActivationId);

  assert.equal(bytesToHex(outcome.resultBytes), 'cafe');
  assert.equal(outcome.trace.length, 2);
  assert.equal(outcome.terminalInfo.continuations.length, 0);
  assert.equal(bytesToHex(outcome.intoResultBytes()), 'cafe');
});

void test('wait raises activation-not-terminal when polling never reaches a terminal status', async () => {
  const transport = new MockTransport();
  const client = makeClient(
    transport,
    new GenClientConfig({pollIntervalMs: 0, maxAttempts: 2}),
  );
  const activationId = prefixed('cc'.repeat(64)) as ActivationId;

  transport.pushResponse('gen_getActivation', activationResponse('pending'));
  transport.pushResponse('gen_getActivation', activationResponse('running'));

  await assert.rejects(client.wait(activationId), (error: unknown) => {
    if (!(error instanceof ActivationPollingError)) {
      return false;
    }
    assert.equal(error.code, 'ACTIVATION_NOT_TERMINAL');
    return true;
  });
});

void test('wait raises activation-info-not-available when activation never appears', async () => {
  const transport = new MockTransport();
  const client = makeClient(
    transport,
    new GenClientConfig({pollIntervalMs: 0, maxAttempts: 2}),
  );
  const activationId = prefixed('dd'.repeat(64)) as ActivationId;

  transport.pushResponse('gen_getActivation', null);
  transport.pushResponse('gen_getActivation', null);

  await assert.rejects(client.wait(activationId), (error: unknown) => {
    if (!(error instanceof ActivationPollingError)) {
      return false;
    }
    assert.equal(error.code, 'ACTIVATION_INFO_NOT_AVAILABLE');
    return true;
  });
});

void test('wait raises stable trace error when terminal trace lacks a result event', async () => {
  const transport = new MockTransport();
  const client = makeClient(
    transport,
    new GenClientConfig({pollIntervalMs: 0, maxAttempts: 1}),
  );
  const activationId = prefixed('ee'.repeat(64)) as ActivationId;

  transport.pushResponse('gen_getActivation', activationResponse('success'));

  await assert.rejects(client.wait(activationId), (error: unknown) => {
    if (!(error instanceof TracePollingError)) {
      return false;
    }
    assert.equal(error.code, 'NO_ROOT_ACTIVATION_RESULT');
    return true;
  });
});

void test('wait surfaces async activation execution failures from result events', async () => {
  const transport = new MockTransport();
  const client = makeClient(
    transport,
    new GenClientConfig({pollIntervalMs: 0, maxAttempts: 1}),
  );
  const activationId = prefixed('ff'.repeat(64)) as ActivationId;

  transport.pushResponse(
    'gen_getActivation',
    activationResponse(
      'success',
      [],
      [
        makeErrorResultEvent({
          code: 42,
          name: 'TestError',
          msg: 'something broke',
        }),
      ],
    ),
  );

  await assert.rejects(
    () => client.wait(activationId),
    /activation execution failed: ExecutionError\(42\): something broke/,
  );
});
