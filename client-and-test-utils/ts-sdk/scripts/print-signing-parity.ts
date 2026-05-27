import {readFileSync} from 'node:fs';

import {ActivationPayload} from '@gen/payloads';

import {
  ChainId,
  DEFAULT_BIP44_DERIVATION_PATH,
  DEFAULT_EXTERNAL_ACTIVATION_CHAIN_ID,
  DEFAULT_EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION,
  DEFAULT_EXTERNAL_ACTIVATION_VERSION,
  ExternalActivationHeader,
  ExternalActivationVersion,
  GenSigner,
  PayloadEncodingVersion,
  bytesToHex,
  hexToBytes,
} from '../packages/signer/src/index.js';

interface SignerVectorFixture {
  default_bip44_derivation_path: string;
  payload: {
    component_id: string;
    function: string;
    args_hex: string;
  };
  private_key: {
    private_key_hex: string;
  };
  mnemonic: {
    phrase: string;
  };
}

interface SigningParityVector {
  readonly public_key_hex: string;
  readonly entity_id_hex: string;
  readonly signable_buffer_hex: string;
  readonly activation_id: string;
  readonly signature_hex: string;
  readonly signed_activation_hex: string;
}

interface SigningParitySnapshot {
  readonly private_key: SigningParityVector;
  readonly mnemonic: SigningParityVector;
}

function loadFixture(): SignerVectorFixture {
  return JSON.parse(
    readFileSync(
      new URL('../../test-vectors/gen_signer_vectors.json', import.meta.url),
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

function testPayload(fixture: SignerVectorFixture): ActivationPayload {
  return new ActivationPayload({
    componentId: fixture.payload.component_id,
    function: fixture.payload.function,
    argsBytes: hexToBytes(fixture.payload.args_hex),
  });
}

function vectorForSigner(
  signer: GenSigner,
  payload: ActivationPayload,
): SigningParityVector {
  const header = testHeader();
  const signable = signer.buildSignableActivation(payload, header);
  const signed = signer.signActivationPayload(payload, header);

  return {
    public_key_hex: signer.publicKey().toHex(),
    entity_id_hex: signer.entityId().slice(2),
    signable_buffer_hex: bytesToHex(signable.signableBuffer()),
    activation_id: signed.activationId(),
    signature_hex: bytesToHex(signed.signature()),
    signed_activation_hex: bytesToHex(signed.toBytes()),
  };
}

function buildSigningParitySnapshot(): SigningParitySnapshot {
  const fixture = loadFixture();
  const payload = testPayload(fixture);

  if (DEFAULT_BIP44_DERIVATION_PATH !== fixture.default_bip44_derivation_path) {
    throw new Error(
      `default derivation path mismatch: expected ${fixture.default_bip44_derivation_path}, got ${DEFAULT_BIP44_DERIVATION_PATH}`,
    );
  }

  return {
    private_key: vectorForSigner(
      GenSigner.fromPrivateKeyHex(fixture.private_key.private_key_hex),
      payload,
    ),
    mnemonic: vectorForSigner(
      GenSigner.fromMnemonicWithPath(
        fixture.mnemonic.phrase,
        fixture.default_bip44_derivation_path,
      ),
      payload,
    ),
  };
}

console.log(JSON.stringify(buildSigningParitySnapshot(), null, 2));
