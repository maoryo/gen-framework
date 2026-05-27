import type {ActivationInfo} from '@gen/rpc-types';

function messageFromUnknown(error: unknown): string {
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

export class SdkError extends Error {
  readonly code: string;

  constructor(code: string, message: string, options?: ErrorOptions) {
    super(message, options);
    this.name = new.target.name;
    this.code = code;
  }
}

export class TransportError extends SdkError {
  static invalidUrl(url: string, cause?: unknown): TransportError {
    return new TransportError(
      'INVALID_URL',
      `invalid url: ${url}${cause ? ` (${messageFromUnknown(cause)})` : ''}`,
      cause === undefined ? undefined : {cause},
    );
  }

  static requestFailed(message: string, cause?: unknown): TransportError {
    return new TransportError(
      'REQUEST_FAILED',
      `request failed: ${message}`,
      cause === undefined ? undefined : {cause},
    );
  }

  static responseReadFailed(message: string, cause?: unknown): TransportError {
    return new TransportError(
      'RESPONSE_READ_FAILED',
      `failed to read response: ${message}`,
      cause === undefined ? undefined : {cause},
    );
  }

  static other(message: string, cause?: unknown): TransportError {
    return new TransportError(
      'OTHER_TRANSPORT',
      message,
      cause === undefined ? undefined : {cause},
    );
  }
}

export class ServerError extends SdkError {
  readonly status?: number;
  readonly body?: string;

  private constructor(
    code: string,
    message: string,
    options?: ErrorOptions,
    details?: {status?: number; body?: string},
  ) {
    super(code, message, options);
    this.status = details?.status;
    this.body = details?.body;
  }

  static httpStatus(status: number, body: string): ServerError {
    return new ServerError(
      'HTTP_STATUS',
      `http error ${status}: ${body}`,
      undefined,
      {status, body},
    );
  }

  static jsonRpc(message: string, cause?: unknown): ServerError {
    return new ServerError(
      'JSON_RPC',
      `json-rpc error: ${message}`,
      cause === undefined ? undefined : {cause},
    );
  }

  static other(message: string, cause?: unknown): ServerError {
    return new ServerError(
      'OTHER_SERVER',
      message,
      cause === undefined ? undefined : {cause},
    );
  }
}

type JsonRpcErrorCause = {
  readonly code?: number;
  readonly message?: string;
  readonly data?: {
    readonly kind?: string;
    readonly resource?: string;
  };
};

export function isActivationNotFoundError(error: unknown): boolean {
  if (!(error instanceof ServerError) || error.code !== 'JSON_RPC') {
    return false;
  }

  const cause = error.cause as JsonRpcErrorCause | undefined;
  return (
    cause?.data?.kind === 'not_found' && cause?.data?.resource === 'activation'
  );
}

export class ActivationPollingError extends SdkError {
  readonly activationId?: string;
  readonly maxAttempts?: number;

  private constructor(
    code: string,
    message: string,
    details?: {activationId?: string; maxAttempts?: number},
  ) {
    super(code, message);
    this.activationId = details?.activationId;
    this.maxAttempts = details?.maxAttempts;
  }

  static maxAttemptsZero(): ActivationPollingError {
    return new ActivationPollingError(
      'MAX_ATTEMPTS_ZERO',
      'activation polling max_attempts=0',
    );
  }

  static activationInfoNotAvailable(
    activationId: string,
    maxAttempts: number,
  ): ActivationPollingError {
    return new ActivationPollingError(
      'ACTIVATION_INFO_NOT_AVAILABLE',
      `activation info not available after ${maxAttempts} attempt(s) for activation id ${activationId}`,
      {activationId, maxAttempts},
    );
  }

  static activationNotTerminal(
    activationId: string,
    maxAttempts: number,
  ): ActivationPollingError {
    return new ActivationPollingError(
      'ACTIVATION_NOT_TERMINAL',
      `activation did not become terminal after ${maxAttempts} attempt(s) for activation id ${activationId}`,
      {activationId, maxAttempts},
    );
  }
}

export class TracePollingError extends SdkError {
  readonly activationId?: string;
  readonly activations?: ActivationInfo[];

  private constructor(
    code: string,
    message: string,
    details?: {activationId?: string; activations?: ActivationInfo[]},
  ) {
    super(code, message);
    this.activationId = details?.activationId;
    this.activations = details?.activations;
  }

  static activationCycleDetected(activationId: string): TracePollingError {
    return new TracePollingError(
      'ACTIVATION_CYCLE_DETECTED',
      `activation graph contains a cycle involving activation id ${activationId}`,
      {activationId},
    );
  }

  static noRootActivationResult(): TracePollingError {
    return new TracePollingError(
      'NO_ROOT_ACTIVATION_RESULT',
      'no root activation result found',
    );
  }

  static tooManyActivationResults(
    expected: number,
    activations: ActivationInfo[],
  ): TracePollingError {
    return new TracePollingError(
      'TOO_MANY_ACTIVATION_RESULTS',
      `too many activation results: expected ${expected}, got ${activations.length}`,
      {activations: activations.slice()},
    );
  }
}

export class SdkValidationError extends SdkError {
  constructor(message: string) {
    super('VALIDATION', message);
  }
}

export class ActivationResultError extends SdkError {
  static missing(): ActivationResultError {
    return new ActivationResultError(
      'ACTIVATION_RESULT_MISSING',
      'activation result event is missing',
    );
  }

  static decodeFailed(message: string, cause?: unknown): ActivationResultError {
    return new ActivationResultError(
      'ACTIVATION_RESULT_DECODE_FAILED',
      `failed to decode activation result event: ${message}`,
      cause === undefined ? undefined : {cause},
    );
  }

  static executionFailed(details: string): ActivationResultError {
    return new ActivationResultError(
      'EXECUTION_FAILED',
      `activation execution failed: ${details}`,
    );
  }
}
