import {WireError} from './errors.js';
import {hmac} from '@noble/hashes/hmac.js';
import {pbkdf2} from '@noble/hashes/pbkdf2.js';
import {
  sha256 as nobleSha256,
  sha512 as nobleSha512,
} from '@noble/hashes/sha2.js';

export function utf8Bytes(value: string): Uint8Array {
  return new TextEncoder().encode(value);
}

export function sha256(bytes: Uint8Array): Uint8Array {
  return Uint8Array.from(nobleSha256(bytes));
}

export function sha512(bytes: Uint8Array): Uint8Array {
  return Uint8Array.from(nobleSha512(bytes));
}

export function hmacSha512(key: Uint8Array, message: Uint8Array): Uint8Array {
  return Uint8Array.from(hmac(nobleSha512, key, message));
}

export function pbkdf2HmacSha512(
  password: Uint8Array,
  salt: Uint8Array,
  iterations: number,
  outputLength: number,
): Uint8Array {
  return Uint8Array.from(
    pbkdf2(nobleSha512, password, salt, {
      c: iterations,
      dkLen: outputLength,
    }),
  );
}

export function secureRandomBytes(length: number): Uint8Array {
  if (!Number.isInteger(length) || length < 0) {
    throw new WireError(
      `secure random length must be a non-negative integer, got ${length}`,
    );
  }
  const cryptoApi = globalThis.crypto;
  if (cryptoApi?.getRandomValues === undefined) {
    throw new WireError('secure randomness is not available in this runtime');
  }
  const bytes = new Uint8Array(length);
  cryptoApi.getRandomValues(bytes);
  return bytes;
}
