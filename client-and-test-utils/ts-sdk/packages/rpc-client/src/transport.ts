/**
 * Transport-agnostic interface for JSON-RPC communication.
 *
 * Consumers provide their own implementation backed by fetch, axios,
 * WebSocket, or any other HTTP/WS library.
 */
export interface JsonRpcTransport {
  request<T>(method: string, params: unknown[]): Promise<T>;
}
