export class SignerError extends Error {
  constructor(message: string, options?: ErrorOptions) {
    super(message, options);
    this.name = new.target.name;
  }
}

export class SignerInputError extends SignerError {}

export class SignerValidationError extends SignerError {}

export class SignerStateError extends SignerError {}

export class ActivationSignerMismatchError extends SignerError {
  static forSignerMismatch(
    expected: string,
    received: string,
  ): ActivationSignerMismatchError {
    return new ActivationSignerMismatchError(
      `activation signer mismatch: expected ${expected}, got ${received}`,
    );
  }
}
