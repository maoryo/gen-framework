import {SerializedGvmComponentId} from '@gen/schemas';
import {
  COMPONENT_TYPE_INDEX_LEN_IN_BYTES,
  GVM_COMPONENT_ID_HRP,
  GVM_ROOT_LEN_IN_BYTES,
  decodeBech32m,
  expectByteLength,
  hexToBytes,
} from '@gen/wire-internal';

import {SignerInputError} from './errors.js';

export interface ParsedGvmContract {
  readonly deployerBytes: Uint8Array;
  readonly componentIndex: number;
}

export interface ParsedGvmContractCodeId {
  readonly pusherEntityBytes: Uint8Array;
  readonly pushIndex: number;
}

export interface ParsedGvmComponentId {
  readonly componentEntityBytes: Uint8Array;
  readonly headerIndex: number;
  readonly contract: ParsedGvmContract;
  readonly contractCodeId: ParsedGvmContractCodeId;
  readonly componentTypeIndex: number;
}

function decodeGvmRoot(value: string): Uint8Array {
  return expectByteLength(
    decodeBech32m(value, GVM_COMPONENT_ID_HRP),
    GVM_ROOT_LEN_IN_BYTES,
    'GVM root',
  );
}

export function parseEntityId(value: string): Uint8Array {
  return expectByteLength(hexToBytes(value), 32, 'EntityId');
}

export function parseActivationId(value: string): {
  readonly hash: Uint8Array;
  readonly entityId: Uint8Array;
} {
  const bytes = expectByteLength(hexToBytes(value), 64, 'ActivationId');
  return {
    hash: bytes.slice(0, 32),
    entityId: bytes.slice(32, 64),
  };
}

export function parseGvmContract(value: string): ParsedGvmContract {
  const bytes = decodeGvmRoot(value);
  return {
    deployerBytes: bytes.slice(0, 32),
    componentIndex: new DataView(
      bytes.buffer,
      bytes.byteOffset + 32,
      4,
    ).getUint32(0, true),
  };
}

export function parseGvmContractCodeId(value: string): ParsedGvmContractCodeId {
  const bytes = decodeGvmRoot(value);
  return {
    pusherEntityBytes: bytes.slice(0, 32),
    pushIndex: new DataView(bytes.buffer, bytes.byteOffset + 32, 4).getUint32(
      0,
      true,
    ),
  };
}

export function parseComponentTypeIndex(value: string): number {
  const bytes = expectByteLength(
    decodeBech32m(value, GVM_COMPONENT_ID_HRP),
    COMPONENT_TYPE_INDEX_LEN_IN_BYTES,
    'ComponentTypeIndex',
  );
  return new DataView(
    bytes.buffer,
    bytes.byteOffset,
    COMPONENT_TYPE_INDEX_LEN_IN_BYTES,
  ).getUint32(0, true);
}

export function parseGvmComponentId(value: string): ParsedGvmComponentId {
  const parts = value.split(',');
  if (parts.length !== 2 && parts.length !== 4) {
    throw new SignerInputError(
      'GvmComponentId must contain two or four comma-separated bech32m parts',
    );
  }

  const first = decodeGvmRoot(parts[0]);
  const componentEntityBytes = first.slice(0, 32);
  const headerIndex = new DataView(
    first.buffer,
    first.byteOffset + 32,
    4,
  ).getUint32(0, true);
  const contractCodeId =
    parts.length === 4
      ? parseGvmContractCodeId(parts[2])
      : {
          pusherEntityBytes: new Uint8Array(32),
          pushIndex: 0,
        };
  const componentTypeIndex =
    parts.length === 4 ? parseComponentTypeIndex(parts[3]) : 0;

  return {
    componentEntityBytes,
    headerIndex,
    contract: parseGvmContract(parts[1]),
    contractCodeId,
    componentTypeIndex,
  };
}

export function serializeGvmComponentId(value: string): Uint8Array {
  const parsed = parseGvmComponentId(value);
  return SerializedGvmComponentId.serialize({
    componentEntityId: parsed.componentEntityBytes,
    contractVersion: 0,
    headerIndex: parsed.headerIndex,
    deployer: parsed.contract.deployerBytes,
    componentIndex: parsed.contract.componentIndex,
    pusherEntity: parsed.contractCodeId.pusherEntityBytes,
    pushIndex: parsed.contractCodeId.pushIndex,
    componentTypeIndex: parsed.componentTypeIndex,
  });
}
