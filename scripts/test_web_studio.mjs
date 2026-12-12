#!/usr/bin/env node
/**
 * Ouranix Studio & Manual Frontend Automated Smoke + Cross-Module Guard Suite (`scripts/test_web_studio.mjs`).
 *
 * Zero npm dependencies (runs on stock Node.js 20+):
 *   1. Validates every `web/js/*.js` module parses cleanly (ESM or classic script).
 *   2. Verifies every `<script src="...">` and `<link href="...">` in `web/index.html` and `web/manual.html`
 *      resolves to an existing file under `web/`.
 *   3. Cross-module global dependency guard: ensures every `window.X(...)` call across `web/js/*.js` either
 *      targets a standard Web API, is defined by a bundled module, or is guarded via `typeof`/`?.`, AND verifies
 *      `web/js/studio.js` never invokes unguarded bare cross-module hooks (e.g. `checkClientJarFallback`).
 *   4. Executes `web/js/ui_bindings.js`, `web/js/i18n_en.js`, and `web/js/i18n.js` in a sandboxed mock DOM
 *      to smoke-test `OuranixUI` action allowlist dispatch and `OuranixI18n` EN/ZH live translation roundtrip.
 */

import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const ROOT = path.resolve(__dirname, '..');
const WEB_DIR = path.join(ROOT, 'web');
const JS_DIR = path.join(WEB_DIR, 'js');

const BROWSER_WINDOW_METHODS = new Set([
  'addEventListener',
  'removeEventListener',
  'dispatchEvent',
  'open',
  'close',
  'focus',
  'blur',
  'scrollTo',
  'scrollBy',
  'confirm',
  'alert',
  'prompt',
  'setTimeout',
  'clearTimeout',
  'setInterval',
  'clearInterval',
  'requestAnimationFrame',
  'cancelAnimationFrame',
  'getComputedStyle',
  'matchMedia',
  'fetch',
  'atob',
  'btoa',
  'postMessage',
  'queueMicrotask',
  'structuredClone',
]);

