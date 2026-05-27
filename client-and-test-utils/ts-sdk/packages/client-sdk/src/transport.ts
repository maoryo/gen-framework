import type {JsonRpcTransport} from '@gen/rpc-client';
import {
  RPC_PROTOCOL_VERSION,
  RPC_PROTOCOL_VERSION_HEADER_NAME,
} from '@gen/rpc-types';

import {ServerError, TransportError} from './errors.js';

interface JsonRpcEnvelope<T> {
  readonly result?: T;
  readonly error?: {
    readonly code?: number;
    readonly message?: string;
    readonly data?: unknown;
  };
}

const DEFAULT_REQUEST_TIMEOUT_MS = 29_000;

export interface FetchJsonRpcTransportInit {
  readonly fetchImpl?: typeof fetch;
  readonly requestTimeoutMs?: number;
  readonly headers?: HeadersInit;
}

function normalizeRequestTimeoutMs(
  requestTimeoutMs: number | undefined,
): number {
  const timeoutMs = requestTimeoutMs ?? DEFAULT_REQUEST_TIMEOUT_MS;
  if (!Number.isFinite(timeoutMs) || timeoutMs <= 0 || timeoutMs >= 30_000) {
    throw TransportError.other(
      `requestTimeoutMs must be > 0 and < 30000, got ${String(timeoutMs)}`,
    );
  }
  return timeoutMs;
}

function buildDefaultHeaders(): Headers {
  return new Headers({
    'content-type': 'application/json',
    [RPC_PROTOCOL_VERSION_HEADER_NAME]: RPC_PROTOCOL_VERSION,
  });
}

function mergeHeaders(
  headers: HeadersInit | undefined,
  includeDefaultHeaders: boolean,
): Headers {
  const merged = includeDefaultHeaders
    ? buildDefaultHeaders()
    : new Headers({'content-type': 'application/json'});

  if (headers === undefined) {
    return merged;
  }

  const overrides = new Headers(headers);
  overrides.forEach((value, key) => {
    merged.set(key, value);
  });
  return merged;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function describeUnknown(error: unknown): string {
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

export class FetchJsonRpcTransport implements JsonRpcTransport {
  private nextId = 1;
  private readonly fetchImpl: typeof fetch;
  private readonly requestTimeoutMs: number;
  private readonly headers: Headers;

  constructor(
    private readonly url: URL,
    init: FetchJsonRpcTransportInit = {},
    includeDefaultHeaders = true,
  ) {
    this.fetchImpl = init.fetchImpl ?? fetch;
    this.requestTimeoutMs = normalizeRequestTimeoutMs(init.requestTimeoutMs);
    this.headers = mergeHeaders(init.headers, includeDefaultHeaders);
  }

  async request<T>(method: string, params: unknown[]): Promise<T> {
    const body = JSON.stringify({
      jsonrpc: '2.0',
      id: this.nextId++,
      method,
      params,
    });

    let response: Response;
    const controller = new AbortController();
    const timeout = setTimeout(() => {
      controller.abort();
    }, this.requestTimeoutMs);
    if (
      typeof timeout === 'object' &&
      timeout !== null &&
      'unref' in timeout &&
      typeof timeout.unref === 'function'
    ) {
      timeout.unref();
    }
    try {
      response = await this.fetchImpl(this.url, {
        method: 'POST',
        headers: this.headers,
        body,
        signal: controller.signal,
      });
    } catch (error) {
      if (controller.signal.aborted) {
        throw TransportError.requestFailed(
          `request timed out after ${this.requestTimeoutMs}ms`,
          error,
        );
      }
      throw TransportError.requestFailed(describeUnknown(error), error);
    } finally {
      clearTimeout(timeout);
    }

    let responseText: string;
    try {
      responseText = await response.text();
    } catch (error) {
      throw TransportError.responseReadFailed(describeUnknown(error), error);
    }

    if (!response.ok) {
      throw ServerError.httpStatus(response.status, responseText);
    }

    let envelope: JsonRpcEnvelope<T>;
    try {
      const parsed = JSON.parse(responseText) as unknown;
      if (!isRecord(parsed)) {
        throw ServerError.other('json-rpc response must be an object');
      }
      envelope = parsed;
    } catch (error) {
      if (error instanceof ServerError) {
        throw error;
      }
      throw TransportError.responseReadFailed(describeUnknown(error), error);
    }

    if (envelope.error !== undefined) {
      if (!isRecord(envelope.error)) {
        throw ServerError.other('json-rpc error must be an object');
      }
      throw ServerError.jsonRpc(
        envelope.error.message ?? 'unknown json-rpc error',
        envelope.error,
      );
    }

    if (!Object.prototype.hasOwnProperty.call(envelope, 'result')) {
      throw ServerError.other('json-rpc response missing result field');
    }

    return envelope.result as T;
  }
}
