import assert from 'node:assert/strict';
import test from 'node:test';

import type {EntityId, GvmComponentCodeId} from '@gen/rpc-types';
import {NewComponent} from '@gen/schemas';
import {bytesToPrefixedHex, hexToBytes} from '@gen/wire-internal';

import {
  decodeNewComponent,
  accountFromEntityId,
  accountFromEntityIdString,
  formatComponentTypeIndex,
  parseGvmComponentCodeId,
} from './gvm.js';

function sampleEntityId(seed: number): EntityId {
  const bytes = new Uint8Array(32);
  bytes.fill(seed);
  return bytesToPrefixedHex(bytes) as EntityId;
}

void test('accountFromEntityIdString matches the branded helper for valid entity ids', () => {
  const entityId = sampleEntityId(0x55);
  assert.equal(
    accountFromEntityIdString(entityId),
    accountFromEntityId(entityId),
  );
});

void test('decodeNewComponent rejects unsupported component-id contract version', () => {
  const ownerEntityId = sampleEntityId(0x11);
  const pusherEntityId = sampleEntityId(0x22);

  const bytes = NewComponent.serialize({
    newComponentIndex: 3,
    owner: {
      Component: {
        componentEntityId: hexToBytes(ownerEntityId),
        contractVersion: 99,
        headerIndex: 5,
        contract: {entityId: new Uint8Array(32).fill(0x33), index: 7},
        contractCodeId: {entityId: new Uint8Array(32).fill(0x44), index: 9},
        componentTypeIndex: 2,
      },
    },
    installResult: new Uint8Array(),
    pusherEntity: hexToBytes(pusherEntityId),
    pushIndex: 1,
    componentTypeIndex: 2,
  });

  assert.throws(
    () => decodeNewComponent(bytes),
    /invalid GvmComponentId contract version 99/,
  );
});

void test('parseGvmComponentCodeId rejects invalid contract-code-id halves', () => {
  const invalid =
    `not-a-contract@${formatComponentTypeIndex(2)}` as unknown as GvmComponentCodeId;
  assert.throws(
    () => parseGvmComponentCodeId(invalid),
    /not-a-contract|GvmContractCodeId|must be present between prefix and data/,
  );
});
