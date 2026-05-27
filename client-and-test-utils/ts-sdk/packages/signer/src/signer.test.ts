import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import test from 'node:test';

import {ActivationPayload} from '@gen/payloads';
import {accountFromEntityIdString} from '@gen/payloads';

import {
  Bip44Account,
  Bip44AddressIndex,
  Bip44Change,
  Bip44CoinType,
  Bip44Path,
  ChainId,
  DEFAULT_BIP44_DERIVATION_PATH,
  DEFAULT_BIP44_PATH,
  DEFAULT_EXTERNAL_ACTIVATION_CHAIN_ID,
  DEFAULT_EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION,
  DEFAULT_EXTERNAL_ACTIVATION_VERSION,
  ExternalActivationHeader,
  ExternalActivationVersion,
  GenSigner,
  PayloadEncodingVersion,
  Seed,
  bytesToHex,
  hexToBytes,
} from './index.js';

interface SignerVectorFixture {
  default_bip44_derivation_path: string;
  payload: {
    component_id: string;
    function: string;
    args_hex: string;
  };
  private_key: {
    private_key_hex: string;
    public_key_hex: string;
    entity_id_hex: string;
    signable_buffer_hex: string;
    signature_hex: string;
  };
  mnemonic: {
    phrase: string;
    public_key_hex: string;
    entity_id_hex: string;
    signable_buffer_hex: string;
    signature_hex: string;
  };
}

function loadFixture(): SignerVectorFixture {
  return JSON.parse(
    readFileSync(
      new URL(
        '../../../../test-vectors/gen_signer_vectors.json',
        import.meta.url,
      ),
      'utf8',
    ),
  ) as SignerVectorFixture;
}

function testHeader(): ExternalActivationHeader {
  return new ExternalActivationHeader(
    new ExternalActivationVersion(DEFAULT_EXTERNAL_ACTIVATION_VERSION),
    new ChainId(DEFAULT_EXTERNAL_ACTIVATION_CHAIN_ID),
    100n,
    new PayloadEncodingVersion(
      DEFAULT_EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION,
    ),
  );
}

function testPayload(fixture: SignerVectorFixture) {
  return new ActivationPayload({
    componentId: fixture.payload.component_id,
    function: fixture.payload.function,
    argsBytes: hexToBytes(fixture.payload.args_hex),
  });
}

function prefixedHex(hex: string): `0x${string}` {
  return `0x${hex}`;
}

void test('private-key signer matches Rust vectors', () => {
  const fixture = loadFixture();
  const signer = GenSigner.fromPrivateKeyHex(
    fixture.private_key.private_key_hex,
  );
  const signable = signer.buildSignableActivation(
    testPayload(fixture),
    testHeader(),
  );
  const signed = signer.signActivationPayload(
    testPayload(fixture),
    testHeader(),
  );

  assert.equal(signer.publicKey().toHex(), fixture.private_key.public_key_hex);
  assert.equal(
    signer.entityId(),
    prefixedHex(fixture.private_key.entity_id_hex),
  );
  assert.equal(signer.account(), accountFromEntityIdString(signer.entityId()));
  assert.equal(
    bytesToHex(signable.signableBuffer()),
    fixture.private_key.signable_buffer_hex,
  );
  assert.equal(
    bytesToHex(signed.signature()),
    fixture.private_key.signature_hex,
  );
});

void test('mnemonic signer matches Rust vectors', () => {
  const fixture = loadFixture();
  assert.equal(
    DEFAULT_BIP44_DERIVATION_PATH,
    fixture.default_bip44_derivation_path,
  );

  const signer = GenSigner.fromMnemonicWithPath(
    fixture.mnemonic.phrase,
    fixture.default_bip44_derivation_path,
  );
  const defaultPathSigner = GenSigner.fromMnemonic(fixture.mnemonic.phrase);
  const signable = signer.buildSignableActivation(
    testPayload(fixture),
    testHeader(),
  );
  const signed = signer.signActivationPayload(
    testPayload(fixture),
    testHeader(),
  );

  assert.equal(
    defaultPathSigner.publicKey().toHex(),
    signer.publicKey().toHex(),
  );
  assert.equal(signer.publicKey().toHex(), fixture.mnemonic.public_key_hex);
  assert.equal(signer.entityId(), prefixedHex(fixture.mnemonic.entity_id_hex));
  assert.equal(signer.account(), accountFromEntityIdString(signer.entityId()));
  assert.equal(
    bytesToHex(signable.signableBuffer()),
    fixture.mnemonic.signable_buffer_hex,
  );
  assert.equal(bytesToHex(signed.signature()), fixture.mnemonic.signature_hex);
});

