import {ed25519} from '@noble/curves/ed25519.js';
import {ActivationPayload, accountFromEntityIdString} from '@gen/payloads';
import type {GvmAccount} from '@gen/rpc-types';
import {
  bytesToHex,
  cloneBytes,
  concatBytes,
  expectByteLength,
  hexToBytes,
  secureRandomBytes,
  sha256,
  utf8Bytes,
} from '@gen/wire-internal';

import {
  GenExternalActivation,
  GenPublicKey,
  SignableGenExternalActivation,
  type ExternalActivationHeader,
} from './wire.js';
import {
  Bip44Path,
  DEFAULT_BIP44_DERIVATION_PATH,
  Seed,
  deriveEd25519PrivateKeyFromSeed,
  mnemonicToSeedBytes,
} from './derivation.js';
import {
  ActivationSignerMismatchError,
  SignerInputError,
  SignerStateError,
  SignerValidationError,
} from './errors.js';

const SIGNER_VALIDATION_MESSAGE = utf8Bytes('gen signer validation');

export interface GenSignerPrivateKeyOptions {
  readonly skipValidation?: boolean;
}

export interface EddsaSigner {
  publicKey(): GenPublicKey;
  signBytes(message: Uint8Array): Uint8Array | Promise<Uint8Array>;
  signActivation?(
    activation: SignableGenExternalActivation,
  ): GenExternalActivation | Promise<GenExternalActivation>;
}

function publicKeyFromSeed(seed: Uint8Array): Uint8Array {
  return expectByteLength(ed25519.getPublicKey(seed), 32, 'Ed25519 public key');
}

function writeU32Le(value: number): Uint8Array {
  if (!Number.isSafeInteger(value) || value < 0 || value > 0xffff_ffff) {
    throw new SignerInputError(`seed index must be a u32, got ${value}`);
  }
  const bytes = new Uint8Array(4);
  new DataView(bytes.buffer).setUint32(0, value, true);
  return bytes;
}

function validatedPublicKeyFromSeed(
  seed: Uint8Array,
  options: GenSignerPrivateKeyOptions = {},
): GenPublicKey {
  const publicKey = new GenPublicKey(publicKeyFromSeed(seed));
  if (!options.skipValidation) {
    // Any 32-byte Ed25519 seed is structurally usable, so this check is aimed
    // at catching runtime/provider corruption rather than rejecting a special
    // subset of seed values.
    const signature = ed25519.sign(SIGNER_VALIDATION_MESSAGE, seed);
    if (
      !ed25519.verify(signature, SIGNER_VALIDATION_MESSAGE, publicKey.toBytes())
    ) {
      throw new SignerValidationError('invalid Ed25519 private key seed');
    }
  }
  return publicKey;
}

export class GenSigner implements EddsaSigner {
  private destroyed = false;

  private constructor(
    private readonly privateKeySeed: Uint8Array,
    private readonly publicKeyValue: GenPublicKey,
  ) {}

  static generate(): GenSigner {
    return GenSigner.fromPrivateKeyBytes(secureRandomBytes(32));
  }

  /**
   * Constructs a signer from the canonical 32-byte Ed25519 secret seed.
   * This is not the expanded 64-byte secret key and not the clamped scalar.
   */
  static fromPrivateKeyBytes(
    bytes: Uint8Array,
    options: GenSignerPrivateKeyOptions = {},
  ): GenSigner {
    const seed = expectByteLength(bytes, 32, 'Ed25519 private key');
    return new GenSigner(
      cloneBytes(seed),
      validatedPublicKeyFromSeed(seed, options),
    );
  }

  static fromPrivateKeyHex(
    hex: string,
    options: GenSignerPrivateKeyOptions = {},
  ): GenSigner {
    return GenSigner.fromPrivateKeyBytes(hexToBytes(hex), options);
  }

  static fromMnemonic(phrase: string): GenSigner {
    return GenSigner.fromMnemonicWithPath(
      phrase,
      DEFAULT_BIP44_DERIVATION_PATH,
    );
  }

  static fromMnemonicWithPassphrase(
    phrase: string,
    passphrase: string,
  ): GenSigner {
    return GenSigner.fromMnemonicWithPassphraseAndPath(
      phrase,
      passphrase,
      DEFAULT_BIP44_DERIVATION_PATH,
    );
  }

