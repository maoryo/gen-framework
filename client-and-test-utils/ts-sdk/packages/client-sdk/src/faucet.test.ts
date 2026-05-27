import assert from 'node:assert/strict';
import test from 'node:test';

import {
  accountFromEntityId,
  formatGvmContract,
  formatGvmContractCodeId,
  formatGvmComponentId,
} from '@gen/payloads';
import type {EntityId, H256} from '@gen/rpc-types';

import {buildFaucetTransferPayload, faucetEntityId} from './faucet.js';

const SAMPLE_ACCOUNT = accountFromEntityId(
  '0x746573742d6661756365742d6163636f756e7400000000000000000000000000' as H256,
);

void test('faucet payload rejects negative amounts', () => {
  assert.throws(
    () => buildFaucetTransferPayload(SAMPLE_ACCOUNT, -1n),
    /Faucet transfer amount must fit in u128/,
  );
});

void test('faucet payload accepts u128 max value', () => {
  const u128Max = (1n << 128n) - 1n;
  const payload = buildFaucetTransferPayload(SAMPLE_ACCOUNT, u128Max);
  assert.ok(payload.argsBytes);
});

void test('faucet payload rejects amounts exceeding u128', () => {
  const tooLarge = 1n << 128n;
  assert.throws(
    () => buildFaucetTransferPayload(SAMPLE_ACCOUNT, tooLarge),
    /must fit in u128/,
  );
});

void test('faucet payload rejects zero amount', () => {
  assert.throws(
    () => buildFaucetTransferPayload(SAMPLE_ACCOUNT, 0n),
    /must be > 0/,
  );
});

void test('faucet payload rejects non-u32 activation tags', () => {
  assert.throws(
    () => buildFaucetTransferPayload(SAMPLE_ACCOUNT, 1n, {tag: -1}),
    /must be a u32/,
  );
  assert.throws(
    () => buildFaucetTransferPayload(SAMPLE_ACCOUNT, 1n, {tag: 0x1_0000_0000}),
    /must be a u32/,
  );
});

void test('faucet payload ignores tag when encoding payload bytes', () => {
  const withoutTag = buildFaucetTransferPayload(SAMPLE_ACCOUNT, 1n, {
    withConfirmation: true,
  });
  const withTag = buildFaucetTransferPayload(SAMPLE_ACCOUNT, 1n, {
    withConfirmation: true,
    tag: 7,
  });

  assert.equal(withTag.componentId, withoutTag.componentId);
  assert.equal(withTag.function, withoutTag.function);
  assert.deepEqual(withTag.argsBytes, withoutTag.argsBytes);
});

void test('faucet payload derives holder ids from the provided token contract', () => {
  const customContract = formatGvmContract(
    '0x636f73746f6d2d746f6b656e2d656e7469747900000000000000000000000000' as EntityId,
    7,
  );
  const payload = buildFaucetTransferPayload(SAMPLE_ACCOUNT, 1n, {
    tokenContract: customContract,
  });

  const expectedSenderHolder = formatGvmComponentId({
    componentEntityId: faucetEntityId(),
    headerIndex: 0,
    contract: customContract,
    contractCodeId: formatGvmContractCodeId(
      '0x636f73746f6d2d746f6b656e2d656e7469747900000000000000000000000000' as EntityId,
      7,
    ),
    componentTypeIndex: 2,
  });

  assert.equal(payload.componentId, expectedSenderHolder);
});
