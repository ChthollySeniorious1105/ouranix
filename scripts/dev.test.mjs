import assert from 'node:assert/strict';
import { EventEmitter, once } from 'node:events';
import { mkdir, mkdtemp, readFile, rm, stat, utimes, writeFile } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { setTimeout as delay } from 'node:timers/promises';
import { createServer as createHttpServer } from 'node:http';
import { fileURLToPath } from 'node:url';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { Script } from 'node:vm';
import { createServer } from 'vite';
import { backendProxy, backendWatchPlugin, isBackendInput, resolveDevPorts, syncDevMetadata } from './dev-tools.mjs';
import { compileWeb, typescriptSyncPlugin } from './dev-web.mjs';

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

test('committed deferred browser scripts parse as classic scripts, not just as ESM', async () => {
  for (const name of ['manual.js', 'ui_bindings.js', 'i18n.js', 'i18n_en.js']) {
    const source = await readFile(new URL(`../web/js/${name}`, import.meta.url), 'utf8');
    new Script(source, { filename: name });
  }
});

test('clean TypeScript build detects missing, orphaned and byte-different JS without writing the checkout', async (t) => {
  const root = await tempRoot(t);
  await put(root, 'tsconfig.json', await readFile(new URL('../tsconfig.json', import.meta.url)));
  const checkWeb = () => promisify(execFile)(process.execPath,
    [fileURLToPath(new URL('./dev-check-web.mjs', import.meta.url))], { cwd: root });
  await put(root, 'web/ts/ui_bindings.ts', 'const caption: string = "Ouranix";\r\n');
  await put(root, 'web/ts/manual.ts', 'document.title = caption;\r\n');
  await put(root, 'web/ts/widget.ts', 'export const title = "Studio";\r\n');
  await put(root, 'web/ts/studio.ts', 'export { title } from "/js/widget.js";\r\n');
  await compileWeb(root);
  assert.match((await checkWeb()).stdout, /web\/js matches/);
  const manual = await readFile(path.join(root, 'web/js/manual.js'), 'utf8');
  assert.ok(!manual.includes('\r'));
  new Script(manual);
  assert.match(await readFile(path.join(root, 'web/js/studio.js'), 'utf8'), /from "\/js\/widget\.js"/);

  await put(root, 'web/js/manual.js', manual.replaceAll('\n', '\r\n'));
  await put(root, 'web/js/nested/orphan.js', '// no corresponding source');
  await put(root, 'web/ts/new.ts', 'export const added = true;');
  await assert.rejects(checkWeb(), (error) => {
    assert.equal(error.code, 1);
    assert.match(error.stderr, /changed: web\/js\/manual\.js/);
    assert.match(error.stderr, /missing: web\/js\/new\.js/);
    assert.match(error.stderr, /unexpected: web\/js\/nested\/orphan\.js/);
    return true;
  });
  assert.equal(await readFile(path.join(root, 'web/js/manual.js'), 'utf8'), manual.replaceAll('\n', '\r\n'));
  await assert.rejects(stat(path.join(root, 'web/js/new.js')), { code: 'ENOENT' });

  await put(root, 'web/ts/widget.ts', 'export function title(x) { try { return x; } catch (e) { return e.message; } }');
  await assert.rejects(compileWeb(root), (error) => {
    assert.match(error.message, /TS7006/, 'expected noImplicitAny diagnostic');
    assert.match(error.message, /TS18046/, 'expected useUnknownInCatchVariables diagnostic');
    return true;
  });
  await assert.rejects(stat(path.join(root, 'web/js/new.js')), { code: 'ENOENT' });
});

test('TS watcher scopes inputs, coalesces saves and recovers after compiler errors', async () => {
  const root = path.resolve('ouranix dev');
  const watcher = new EventEmitter();
  const watched = [];
  watcher.add = (file) => watched.push(file);
  const builds = [];
  const messages = [];
  const errors = [];
  const compile = () => new Promise((resolve, reject) => builds.push({ resolve, reject }));
  const plugin = typescriptSyncPlugin(root, compile);
  plugin.configureServer({
    watcher, ws: { send: (message) => messages.push(message) },
    config: { logger: { error: (message) => errors.push(message) } },
  });
  const emit = (event, file) => watcher.emit('all', event, path.join(root, file));
  assert.deepEqual(watched, [path.join(root, 'tsconfig.json')]);
  for (const file of ['web/js/manual.js', 'src/backend.ts', '../other/web/ts/main.ts']) emit('change', file);
  emit('addDir', 'web/ts');
  await delay(0);
  assert.equal(builds.length, 0);
  emit('add', 'web/ts/panel.ts');
  await delay(0);
  emit('change', 'web/ts/global.d.ts');
  emit('unlink', 'web/ts/old.ts');
  assert.equal(builds.length, 1);
  builds[0].resolve();
  await delay(0);
  assert.equal(builds.length, 2);
  assert.deepEqual(messages, []);
  builds[1].reject(new Error('TS7006'));
  await delay(0);
  assert.match(errors[0], /TS7006/);
  assert.equal(messages[0].type, 'error');
  emit('change', 'tsconfig.json');
  await delay(0);
  builds[2].resolve();
  await delay(0);
  assert.equal(messages[1].type, 'full-reload');
  emit('unlink', 'web/ts/global.d.ts');
  await delay(0);
  emit('change', 'web/ts/manual.ts');
  const closing = plugin.closeServer();
  builds[3].resolve();
  await closing;
  assert.equal(builds.length, 4);
  assert.equal(messages.length, 2);
  assert.equal(watcher.listenerCount('all'), 0);
});

