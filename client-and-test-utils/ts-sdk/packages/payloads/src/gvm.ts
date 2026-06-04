import {
  DefaultGvmOrigin as DefaultGvmOriginSchema,
  GvmRoot,
  NewComponent,
  SerializedComponentId,
} from '@gen/schemas';
import {
  COMPONENT_TYPE_INDEX_LEN_IN_BYTES,
  GVM_COMPONENT_ID_HRP,
  GVM_ROOT_LEN_IN_BYTES,
  bytesToPrefixedHex,
  decodeBech32m as decodeBech32mRaw,
  deserialize,
  encodeBech32m as encodeBech32mRaw,
  expectByteLength,
  fixedBytes,
  hexToBytes,
} from '@gen/wire-internal';

import {PayloadParseError, PayloadValidationError} from './errors.js';
import {
  ACCOUNT_COMPONENT_INDEX,
  CONTRACT_VERSION_LATEST,
  ROOT_COMPONENT_TYPE_INDEX,
} from './generated-constants.js';
import type {
  ComponentId,
  EntityId,
  GvmAccount,
  GvmComponentCodeId,
  GvmComponentId,
  GvmContract,
  GvmContractCodeId,
} from '@gen/rpc-types';

function asGvmAccount(value: string): GvmAccount {
  return value as unknown as GvmAccount;
}

function asGvmContract(value: string): GvmContract {
  return value as unknown as GvmContract;
}

function asGvmContractCodeId(value: string): GvmContractCodeId {
  return value as unknown as GvmContractCodeId;
}

function asGvmComponentId(value: string): GvmComponentId {
  return value as unknown as GvmComponentId;
}

function asGvmComponentCodeId(value: string): GvmComponentCodeId {
  return value as unknown as GvmComponentCodeId;
}

function componentIdDisplayString(componentId: GvmComponentId): string {
  return componentId as unknown as string;
}

function componentCodeIdDisplayString(
  componentCodeId: GvmComponentCodeId,
): string {
  return componentCodeId as unknown as string;
}

export interface ParsedComponentOwnerSigner {
  readonly kind: 'signer';
  readonly entityId: EntityId;
}

export interface ParsedComponentOwnerComponent {
  readonly kind: 'component';
  readonly componentId: GvmComponentId;
}

export interface ParsedComponentOwnerCanonical {
  readonly kind: 'canonical';
}

export type ParsedComponentOwner =
  | ParsedComponentOwnerSigner
  | ParsedComponentOwnerComponent
  | ParsedComponentOwnerCanonical;

export type DefaultGvmOrigin =
  | {
      readonly kind: 'signer';
      readonly entityId: EntityId;
    }
  | {
      readonly kind: 'component';
      readonly componentId: GvmComponentId;
    };

export interface ParsedNewComponent {
  readonly newComponentIndex: number;
  readonly owner: ParsedComponentOwner;
  readonly installResult: Uint8Array;
  readonly componentCodeId: GvmComponentCodeId;
}

function decodeBech32m(
  value: string,
  expectedBytes: number,
  label: string,
): Uint8Array {
  return expectByteLength(
    decodeBech32mRaw(value, GVM_COMPONENT_ID_HRP),
    expectedBytes,
    label,
  );
}

function encodeBech32m(bytes: Uint8Array): string {
  return encodeBech32mRaw(GVM_COMPONENT_ID_HRP, bytes);
}

function entityIdToBytes(entityId: EntityId): Uint8Array {
  return expectByteLength(hexToBytes(entityId), 32, 'EntityId');
}

function rootBytes(entityId: EntityId, index: number): Uint8Array {
  const bytes = new Uint8Array(GVM_ROOT_LEN_IN_BYTES);
  bytes.set(entityIdToBytes(entityId), 0);
  new DataView(bytes.buffer).setUint32(32, index, true);
  return bytes;
}

function readEntityIdFromRoot(root: Uint8Array): EntityId {
  return bytesToPrefixedHex(root.subarray(0, 32)) as EntityId;
}

function readIndexFromRoot(root: Uint8Array): number {
  return new DataView(root.buffer, root.byteOffset + 32, 4).getUint32(0, true);
}

function zeroEntityId(): EntityId {
  return bytesToPrefixedHex(new Uint8Array(32)) as EntityId;
}

