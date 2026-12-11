import { execFile } from 'node:child_process';
import { createRequire } from 'node:module';
import path from 'node:path';
import { promisify } from 'node:util';

const require = createRequire(import.meta.url);
const tsc = path.resolve(path.dirname(require.resolve('typescript/package.json')), require('typescript/package.json').bin.tsc);
const run = promisify(execFile);

export async function compileWeb(root, args = []) {
  try {
    // Run the package's JS launcher directly: no shell or Windows .cmd shim.
    await run(process.execPath, [tsc, '-p', 'tsconfig.json', '--pretty', 'false', ...args], {
      cwd: root, windowsHide: true, maxBuffer: 8 * 1024 * 1024,
    });
  } catch (error) {
    const diagnostics = [error.stdout, error.stderr].filter(Boolean).join('\n').trim();
    throw new Error(diagnostics || error.message, { cause: error });
  }
}

export function typescriptSyncPlugin(root, compile = compileWeb) {
  const name = 'ouranix-typescript-sync';
  let shutdown;
  return {
    name,
    apply: 'serve',
    configureServer(server) {
      const { watcher } = server;
      let active = Promise.resolve();
      let queued = false;
      let closed = false;
      function onFile(event, file) {
        if (closed || queued || (event !== 'change' && event !== 'add' && event !== 'unlink')) return;
        const relative = path.relative(root, file).split(path.sep).join('/');
        if (relative !== 'tsconfig.json' && !(relative.startsWith('web/ts/') && relative.endsWith('.ts'))) return;
        // Hold at most one follow-up build while the current compiler is writing JS.
        queued = true;
        active = active.then(async () => {
          queued = false;
          if (closed) return;
          try {
            await compile(root);
          } catch (error) {
            if (!closed) {
              const message = `[tsc] ${error.message}`;
              server.config.logger.error(message);
              if (!queued) server.ws.send({ type: 'error', err: { message, stack: '', plugin: name } });
            }
            return;
          }
          if (!closed && !queued) server.ws.send({ type: 'full-reload', path: '*' });
        });
      }
      // Vite already watches web/; tsconfig.json is outside its root.
      watcher.add(path.join(root, 'tsconfig.json'));
      watcher.on('all', onFile);
      shutdown = () => {
        closed = true;
        watcher.off('all', onFile);
        return active;
      };
    },
    closeServer() {
      // Let the current short-lived tsc finish before Vite restarts or exits.
      return shutdown?.();
    },
  };
}