  static fromMnemonicWithPath(
    phrase: string,
    path: string | Bip44Path,
  ): GenSigner {
    return GenSigner.fromMnemonicWithPassphraseAndPath(phrase, '', path);
  }

  static fromMnemonicWithPassphraseAndPath(
    phrase: string,
    passphrase: string,
    path: string | Bip44Path,
  ): GenSigner {
    const seed = mnemonicToSeedBytes(phrase, passphrase);
    try {
      const derivedPrivateKey = deriveEd25519PrivateKeyFromSeed(seed, path);
      try {
        return GenSigner.fromPrivateKeyBytes(derivedPrivateKey);
      } finally {
        derivedPrivateKey.fill(0);
      }
    } finally {
      seed.fill(0);
    }
  }

  static fromSlip10Seed(seedBytes: Uint8Array | Seed): GenSigner {
    return GenSigner.fromSlip10SeedWithPath(
      seedBytes,
      DEFAULT_BIP44_DERIVATION_PATH,
    );
  }

  static fromSlip10SeedWithPath(
    seedBytes: Uint8Array | Seed,
    path: string | Bip44Path,
  ): GenSigner {
    const seed =
      seedBytes instanceof Seed
        ? seedBytes.asBytes()
        : cloneBytes(expectByteLength(seedBytes, 32, 'SLIP-0010 seed'));
    const derivedPrivateKey = deriveEd25519PrivateKeyFromSeed(seed, path);
    try {
      return GenSigner.fromPrivateKeyBytes(derivedPrivateKey);
    } finally {
      derivedPrivateKey.fill(0);
      seed.fill(0);
    }
  }

  static fromSeed(seed: Uint8Array): GenSigner {
    return GenSigner.fromPrivateKeyBytes(sha256(seed));
  }

  static fromSeedAndIndex(seed: Uint8Array, index: number): GenSigner {
    return GenSigner.fromSeed(concatBytes(seed, writeU32Le(index)));
  }

  publicKey(): GenPublicKey {
    return this.publicKeyValue;
  }

  entityId(): string {
    return this.publicKeyValue.entityId();
  }

  account(): GvmAccount {
    return accountFromEntityIdString(this.entityId());
  }

  buildSignableActivation(
    payload: ActivationPayload,
    header: ExternalActivationHeader,
    tag = 0,
  ): SignableGenExternalActivation {
    this.assertActive();
    return SignableGenExternalActivation.fromPayload(
      payload,
      header,
      this.publicKeyValue,
      tag,
    );
  }

  signActivation(
    activation: SignableGenExternalActivation,
  ): GenExternalActivation {
    this.assertActive();
    if (activation.signer().toHex() !== this.publicKeyValue.toHex()) {
      throw ActivationSignerMismatchError.forSignerMismatch(
        this.publicKeyValue.toHex(),
        activation.signer().toHex(),
      );
    }
    return activation.intoSigned(this.signBytes(activation.signableBuffer()));
  }

  sign(activation: SignableGenExternalActivation): GenExternalActivation {
    return this.signActivation(activation);
  }

  signActivationPayload(
    payload: ActivationPayload,
    header: ExternalActivationHeader,
    tag = 0,
  ): GenExternalActivation {
    this.assertActive();
    return this.sign(this.buildSignableActivation(payload, header, tag));
  }

  signBytes(message: Uint8Array): Uint8Array {
    this.assertActive();
    return ed25519.sign(message, this.privateKeySeed);
  }

  destroy(): void {
    if (this.destroyed) {
      return;
    }
    this.privateKeySeed.fill(0);
    this.destroyed = true;
  }

  isDestroyed(): boolean {
    return this.destroyed;
  }

  static verify(
    publicKey: GenPublicKey,
    message: Uint8Array,
    signature: Uint8Array,
  ): boolean {
    return ed25519.verify(
      expectByteLength(signature, 64, 'Ed25519 signature'),
      message,
      publicKey.toBytes(),
    );
  }

  toString(): string {
    return `GenSigner(${this.publicKeyValue.toHex()})`;
  }

  private assertActive(): void {
    if (this.destroyed) {
      throw new SignerStateError('signer has been destroyed');
    }
  }
}

export function bytesToEd25519SignatureHex(bytes: Uint8Array): string {
  return bytesToHex(expectByteLength(bytes, 64, 'Ed25519 signature'));
}
