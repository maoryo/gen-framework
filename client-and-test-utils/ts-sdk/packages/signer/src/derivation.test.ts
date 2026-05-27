import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import test from 'node:test';

import {ActivationPayload} from '@gen/payloads';

import {bytesToHex} from './index.js';
import {
  ChainId,
  DEFAULT_EXTERNAL_ACTIVATION_CHAIN_ID,
  DEFAULT_EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION,
  DEFAULT_EXTERNAL_ACTIVATION_VERSION,
  ExternalActivationVersion,
  PayloadEncodingVersion,
} from './index.js';
import {
  deriveEd25519PrivateKeyFromSeed,
  mnemonicToSeedBytes,
} from './derivation.js';
import {GenSigner} from './signer.js';
import {ExternalActivationHeader} from './wire.js';

interface DerivationVectorCase {
  readonly path: string;
  readonly private_key_hex: string;
  readonly public_key_hex: string;
  readonly entity_id_hex: string;
  readonly signable_buffer_hex: string;
  readonly signature_hex: string;
}

interface DerivationVectorFixture {
  readonly mnemonic_phrase: string;
  readonly cases: readonly DerivationVectorCase[];
}

function loadFixture(): DerivationVectorFixture {
  return JSON.parse(
    readFileSync(
      new URL(
        '../../../../test-vectors/gen_signer_derivation_vectors.json',
        import.meta.url,
      ),
      'utf8',
    ),
  ) as DerivationVectorFixture;
}

function testPayload(): ActivationPayload {
  return new ActivationPayload({
    componentId:
      'grd@10vqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzqqqqqj3v6r0,grd@1z5psqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzqqqqq2z5c04,grd@10vqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzqqqqqj3v6r0,grd@1qqqqqqqrrzp3j',
    function: 'mint',
    argsBytes: Uint8Array.from([1, 2, 3]),
  });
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

void test('derivation vectors remain stable across supported Ed25519 paths', () => {
  const fixture = loadFixture();
  const seed = mnemonicToSeedBytes(fixture.mnemonic_phrase);

  for (const testCase of fixture.cases) {
    const privateKeyHex = bytesToHex(
      deriveEd25519PrivateKeyFromSeed(seed, testCase.path),
    );
    const signer = GenSigner.fromMnemonicWithPath(
      fixture.mnemonic_phrase,
      testCase.path,
    );
    const signable = signer.buildSignableActivation(
      testPayload(),
      testHeader(),
    );
    const signatureHex = bytesToHex(
      signer.signActivation(signable).signature(),
    );

    assert.equal(privateKeyHex, testCase.private_key_hex);
    assert.equal(signer.publicKey().toHex(), testCase.public_key_hex);
    assert.equal(signer.entityId(), `0x${testCase.entity_id_hex}`);
    assert.equal(
      bytesToHex(signable.signableBuffer()),
      testCase.signable_buffer_hex,
    );
    assert.equal(signatureHex, testCase.signature_hex);
  }
});
