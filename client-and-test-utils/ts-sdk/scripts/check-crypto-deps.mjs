import {readdirSync, readFileSync} from 'node:fs';
import path from 'node:path';
import process from 'node:process';

const rootDir = process.cwd();
const packageDirs = [
  rootDir,
  ...readdirSync(path.join(rootDir, 'packages'), {withFileTypes: true})
    .filter(entry => entry.isDirectory())
    .map(entry => path.join(rootDir, 'packages', entry.name)),
];
const requiredExactVersions = new Set([
  '@noble/curves',
  '@noble/hashes',
  '@scure/bip39',
]);
const exactVersionPattern = /^\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?$/;

const violations = [];

for (const packageDir of packageDirs) {
  const packageJsonPath = path.join(packageDir, 'package.json');
  const packageJson = JSON.parse(readFileSync(packageJsonPath, 'utf8'));
  for (const dependencyField of [
    'dependencies',
    'devDependencies',
    'peerDependencies',
  ]) {
    const dependencies = packageJson[dependencyField] ?? {};
    for (const [name, version] of Object.entries(dependencies)) {
      if (!requiredExactVersions.has(name)) {
        continue;
      }
      if (typeof version !== 'string' || !exactVersionPattern.test(version)) {
        violations.push(
          `${path.relative(rootDir, packageJsonPath)}: ${dependencyField}.${name} must use an exact version, got ${String(version)}`,
        );
      }
    }
  }
}

if (violations.length > 0) {
  console.error('Pinned crypto dependency check failed:');
  for (const violation of violations) {
    console.error(`- ${violation}`);
  }
  process.exit(1);
}

console.log('Pinned crypto dependency check passed.');
