import assert from 'node:assert/strict';
import { cp, mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { chromium } from 'playwright-core';
import { compileWeb } from './dev-web.mjs';

// No listener on this origin: every HTTP and WebSocket request is intercepted.
const origin = 'http://studio.localhost';
// Mirrors the production header in src/server/security.rs. Do not derive the import map hash from the test page.
const csp = "default-src 'self'; script-src 'self' 'sha256-OjW5HPEawbSWwouwjBRCk15ahWz5oueXYX3a28k+sYo='; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' blob:; connect-src 'self' ws: wss:; font-src 'self' data:; object-src 'none'; base-uri 'self'; frame-ancestors 'none'";
const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css' };
const replies = {
  '/assets/atlas_meta.json': { blocks: {} },
  '/api/config': { ok: true },
  '/api/blocks/search': { ok: true, items: [] },
  '/api/prompt_perturbation': { ok: true, enabled: true, intensity: 0.45 },
  '/api/library': { ok: true, assets: [], total: 0 },
  '/api/resource_packs': { ok: true, data: { packs: [] } },
  '/api/studio/capabilities': { ok: true, capabilities: { gpu_enabled: false, ffmpeg_available: false } },
  '/api/parts': { ok: true, parts: [] },
  '/api/snapshots': { ok: true, snapshots: [] },
};

export async function startFixture() {
  const repo = fileURLToPath(new URL('../', import.meta.url));
  const web = path.join(repo, 'web');
  const dir = await mkdtemp(path.join(tmpdir(), 'ouranix-browser-'));
  let browser;
  async function close() {
    try { await browser?.close(); } finally { await rm(dir, { recursive: true, force: true }); }
  }
  try {
    await Promise.all(['index.html', 'manual.html', 'studio.css', 'vendor'].map(name =>
      cp(path.join(web, name), path.join(dir, name), { recursive: true })));
    await compileWeb(repo, ['--outDir', path.join(dir, 'js')]);
    browser = await chromium.launch({
      executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH || undefined,
      args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'],
    });
  } catch (error) { await close(); throw error; }

  async function open(t, { manual = false, warnings = false, ...options } = {}) {
    // Default to reduced motion so CSS reveal animations do not race Playwright stability checks under SwiftShader; pass reducedMotion: 'no-preference' when explicitly testing motion.
    const context = await browser.newContext({ deviceScaleFactor: 0.5, reducedMotion: 'reduce', ...options, serviceWorkers: 'block', offline: true });
    const problems = [];
    t.after(async () => {
      await context.close();
      assert.deepEqual(problems, [], 'unexpected browser errors or requests');
    });
    const page = await context.newPage();
    // Generous ceilings avoid slow-frame false timeouts on 2-vCPU SwiftShader CI runners without slowing down passing runs.
    page.setDefaultTimeout(12000);
    page.setDefaultNavigationTimeout(15000);
    page.on('pageerror', error => problems.push(error.message));
    page.on('console', msg => { if (msg.type() === 'error') problems.push(msg.text()); });
    await context.addInitScript(() => {
      document.addEventListener('securitypolicyviolation', e => console.error(`CSP: ${e.effectiveDirective} ${e.blockedURI}`));
    });
    const local = pathToFileURL(dir + path.sep).href;
    const data = {
      ...replies,
      '/api/info': { ok: true, atlas: { atlas_mode: warnings ? 'procedural_fallback' : 'vanilla_jar' } },
      '/api/recovery': { ok: true, pending: warnings ? { world_id: 'fixture', title: 'Browser fixture' } : null },
    };
    await context.routeWebSocket(/.*/, socket => {
      if (!manual && socket.url().startsWith(`${origin.replace('http:', 'ws:')}/ws`)) return; // Empty world; never connect to a server.
      problems.push(`unexpected socket: ${socket.url()}`);
      return socket.close();
    });
    await context.route('**/*', async route => {
      const req = route.request();
      const url = new URL(req.url());
      if (manual && url.href.startsWith(local)) return route.continue();
      if (!manual && url.origin === origin && req.method() === 'POST') {
        if (url.pathname === '/api/wizard/tutorial') {
          return route.fulfill({
            json: {
              ok: true,
              world_id: 'tutorial_fixture',
              report: {
                summary: '已载入教程茶坊',
                non_air_blocks: 1200,
                parts_count: 5,
                defect_budget_summary: '0 项阻断 / 0 项建议',
              },
            },
          });
        }
        if (url.pathname === '/api/wizard/tutorial_step') {
          return route.fulfill({
            json: {
              ok: true,
              world_id: 'tutorial_fixture',
              report: {
                summary: '步骤完成',
                defect_budget_summary: '0 项阻断 / 0 项建议',
              },
            },
          });
        }
        if (/^\/api\/workflows\/[^/]+\/select$/.test(url.pathname)) {
          return route.fulfill({ json: { ok: true } });
        }
      }
      if (!manual && url.origin === origin && req.method() === 'GET') {
        if (Object.hasOwn(data, url.pathname)) return route.fulfill({ json: data[url.pathname] });
        const name = url.pathname === '/' ? '/index.html' : url.pathname;
        const type = types[path.extname(name)];
        if (type) return route.fulfill({ path: path.join(dir, name), contentType: type, headers: { 'Content-Security-Policy': csp } });
      }
      problems.push(`${req.method()} ${url.href}`);
      return route.abort('blockedbyclient');
    });
    const response = await page.goto(manual ? `${local}manual.html` : origin, { waitUntil: 'load' });
    if (!manual) assert.equal(await response.headerValue('content-security-policy'), csp);
    return page;
  }
  return { open, close };
}
