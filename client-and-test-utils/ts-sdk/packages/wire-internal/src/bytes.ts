import {
  bytesToHex as nobleBytesToHex,
  concatBytes as nobleConcatBytes,
  hexToBytes as nobleHexToBytes,
} from '@noble/hashes/utils.js';
import {base64, bech32m as bech32mCodec} from '@scure/base';

import {WireDecodingError, WireEncodingError} from './errors.js';

export function cloneBytes(bytes: Uint8Array): Uint8Array {
  return Uint8Array.from(bytes);
}

export const concatBytes: (...chunks: Uint8Array[]) => Uint8Array =
  nobleConcatBytes;

export function hexToBytes(hex: string): Uint8Array {
  return nobleHexToBytes(hex.startsWith('0x') ? hex.slice(2) : hex);
}

export function bytesToHex(bytes: Uint8Array): string {
  return nobleBytesToHex(bytes);
}

export function bytesToPrefixedHex(bytes: Uint8Array): string {
  return `0x${nobleBytesToHex(bytes)}`;
}

export function base64ToBytes(value: string): Uint8Array {
  return base64.decode(value);
}

export function bytesToBase64(bytes: Uint8Array): string {
  return base64.encode(bytes);
}

export function equalBytes(left: Uint8Array, right: Uint8Array): boolean {
  let diff = left.length ^ right.length;
  const maxLength = Math.max(left.length, right.length);
  for (let index = 0; index < maxLength; index += 1) {
    diff |= (left[index] ?? 0) ^ (right[index] ?? 0);
  }
  return diff === 0;
}

export function expectByteLength(
  bytes: Uint8Array,
  expected: number,
  label: string,
): Uint8Array {
  if (bytes.length !== expected) {
    throw new WireEncodingError(
      `${label} must be ${expected} bytes, got ${bytes.length}`,
    );
  }
  return bytes;
}

export function compareBytesLexicographic(
  left: Uint8Array,
  right: Uint8Array,
): number {
  const sharedLength = Math.min(left.length, right.length);
  for (let index = 0; index < sharedLength; index += 1) {
    const difference = (left[index] ?? 0) - (right[index] ?? 0);
    if (difference !== 0) {
      return difference;
    }
  }
  return left.length - right.length;
}

export function decodeBech32m(value: string, hrp?: string): Uint8Array {
  const decoded = bech32mCodec.decodeToBytes(value);
  if (hrp !== undefined && decoded.prefix !== hrp) {
    throw new WireDecodingError(
      `expected bech32m HRP ${hrp}, got ${decoded.prefix}`,
    );
  }
  return decoded.bytes;
}

export function encodeBech32m(hrp: string, bytes: Uint8Array): string {
  return bech32mCodec.encodeFromBytes(hrp, bytes);
}
