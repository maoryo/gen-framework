import assert from 'node:assert/strict';
import test from 'node:test';

import {
  RPC_PROTOCOL_VERSION,
  RPC_PROTOCOL_VERSION_HEADER_NAME,
} from '@gen/rpc-types';

import {FetchJsonRpcTransport} from './transport.js';

void test('transport includes the default rpc protocol version header', async () => {
  let seenHeaders: HeadersInit | undefined;
  const transport = new FetchJsonRpcTransport(new URL('http://127.0.0.1'), {
    fetchImpl: (_input, init) => {
      seenHeaders = init?.headers;
      return Promise.resolve(
        new Response(JSON.stringify({jsonrpc: '2.0', id: 1, result: null}), {
          status: 200,
        }),
      );
    },
  });

  await transport.request('gen_ping', []);

  const headers = new Headers(seenHeaders);
  assert.equal(
    headers.get(RPC_PROTOCOL_VERSION_HEADER_NAME),
    RPC_PROTOCOL_VERSION,
  );
});

void test('transport can be constructed without default rpc protocol headers', async () => {
  let seenHeaders: HeadersInit | undefined;
  const transport = new FetchJsonRpcTransport(
    new URL('http://127.0.0.1'),
    {
      fetchImpl: (_input, init) => {
        seenHeaders = init?.headers;
        return Promise.resolve(
          new Response(JSON.stringify({jsonrpc: '2.0', id: 1, result: null}), {
            status: 200,
          }),
        );
      },
    },
    false,
  );

  await transport.request('gen_ping', []);

  const headers = new Headers(seenHeaders);
  assert.equal(headers.get(RPC_PROTOCOL_VERSION_HEADER_NAME), null);
});

void test('transport rejects non-object json-rpc bodies', async () => {
  const transport = new FetchJsonRpcTransport(new URL('http://127.0.0.1'), {
    fetchImpl: () => Promise.resolve(new Response('null', {status: 200})),
  });

  await assert.rejects(
    () => transport.request('gen_ping', []),
    /json-rpc response must be an object/,
  );
});

void test('transport times out stalled requests', async () => {
  const transport = new FetchJsonRpcTransport(new URL('http://127.0.0.1'), {
    fetchImpl: async (_input, init) => {
      const signal = init?.signal;
      assert.ok(signal, 'transport should pass an abort signal to fetch');

      await new Promise<void>(resolve => {
        // Keep the event loop alive until the abort arrives. The transport
        // intentionally `unref()`s its timeout handle, so the test fixture
        // must provide one referenced handle or Node can treat the pending
        // fetch as abandoned before the timeout callback fires.
        const keepAlive = setInterval(() => {}, 1_000);

        const finish = () => {
          clearInterval(keepAlive);
          resolve();
        };

        if (signal.aborted) {
          finish();
          return;
        }

        signal.addEventListener('abort', finish, {once: true});
      });

      throw signal.reason ?? new Error('aborted');
    },
    requestTimeoutMs: 10,
  });

  await assert.rejects(
    () => transport.request('gen_ping', []),
    /request timed out after 10ms/,
  );
});

void test('transport rejects invalid timeout configuration', () => {
  assert.throws(
    () =>
      new FetchJsonRpcTransport(new URL('http://127.0.0.1'), {
        requestTimeoutMs: 0,
      }),
    /requestTimeoutMs must be > 0 and < 30000/,
  );

  assert.throws(
    () =>
      new FetchJsonRpcTransport(new URL('http://127.0.0.1'), {
        requestTimeoutMs: 30_000,
      }),
    /requestTimeoutMs must be > 0 and < 30000/,
  );
});
