// ---------------------------------------------------------------------------
// OpenRPC -> TypeScript code generator
//
// Type generation:
//   Delegates JSON Schema -> TypeScript conversion to `json-schema-to-typescript`.
//   All schemas from the OpenRPC spec are bundled into a single JSON Schema
//   document (via `definitions`) so that self-referencing and cross-referencing
//   types resolve correctly. Schema `title` fields are overridden to match
//   their definition key, preventing the library from collapsing aliases
//   (e.g. schemars may emit a schema keyed "EntityId2" with title "EntityId").
//
// Client generation:
//   The RPC client classes (GenRpcClient / GenRpcTestClient) are generated with
//   custom string templating. No library produces the exact class shape we need
//   (transport-generic, split by production/test tags), so this stays hand-rolled.
//
// Trade-offs:
//   Using `json-schema-to-typescript` means we depend on its formatting and
//   naming conventions and lose fine-grained control over individual type
//   output. In exchange we get a battle-tested schema walker that handles
//   recursive types, allOf/oneOf/anyOf, nullable unions, enums, and
//   additionalProperties without custom code.
//
// Future:
//   If we need per-type overrides (renaming, flattening, custom mappings),
//   consider switching to the TypeScript compiler API (`typescript` package)
//   and walking the schema manually. This gives full AST-level control at the
//   cost of a larger generator (~400-600 lines).
// ---------------------------------------------------------------------------

