import { mkdir, readFile, readdir, realpath, writeFile } from 'node:fs/promises';
import path from 'node:path';

export function resolveDevPorts(args, env = process.env) {
  const values = new Map([
    ['--port', env.OURANIX_PORT ?? '7860'],
    ['--tcp-port', env.OURANIX_TCP_PORT ?? '7861'],
  ]);
  for (let index = 0; index < args.length; index++) {
    const argument = args[index];
    if (argument === '--') break;
    const separator = argument.indexOf('=');
    const name = separator < 0 ? argument : argument.slice(0, separator);
    if (!values.has(name)) continue;
    const value = separator < 0 ? args[++index] : argument.slice(separator + 1);
    if (value === undefined || value.startsWith('--')) throw new Error(`${name} requires a port`);
    values.set(name, value);
  }
  function parsePort(name, value, minimum) {
    const number = Number(value);
    if (!/^\+?\d+$/.test(value) || !Number.isInteger(number) || number < minimum || number > 65535) {
      throw new Error(`${name} must be an integer between ${minimum} and 65535`);
    }
    return number;
  }
  return {
    port: parsePort('--port / OURANIX_PORT', values.get('--port'), 1),
    tcpPort: parsePort('--tcp-port / OURANIX_TCP_PORT', values.get('--tcp-port'), 0),
    devPort: parsePort('OURANIX_DEV_PORT', env.OURANIX_DEV_PORT ?? '5173', 1),
  };
}

export function backendProxy(port) {
  const target = `http://127.0.0.1:${port}`;
  return {
    '^/(api|assets|mcp|sse|messages)(/|\\?|$)': { target, changeOrigin: true },
    '^/ws(\\?|$)': { target, changeOrigin: true, ws: true },
  };
}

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
