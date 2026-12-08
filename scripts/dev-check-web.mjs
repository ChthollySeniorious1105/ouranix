import { mkdtemp, readFile, readdir, rm } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { compileWeb } from './dev-web.mjs';

async function filesIn(root, directory = '') {
  const files = [];
  for (const entry of await readdir(path.join(root, directory), { withFileTypes: true })) {
    const name = path.posix.join(directory, entry.name);
    if (entry.isDirectory()) files.push(...await filesIn(root, name));
    else if (entry.isFile()) files.push(name);
    else throw new Error(`Expected a regular file: ${path.join(root, name)}`);
  }
  return files;
}

async function checkWeb(root) {
  const output = await mkdtemp(path.join(os.tmpdir(), 'ouranix-tsc-'));
  const committed = path.join(root, 'web', 'js');
  try {
    // A build in place would retain orphaned files left by renames or deletions.
    await compileWeb(root, ['--outDir', output]);
    const generated = new Set(await filesIn(output));
    const existing = new Set(await filesIn(committed));
    const differences = [];
    for (const name of [...new Set([...generated, ...existing])].sort()) {
      if (!existing.has(name)) differences.push(`missing: web/js/${name}`);
      else if (!generated.has(name)) differences.push(`unexpected: web/js/${name}`);
      else if (!(await readFile(path.join(output, name))).equals(await readFile(path.join(committed, name)))) {
        differences.push(`changed: web/js/${name}`);
      }
    }
    if (differences.length) {
      throw new Error(`${differences.join('\n')}\nRun pnpm build:web, remove orphaned outputs, and commit web/js with web/ts.`);
    }
  } finally {
    await rm(output, { recursive: true, force: true });
  }
}

try {
  await checkWeb(process.cwd());
  console.log('web/js matches the TypeScript build.');
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
