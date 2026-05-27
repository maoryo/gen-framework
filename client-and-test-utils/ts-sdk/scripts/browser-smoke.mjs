import {build} from 'esbuild';
import process from 'node:process';

const smokeEntrypoints = [
  {
    label: '@gen/signer',
    contents: 'import { GenSigner } from "@gen/signer";\nvoid GenSigner;',
  },
  {
    label: '@gen/payloads',
    contents:
      'import { buildActivationPayload } from "@gen/payloads";\nvoid buildActivationPayload;',
  },
  {
    label: '@gen/client-sdk',
    contents: 'import { GenClient } from "@gen/client-sdk";\nvoid GenClient;',
  },
];

for (const entrypoint of smokeEntrypoints) {
  await build({
    stdin: {
      contents: entrypoint.contents,
      resolveDir: process.cwd(),
      sourcefile: `${entrypoint.label.replaceAll('/', '_')}.ts`,
      loader: 'ts',
    },
    bundle: true,
    format: 'esm',
    platform: 'browser',
    target: 'es2022',
    write: false,
    logLevel: 'silent',
  });
}

console.log('Browser bundle smoke passed.');
