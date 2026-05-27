import type {GvmAccount} from '@gen/rpc-types';
import {cloneBytes} from '@gen/wire-internal';

export interface ActivationPayloadInit {
  readonly componentId: string;
  readonly function: string;
  readonly argsBytes?: Uint8Array;
}

export interface ViewPayloadInit extends ActivationPayloadInit {
  readonly senderAccount: GvmAccount;
}

export class ActivationPayload {
  private readonly componentIdValue: string;
  private readonly functionValue: string;
  private readonly argsBytesValue: Uint8Array;

  constructor(init: ActivationPayloadInit) {
    this.componentIdValue = init.componentId;
    this.functionValue = init.function;
    this.argsBytesValue = cloneBytes(init.argsBytes ?? new Uint8Array());
  }

  get componentId(): string {
    return this.componentIdValue;
  }

  get function(): string {
    return this.functionValue;
  }

  get argsBytes(): Uint8Array {
    return cloneBytes(this.argsBytesValue);
  }
}

export class ViewPayload extends ActivationPayload {
  private readonly senderAccountValue: GvmAccount;

  constructor(init: ViewPayloadInit) {
    super(init);
    this.senderAccountValue = init.senderAccount;
  }

  get senderAccount(): GvmAccount {
    return this.senderAccountValue;
  }
}
