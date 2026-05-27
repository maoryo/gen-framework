import type {ActivationInfo, Event} from '@gen/rpc-types';
import {
  type ComponentCallResult,
  type GvmErrorDetails,
  type GvmEventPayload,
  type KernelEvent,
  GvmEventPayload as GvmEventPayloadSchema,
} from '@gen/schemas';
import {base64ToBytes} from '@gen/signer';
import {deserialize} from '@gen/wire-internal';

import {ActivationResultError} from './errors.js';

const GVM_KERNEL_EVENT_TYPE = 'GvmKernel';
const ASYNC_ENTRYPOINT_CALL_RESULT = 'AsyncEntrypointCallResult';

export function findActivationResultEvent(events: Event[]): Event | undefined {
  return events.find(
    event =>
      event.event_type === GVM_KERNEL_EVENT_TYPE &&
      event.event_name === ASYNC_ENTRYPOINT_CALL_RESULT,
  );
}

function extractCallResult(raw: GvmEventPayload): ComponentCallResult {
  const [payloadVariant] = Object.keys(raw);
  if (payloadVariant !== 'KernelEvent') {
    throw ActivationResultError.decodeFailed(
      `expected KernelEvent, got ${payloadVariant}`,
    );
  }

  const kernelEvent = (raw as {KernelEvent: KernelEvent}).KernelEvent;
  const [eventVariant] = Object.keys(kernelEvent);
  if (eventVariant !== 'AsyncEntrypointCallResult') {
    throw ActivationResultError.decodeFailed(
      `expected AsyncEntrypointCallResult, got ${eventVariant}`,
    );
  }

  return kernelEvent.AsyncEntrypointCallResult.callResult;
}

export function extractActivationOkBytes(
  activationInfo: ActivationInfo,
): Uint8Array {
  const event = findActivationResultEvent(activationInfo.events);
  if (event === undefined) {
    throw ActivationResultError.missing();
  }

  try {
    const payloadBytes = base64ToBytes(event.payload);
    const raw = deserialize(
      GvmEventPayloadSchema.schema,
      payloadBytes,
    ) as GvmEventPayload;
    const callResult = extractCallResult(raw);

    const [resultVariant] = Object.keys(callResult);
    switch (resultVariant) {
      case 'Ok':
        // borsh npm deserializes vecBytes() as number[], convert to Uint8Array
        return new Uint8Array((callResult as unknown as {Ok: number[]}).Ok);
      case 'Err': {
        const err = (callResult as {Err: Record<string, GvmErrorDetails>}).Err;
        const [variant, details] = Object.entries(err)[0];
        throw ActivationResultError.executionFailed(
          `${variant}(${details.code}): ${details.msg}`,
        );
      }
      default:
        throw ActivationResultError.decodeFailed(
          `unexpected ComponentCallResult variant: ${resultVariant}`,
        );
    }
  } catch (error) {
    if (error instanceof ActivationResultError) {
      throw error;
    }
    throw ActivationResultError.decodeFailed(String(error), error);
  }
}
