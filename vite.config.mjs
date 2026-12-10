import { fileURLToPath } from 'node:url';
import { defineConfig, normalizePath } from 'vite';
import { backendProxy } from './scripts/dev-tools.mjs';
import { typescriptSyncPlugin } from './scripts/dev-web.mjs';

const repoRoot = fileURLToPath(new URL('./', import.meta.url));
const root = normalizePath(fileURLToPath(new URL('./web', import.meta.url)));

export default defineConfig({
  root,
  appType: 'mpa',
  resolve: {
    alias: [
      { find: /^three$/, replacement: `${root}/vendor/three.module.min.js` },
      { find: /^three\/addons\/controls\/OrbitControls\.js$/, replacement: `${root}/vendor/OrbitControls.js` },
    ],
  },
  optimizeDeps: { noDiscovery: true, include: [] },
  plugins: [
    {
      name: 'ouranix-manual-route',
      configureServer(server) {
        server.middlewares.use((req, _res, next) => {
          if (req.url === '/manual' || req.url?.startsWith('/manual?')) {
            req.url = req.url.replace('/manual', '/manual.html');
          }
          next();
        });
      },
    },
    typescriptSyncPlugin(repoRoot),
  ],
  server: {
    host: '127.0.0.1',
    port: Number(process.env.OURANIX_DEV_PORT || 5173),
    strictPort: true,
    fs: { strict: true, allow: [root] },
    proxy: backendProxy(Number(process.env.OURANIX_PORT || 7860)),
  },
});