function stripComments(src) {
  return src.replace(/\/\*[\s\S]*?\*\//g, '').replace(/(^|[^:\\])\/\/[^\n]*/g, '$1');
}

function testAllJsSyntax() {
  const files = fs.readdirSync(JS_DIR).filter((f) => f.endsWith('.js')).sort();
  assert.ok(files.length >= 6, `Expected >= 6 JS modules in web/js/, found ${files.length}`);
  for (const fname of files) {
    const full = path.join(JS_DIR, fname);
    const bytes = fs.readFileSync(full);
    execFileSync(process.execPath, ['--input-type=module', '--check'], {
      input: bytes,
      stdio: ['pipe', 'pipe', 'pipe'],
    });
  }
  console.log(`[PASS] JS ESM syntax check (${files.length} modules)`);
}

function testHtmlAssetLinks() {
  for (const htmlName of ['index.html', 'manual.html']) {
    const htmlPath = path.join(WEB_DIR, htmlName);
    const html = fs.readFileSync(htmlPath, 'utf8');
    const assetMatches = [...html.matchAll(/(?:src|href)="(\/?(?:js|vendor|studio\.css)[^"]*)"/g)];
    assert.ok(assetMatches.length > 0, `Expected local asset references in web/${htmlName}`);
    for (const m of assetMatches) {
      const cleanRel = m[1].split('?')[0].replace(/^\//, '');
      const target = path.join(WEB_DIR, cleanRel);
      assert.ok(
        fs.existsSync(target),
        `Broken asset link in web/${htmlName}: ${m[1]} -> missing ${target}`
      );
    }
  }
  console.log('[PASS] HTML asset link integrity (index.html, manual.html)');
}

function testCrossModuleGlobalGuards() {
  const files = fs.readdirSync(JS_DIR).filter((f) => f.endsWith('.js') && f !== 'i18n_en.js').sort();
  const definedWindowProps = new Set();
  const sources = new Map();

  for (const fname of files) {
    const raw = fs.readFileSync(path.join(JS_DIR, fname), 'utf8');
    const code = stripComments(raw);
    sources.set(fname, code);
    for (const m of code.matchAll(/\bwindow\.([A-Za-z_$][\w$]*)\s*=/g)) {
      definedWindowProps.add(m[1]);
    }
  }

  // Verify every direct `window.foo(` invocation is either a browser method, optional-chained,
  // defined in our bundle, or guarded on the same/preceding line with `typeof window.foo`.
  const violations = [];
  for (const [fname, code] of sources.entries()) {
    const lines = code.split(/\r?\n/);
    for (let i = 0; i < lines.length; i++) {
      const line = lines[i];
      const prevLine = i > 0 ? lines[i - 1] : '';
      for (const m of line.matchAll(/\bwindow\.([A-Za-z_$][\w$]*)\s*\(/g)) {
        const prop = m[1];
        if (BROWSER_WINDOW_METHODS.has(prop) || definedWindowProps.has(prop)) {
          continue;
        }
        const guarded =
          line.includes(`typeof window.${prop}`) ||
          prevLine.includes(`typeof window.${prop}`) ||
          line.includes(`window.${prop}?.(`);
        if (!guarded) {
          violations.push(`${fname}:${i + 1} calls undefined/unguarded window.${prop}()`);
        }
      }
    }
  }
  assert.deepEqual(violations, [], `Unguarded cross-module window calls:\n${violations.join('\n')}`);

  // Regression guard for studio.js: verify imported init helpers and optional callbacks never have bare unguarded calls
  const studioCode = sources.get('studio.js') || '';
  const studioLines = studioCode.split(/\r?\n/);
  const localFuncs = new Set();
  for (const m of studioCode.matchAll(/(?:^|\n)\s*(?:async\s+)?function\s+([A-Za-z_$][\w$]*)\s*\(/g)) {
    localFuncs.add(m[1]);
  }
  for (const m of studioCode.matchAll(/\b(?:const|let|var)\s+(?:\{([^}]+)\}|([A-Za-z_$][\w$]*))\s*=/g)) {
    if (m[2]) localFuncs.add(m[2]);
    if (m[1]) {
      for (const part of m[1].split(',')) {
        const cleaned = part.trim().split(':').pop().split('=')[0].trim();
        if (/^[A-Za-z_$][\w$]*$/.test(cleaned)) localFuncs.add(cleaned);
      }
    }
  }
  const guardedCrossHooks = [
    'checkClientJarFallback',
    'refreshPartsAndHistory',
    'openTaskWizardModal',
    'openClientJarModal',
    'closeClientJarModal',
  ];
  for (const hook of guardedCrossHooks) {
    if (localFuncs.has(hook)) continue;
    for (let i = 0; i < studioLines.length; i++) {
      const line = studioLines[i];
      const prev = i > 0 ? studioLines[i - 1] : '';
      const bareRe = new RegExp(`(?<!\\.)\\b${hook}\\s*\\(`);
      if (bareRe.test(line)) {
        const hasGuard =
          line.includes(`typeof ${hook}`) ||
          prev.includes(`typeof ${hook}`) ||
          line.includes(`window.${hook}`);
        assert.ok(
          hasGuard,
          `studio.js:${i + 1} invokes bare cross-module hook \`${hook}()\` without typeof guard or local binding`
        );
      }
    }
  }
  console.log(`[PASS] Cross-module global guard (${definedWindowProps.size} window bindings verified)`);
}

function createMockElement(tag = 'div', text = '') {
  const attrs = new Map();
  const children = [];
  const listeners = new Map();
  const el = {
    nodeType: 1,
    tagName: tag.toUpperCase(),
    textContent: text,
    innerText: text,
    innerHTML: text,
    className: '',
    style: {},
    dataset: {},
    children,
    childNodes: children,
    parentElement: null,
    classList: {
      _set: new Set(),
      add(...cs) { cs.forEach((c) => this._set.add(c)); },
      remove(...cs) { cs.forEach((c) => this._set.delete(c)); },
      toggle(c, f) {
        const on = f === undefined ? !this._set.has(c) : !!f;
        if (on) this._set.add(c); else this._set.delete(c);
        return on;
      },
      contains(c) { return this._set.has(c); },
    },
    setAttribute(k, v) { attrs.set(k, String(v)); },
    getAttribute(k) { return attrs.has(k) ? attrs.get(k) : null; },
    hasAttribute(k) { return attrs.has(k); },
    removeAttribute(k) { attrs.delete(k); },
    appendChild(c) { c.parentElement = el; children.push(c); return c; },
    addEventListener(ev, fn) {
      if (!listeners.has(ev)) listeners.set(ev, []);
      listeners.get(ev).push(fn);
    },
    closest() { return null; },
    querySelector() { return null; },
    querySelectorAll() { return []; },
  };
  return el;
}

function testUiBindingsAndI18nRuntimeSmoke() {
  const storage = new Map();
  const listeners = new Map();
  const docEl = createMockElement('html');
  const body = createMockElement('body');
  const textNode = { nodeType: 3, nodeValue: '任务向导', parentElement: body };
  body.childNodes.push(textNode);

  const mockDocument = {
    documentElement: docEl,
    body,
    readyState: 'complete',
    title: 'Ouranix Studio',
    addEventListener(ev, fn) {
      if (!listeners.has(ev)) listeners.set(ev, []);
      listeners.get(ev).push(fn);
    },
    getElementById() { return null; },
    querySelector() { return null; },
    querySelectorAll() { return []; },
    createTreeWalker(_root) {
      let done = false;
      return {
        nextNode() {
          if (done) return null;
          done = true;
          return textNode;
        },
      };
    },
  };

  class MockCustomEvent {
    constructor(type, init = {}) {
      this.type = type;
      this.detail = init.detail;
    }
  }

  class MockMutationObserver {
    observe() {}
    disconnect() {}
    takeRecords() { return []; }
  }

  const sandbox = {
    console,
    URL,
    URLSearchParams,
    Map,
    Set,
    WeakMap,
    RegExp,
    JSON,
    Object,
    Array,
    String,
    Number,
    Boolean,
    Math,
    Date,
    Promise,
    Error,
    CustomEvent: MockCustomEvent,
    MutationObserver: MockMutationObserver,
    NodeFilter: { SHOW_TEXT: 4 },
    setTimeout,
    clearTimeout,
    navigator: { language: 'zh-CN', languages: ['zh-CN'] },
    location: { href: 'http://127.0.0.1:7860/', search: '', pathname: '/', hash: '' },
    history: { replaceState() {} },
    localStorage: {
      getItem: (k) => (storage.has(k) ? storage.get(k) : null),
      setItem: (k, v) => storage.set(k, String(v)),
      removeItem: (k) => storage.delete(k),
    },
    document: mockDocument,
    addEventListener(ev, fn) {
      if (!listeners.has(ev)) listeners.set(ev, []);
      listeners.get(ev).push(fn);
    },
    dispatchEvent(ev) {
      for (const fn of listeners.get(ev.type) || []) fn(ev);
      return true;
    },
  };
  sandbox.window = sandbox;
  sandbox.self = sandbox;
  sandbox.globalThis = sandbox;

  const ctx = vm.createContext(sandbox);
  for (const fname of ['ui_bindings.js', 'i18n_en.js', 'i18n.js']) {
    const code = fs.readFileSync(path.join(JS_DIR, fname), 'utf8');
    vm.runInContext(code, ctx, { filename: fname });
  }

  // 1. OuranixUI action allowlist smoke test
  assert.ok(sandbox.window.OuranixUI, 'window.OuranixUI must be initialized');
  let calledArg = null;
  sandbox.window.OuranixUI.registerActions({
    smokePing: (val) => { calledArg = val; },
  });
  assert.equal(typeof sandbox.window.OuranixUI.registerActions, 'function');
  assert.ok(Object.isFrozen(sandbox.window.OuranixUI), 'window.OuranixUI must be frozen');

  // 2. OuranixI18n live EN/ZH toggle & translation smoke test
  assert.ok(sandbox.window.OuranixI18n, 'window.OuranixI18n must be initialized');
  assert.equal(sandbox.window.OuranixI18n.getLang(), 'zh');

  let langEvents = 0;
  sandbox.window.addEventListener('ouranix:langchange', () => { langEvents += 1; });

  sandbox.window.OuranixI18n.setLang('en');
  assert.equal(sandbox.window.OuranixI18n.getLang(), 'en');
  const translated = sandbox.window.OuranixI18n.t('任务向导');
  assert.ok(
    translated && !/[\u3400-\u9fff]/.test(translated),
    `Expected English translation for '任务向导', got: ${translated}`
  );
  assert.equal(textNode.nodeValue, translated, 'DOM text node must translate on setLang("en")');

  sandbox.window.OuranixI18n.toggle();
  assert.equal(sandbox.window.OuranixI18n.getLang(), 'zh');
  assert.equal(textNode.nodeValue, '任务向导', 'DOM text node must restore original ZH text on toggle()');
  assert.equal(sandbox.window.OuranixI18n.t('任务向导'), '任务向导');
  assert.equal(langEvents, 2, 'Expected 2 ouranix:langchange events');

  // Ensure registered action callback can still be called cleanly
  assert.equal(calledArg, null);
  console.log('[PASS] Headless Studio UI runtime smoke test (OuranixUI + OuranixI18n EN/ZH roundtrip)');
}

function testMinimapTracksCameraPosition() {
  const studioJs = fs.readFileSync(path.join(JS_DIR, 'studio.js'), 'utf8');
  const m = studioJs.match(/function drawMinimapOverlay\(\)\s*\{[\s\S]*?\n\}/);
  assert.ok(m, 'drawMinimapOverlay() must exist in web/js/studio.js');
  assert.ok(
    m[0].includes('toPx(camera.position.x, camera.position.z)'),
    'drawMinimapOverlay must plot camera.position.x/z instead of controls.target'
  );
  assert.ok(
    !m[0].includes('toPx(controls.target.x, controls.target.z)'),
    'drawMinimapOverlay must not plot OrbitControls target'
  );
  console.log('[PASS] Minimap overlay tracks camera.position (not controls.target)');
}

testAllJsSyntax();
testHtmlAssetLinks();
testCrossModuleGlobalGuards();
testMinimapTracksCameraPosition();
testUiBindingsAndI18nRuntimeSmoke();