test('dev ports use the last CLI override in split or equals form before environment defaults', () => {
  assert.deepEqual(resolveDevPorts([], {}), { port: 7860, tcpPort: 7861, devPort: 5173 });
  const env = { OURANIX_PORT: '18760', OURANIX_TCP_PORT: '18761', OURANIX_DEV_PORT: '15173' };
  assert.deepEqual(resolveDevPorts([], env), { port: 18760, tcpPort: 18761, devPort: 15173 });
  for (const args of [
    ['--port', '18762', '--tcp-port', '0', '--no-gpu'],
    ['--port=18762', '--tcp-port=0'],
    ['--port=invalid', '--port', '18763', '--port=18762', '--tcp-port=18761', '--tcp-port', '0'],
  ]) {
    assert.deepEqual(resolveDevPorts(args, env), { port: 18762, tcpPort: 0, devPort: 15173 });
  }
  assert.equal(resolveDevPorts(['--port=18762'], { OURANIX_PORT: 'invalid' }).port, 18762);
  assert.equal(resolveDevPorts(['--auth-token=--port=1'], env).port, 18760);
  assert.equal(resolveDevPorts(['--', '--port=1'], env).port, 18760);
});

test('dev ports reject missing, malformed and out-of-range final values before starting servers', () => {
  for (const args of [
    ['--port'], ['--port='], ['--port', '--no-gpu'], ['--port=0'],
    ['--port=65536'], ['--port=-1'], ['--port=1.5'], ['--port=0x3000'],
    ['--port=1e4'], ['--port=18760', '--port=invalid'], ['--tcp-port=-1'], ['--tcp-port=65536'],
  ]) {
    assert.throws(() => resolveDevPorts(args, {}), /port.*(requires|must be)/);
  }
  assert.throws(() => resolveDevPorts([], { OURANIX_DEV_PORT: '0' }), /OURANIX_DEV_PORT/);
  assert.equal(resolveDevPorts(['--port=65535', '--tcp-port=0'], {}).port, 65535);
});

test('real Vite proxy follows resolved CLI ports across config restarts', { timeout: 30000 }, async () => {
  const backend = createHttpServer((request, response) => {
    response.setHeader('Content-Type', 'application/json');
    response.end(JSON.stringify({ path: request.url }));
  });
  let server;
  const frontend = createHttpServer((req, res) => server.middlewares(req, res));
  try {
    backend.listen(0, '127.0.0.1');
    await once(backend, 'listening');
    const actualPort = backend.address().port;
    const { port } = resolveDevPorts(['--port', '1', `--port=${actualPort}`], { OURANIX_PORT: '2' });
    // Let the OS allocate a loopback port, rather than Vite probing wildcard IPv4/IPv6 addresses.
    server = await createServer({
      configFile: fileURLToPath(new URL('../vite.config.mjs', import.meta.url)),
      logLevel: 'silent',
      server: { middlewareMode: { server: frontend }, watch: null, ws: false, proxy: backendProxy(port) },
    });
    frontend.listen(0, '127.0.0.1');
    await once(frontend, 'listening');
    const address = frontend.address();
    for (let generation = 0; generation < 3; generation++) {
      if (generation > 0) await server.restart();
      assert.equal(server.config.server.proxy['^/ws(\\?|$)'].target, `http://127.0.0.1:${actualPort}`);
      assert.equal(server.config.server.proxy['^/ws(\\?|$)'].ws, true);
      for (const endpoint of ['/api/info', '/assets/atlas_meta.json', '/mcp?profile=progressive', '/sse', '/messages']) {
        const response = await fetch(`http://127.0.0.1:${address.port}${endpoint}`, { signal: AbortSignal.timeout(3000) });
        assert.equal(response.status, 200, endpoint);
        assert.deepEqual(await response.json(), { path: endpoint });
      }
    }
  } finally {
    await server?.close();
    await new Promise((resolve) => frontend.close(resolve));
    await new Promise((resolve) => backend.close(resolve));
  }
});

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
      server: { middlewareMode: true, ws: false },
    });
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
