import {
  ActivationPayload,
  accountComponentIdForEntity,
  buildActivationPayload,
  componentIdData,
  entityIdFromAccount,
  formatGvmContract,
  formatGvmContractCodeId,
  formatGvmComponentId,
  parseGvmContract,
} from '@gen/payloads';
import {FaucetTransferArgs} from '@gen/schemas';
import type {
  EntityId,
  GvmAccount,
  GvmComponentId,
  GvmContract,
  GvmContractCodeId,
} from '@gen/rpc-types';
import {
  bytesToPrefixedHex,
  hexToBytes,
  sha256,
  utf8Bytes,
} from '@gen/wire-internal';
import {GenSigner} from '@gen/signer';

import {ActivationTag} from './activation-options.js';
import {SdkValidationError} from './errors.js';

const ACCOUNT_CREATE_ENTITY_WITH_ID_FUNC = 'create_entity_with_id';
export const FAUCET_TRANSFER_METHOD = 'transfer';
export const FAUCET_TRANSFER_WITH_CONFIRMATION_METHOD =
  'transfer_with_confirmation';
const FAUCET_SEED = 'gen-faucet';
const GENESIS_FT_ENTITY_ID_LABEL = 'gen_fungible_token';
const FAUCET_ENTITY_ID_LOW_U64 = 0xd198_c938_33ea_6bdfn;
const GENESIS_FT_HOLDER_COMPONENT_TYPE_INDEX = 2;
const GENESIS_FT_PUSH_INDEX = 1;
const MAX_U128 = 0xffff_ffff_ffff_ffff_ffff_ffff_ffff_ffffn;

let cachedFaucetSigner: GenSigner | undefined;
let cachedGenesisFungibleTokenEntityId: EntityId | undefined;
let cachedGenesisFungibleTokenContract: GvmContract | undefined;
let cachedGenesisFungibleTokenCodeId: GvmContractCodeId | undefined;

export interface FaucetTransferOptionsInit {
  readonly tokenContract?: GvmContract;
  readonly withConfirmation?: boolean;
  /**
   * Optional external-activation tag forwarded by `GenClient.faucet(...)`
   * during submission. This is intentionally accepted here for Rust SDK parity,
   * but is not encoded into the raw payload bytes.
   */
  readonly tag?: number;
}

export interface FaucetTransferOptions {
  readonly tokenContract: GvmContract;
  readonly withConfirmation: boolean;
  readonly tag: number;
}

function resolvedFaucetOptions(
  init: FaucetTransferOptionsInit = {},
): FaucetTransferOptions {
  return {
    tokenContract: init.tokenContract ?? genesisFungibleTokenContract(),
    withConfirmation: init.withConfirmation ?? false,
    tag: normalizeActivationTag(init.tag ?? 0),
  };
}

function validateAmount(amount: bigint): bigint {
  if (amount < 0n || amount > MAX_U128) {
    throw new SdkValidationError(
      `Faucet transfer amount must fit in u128 (0..2^128-1), got ${amount}`,
    );
  }
  return amount;
}

function normalizeActivationTag(tag: number): number {
  return new ActivationTag(tag).asNumber();
}

function faucetSeedPrivateKey(): Uint8Array {
  return sha256(utf8Bytes(FAUCET_SEED));
}

export function faucetSigner(): GenSigner {
  cachedFaucetSigner ??= GenSigner.fromPrivateKeyBytes(faucetSeedPrivateKey());
  return cachedFaucetSigner;
}

export function faucetEntityId(): EntityId {
  return faucetSigner().entityId() as EntityId;
}

export function genesisFungibleTokenEntityId(): EntityId {
  if (cachedGenesisFungibleTokenEntityId === undefined) {
    const bytes = new Uint8Array(32);
    new DataView(bytes.buffer).setBigUint64(0, FAUCET_ENTITY_ID_LOW_U64, true);
    bytes.set(utf8Bytes(GENESIS_FT_ENTITY_ID_LABEL), 8);
    cachedGenesisFungibleTokenEntityId = bytesToPrefixedHex(bytes) as EntityId;
  }
  return cachedGenesisFungibleTokenEntityId;
}

export function genesisFungibleTokenCodeId(): GvmContractCodeId {
  cachedGenesisFungibleTokenCodeId ??= formatGvmContractCodeId(
    genesisFungibleTokenEntityId(),
    GENESIS_FT_PUSH_INDEX,
  );
  return cachedGenesisFungibleTokenCodeId;
}

export function genesisFungibleTokenContract(): GvmContract {
  cachedGenesisFungibleTokenContract ??= formatGvmContract(
    genesisFungibleTokenEntityId(),
    GENESIS_FT_PUSH_INDEX,
  );
  return cachedGenesisFungibleTokenContract;
}

export function genesisFungibleTokenHolderComponentId(
  entityId: EntityId,
  tokenContract: GvmContract = genesisFungibleTokenContract(),
): GvmComponentId {
  const parsedTokenContract = parseGvmContract(tokenContract);
  return formatGvmComponentId({
    componentEntityId: entityId,
    headerIndex: 0,
    contract: tokenContract,
    contractCodeId: formatGvmContractCodeId(
      parsedTokenContract.deployerEntityId,
      parsedTokenContract.componentIndex,
    ),
    componentTypeIndex: GENESIS_FT_HOLDER_COMPONENT_TYPE_INDEX,
  });
}

export function buildCreateAccountPayload(
  account: GvmAccount,
): ActivationPayload {
  return buildActivationPayload(
    accountComponentIdForEntity(faucetEntityId()),
    ACCOUNT_CREATE_ENTITY_WITH_ID_FUNC,
    serializeEntityId(entityIdFromAccount(account)),
  );
}

export function buildFaucetTransferPayload(
  recipient: GvmAccount,
  amount: bigint,
  init: FaucetTransferOptionsInit = {},
): ActivationPayload {
  const resolvedAmount = validateAmount(amount);
  if (resolvedAmount === 0n) {
    throw new SdkValidationError('Faucet transfer amount must be > 0');
  }

  const options = resolvedFaucetOptions(init);
  const senderHolder = genesisFungibleTokenHolderComponentId(
    faucetEntityId(),
    options.tokenContract,
  );
  const recipientHolder = genesisFungibleTokenHolderComponentId(
    entityIdFromAccount(recipient),
    options.tokenContract,
  );
  const argsBytes = FaucetTransferArgs.serialize({
    amount: resolvedAmount,
    recipientHolder: componentIdData(recipientHolder),
  });

  return buildActivationPayload(
    senderHolder,
    options.withConfirmation
      ? FAUCET_TRANSFER_WITH_CONFIRMATION_METHOD
      : FAUCET_TRANSFER_METHOD,
    argsBytes,
  );
}

function serializeEntityId(entityId: EntityId): Uint8Array {
  return hexToBytes(entityId);
}