import {compile, type JSONSchema} from 'json-schema-to-typescript';
import {readFileSync, writeFileSync} from 'node:fs';
import {resolve, dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
import prettier from 'prettier';

const __dirname = dirname(fileURLToPath(import.meta.url));
const SPEC_PATH = resolve(__dirname, '../../gen-rpc-client/spec/openrpc.json');
const TYPES_OUTPUT = resolve(__dirname, '../packages/rpc-types/src/types.ts');
const CLIENT_OUTPUT = resolve(
  __dirname,
  '../packages/rpc-client/src/client.ts',
);

const HEADER =
  '// This file is auto-generated from the OpenRPC spec. Do not edit.\n// Regenerate with: yarn generate\n\n';

interface OpenRpcSpec {
  methods: OpenRpcMethod[];
  components: {schemas: Record<string, JsonSchema>};
}

interface OpenRpcMethod {
  name: string;
  description?: string;
  params: OpenRpcParam[];
  result: {schema: JsonSchema};
  tags?: {name: string}[];
}

interface OpenRpcParam {
  name: string;
  description?: string;
  required?: boolean;
  schema: JsonSchema;
}

interface JsonSchema {
  $ref?: string;
  type?: string | string[];
  anyOf?: JsonSchema[];
  oneOf?: JsonSchema[];
  allOf?: JsonSchema[];
  enum?: string[];
  properties?: Record<string, JsonSchema>;
  required?: string[];
  items?: JsonSchema;
  description?: string;
  additionalProperties?: boolean;
  format?: string;
  minimum?: number;
  pattern?: string;
  default?: unknown;
  [key: string]: unknown;
}

function parseJsonAsUnknown(input: string): unknown {
  return JSON.parse(input) as unknown;
}

// ---------------------------------------------------------------------------
// Type generator: JSON Schema -> TypeScript via json-schema-to-typescript
// ---------------------------------------------------------------------------

const ROOT_TITLE = '_Root';

async function generateTypes(
  schemas: Record<string, JsonSchema>,
): Promise<string> {
  // OpenRPC uses "#/components/schemas/" for $ref paths, but
  // json-schema-to-typescript expects standard JSON Schema "#/definitions/".
  const raw = JSON.stringify(schemas);
  const parsedDefinitions = parseJsonAsUnknown(
    raw.replaceAll('#/components/schemas/', '#/definitions/'),
  );
  const definitions = parsedDefinitions as Record<string, JsonSchema>;

  for (const [name, schema] of Object.entries(definitions)) {
    // json-schema-to-typescript uses the `title` field to name generated types.
    // schemars sometimes emits a title that differs from the definition key
    // (e.g. key "EntityId2" with title "EntityId"), which causes the library
    // to collapse distinct definitions. Overriding title to match the key
    // ensures each definition produces its own named type.
    schema.title = name;

    // 128-bit integers overflow JSON's number type (max safe integer is 2^53-1).
    // Patch top-level schema definitions to use string representation. Inline
    // occurrences (inside method params/returns) are handled separately in
    // resolveTypeName() since they aren't part of the definitions object.
    if (
      (schema.type === 'integer' || schema.type === 'number') &&
      (schema.format === 'uint128' || schema.format === 'int128')
    ) {
      schema.type = 'string';
      delete schema.format;
      delete schema.minimum;
    }
  }

  const bundled = {
    title: ROOT_TITLE,
    type: 'object',
    definitions,
    additionalProperties: false,
  } as JSONSchema;

  const ts = await compile(bundled, ROOT_TITLE, {
    bannerComment: '',
    unknownAny: true,
    additionalProperties: false,
    format: true,
    unreachableDefinitions: true,
  });

  let cleaned = ts
    .replace(
      new RegExp(`export interface ${ROOT_TITLE} \\{[^}]*\\}\n*`, 's'),
      '',
    )
    .replace(
      /\s*\*\s*This interface was referenced by `_Root`'s JSON-Schema\n\s*\* via the `definition` "[^"]+"\.\n/g,
      '',
    );

  cleaned = cleaned.replace(
    /export type (\w+) = (string|number);/g,
    (_, name: string, base: string) =>
      `export type ${name} = ${base} & { readonly __brand: "${name}" };`,
  );

  return HEADER + cleaned.trim() + '\n';
}

function refName(ref: string): string {
  const name = ref.split('/').pop();
  if (!name) {
    throw new Error(`Invalid $ref format: "${ref}"`);
  }
  return name;
}

// ---------------------------------------------------------------------------
// Client generator
// ---------------------------------------------------------------------------

function stripGenPrefix(wireName: string): string {
  return wireName.startsWith('gen_') ? wireName.slice(4) : wireName;
}

function toCamelCase(wireName: string): string {
  const stripped = stripGenPrefix(wireName);
  return stripped.charAt(0).toLowerCase() + stripped.slice(1);
}

function paramNameToCamel(snakeName: string): string {
  return snakeName.replace(/_([a-z])/g, (_, c: string) => c.toUpperCase());
}

function resolveUnionType(variants: JsonSchema[]): string {
  const nonNull = variants.filter(s => s.type !== 'null');
  const hasNull = variants.some(s => s.type === 'null');
  const parts = nonNull.map(resolveTypeName);
  if (hasNull) parts.push('null');
  return parts.join(' | ');
}

function resolveTypeName(schema: JsonSchema): string {
  if (schema.$ref) return refName(schema.$ref);
  if (schema.anyOf) return resolveUnionType(schema.anyOf);
  if (schema.oneOf) return resolveUnionType(schema.oneOf);

  if (schema.allOf) {
    return schema.allOf.map(resolveTypeName).join(' & ');
  }

  if (schema.type === 'boolean') return 'boolean';
  if (schema.type === 'string') return 'string';
  if (schema.type === 'integer' || schema.type === 'number') {
    if (schema.format === 'uint128' || schema.format === 'int128') {
      return 'string';
    }
    return 'number';
  }

  return 'unknown';
}

function collectUsedTypes(methods: OpenRpcMethod[]): Set<string> {
  const types = new Set<string>();

  function collect(schema: JsonSchema) {
    if (schema.$ref) {
      types.add(refName(schema.$ref));
    }
    if (schema.anyOf) {
      schema.anyOf.forEach(collect);
    }
    if (schema.oneOf) {
      schema.oneOf.forEach(collect);
    }
    if (schema.allOf) {
      schema.allOf.forEach(collect);
    }
  }

  for (const method of methods) {
    for (const param of method.params) collect(param.schema);
    collect(method.result.schema);
  }
  return types;
}

function generateClientClass(
  className: string,
  methods: OpenRpcMethod[],
): string {
  let output = `export class ${className} {\n`;
  output += '  constructor(private readonly transport: JsonRpcTransport) {}\n';

  for (const method of methods) {
    const fnName = toCamelCase(method.name);
    const returnType = resolveTypeName(method.result.schema);

    const params = method.params.map(p => {
      const name = paramNameToCamel(p.name);
      const type = resolveTypeName(p.schema);
      return `${name}: ${type}`;
    });

    const paramNames = method.params.map(p => paramNameToCamel(p.name));

    output += '\n';
    if (method.description) {
      const safeDesc = method.description.replace(/\*\//g, '*\\/');
      output += `  /** ${safeDesc} */\n`;
    }
    output += `  async ${fnName}(${params.join(', ')}): Promise<${returnType}> {\n`;
    output += `    return this.transport.request("${method.name}", [${paramNames.join(', ')}]);\n`;
    output += '  }\n';
  }

  output += '}\n';
  return output;
}

function generateClient(methods: OpenRpcMethod[]): string {
  const production = methods.filter(m => !m.tags?.some(t => t.name === 'Test'));
  const test = methods.filter(m => m.tags?.some(t => t.name === 'Test'));

  const usedTypes = collectUsedTypes(methods);
  const sortedTypes = [...usedTypes].sort();
  const typeImports =
    sortedTypes.length > 0
      ? `import type { ${sortedTypes.join(', ')} } from "@gen/rpc-types";\n`
      : '';

  let output = HEADER;
  output += 'import type { JsonRpcTransport } from "./transport.js";\n';
  output += typeImports;
  output += '\n';
  output += generateClientClass('GenRpcClient', production);
  output += '\n';
  output += generateClientClass('GenRpcTestClient', test);

  return output;
}

// ---------------------------------------------------------------------------
// Main
// ---------------------------------------------------------------------------

async function main() {
  const isTest = process.argv.includes('--test');

  const specJson = readFileSync(SPEC_PATH, 'utf-8');
  const parsedSpec = parseJsonAsUnknown(specJson);
  const spec = parsedSpec as OpenRpcSpec;

  const sortedMethods = [...spec.methods].sort((a, b) =>
    a.name.localeCompare(b.name),
  );

  const typesContent = await generateTypes(spec.components.schemas);
  const rawClientContent = generateClient(sortedMethods);
  const prettierConfig = await prettier.resolveConfig(CLIENT_OUTPUT);
  const clientContent = await prettier.format(rawClientContent, {
    ...prettierConfig,
    parser: 'typescript',
  });

  if (isTest) {
    const filesToCheck: {path: string; expected: string; label: string}[] = [
      {
        path: TYPES_OUTPUT,
        expected: typesContent,
        label: 'packages/rpc-types/src/types.ts',
      },
      {
        path: CLIENT_OUTPUT,
        expected: clientContent,
        label: 'packages/rpc-client/src/client.ts',
      },
    ];

    let failed = false;
    for (const file of filesToCheck) {
      try {
        const existing = readFileSync(file.path, 'utf-8');
        if (existing !== file.expected) {
          console.error(
            `FAIL: ${file.label} is out of date. Run \`yarn generate\` to update.`,
          );
          failed = true;
        }
      } catch {
        console.error(
          `FAIL: ${file.label} does not exist. Run \`yarn generate\` to create it.`,
        );
        failed = true;
      }
    }

    if (failed) process.exit(1);

    console.log('OK: Generated files are up to date.');
    return;
  }

  writeFileSync(TYPES_OUTPUT, typesContent);
  writeFileSync(CLIENT_OUTPUT, clientContent);

  const testCount = sortedMethods.filter(m =>
    m.tags?.some(t => t.name === 'Test'),
  ).length;
  console.log(
    `Generated ${sortedMethods.length} methods (${testCount} test-only)`,
  );
  console.log(`  -> ${TYPES_OUTPUT}`);
  console.log(`  -> ${CLIENT_OUTPUT}`);
}

void main().catch((error: unknown) => {
  console.error(error);
  process.exit(1);
});