void test('typed Bip44Path is accepted anywhere a derivation path is expected', () => {
  const fixture = loadFixture();
  const typedPath = new Bip44Path(
    Bip44CoinType.GEN,
    Bip44Account.ZERO,
    Bip44Change.EXTERNAL,
    Bip44AddressIndex.ZERO,
  );
  const parsedPath = Bip44Path.parse(DEFAULT_BIP44_DERIVATION_PATH);
  const signerFromString = GenSigner.fromMnemonicWithPath(
    fixture.mnemonic.phrase,
    DEFAULT_BIP44_DERIVATION_PATH,
  );
  const signerFromTyped = GenSigner.fromMnemonicWithPath(
    fixture.mnemonic.phrase,
    typedPath,
  );
  const signerFromParsed = GenSigner.fromMnemonicWithPath(
    fixture.mnemonic.phrase,
    parsedPath,
  );

  assert.equal(DEFAULT_BIP44_PATH.toString(), DEFAULT_BIP44_DERIVATION_PATH);
  assert.equal(typedPath.toString(), DEFAULT_BIP44_DERIVATION_PATH);
  assert.equal(parsedPath.toString(), DEFAULT_BIP44_DERIVATION_PATH);
  assert.equal(
    signerFromTyped.publicKey().toHex(),
    signerFromString.publicKey().toHex(),
  );
  assert.equal(
    signerFromParsed.publicKey().toHex(),
    signerFromString.publicKey().toHex(),
  );
});

void test('signer rejects invalid mnemonics before derivation', () => {
  assert.throws(
    () => GenSigner.fromMnemonic('abandon abandon abandon'),
    /invalid mnemonic/i,
  );
});

void test('mnemonic passphrase changes the derived signer and remains stable', () => {
  const fixture = loadFixture();
  const withoutPassphrase = GenSigner.fromMnemonic(fixture.mnemonic.phrase);
  const withPassphraseA = GenSigner.fromMnemonicWithPassphrase(
    fixture.mnemonic.phrase,
    'gen-passphrase',
  );
  const withPassphraseB = GenSigner.fromMnemonicWithPassphrase(
    fixture.mnemonic.phrase,
    'gen-passphrase',
  );

  assert.notEqual(
    withoutPassphrase.publicKey().toHex(),
    withPassphraseA.publicKey().toHex(),
  );
  assert.equal(
    withPassphraseA.publicKey().toHex(),
    withPassphraseB.publicKey().toHex(),
  );
});

void test('slip10 seed constructors remain stable for the default path', () => {
  const seed = Uint8Array.from({length: 32}, (_value, index) => index);
  const fromDefault = GenSigner.fromSlip10Seed(seed);
  const fromExplicit = GenSigner.fromSlip10SeedWithPath(
    seed,
    DEFAULT_BIP44_DERIVATION_PATH,
  );
  const typedSeed = new Seed(seed);
  const typedPath = Bip44Path.parse(DEFAULT_BIP44_DERIVATION_PATH);
  const fromTyped = GenSigner.fromSlip10SeedWithPath(typedSeed, typedPath);

  assert.equal(
    fromDefault.publicKey().toHex(),
    fromExplicit.publicKey().toHex(),
  );
  assert.equal(fromDefault.entityId(), fromExplicit.entityId());
  assert.equal(fromTyped.publicKey().toHex(), fromExplicit.publicKey().toHex());
  assert.equal(fromTyped.entityId(), fromExplicit.entityId());
});

void test('signer rejects unhardened mnemonic derivation paths', () => {
  const fixture = loadFixture();

  assert.throws(
    () =>
      GenSigner.fromMnemonicWithPath(
        fixture.mnemonic.phrase,
        "m/44/218'/0'/0/0",
      ),
    /purpose must be hardened/i,
  );
});

void test('signer rejects hardened change and address segments', () => {
  const fixture = loadFixture();

  assert.throws(
    () =>
      GenSigner.fromMnemonicWithPath(
        fixture.mnemonic.phrase,
        "m/44'/218'/0'/0'/0'",
      ),
    /change must be unhardened/i,
  );
});

void test('signer rejects mismatched signable activation', () => {
  const fixture = loadFixture();
  const signer = GenSigner.fromPrivateKeyHex(
    fixture.private_key.private_key_hex,
  );
  const otherSigner = GenSigner.fromMnemonic(fixture.mnemonic.phrase);
  const foreignActivation = otherSigner.buildSignableActivation(
    testPayload(fixture),
    testHeader(),
  );

  assert.throws(
    () => signer.signActivation(foreignActivation),
    /activation signer mismatch/,
  );
});

void test('private-key constructors require the canonical 32-byte Ed25519 seed', () => {
  assert.throws(
    () => GenSigner.fromPrivateKeyHex('11'.repeat(31)),
    /Ed25519 private key must be 32 bytes/i,
  );
});

void test('trusted callers can explicitly skip raw private-key self-validation', () => {
  const fixture = loadFixture();
  const validated = GenSigner.fromPrivateKeyHex(
    fixture.private_key.private_key_hex,
  );
  const skipped = GenSigner.fromPrivateKeyHex(
    fixture.private_key.private_key_hex,
    {
      skipValidation: true,
    },
  );

  assert.equal(skipped.publicKey().toHex(), validated.publicKey().toHex());
  assert.equal(skipped.entityId(), validated.entityId());
});

void test('destroy zeroizes the private key seed and blocks future signing', () => {
  const fixture = loadFixture();
  const signer = GenSigner.fromPrivateKeyHex(
    fixture.private_key.private_key_hex,
  );
  const signable = signer.buildSignableActivation(
    testPayload(fixture),
    testHeader(),
  );

  signer.destroy();

  assert.equal(signer.isDestroyed(), true);
  assert.throws(
    () => signer.signBytes(signable.signableBuffer()),
    /signer has been destroyed/i,
  );
  assert.throws(
    () => signer.signActivation(signable),
    /signer has been destroyed/i,
  );
});
