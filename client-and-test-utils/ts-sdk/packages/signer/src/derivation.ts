import {mnemonicToSeedSync, validateMnemonic} from '@scure/bip39';
import {wordlist as englishWordlist} from '@scure/bip39/wordlists/english.js';
import {
  concatBytes,
  hmacSha512,
  hexToBytes,
  secureRandomBytes,
  utf8Bytes,
  bytesToHex,
  cloneBytes,
  expectByteLength,
} from '@gen/wire-internal';

import {SignerInputError} from './errors.js';
import {
  DEFAULT_BIP44_DERIVATION_PATH,
  GEN_COIN_TYPE,
} from './generated-constants.js';

export {DEFAULT_BIP44_DERIVATION_PATH};
export const SEED_LENGTH_IN_BYTES = 32;
const HARDENED_OFFSET = 0x8000_0000;
const MAX_UNHARDENED_INDEX = HARDENED_OFFSET - 1;
const BIP44_PURPOSE = 44;
const ED25519_CURVE_LABEL = utf8Bytes('ed25519 seed');

function writeU32Be(value: number): Uint8Array {
  const bytes = new Uint8Array(4);
  new DataView(bytes.buffer).setUint32(0, value, false);
  return bytes;
}

function normalizeMnemonic(phrase: string): string {
  return phrase.normalize('NFKD').trim().replace(/\s+/g, ' ');
}

function normalizePassphrase(passphrase: string): string {
  return passphrase.normalize('NFKD');
}

function assertU31(value: number, label: string): number {
  if (
    !Number.isSafeInteger(value) ||
    value < 0 ||
    value > MAX_UNHARDENED_INDEX
  ) {
    throw new SignerInputError(
      `invalid ${label}: ${value} already has the hardened bit set`,
    );
  }
  return value;
}

export class Bip44Purpose {
  static readonly BIP44 = new Bip44Purpose();

  private constructor() {}

  get(): number {
    return BIP44_PURPOSE;
  }
}

export class Bip44CoinType {
  static readonly GEN = new Bip44CoinType(GEN_COIN_TYPE);
  static readonly ZERO = new Bip44CoinType(0);

  constructor(private readonly value: number) {
    assertU31(value, 'coin type');
  }

  get(): number {
    return this.value;
  }
}

export class Bip44Account {
  static readonly ZERO = new Bip44Account(0);

  constructor(private readonly value: number) {
    assertU31(value, 'account');
  }

  get(): number {
    return this.value;
  }
}

export class Bip44Change {
  static readonly EXTERNAL = new Bip44Change(0);
  static readonly INTERNAL = new Bip44Change(1);
  static readonly ZERO = Bip44Change.EXTERNAL;

  constructor(private readonly value: number) {
    assertU31(value, 'change');
  }

  get(): number {
    return this.value;
  }
}

export class Bip44AddressIndex {
  static readonly ZERO = new Bip44AddressIndex(0);

  constructor(private readonly value: number) {
    assertU31(value, 'address index');
  }

  get(): number {
    return this.value;
  }
}

export class Bip44Path {
  static readonly DEFAULT = new Bip44Path(
    Bip44CoinType.GEN,
    Bip44Account.ZERO,
    Bip44Change.EXTERNAL,
    Bip44AddressIndex.ZERO,
  );

  static parse(path: string): Bip44Path {
    const [purpose, coinType, account, change, addressIndex] =
      parseGenEd25519Path(path);
    if (purpose !== BIP44_PURPOSE) {
      throw new SignerInputError('Invalid derivation path purpose');
    }
    return new Bip44Path(
      new Bip44CoinType(coinType),
      new Bip44Account(account),
      new Bip44Change(change),
      new Bip44AddressIndex(addressIndex),
    );
  }

  constructor(
    private readonly coinTypeValue: Bip44CoinType,
    private readonly accountValue: Bip44Account,
    private readonly changeValue: Bip44Change,
    private readonly addressIndexValue: Bip44AddressIndex,
  ) {}

  purpose(): Bip44Purpose {
    return Bip44Purpose.BIP44;
  }

  coinType(): Bip44CoinType {
    return this.coinTypeValue;
  }

  account(): Bip44Account {
    return this.accountValue;
  }

  change(): Bip44Change {
    return this.changeValue;
  }

  addressIndex(): Bip44AddressIndex {
    return this.addressIndexValue;
  }

  segments(): [number, number, number, number, number] {
    return [
      this.purpose().get(),
      this.coinTypeValue.get(),
      this.accountValue.get(),
      this.changeValue.get(),
      this.addressIndexValue.get(),
    ];
  }