function defaultAccountContract(): GvmContract {
  return formatGvmContract(zeroEntityId(), ACCOUNT_COMPONENT_INDEX);
}

function defaultAccountContractCodeId(): GvmContractCodeId {
  return formatGvmContractCodeId(zeroEntityId(), ACCOUNT_COMPONENT_INDEX);
}

function componentIdFromDeserialized(
  raw: SerializedComponentId,
): GvmComponentId {
  if (raw.contractVersion !== CONTRACT_VERSION_LATEST) {
    throw new PayloadValidationError(
      `invalid GvmComponentId contract version ${raw.contractVersion}: expected ${CONTRACT_VERSION_LATEST}`,
    );
  }
  const contract = formatGvmContract(
    gvmRootToEntityId(raw.contract),
    raw.contract.index,
  );
  const contractCodeId = formatGvmContractCodeId(
    gvmRootToEntityId(raw.contractCodeId),
    raw.contractCodeId.index,
  );
  return formatGvmComponentId({
    componentEntityId: bytesToPrefixedHex(
      new Uint8Array(raw.componentEntityId),
    ) as EntityId,
    headerIndex: raw.headerIndex,
    contract,
    contractCodeId,
    componentTypeIndex: raw.componentTypeIndex,
  });
}

function gvmRootToEntityId(root: GvmRoot): EntityId {
  return bytesToPrefixedHex(new Uint8Array(root.entityId)) as EntityId;
}

function ownerFromDeserialized(
  raw: NewComponent['owner'],
): ParsedComponentOwner {
  const [variant] = Object.keys(raw);
  switch (variant) {
    case 'Signer':
      return {
        kind: 'signer',
        entityId: bytesToPrefixedHex(
          new Uint8Array((raw as {Signer: Uint8Array}).Signer),
        ) as EntityId,
      };
    case 'Component':
      return {
        kind: 'component',
        componentId: componentIdFromDeserialized(
          (raw as {Component: SerializedComponentId}).Component,
        ),
      };
    case 'Canonical':
      return {kind: 'canonical'};
    default:
      throw new PayloadParseError(`invalid ComponentOwner variant: ${variant}`);
  }
}

export function formatGvmContract(
  deployerEntityId: EntityId,
  componentIndex: number,
): GvmContract {
  return asGvmContract(
    encodeBech32m(rootBytes(deployerEntityId, componentIndex)),
  );
}

export function formatGvmContractCodeId(
  pusherEntityId: EntityId,
  pushIndex: number,
): GvmContractCodeId {
  return asGvmContractCodeId(
    encodeBech32m(rootBytes(pusherEntityId, pushIndex)),
  );
}

export function formatComponentTypeIndex(componentTypeIndex: number): string {
  const bytes = new Uint8Array(COMPONENT_TYPE_INDEX_LEN_IN_BYTES);
  new DataView(bytes.buffer).setUint32(0, componentTypeIndex, true);
  return encodeBech32m(bytes);
}

export function formatGvmComponentId(args: {
  readonly componentEntityId: EntityId;
  readonly headerIndex: number;
  readonly contract: GvmContract;
  readonly contractCodeId: GvmContractCodeId;
  readonly componentTypeIndex: number;
}): GvmComponentId {
  return asGvmComponentId(
    [
      encodeBech32m(rootBytes(args.componentEntityId, args.headerIndex)),
      args.contract,
      args.contractCodeId,
      formatComponentTypeIndex(args.componentTypeIndex),
    ].join(','),
  );
}

export function accountFromEntityId(entityId: EntityId): GvmAccount {
  return asGvmAccount(
    encodeBech32m(rootBytes(entityId, ACCOUNT_COMPONENT_INDEX)),
  );
}

export function accountFromEntityIdString(entityId: string): GvmAccount {
  return accountFromEntityId(entityId as EntityId);
}

export function entityIdFromAccount(account: GvmAccount): EntityId {
  return readEntityIdFromRoot(
    decodeBech32m(account, GVM_ROOT_LEN_IN_BYTES, 'GvmAccount'),
  );
}

export function accountComponentIdForEntity(
  entityId: EntityId,
): GvmComponentId {
  return asGvmComponentId(
    [
      encodeBech32m(rootBytes(entityId, ACCOUNT_COMPONENT_INDEX)),
      defaultAccountContract(),
    ].join(','),
  );
}

