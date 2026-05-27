import {
  serialize as borshSerialize,
  deserialize as borshDeserialize,
  type Schema,
} from 'borsh';

export {type Schema} from 'borsh';

export const MAX_U32 = 0xffff_ffff;

export function serialize(schema: Schema, value: unknown): Uint8Array {
  return borshSerialize(schema, value);
}

export function deserialize(schema: Schema, buffer: Uint8Array): unknown {
  return borshDeserialize(schema, buffer);
}

export function fixedBytes(len: number): Schema {
  return {array: {type: 'u8', len}};
}

export function vecBytes(): Schema {
  return {array: {type: 'u8'}};
}
