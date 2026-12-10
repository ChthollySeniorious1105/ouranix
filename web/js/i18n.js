"use strict";
/**
 * Ouranix Studio & Ore UI Manual — Bilingual Live i18n Runtime (zh-CN / English).
 *
 * Features:
 * - Zero-FOUC synchronous dictionary loaded via external `/js/i18n_en.js` (strict CSP compliant).
 * - Resolution precedence: `?lang=en|zh` query param -> `localStorage.ouranix_lang` -> `navigator.language`.
 * - Lossless live `中文 ⇄ EN` switching without page reload via WeakMap original-text/attr caches.
 * - Guarded microtask-batched MutationObserver so dynamic modals, WebSocket logs, toasts,
 *   Decision Tray cards, Task Wizard, Parts & History panel, and Manual tabs translate automatically.
 */
(function () {
    'use strict';
    const STORAGE_KEY = 'ouranix_lang';
    const CJK_RE = /[\u3400-\u9fff\uf900-\ufaff]/;
    const ATTRS = ['title', 'placeholder', 'aria-label', 'alt'];
    const SKIP_TAGS = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'TEXTAREA', 'SVG']);
    const origTextMap = new WeakMap();
    const origAttrMap = new WeakMap();
    let origDocTitle = null;
    let currentLang = 'zh';
    let compiledExact = null;
    let compiledNormExact = null;
    let compiledPatterns = null;
    let observer = null;
    let isApplying = false;
    const pendingNodes = new Set();
    let flushScheduled = false;
    function normalizeLang(raw) {
        if (typeof raw !== 'string')
            return null;
        const s = raw.trim().toLowerCase();
        if (!s)
            return null;
        if (s === 'en' || s.startsWith('en-') || s.startsWith('en_'))
            return 'en';
        if (s === 'zh' || s.startsWith('zh-') || s.startsWith('zh_'))
            return 'zh';
        return null;
    }
    function detectInitialLang() {
        try {
            const params = new URLSearchParams(window.location.search || '');
            const fromQuery = normalizeLang(params.get('lang'));
            if (fromQuery) {
                try {
                    window.localStorage.setItem(STORAGE_KEY, fromQuery);
                }
                catch {
                    // Ignore storage quota / privacy mode errors.
                }
                return fromQuery;
            }
        }
        catch {
            // Ignore malformed URL.
        }
        try {
            const stored = normalizeLang(window.localStorage.getItem(STORAGE_KEY));
            if (stored)
                return stored;
        }
        catch {
            // Ignore storage access errors.
        }
        const navList = Array.isArray(navigator.languages) && navigator.languages.length
            ? navigator.languages
            : [navigator.language || 'zh-CN'];
        for (const item of navList) {
            const parsed = normalizeLang(item);
            if (parsed)
                return parsed;
        }
        return 'en';
    }
    function normSpace(str) {
        return str.replace(/\s+/g, ' ').trim();
    }
    function ensureCompiled() {
        if (compiledExact !== null)
            return;
        compiledExact = new Map();
        compiledNormExact = new Map();
        compiledPatterns = [];
        const dict = window.__OURANIX_I18N_EN__;
        if (!dict || typeof dict !== 'object')
            return;
        if (dict.exact && typeof dict.exact === 'object') {
            for (const [k, v] of Object.entries(dict.exact)) {
                if (typeof k !== 'string' || typeof v !== 'string')
                    continue;
                const kt = k.trim();
                if (!kt)
                    continue;
                compiledExact.set(kt, v);
                const kn = normSpace(kt);
                if (kn && !compiledNormExact.has(kn)) {
                    compiledNormExact.set(kn, v);
                }
            }
        }
        if (Array.isArray(dict.patterns)) {
            for (const entry of dict.patterns) {
                if (!Array.isArray(entry) || entry.length < 2)
                    continue;
                const [src, rep] = entry;
                if (typeof src !== 'string' || typeof rep !== 'string')
                    continue;
                try {
                    compiledPatterns.push({ re: new RegExp(src), rep });
                }
                catch {
                    // Skip invalid pattern safely.
                }
            }
        }
    }
    function lookupDirect(trimmed, allowNorm) {
        const hit = compiledExact.get(trimmed);
        if (hit !== undefined)
            return hit;
        if (allowNorm) {
            const norm = normSpace(trimmed);
            if (norm !== trimmed) {
                const nhit = compiledNormExact.get(norm);
                if (nhit !== undefined)
                    return nhit;
            }
        }
        return undefined;
    }
    function applyPatternMatch(core, depth) {
        const patterns = compiledPatterns;
        for (let i = 0; i < patterns.length; i += 1) {
            const { re, rep } = patterns[i];
            const m = re.exec(core);
            if (!m)
                continue;
            return rep.replace(/\{(\d+)\}/g, (_all, idxStr) => {
                const idx = Number(idxStr) + 1;
                const rawGroup = m[idx] !== undefined ? m[idx] : '';
                if (depth < 2 && CJK_RE.test(rawGroup)) {
                    return translateCore(rawGroup, depth + 1);
                }
                return rawGroup;
            });
        }
        return null;
    }
    function countCjk(str) {
        const m = str.match(/[\u3400-\u9fff\uf900-\ufaff]/g);
        return m ? m.length : 0;
    }
    function translatePreLine(line) {
        if (!CJK_RE.test(line))
            return line;
        const leadMatch = line.match(/^\s*/);
        const lead = leadMatch ? leadMatch[0] : '';
        const trimmed = line.slice(lead.length);
        const direct = lookupDirect(trimmed, false);
        if (direct !== undefined)
            return lead + direct;
        // Inline shell/Python `# comment` or JS `// comment`
        const hashIdx = line.indexOf('#');
        if (hashIdx >= 0 && CJK_RE.test(line.slice(hashIdx))) {
            const comment = line.slice(hashIdx).trimEnd();
            const tr = lookupDirect(comment, false) || translateCore(comment, 1);
            if (tr !== comment) {
                return line.slice(0, hashIdx) + tr;
            }
        }
        const slashIdx = line.indexOf('//');
        if (slashIdx >= 0 && CJK_RE.test(line.slice(slashIdx))) {
            const comment = line.slice(slashIdx).trimEnd();
            const tr = lookupDirect(comment, false) || translateCore(comment, 1);
            if (tr !== comment) {
                return line.slice(0, slashIdx) + tr;
            }
        }
        return line;
    }
    function translatePreText(raw) {
        if (!CJK_RE.test(raw))
            return raw;
        ensureCompiled();
        const lines = raw.split('\n');
        let changed = false;
        const out = lines.map((line) => {
            const tr = translatePreLine(line);
            if (tr !== line)
                changed = true;
            return tr;
        });
        return changed ? out.join('\n') : raw;
    }
    function translateCore(core, depth) {
        if (!core || !CJK_RE.test(core))
            return core;
        ensureCompiled();
        const direct = lookupDirect(core, true);
        if (direct !== undefined)
            return direct;
        const pat = applyPatternMatch(core, depth);
        if (pat !== null)
            return pat;
        if (depth >= 2)
            return core;
        // Quotation wrappers like 「...」 (used on prompt recipe cards)
        const quoteMatch = core.match(/^「([\s\S]+)」$/);
        if (quoteMatch) {
            const innerTr = translateCore(quoteMatch[1], depth + 1);
            if (innerTr !== quoteMatch[1]) {
                return `“${innerTr}”`;
            }
        }
        // Leading list / folder-description / FAQ prefixes (`— `, `• `, `· `, `Q1. `)
        const prefixMatch = core.match(/^((?:[—–•·]|Q\d+\.)\s+)([\s\S]+)$/);
        if (prefixMatch) {
            const [, pref, rest] = prefixMatch;
            const restTr = translateCore(rest, depth + 1);
            if (restTr !== rest) {
                return pref + restTr;
            }
        }
        // Multi-line text (e.g. <pre> shell comments, tooltips, logs): translate line-by-line.
        if (core.includes('\n')) {
            const lines = core.split('\n');
            let changed = false;
            const out = lines.map((line) => {
                if (!CJK_RE.test(line))
                    return line;
                const tr = translateText(line, depth + 1);
                if (tr !== line)
                    changed = true;
                return tr;
            });
            if (changed)
                return out.join('\n');
        }
        // Clause-level fallback for dynamically joined UI breadcrumbs/labels.
        const seps = [' · ', ' ｜ ', ' | ', ' — ', '；', ' / ', '：', ': '];
        for (const sep of seps) {
            if (!core.includes(sep))
                continue;
            const parts = core.split(sep);
            if (parts.length < 2)
                continue;
            let changed = false;
            const mapped = parts.map((seg) => {
                if (!CJK_RE.test(seg))
                    return seg;
                const tr = translateText(seg, depth + 1);
                if (tr !== seg)
                    changed = true;
                return tr;
            });
            if (changed) {
                const outSep = sep === '：' ? ': ' : sep === '；' ? '; ' : sep === ' ｜ ' ? ' | ' : sep;
                const joined = mapped.join(outSep);
                if (countCjk(joined) < countCjk(core)) {
                    return joined;
                }
            }
        }
        // Parenthetical suffix / prefix fallback: e.g. "xxx（说明）" or "xxx (说明)"
        const parenMatch = core.match(/^(.+?)([（(])([^）)]+)([）)])$/);
        if (parenMatch) {
            const [, head, , inner] = parenMatch;
            const headTr = CJK_RE.test(head) ? translateText(head, depth + 1) : head;
            const innerTr = CJK_RE.test(inner) ? translateText(inner, depth + 1) : inner;
            const rebuilt = `${headTr.trimEnd()} (${innerTr.trim()})`;
            if (countCjk(rebuilt) < countCjk(core)) {
                return rebuilt;
            }
        }
        return core;
    }
    function translateText(raw, depth = 0) {
        if (typeof raw !== 'string' || !raw || !CJK_RE.test(raw))
            return raw;
        const leadMatch = raw.match(/^\s*/);
        const trailMatch = raw.match(/\s*$/);
        const lead = leadMatch ? leadMatch[0] : '';
        const trail = trailMatch ? trailMatch[0] : '';
        const core = raw.slice(lead.length, raw.length - trail.length);
        if (!core)
            return raw;
        const translated = translateCore(core, depth);
        if (translated === core)
            return raw;
        return lead + translated + trail;
    }
    function shouldSkipElement(el) {
        if (!el || el.nodeType !== 1)
            return false;
        const elem = el;
        if (SKIP_TAGS.has(elem.tagName))
            return true;
        if (elem.hasAttribute && elem.hasAttribute('data-i18n-skip'))
            return true;
        return false;
    }
    function isInsideSkipped(node) {
        let p = node && node.nodeType === 1 ? node : node ? node.parentElement : null;
        while (p && p.nodeType === 1) {
            if (shouldSkipElement(p))
                return true;
            p = p.parentElement;
        }
        return false;
    }
    function isInsidePre(node) {
        let p = node && node.nodeType === 1 ? node : node ? node.parentElement : null;
        while (p && p.nodeType === 1) {
            if (p.tagName === 'PRE')
                return true;
            p = p.parentElement;
        }
        return false;
    }
    function processTextNode(node, lang) {
        if (!node || node.nodeType !== 3)
            return;
        const parent = node.parentElement;
        if (parent && isInsideSkipped(parent))
            return;
        const val = node.nodeValue || '';
        let rec = origTextMap.get(node);
        if (lang === 'zh') {
            if (rec && rec.lastEn !== null && val === rec.lastEn) {
                node.nodeValue = rec.zh;
                rec.lastEn = null;
            }
            return;
        }
        // English mode
        if (!rec) {
            if (!CJK_RE.test(val))
                return;
            rec = { zh: val, lastEn: null };
            origTextMap.set(node, rec);
        }
        else if (val !== rec.lastEn && CJK_RE.test(val)) {
            rec.zh = val;
            rec.lastEn = null;
        }
        if (!CJK_RE.test(rec.zh))
            return;
        const en = isInsidePre(parent) ? translatePreText(rec.zh) : translateText(rec.zh);
        if (en !== val) {
            node.nodeValue = en;
        }
        rec.lastEn = en;
    }
    function processElementAttrs(el, lang) {
        if (!el || el.nodeType !== 1)
            return;
        if (el.hasAttribute && el.hasAttribute('data-i18n-skip'))
            return;
        if (SKIP_TAGS.has(el.tagName) && el.tagName !== 'TEXTAREA')
            return;
        let attrMap = origAttrMap.get(el);
        for (let i = 0; i < ATTRS.length; i += 1) {
            const attr = ATTRS[i];
            if (!el.hasAttribute(attr))
                continue;
            const cur = el.getAttribute(attr) || '';
            let rec = attrMap ? attrMap.get(attr) : undefined;
            if (lang === 'zh') {
                if (rec && rec.lastEn !== null && cur === rec.lastEn) {
                    el.setAttribute(attr, rec.zh);
                    rec.lastEn = null;
                }
                continue;
            }
            if (!rec) {
                if (!CJK_RE.test(cur))
                    continue;
                if (!attrMap) {
                    attrMap = new Map();
                    origAttrMap.set(el, attrMap);
                }
                rec = { zh: cur, lastEn: null };
                attrMap.set(attr, rec);
            }
            else if (cur !== rec.lastEn && CJK_RE.test(cur)) {
                rec.zh = cur;
                rec.lastEn = null;
            }
            if (!CJK_RE.test(rec.zh))
                continue;
            const en = translateText(rec.zh);
            if (en !== cur) {
                el.setAttribute(attr, en);
            }
            rec.lastEn = en;
        }
    }
    function processSubtree(root, lang) {
        if (!root)
            return;
        if (root.nodeType === 3) {
            processTextNode(root, lang);
            return;
        }
        if (root.nodeType === 1) {
            processElementAttrs(root, lang);
            if (shouldSkipElement(root))
                return;
        }
        if (root.nodeType !== 1 && root.nodeType !== 9 && root.nodeType !== 11)
            return;
        const walker = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT, {
            acceptNode(node) {
                if (node.nodeType === 1) {
                    const elem = node;
                    if (elem.hasAttribute && elem.hasAttribute('data-i18n-skip')) {
                        return NodeFilter.FILTER_REJECT;
                    }
                    if (SKIP_TAGS.has(elem.tagName)) {
                        if (elem.tagName === 'TEXTAREA') {
                            processElementAttrs(elem, lang);
                        }
                        return NodeFilter.FILTER_REJECT;
                    }
                    return NodeFilter.FILTER_ACCEPT;
                }
                return NodeFilter.FILTER_ACCEPT;
            },
        });
        let cur = walker.nextNode();
        while (cur) {
            if (cur.nodeType === 3) {
                processTextNode(cur, lang);
            }
            else if (cur.nodeType === 1) {
                processElementAttrs(cur, lang);
            }
            cur = walker.nextNode();
        }
    }
    function updateDocumentMeta(lang) {
        document.documentElement.lang = lang === 'en' ? 'en' : 'zh-CN';
        document.documentElement.dataset.lang = lang;
        if (origDocTitle === null) {
            origDocTitle = document.title;
        }
        if (lang === 'en') {
            document.title = translateText(origDocTitle);
        }
        else if (origDocTitle !== null) {
            document.title = origDocTitle;
        }
        const toggleText = document.getElementById('btnLangToggleText');
        if (toggleText) {
            toggleText.textContent = lang === 'en' ? '中文' : 'EN';
        }
        const toggleBtn = document.getElementById('btnLangToggle');
        if (toggleBtn) {
            toggleBtn.setAttribute('title', lang === 'en'
                ? 'Switch interface language to Simplified Chinese (简体中文)'
                : '切换界面语言为英文 (Switch UI to English)');
            toggleBtn.setAttribute('aria-label', lang === 'en' ? 'Switch to Chinese' : 'Switch to English');
        }
    }
    function applyFullDocument(lang) {
        isApplying = true;
        try {
            updateDocumentMeta(lang);
            if (document.body) {
                processSubtree(document.body, lang);
            }
        }
        finally {
            if (observer)
                observer.takeRecords();
            isApplying = false;
        }
    }
    function flushPending() {
        flushScheduled = false;
        if (currentLang !== 'en' || pendingNodes.size === 0) {
            pendingNodes.clear();
            return;
        }
        const batch = Array.from(pendingNodes);
        pendingNodes.clear();
        isApplying = true;
        try {
            for (let i = 0; i < batch.length; i += 1) {
                const node = batch[i];
                if (!node || !node.isConnected)
                    continue;
                processSubtree(node, 'en');
            }
        }
        finally {
            if (observer)
                observer.takeRecords();
            isApplying = false;
        }
    }
    function schedulePending(node) {
        if (!node || currentLang !== 'en')
            return;
        pendingNodes.add(node);
        if (!flushScheduled) {
            flushScheduled = true;
            queueMicrotask(flushPending);
        }
    }
    function ensureObserver() {
        if (observer || typeof MutationObserver === 'undefined' || !document.body)
            return;
        observer = new MutationObserver((records) => {
            if (isApplying || currentLang !== 'en')
                return;
            for (let i = 0; i < records.length; i += 1) {
                const rec = records[i];
                if (rec.type === 'characterData') {
                    schedulePending(rec.target);
                }
                else if (rec.type === 'attributes') {
                    schedulePending(rec.target);
                }
                else if (rec.type === 'childList') {
                    for (let j = 0; j < rec.addedNodes.length; j += 1) {
                        schedulePending(rec.addedNodes[j]);
                    }
                }
            }
        });
        observer.observe(document.body, {
            subtree: true,
            childList: true,
            characterData: true,
            attributes: true,
            attributeFilter: ATTRS,
        });
    }
    function syncUrlLangParam(lang) {
        try {
            const url = new URL(window.location.href);
            if (url.searchParams.has('lang')) {
                url.searchParams.set('lang', lang);
                window.history.replaceState(null, '', url.pathname + url.search + url.hash);
            }
        }
        catch {
            // Ignore history API restrictions.
        }
    }
    function setLang(nextLang, options = {}) {
        const normalized = normalizeLang(nextLang) || 'zh';
        const persist = options.persist !== false;
        const prev = currentLang;
        currentLang = normalized;
        if (persist) {
            try {
                window.localStorage.setItem(STORAGE_KEY, normalized);
            }
            catch {
                // Ignore storage errors.
            }
            syncUrlLangParam(normalized);
        }
        ensureCompiled();
        applyFullDocument(normalized);
        if (prev !== normalized && window.OuranixUI && typeof window.OuranixUI.refreshMirrors === 'function') {
            window.OuranixUI.refreshMirrors();
        }
        ensureObserver();
        if (options.emit !== false) {
            try {
                window.dispatchEvent(new CustomEvent('ouranix:langchange', { detail: { lang: normalized } }));
            }
            catch {
                // Ignore event errors.
            }
        }
        return normalized;
    }
    function toggleStudioLanguage() {
        return setLang(currentLang === 'en' ? 'zh' : 'en');
    }
    function t(text) {
        if (currentLang !== 'en')
            return text;
        return translateText(text);
    }
    const api = Object.freeze({
        getLang: () => currentLang,
        setLang,
        toggle: toggleStudioLanguage,
        t,
        refresh: () => applyFullDocument(currentLang),
    });
    window.OuranixI18n = api;
    function registerUiAction() {
        if (window.OuranixUI && typeof window.OuranixUI.registerActions === 'function') {
            window.OuranixUI.registerActions({
                toggleStudioLanguage,
            });
        }
    }
    function boot() {
        registerUiAction();
        currentLang = detectInitialLang();
        ensureCompiled();
        applyFullDocument(currentLang);
        ensureObserver();
    }
    registerUiAction();
    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', boot);
    }
    else {
        boot();
    }
})();
