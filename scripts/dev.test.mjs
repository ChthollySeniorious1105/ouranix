import assert from 'node:assert/strict';
import { EventEmitter, once } from 'node:events';
import { mkdir, mkdtemp, readFile, rm, stat, utimes, writeFile } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { setTimeout as delay } from 'node:timers/promises';
import { createServer } from 'vite';
import { backendWatchPlugin, isBackendInput, syncDevMetadata } from './dev-tools.mjs';

const metadataFiles = [
  'atlas_meta.json', 'block_affordances.json', 'builtin_details_pack.json',
  'overworld_1.21.11_template.json',
];

async function tempRoot(t) {
  const root = await mkdtemp(path.join(os.tmpdir(), 'ouranix dev '));
  t.after(() => rm(root, { recursive: true, force: true, maxRetries: 5 }));
  return root;
}

async function put(root, file, value) {
  const target = path.join(root, file);
  await mkdir(path.dirname(target), { recursive: true });
  await writeFile(target, value);
}

test('backend inputs cover Rust, compile-time resources and Cargo but not runtime output', () => {
  const root = path.resolve('ouranix source');
  for (const file of [
    'src/main.rs', 'src/mcp/manifest.json', 'src/gpu/shaders/raycast.wgsl',
    'src/gpu/shaders/new-shader.wgsl', 'assets/atlas_meta.json',
    'assets/new-metadata.json', 'Cargo.toml', 'Cargo.lock', 'build.rs',
  ]) {
    assert.equal(isBackendInput(root, path.join(root, file)), true, file);
  }
  for (const file of [
    '../other/src/main.rs', 'src-other/main.rs', 'web/index.html', 'web/studio.css',
    'assets/atlas.png', 'assets/custom.zip', '.ouranix-dev/assets/atlas_meta.json',
    'target/debug/build/output.json', 'projects/world.json', 'vite.config.mjs',
  ]) {
    assert.equal(isBackendInput(root, path.join(root, file)), false, file);
  }
});

test('watcher forwards add/change/unlink for backend dependencies only', () => {
  const root = path.resolve('ouranix source');
  const watcher = new EventEmitter();
  const watched = [];
  watcher.add = (files) => watched.push(...files);
  let changes = 0;
  backendWatchPlugin(root, () => changes++).configureServer({ watcher });
  assert.deepEqual(watched, ['src', 'assets', 'Cargo.toml', 'Cargo.lock', 'build.rs'].map((file) => path.join(root, file)));
  for (const event of ['add', 'change', 'unlink']) {
    watcher.emit('all', event, path.join(root, 'src/mcp/manifest.json'));
    watcher.emit('all', event, path.join(root, 'src/gpu/shaders/raycast.wgsl'));
    watcher.emit('all', event, path.join(root, 'web/index.html'));
    watcher.emit('all', event, path.join(root, '.ouranix-dev/assets/atlas_meta.json'));
  }
  assert.equal(changes, 6);
});

test('dev metadata refreshes existing JSON without replacing caches or user data', async (t) => {
  const root = await tempRoot(t);
  const dataDir = path.join(root, 'custom dev data');
  for (const file of metadataFiles) await put(root, `assets/${file}`, '{"version":1}');
  await put(root, 'assets/atlas.png', 'source texture');
  await put(root, 'assets/nested/private.json', 'source nested file');
  await put(dataDir, 'assets/atlas.png', 'cached texture');
  await put(dataDir, 'assets/custom.json', 'custom metadata');
  await put(dataDir, 'projects/world.ouranix', 'user project');
  await put(dataDir, 'ouranix_config.json', 'user settings');

  await syncDevMetadata(root, dataDir);
  for (const file of metadataFiles) {
    assert.equal(await readFile(path.join(dataDir, 'assets', file), 'utf8'), '{"version":1}');
    await put(root, `assets/${file}`, '{"version":2}');
  }
  await syncDevMetadata(root, dataDir);
  for (const file of metadataFiles) {
    assert.equal(await readFile(path.join(dataDir, 'assets', file), 'utf8'), '{"version":2}');
  }
  for (const [file, value] of [
    ['assets/atlas.png', 'cached texture'], ['assets/custom.json', 'custom metadata'],
    ['projects/world.ouranix', 'user project'], ['ouranix_config.json', 'user settings'],
  ]) {
    assert.equal(await readFile(path.join(dataDir, file), 'utf8'), value);
  }
  await assert.rejects(stat(path.join(dataDir, 'assets/nested')), { code: 'ENOENT' });

  const target = path.join(dataDir, 'assets/atlas_meta.json');
  await utimes(target, new Date('2000-01-01'), new Date('2000-01-01'));
  const before = (await stat(target)).mtimeMs;
  await syncDevMetadata(root, dataDir);
  assert.equal((await stat(target)).mtimeMs, before, 'unchanged JSON should not be rewritten');
});

test('metadata sync can use the source root and surfaces write failures', async (t) => {
  const root = await tempRoot(t);
  await put(root, 'assets/atlas_meta.json', '{"version":1}');
  await syncDevMetadata(root, root);
  assert.equal(await readFile(path.join(root, 'assets/atlas_meta.json'), 'utf8'), '{"version":1}');
  const dataDir = path.join(root, 'dev data');
  await mkdir(path.join(dataDir, 'assets/atlas_meta.json'), { recursive: true });
  await assert.rejects(syncDevMetadata(root, dataDir));
});

test('real Vite watchers keep backend inputs across repeated restarts without duplicate listeners', { timeout: 30000 }, async () => {
  const root = await mkdtemp(path.join(os.tmpdir(), 'ouranix vite '));
  let server;
  const files = ['src/main.rs', 'src/mcp/manifest.json', 'src/gpu/shaders/raycast.wgsl', 'assets/atlas_meta.json'];
  const events = new EventEmitter();
  let changes = 0;
  const plugin = backendWatchPlugin(root, () => { changes++; events.emit('backend'); });
  try {
    await put(root, 'web/index.html', '<!doctype html><title>Dev watcher test</title>');
    for (const file of files) await put(root, file, '// initial input');
    server = await createServer({
      configFile: false, root: path.join(root, 'web'), logLevel: 'silent',
      plugins: [plugin], optimizeDeps: { noDiscovery: true, include: [] },
      server: { host: '127.0.0.1', port: 0, strictPort: false, ws: false },
    });
    await server.listen();
    for (let generation = 0; generation < 3; generation++) {
      if (generation > 0) {
        const previous = server.watcher;
        await server.restart();
        assert.notEqual(server.watcher, previous);
        assert.equal(previous.listenerCount('all'), 0, 'closed watcher must release listeners');
      }
      // Vite adds multiple watch roots asynchronously; the first ready event is not enough.
      for (let attempt = 0; ; attempt++) {
        const watched = new Set(Object.entries(server.watcher.getWatched())
          .flatMap(([directory, names]) => names.map((name) => path.resolve(directory, name))));
        if (files.every((file) => watched.has(path.join(root, file)))) break;
        assert.ok(attempt < 200, 'all backend inputs outside the web root must become watched');
        await delay(25);
      }
      for (const file of files) {
        const before = changes;
        const changed = once(events, 'backend', { signal: AbortSignal.timeout(5000) });
        await put(root, file, `// generation ${generation} ${file}`);
        await changed;
        await delay(120);
        assert.equal(changes, before + 1, `${file}: exactly one callback per save`);
      }
    }
  } finally {
    await server?.close();
    await rm(root, { recursive: true, force: true, maxRetries: 5 });
  }
});