  toString(): string {
    return `m/${this.purpose().get()}'/${this.coinTypeValue.get()}'/${this.accountValue.get()}'/${this.changeValue.get()}/${this.addressIndexValue.get()}`;
  }
}

export const DEFAULT_BIP44_PATH = Bip44Path.DEFAULT;

export class Seed {
  static generate(): Seed {
    return new Seed(secureRandomBytes(SEED_LENGTH_IN_BYTES));
  }

  static fromHex(seedHex: string): Seed {
    return new Seed(hexToBytes(seedHex));
  }

  private readonly bytesValue: Uint8Array;

  constructor(bytes: Uint8Array) {
    this.bytesValue = cloneBytes(
      expectByteLength(bytes, SEED_LENGTH_IN_BYTES, 'SLIP-0010 seed'),
    );
  }

  asBytes(): Uint8Array {
    return cloneBytes(this.bytesValue);
  }

  toHex(): string {
    return bytesToHex(this.bytesValue);
  }

  destroy(): void {
    this.bytesValue.fill(0);
  }
}

function parsePathSegment(
  segment: string,
  requireHardened: boolean,
  label: string,
): number {
  const hardened = segment.endsWith("'");
  if (requireHardened && !hardened) {
    throw new SignerInputError(`${label} must be hardened`);
  }
  if (!requireHardened && hardened) {
    throw new SignerInputError(`${label} must be unhardened`);
  }

  const rawValue = hardened ? segment.slice(0, -1) : segment;
  if (!/^\d+$/.test(rawValue)) {
    throw new SignerInputError('Invalid derivation path');
  }

  return assertU31(Number.parseInt(rawValue, 10), label);
}

function parseGenEd25519Path(path: string): number[] {
  const segments = path.trim().split('/');
  if (segments.length !== 6 || segments[0] !== 'm') {
    throw new SignerInputError('Invalid derivation path');
  }

  const purpose = parsePathSegment(segments[1] ?? '', true, 'purpose');
  if (purpose !== BIP44_PURPOSE) {
    throw new SignerInputError('Invalid derivation path purpose');
  }

  return [
    purpose,
    parsePathSegment(segments[2] ?? '', true, 'coin_type'),
    parsePathSegment(segments[3] ?? '', true, 'account'),
    parsePathSegment(segments[4] ?? '', false, 'change'),
    parsePathSegment(segments[5] ?? '', false, 'address_index'),
  ];
}

function pathSegments(
  path: string | Bip44Path,
): [number, number, number, number, number] {
  if (path instanceof Bip44Path) {
    return path.segments();
  }
  return parseGenEd25519Path(path) as [number, number, number, number, number];
}

export function mnemonicToSeedBytes(
  phrase: string,
  passphrase = '',
): Uint8Array {
  const normalized = normalizeMnemonic(phrase);
  if (!validateMnemonic(normalized, englishWordlist)) {
    throw new SignerInputError('Invalid mnemonic');
  }
  return mnemonicToSeedSync(normalized, normalizePassphrase(passphrase));
}

export function deriveEd25519PrivateKeyFromSeed(
  seedBytes: Uint8Array | Seed,
  path: string | Bip44Path,
): Uint8Array {
  const seed =
    seedBytes instanceof Seed ? seedBytes.asBytes() : cloneBytes(seedBytes);
  const indices = pathSegments(path);
  let keyMaterial = hmacSha512(ED25519_CURVE_LABEL, seed);
  let privateKey = Uint8Array.from(keyMaterial.subarray(0, 32));
  let chainCode = Uint8Array.from(keyMaterial.subarray(32));
  keyMaterial.fill(0);
  seed.fill(0);

  // SLIP-0010 Ed25519 derivation hardens every path segment on the wire, even
  // for the unhardened-looking change/address path notation in the string form.
  for (const index of indices) {
    const nextKeyMaterial = hmacSha512(
      chainCode,
      concatBytes(
        Uint8Array.of(0),
        privateKey,
        writeU32Be(index + HARDENED_OFFSET),
      ),
    );
    privateKey.fill(0);
    chainCode.fill(0);
    keyMaterial = nextKeyMaterial;
    privateKey = Uint8Array.from(keyMaterial.subarray(0, 32));
    chainCode = Uint8Array.from(keyMaterial.subarray(32));
    keyMaterial.fill(0);
  }

  chainCode.fill(0);
  return privateKey;
}
