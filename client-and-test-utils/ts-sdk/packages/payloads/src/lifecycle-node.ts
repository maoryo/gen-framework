import type {EntityId} from '@gen/rpc-types';

import {codeArtifactsFromManifest} from './artifacts-node.js';
import {PushPayload} from './lifecycle.js';

export async function pushPayloadFromManifest(
  manifestPath: string,
  pusherEntityId: EntityId,
): Promise<PushPayload> {
  return PushPayload.fromCodeArtifacts(
    pusherEntityId,
    await codeArtifactsFromManifest(manifestPath),
  );
}