export function componentIdFromNewComponentEntityId(
  entityId: EntityId,
  root: GvmContract,
  newComponent: Pick<
    ParsedNewComponent,
    'newComponentIndex' | 'componentCodeId'
  >,
): GvmComponentId {
  const parsedCodeId = parseGvmComponentCodeId(newComponent.componentCodeId);
  return formatGvmComponentId({
    componentEntityId: entityId,
    headerIndex: newComponent.newComponentIndex,
    contract: root,
    contractCodeId: parsedCodeId.contractCodeId,
    componentTypeIndex: parsedCodeId.componentTypeIndex,
  });
}

export function parseGvmContract(contract: GvmContract): {
  readonly deployerEntityId: EntityId;
  readonly componentIndex: number;
} {
  const bytes = decodeBech32m(contract, GVM_ROOT_LEN_IN_BYTES, 'GvmContract');
  return {
    deployerEntityId: readEntityIdFromRoot(bytes),
    componentIndex: readIndexFromRoot(bytes),
  };
}

export function parseGvmContractCodeId(contractCodeId: GvmContractCodeId): {
  readonly pusherEntityId: EntityId;
  readonly pushIndex: number;
} {
  const bytes = decodeBech32m(
    contractCodeId,
    GVM_ROOT_LEN_IN_BYTES,
    'GvmContractCodeId',
  );
  return {
    pusherEntityId: readEntityIdFromRoot(bytes),
    pushIndex: readIndexFromRoot(bytes),
  };
}

export function parseGvmComponentCodeId(componentCodeId: GvmComponentCodeId): {
  readonly contractCodeId: GvmContractCodeId;
  readonly componentTypeIndex: number;
} {
  const raw = componentCodeIdDisplayString(componentCodeId);
  const secondPrefixIndex = raw.indexOf(
    GVM_COMPONENT_ID_HRP,
    GVM_COMPONENT_ID_HRP.length,
  );
  if (
    secondPrefixIndex <= 0 ||
    secondPrefixIndex === raw.length ||
    raw[secondPrefixIndex - 1] !== '@'
  ) {
    throw new PayloadParseError(`invalid GvmComponentCodeId: ${raw}`);
  }
  const contractCodeId = raw.slice(0, secondPrefixIndex - 1);
  const componentTypeIndexPart = raw.slice(secondPrefixIndex);
  const componentTypeIndexBytes = decodeBech32m(
    componentTypeIndexPart,
    COMPONENT_TYPE_INDEX_LEN_IN_BYTES,
    'ComponentTypeIndex',
  );
  const parsedContractCodeId = parseGvmContractCodeId(
    asGvmContractCodeId(contractCodeId),
  );
  return {
    contractCodeId: formatGvmContractCodeId(
      parsedContractCodeId.pusherEntityId,
      parsedContractCodeId.pushIndex,
    ),
    componentTypeIndex: new DataView(
      componentTypeIndexBytes.buffer,
      componentTypeIndexBytes.byteOffset,
      4,
    ).getUint32(0, true),
  };
}

export function parseGvmRootData(bech32mValue: string, label: string): GvmRoot {
  const bytes = decodeBech32m(bech32mValue, GVM_ROOT_LEN_IN_BYTES, label);
  return deserialize(GvmRoot.schema, bytes) as GvmRoot;
}

export function serializeGvmContract(contract: GvmContract): Uint8Array {
  return GvmRoot.serialize(parseGvmRootData(contract, 'GvmContract'));
}

export function serializeGvmContractCodeId(
  contractCodeId: GvmContractCodeId,
): Uint8Array {
  return GvmRoot.serialize(
    parseGvmRootData(contractCodeId, 'GvmContractCodeId'),
  );
}

export function defaultGvmOriginData(
  origin: DefaultGvmOrigin,
): {readonly Signer: Uint8Array} | {readonly Component: SerializedComponentId} {
  if (origin.kind === 'signer') {
    return {Signer: entityIdToBytes(origin.entityId)};
  }
  return {Component: componentIdData(origin.componentId)};
}

