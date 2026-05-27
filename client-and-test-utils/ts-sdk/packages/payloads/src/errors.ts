export class PayloadError extends Error {
  constructor(message: string, options?: ErrorOptions) {
    super(message, options);
    this.name = new.target.name;
  }
}

export class PayloadParseError extends PayloadError {}

export class PayloadValidationError extends PayloadError {}
