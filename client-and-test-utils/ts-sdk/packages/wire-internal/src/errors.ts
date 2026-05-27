export class WireError extends Error {
  constructor(message: string, options?: ErrorOptions) {
    super(message, options);
    this.name = new.target.name;
  }
}

export class WireEncodingError extends WireError {}

export class WireDecodingError extends WireError {}
