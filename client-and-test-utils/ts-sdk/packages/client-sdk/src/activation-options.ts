import {DEFAULT_EXTERNAL_ACTIVATION_VALID_UNTIL_BLOCK} from '@gen/signer';
import {MAX_U32} from '@gen/wire-internal';

import {SdkValidationError} from './errors.js';

export function defaultExternalActivationValidUntilBlock(): bigint {
  return DEFAULT_EXTERNAL_ACTIVATION_VALID_UNTIL_BLOCK;
}

export class ActivationTag {
  static zero(): ActivationTag {
    return new ActivationTag(0);
  }

  constructor(private readonly value: number) {
    if (!Number.isSafeInteger(value) || value < 0 || value > MAX_U32) {
      throw new SdkValidationError(
        `Activation tag must be a u32, got ${value}`,
      );
    }
  }

  asNumber(): number {
    return this.value;
  }
}

export interface ActivationOptionsInit {
  readonly validUntilBlock?: bigint | number | string;
  readonly tag?: ActivationTag | number;
}

export class ActivationOptions {
  static default(): ActivationOptions {
    return new ActivationOptions();
  }

  private readonly validUntilBlockValue: bigint | undefined;
  private readonly tagValue: ActivationTag | undefined;

  constructor(init: ActivationOptionsInit = {}) {
    this.validUntilBlockValue =
      init.validUntilBlock === undefined
        ? undefined
        : BigInt(init.validUntilBlock);
    this.tagValue =
      init.tag === undefined
        ? undefined
        : init.tag instanceof ActivationTag
          ? init.tag
          : new ActivationTag(init.tag);
  }

  validUntilBlockOrDefault(): bigint {
    return (
      this.validUntilBlockValue ?? DEFAULT_EXTERNAL_ACTIVATION_VALID_UNTIL_BLOCK
    );
  }

  tagOrDefault(): ActivationTag {
    return this.tagValue ?? ActivationTag.zero();
  }
}