export function serializeDefaultGvmOrigin(
  origin: DefaultGvmOrigin,
): Uint8Array {
  return DefaultGvmOriginSchema.serialize(defaultGvmOriginData(origin));
}

export function componentIdData(
  componentId: GvmComponentId,
): SerializedComponentId {
  const rawComponentId = componentIdDisplayString(componentId);
  const parts = rawComponentId.split(',');
  if (parts.length !== 2 && parts.length !== 4) {
    throw new PayloadParseError(
      'GvmComponentId must contain two or four comma-separated bech32m parts',
    );
  }

  const entityAndIndex = decodeBech32m(
    parts[0],
    GVM_ROOT_LEN_IN_BYTES,
    'component_entity_id',
  );
  const contract = parseGvmRootData(parts[1], 'GvmContract');
  const contractCodeId =
    parts.length === 2
      ? parseGvmRootData(defaultAccountContractCodeId(), 'GvmContractCodeId')
      : parseGvmRootData(parts[2], 'GvmContractCodeId');
  let componentTypeIndex = ROOT_COMPONENT_TYPE_INDEX;
  if (parts.length === 4) {
    const componentTypeIndexBytes = decodeBech32m(
      parts[3],
      COMPONENT_TYPE_INDEX_LEN_IN_BYTES,
      'ComponentTypeIndex',
    );
    componentTypeIndex = new DataView(
      componentTypeIndexBytes.buffer,
      componentTypeIndexBytes.byteOffset,
      4,
    ).getUint32(0, true);
  }

  return {
    componentEntityId: entityAndIndex.slice(0, 32),
    contractVersion: CONTRACT_VERSION_LATEST,
    headerIndex: readIndexFromRoot(entityAndIndex),
    contract,
    contractCodeId,
    componentTypeIndex,
  };
}

export function readSerializedComponentId(
  componentId: GvmComponentId,
): Uint8Array {
  return SerializedComponentId.serialize(componentIdData(componentId));
}

export function decodeNewComponent(bytes: Uint8Array): ParsedNewComponent {
  const raw = deserialize(NewComponent.schema, bytes) as NewComponent;

  const owner = ownerFromDeserialized(raw.owner);
  const pusherEntityId = bytesToPrefixedHex(
    new Uint8Array(raw.pusherEntity),
  ) as EntityId;
  const contractCodeId = formatGvmContractCodeId(pusherEntityId, raw.pushIndex);
  return {
    newComponentIndex: raw.newComponentIndex,
    owner,
    installResult: new Uint8Array(raw.installResult),
    componentCodeId: asGvmComponentCodeId(
      `${contractCodeId}@${formatComponentTypeIndex(raw.componentTypeIndex)}`,
    ),
  };
}

const GvmComponentCodeIdVecSchema = {
  array: {
    type: {
      struct: {
        pusherEntity: fixedBytes(32),
        pushIndex: 'u32' as const,
        componentTypeIndex: 'u32' as const,
      },
    },
  },
};

export function decodeGvmComponentCodeIds(
  bytes: Uint8Array,
): GvmComponentCodeId[] {
  const raw = deserialize(GvmComponentCodeIdVecSchema, bytes) as Array<{
    pusherEntity: number[];
    pushIndex: number;
    componentTypeIndex: number;
  }>;

  return raw.map(item => {
    const pusherEntityId = bytesToPrefixedHex(
      new Uint8Array(item.pusherEntity),
    ) as EntityId;
    return asGvmComponentCodeId(
      `${formatGvmContractCodeId(pusherEntityId, item.pushIndex)}@${formatComponentTypeIndex(
        item.componentTypeIndex,
      )}`,
    );
  });
}

export function componentIdToStorageComponentId(
  componentId: GvmComponentId,
): ComponentId {
  const serializedComponentId = readSerializedComponentId(componentId);
  const componentEntityId = serializedComponentId.subarray(0, 32);
  const headerIndex = new DataView(
    serializedComponentId.buffer,
    serializedComponentId.byteOffset + 36,
    4,
  ).getUint32(0, true);
  const storageBytes = new Uint8Array(37);
  storageBytes.set(componentEntityId, 0);
  new DataView(storageBytes.buffer).setUint32(32, headerIndex, true);
  storageBytes[36] = 3;
  return bytesToPrefixedHex(storageBytes) as ComponentId;
}
