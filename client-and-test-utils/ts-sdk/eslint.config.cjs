'use strict';
const gts = require('gts');
const globals = require('globals');

module.exports = [
  {
    ignores: [
      '**/dist/**',
      // TODO(GVM-1141): Remove once the RPC types generator stops emitting empty interfaces.
      'packages/rpc-types/src/types.ts',
    ],
  },
  ...gts,
  {
    files: ['**/*.cjs'],
    languageOptions: {
      sourceType: 'commonjs',
      globals: globals.node,
    },
  },
  {
    files: ['**/*.mjs'],
    languageOptions: {
      globals: globals.node,
    },
  },
  {
    files: ['**/*.ts', '**/*.tsx'],
    languageOptions: {
      parserOptions: {
        // gts hardcodes `project: './tsconfig.json'`, but the SDK's root tsconfig
        // is a project-references shell with `files: []`. Use the project service
        // so typescript-eslint walks up to the nearest tsconfig per file.
        project: null,
        projectService: true,
        tsconfigRootDir: __dirname,
      },
    },
  },
];
