import { mkdir, readFile, readdir, realpath, writeFile } from 'node:fs/promises';
import path from 'node:path';

export function isBackendInput(root, file) {
  const relative = path.relative(root, file).replaceAll('\\', '/');
  return /^(src\/.*|assets\/.*\.json|Cargo\.(toml|lock)|build\.rs)$/.test(relative);
}

export function backendWatchPlugin(root, onChange) {
  return {
    name: 'ouranix-backend-watch',
    configureServer(server) {
      // Vite replaces and closes its watcher (including listeners) on restart.
      server.watcher.add(['src', 'assets', 'Cargo.toml', 'Cargo.lock', 'build.rs'].map((entry) => path.join(root, entry)));
      server.watcher.on('all', (_event, file) => {
        if (isBackendInput(root, file)) onChange();
      });
    },
  };
}

export async function syncDevMetadata(root, dataDir) {
  const source = path.join(root, 'assets');
  const destination = path.join(dataDir, 'assets');
  await mkdir(destination, { recursive: true });
  if (await realpath(source) === await realpath(destination)) return;
  for (const entry of await readdir(source, { withFileTypes: true })) {
    if (!entry.isFile() || !entry.name.endsWith('.json')) continue;
    // Only source metadata is managed here; never copy texture caches or user data.
    const bytes = await readFile(path.join(source, entry.name));
    const target = path.join(destination, entry.name);
    let current;
    try {
      current = await readFile(target);
    } catch (error) {
      if (error.code !== 'ENOENT') throw error;
    }
    if (!current?.equals(bytes)) await writeFile(target, bytes);
  }
}
