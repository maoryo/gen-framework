import {readFile} from 'node:fs/promises';
import {dirname, resolve} from 'node:path';

import {type AbiContract, RiscvCodeArtifact} from './artifacts.js';
import {PayloadValidationError} from './errors.js';

interface ContractArtifactsManifestModule {
  readonly name: string;
  readonly component_type_index: number;
  readonly object_path?: string;
  readonly abi_path?: string;
}

interface ContractArtifactsManifest {
  readonly modules: readonly ContractArtifactsManifestModule[];
}

function normalizePath(file: string, baseDir: string): string {
  return file.startsWith('/') ? file : resolve(baseDir, file);
}

export async function codeArtifactsFromManifest(
  manifestPath: string,
): Promise<RiscvCodeArtifact[]> {
  const manifestJson = JSON.parse(
    await readFile(manifestPath, 'utf8'),
  ) as ContractArtifactsManifest;
  const manifestDir = dirname(manifestPath);
  const modules = [...manifestJson.modules].sort(
    (left, right) => left.component_type_index - right.component_type_index,
  );

  modules.forEach((module, index) => {
    if (module.component_type_index !== index) {
      throw new PayloadValidationError(
        `manifest component_type_index values must be contiguous starting at 0; got ${modules
          .map(entry => entry.component_type_index)
          .join(',')}`,
      );
    }
  });

  if (modules.length === 0) {
    throw new PayloadValidationError('manifest contains no modules');
  }

  const artifacts: RiscvCodeArtifact[] = [];
  for (const module of modules) {
    if (module.object_path === undefined) {
      throw new PayloadValidationError(
        `module '${module.name}' is missing required object_path`,
      );
    }
    if (module.abi_path === undefined) {
      throw new PayloadValidationError(
        `module '${module.name}' is missing required abi_path`,
      );
    }

    const [elfBytes, abiJson] = await Promise.all([
      readFile(normalizePath(module.object_path, manifestDir)),
      readFile(normalizePath(module.abi_path, manifestDir), 'utf8'),
    ]);
    artifacts.push(
      RiscvCodeArtifact.fromElfAndAbi(
        Uint8Array.from(elfBytes),
        JSON.parse(abiJson) as AbiContract,
      ),
    );
  }

  return artifacts;
}
