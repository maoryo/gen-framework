export {
  base64ToBytes,
  compareBytesLexicographic,
  bytesToBase64,
  bytesToHex,
  bytesToPrefixedHex,
  cloneBytes,
  concatBytes,
  decodeBech32m,
  encodeBech32m,
  equalBytes,
  hexToBytes,
  serialize,
} from '@gen/wire-internal';
export {
  Bip44Account,
  Bip44AddressIndex,
  Bip44Change,
  Bip44CoinType,
  Bip44Path,
  Bip44Purpose,
  DEFAULT_BIP44_DERIVATION_PATH,
  DEFAULT_BIP44_PATH,
  SEED_LENGTH_IN_BYTES,
  Seed,
} from './derivation.js';
export {parseActivationId, serializeGvmComponentId} from './ids.js';
export {
  ActivationSignerMismatchError,
  SignerError,
  SignerInputError,
  SignerStateError,
  SignerValidationError,
} from './errors.js';
export {
  type EddsaSigner,
  GenSigner,
  type GenSignerPrivateKeyOptions,
} from './signer.js';
export {
  DEFAULT_EXTERNAL_ACTIVATION_CHAIN_ID,
  DEFAULT_EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION,
  DEFAULT_EXTERNAL_ACTIVATION_VALID_UNTIL_BLOCK,
  DEFAULT_EXTERNAL_ACTIVATION_VERSION,
  DEFAULT_MAX_EXTERNAL_ACTIVATION_VALIDITY_WINDOW_IN_BLOCKS,
} from './runtime-defaults.js';
export {GVM_COMPONENT_ID_HRP} from '@gen/wire-internal';
export {GEN_COIN_TYPE} from './generated-constants.js';
export {
  ChainId,
  ExternalActivationHeader,
  ExternalActivationVersion,
  GenExternalActivation,
  GenPublicKey,
  GenReadOnlyActivation,
  PayloadEncodingVersion,
  SignableGenExternalActivation,
} from './wire.js';
