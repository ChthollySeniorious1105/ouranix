import { spawn, execFileSync } from 'node:child_process';
import { once } from 'node:events';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import { createServer } from 'vite';

const root = fileURLToPath(new URL('../', import.meta.url));
const port = readPort('OURANIX_PORT', 7860);
const tcpPort = readPort('OURANIX_TCP_PORT', 7861, true);
readPort('OURANIX_DEV_PORT', 5173);
const extraArgs = process.argv.slice(2).filter((arg, index) => index !== 0 || arg !== '--');
const metadata = JSON.parse(execFileSync('cargo', ['metadata', '--no-deps', '--format-version', '1'], { cwd: root, encoding: 'utf8' }));
const binary = path.join(metadata.target_directory, 'debug', process.platform === 'win32' ? 'ouranix.exe' : 'ouranix');
let backend;
let compiler;
let timer;
let rebuilding = false;
let pending = false;
let stopping = false;
const vite = await createServer({ configFile: path.join(root, 'vite.config.mjs') });

function readPort(name, fallback, allowZero = false) {
  const value = Number(process.env[name] ?? fallback);
  if (!Number.isInteger(value) || value < (allowZero ? 0 : 1) || value > 65535) {
    throw new Error(`${name} must be an integer between ${allowZero ? 0 : 1} and 65535`);
  }
  return value;
}

async function stopChild(child) {
  if (!child || child.exitCode !== null || child.signalCode !== null) return;
  const exited = once(child, 'exit');
  // Only terminate this launcher's own child tree, never processes by name.
  if (process.platform === 'win32') {
    await new Promise((resolve) => {
      const killer = spawn('taskkill', ['/PID', String(child.pid), '/T', '/F'], { stdio: 'ignore' });
      killer.once('error', resolve);
      killer.once('exit', resolve);
    });
  } else {
    child.kill('SIGTERM');
  }
  const timeout = setTimeout(() => child.kill('SIGKILL'), 3000);
  await exited;
  clearTimeout(timeout);
}

async function restart() {
  pending = true;
  if (rebuilding || stopping) return;
  rebuilding = true;
  try {
    while (pending && !stopping) {
      pending = false;
      await stopChild(backend);
      if (stopping) break;
      console.log('\n[dev] Building Rust backend...');
      compiler = spawn('cargo', ['build', '--locked', '--bin', 'ouranix', '--no-default-features'], { cwd: root, stdio: 'inherit' });
      const [code] = await once(compiler, 'exit');
      if (stopping) break;
      if (code !== 0) {
        console.error('[dev] Build failed. Save a Rust file to retry.');
        continue;
      }
      if (pending) continue;
      backend = spawn(binary, [
        'serve', '--data-dir', process.env.OURANIX_DATA_DIR || path.join(root, '.ouranix-dev'),
        '--web-dir', path.join(root, 'web'), '--port', String(port), '--tcp-port', String(tcpPort), ...extraArgs,
      ], { cwd: root, stdio: 'inherit' });
      backend.on('error', (error) => console.error('[dev] Backend:', error.message));
      for (let attempt = 0; attempt < 600 && !stopping; attempt++) {
        if (backend.exitCode !== null || backend.signalCode !== null) throw new Error('Backend exited during startup');
        try {
          const response = await fetch(`http://127.0.0.1:${port}/mcp`, { signal: AbortSignal.timeout(500) });
          await response.body?.cancel();
          vite.ws.send({ type: 'full-reload' });
          console.log(`[dev] Backend ready on :${port}; frontend ${vite.resolvedUrls.local[0]}`);
          break;
        } catch {
          if (attempt === 599) throw new Error('Backend startup timed out');
          await new Promise((resolve) => setTimeout(resolve, 200));
        }
      }
    }
  } catch (error) {
    console.error('[dev]', error.message);
  } finally {
    rebuilding = false;
  }
}

async function shutdown(code = 0) {
  if (stopping) return;
  stopping = true;
  clearTimeout(timer);
  await Promise.all([vite.close(), stopChild(backend), stopChild(compiler)]);
  process.exit(code);
}

process.once('SIGINT', () => void shutdown());
process.once('SIGTERM', () => void shutdown());
try {
  await vite.listen();
  vite.printUrls();
  const watched = ['src', 'assets', 'Cargo.toml', 'Cargo.lock', 'build.rs'].map((entry) => path.join(root, entry));
  vite.watcher.add(watched);
  vite.watcher.on('all', (_event, file) => {
    const relative = path.relative(root, file).replaceAll('\\', '/');
    if (!/^(src\/.*\.rs|assets\/.*\.json|Cargo\.(toml|lock)|build\.rs)$/.test(relative)) return;
    clearTimeout(timer);
    timer = setTimeout(() => void restart(), 250);
  });
  await restart();
} catch (error) {
  console.error('[dev]', error);
  await shutdown(1);
}
