"use strict";
/**
 * Ouranix Studio & Ore UI Manual — Strict-CSP Explicit-Allowlist Event Delegation.
 *
 * Eliminates all inline `onclick`/`onchange`/`oninput`/`onkeydown` attributes so the server
 * can enforce `script-src 'self'` without `'unsafe-inline'`, and dispatches ONLY actions
 * explicitly registered into the private `actionRegistry` (never reading arbitrary `window[name]`).
 */
(function () {
    "use strict";
    const actionRegistry = new Map();
    const boundRoots = new WeakSet();
    function registerAction(name, fn) {
        if (typeof name === "string" && name && typeof fn === "function") {
            actionRegistry.set(name, fn);
        }
    }
    function registerActions(entries) {
        if (!entries || typeof entries !== "object")
            return;
        for (const [name, fn] of Object.entries(entries))
            registerAction(name, fn);
    }
    function hasValue(el) {
        return (el instanceof HTMLInputElement ||
            el instanceof HTMLSelectElement ||
            el instanceof HTMLTextAreaElement ||
            el instanceof HTMLButtonElement);
    }
    function resolveArg(token, el, event) {
        if (typeof token !== "string")
            return token;
        if (token === "$this")
            return el;
        if (token === "$event")
            return event;
        if (token === "$value")
            return hasValue(el) ? el.value : undefined;
        if (token === "$files")
            return el instanceof HTMLInputElement ? el.files : undefined;
        if (token === "$file0")
            return el instanceof HTMLInputElement ? el.files?.[0] : undefined;
        if (token === "$shift")
            return "shiftKey" in event && event.shiftKey === true;
        if (token.startsWith("$elText:")) {
            return document.getElementById(token.slice(8))?.innerText ?? "";
        }
        if (token.startsWith("$elVal:")) {
            const target = document.getElementById(token.slice(7));
            return hasValue(target) ? target.value : "";
        }
        return token;
    }
    function parseArgs(raw, el, event) {
        if (!raw)
            return [];
        try {
            const parsed = JSON.parse(raw);
            const tokens = Array.isArray(parsed) ? parsed : [parsed];
            return tokens.map((token) => resolveArg(token, el, event));
        }
        catch (err) {
            console.error("[OuranixUI] Invalid JSON in data-*-args:", raw, err);
            return null;
        }
    }
    function invokeAction(name, args) {
        if (!name || !args)
            return;
        const fn = actionRegistry.get(name);
        if (fn)
            fn(...args);
        else
            console.warn("[OuranixUI] Rejected unregistered action:", name);
    }
    function isEnglishUi() {
        return !!(window.OuranixI18n &&
            typeof window.OuranixI18n.getLang === "function" &&
            window.OuranixI18n.getLang() === "en");
    }
    function formatMirrorValue(val, fmt) {
        const s = val;
        const en = isEnglishUi();
        switch (fmt) {
            case "deg":
                return s + "°";
            case "fixed1":
                return Number(s).toFixed(1);
            case "fixed2":
                return Number(s).toFixed(2);
            case "drops":
                return Number(s).toLocaleString() + (en ? " drops" : " 滴");
            case "blocks":
                return s + (en ? " blk" : " 格");
            case "y":
                return "Y=" + s;
            case "copies":
                return s + (en ? "x" : "份");
            case "x2mul":
                return s.replace("x", "×");
            default:
                return s;
        }
    }
    function refreshMirrors() {
        const mirrors = document.querySelectorAll("[data-mirror-text][data-mirror-fmt]");
        for (let i = 0; i < mirrors.length; i += 1) {
            const el = mirrors[i];
            const fmt = el.getAttribute("data-mirror-fmt");
            if (fmt === "drops" || fmt === "blocks" || fmt === "copies") {
                applyMirror(el);
            }
        }
    }
    function applyMirror(el) {
        if (!hasValue(el))
            return;
        const textId = el.getAttribute("data-mirror-text");
        const text = textId && document.getElementById(textId);
        if (text)
            text.innerText = formatMirrorValue(el.value, el.getAttribute("data-mirror-fmt"));
        const upperId = el.getAttribute("data-mirror-upper");
        const upper = upperId ? document.getElementById(upperId) : null;
        if (hasValue(upper))
            upper.value = el.value.toUpperCase();
    }
    function bindDeclarativeEvents(scope = document) {
        if (boundRoots.has(scope))
            return;
        boundRoots.add(scope);
        // Capture before pin/workflow card listeners. An SVG path or <use> can be the target.
        scope.addEventListener("click", (event) => {
            const target = event.target;
            const origin = target instanceof Element
                ? target
                : target instanceof Node
                    ? target.parentElement
                    : null;
            if (!origin)
                return;
            const trigger = origin.closest("[data-trigger-click]");
            if (trigger && scope.contains(trigger)) {
                const id = trigger.getAttribute("data-trigger-click");
                const input = id && document.getElementById(id);
                if (input && input !== origin)
                    input.click();
            }
            const el = origin.closest("[data-action], [data-click]");
            if (!el || !scope.contains(el))
                return;
            if (el.getAttribute("data-self") === "1" && target !== el)
                return;
            if (el.getAttribute("data-stop") === "1")
                event.stopPropagation();
            const name = el.getAttribute("data-action") || el.getAttribute("data-click");
            const raw = el.getAttribute("data-action-args") ||
                el.getAttribute("data-click-args");
            invokeAction(name, parseArgs(raw, el, event));
        }, true);
        for (const kind of ["change", "input"]) {
            scope.addEventListener(kind, (event) => {
                const el = event.target;
                if (!(el instanceof Element))
                    return;
                applyMirror(el);
                const name = el.getAttribute(`data-${kind}`);
                if (!name)
                    return;
                invokeAction(name, parseArgs(el.getAttribute(`data-${kind}-args`), el, event));
                if (kind === "change" &&
                    el.getAttribute("data-clear") === "1" &&
                    hasValue(el))
                    el.value = "";
            });
        }
        scope.addEventListener("keydown", (event) => {
            if (!(event instanceof KeyboardEvent) || event.key !== "Enter")
                return;
            const el = event.target;
            if (el instanceof Element)
                invokeAction(el.getAttribute("data-enter"), [el, event]);
        });
    }
    registerAction("openUrl", (url, target) => {
        if (typeof url !== "string" ||
            !url.startsWith("/") ||
            url.startsWith("//") ||
            url.includes("\\"))
            return;
        const current = new URL(window.location.href);
        const resolved = new URL(url, current);
        if (resolved.protocol === current.protocol &&
            resolved.host === current.host) {
            window.open(resolved.href, typeof target === "string" && target ? target : "_blank", "noopener");
        }
    });
    window.OuranixUI = Object.freeze({
        bindDeclarativeEvents,
        registerAction,
        registerActions,
        refreshMirrors,
        hasAction: (name) => actionRegistry.has(name),
    });
    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", () => bindDeclarativeEvents(document));
    }
    else {
        bindDeclarativeEvents(document);
    }
})();
