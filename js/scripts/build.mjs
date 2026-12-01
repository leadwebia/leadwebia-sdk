// Builds dist/esm (tsc) and dist/cjs (tsc with CommonJS, renamed to .cjs/.d.cts).
import { execFileSync } from 'node:child_process';
import { readdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { join } from 'node:path';

const tsc = createRequire(import.meta.url).resolve('typescript/bin/tsc');
const run = (...args) => execFileSync(process.execPath, [tsc, ...args], { stdio: 'inherit' });

rmSync('dist', { recursive: true, force: true });
run('-p', 'tsconfig.json');
run('-p', 'tsconfig.json', '--module', 'commonjs', '--outDir', 'dist/cjs');

for (const file of readdirSync('dist/cjs')) {
  const from = join('dist/cjs', file);
  const to = file.endsWith('.d.ts') ? from.replace(/\.d\.ts$/, '.d.cts') : from.replace(/\.js$/, '.cjs');
  // Relative imports point at the renamed files.
  const text = readFileSync(from, 'utf8').replace(/(["'])(\.\/[\w-]+)\.js\1/g, '$1$2.cjs$1');
  writeFileSync(from, text);
  if (to !== from) renameSync(from, to);
}
