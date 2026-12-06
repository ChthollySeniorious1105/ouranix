/**
 * Ouranix Studio & Ore UI Manual — Strict-CSP Declarative Event Delegation.
 *
 * Eliminates all inline `onclick`/`onchange`/`oninput`/`onkeydown` attributes so the server
 * can enforce `script-src 'self'` without `'unsafe-inline'`, using zero `eval` / `new Function`.
 */
(function () {
  'use strict';

  function resolveArg(token, el, event) {
    if (typeof token !== 'string') return token;
    if (token === '$this') return el;
    if (token === '$event') return event;
    if (token === '$value') return el.value;
    if (token === '$files') return el.files;
    if (token === '$file0') return el.files ? el.files[0] : undefined;
    if (token === '$shift') return !!(event && event.shiftKey);
    if (token.startsWith('$elText:')) {
      const target = document.getElementById(token.slice(8));
      return target ? target.innerText : '';
    }
    if (token.startsWith('$elVal:')) {
      const target = document.getElementById(token.slice(7));
      return target ? target.value : '';
    }
    return token;
  }

  function parseArgs(raw, el, event) {
    if (!raw) return [];
    try {
      const parsed = JSON.parse(raw);
      if (!Array.isArray(parsed)) return [resolveArg(parsed, el, event)];
      return parsed.map((item) => resolveArg(item, el, event));
    } catch (err) {
      console.error('[OuranixUI] Invalid JSON in data-*-args:', raw, err);
      return [];
    }
  }

  function invokeGlobal(fnName, args) {
    if (!fnName) return;
    const fn = window[fnName];
    if (typeof fn === 'function') {
      fn.apply(window, args);
    } else {
      console.warn('[OuranixUI] Unregistered handler:', fnName);
    }
  }

  function formatMirrorValue(val, fmt) {
    const s = String(val ?? '');
    switch (fmt) {
      case 'deg':
        return s + '°';
      case 'fixed1':
        return Number(s).toFixed(1);
      case 'fixed2':
        return Number(s).toFixed(2);
      case 'drops':
        return Number(s).toLocaleString() + ' 滴';
      case 'blocks':
        return s + ' 格';
      case 'y':
        return 'Y=' + s;
      case 'copies':
        return s + '份';
      case 'x2mul':
        return s.replace('x', '×');
      default:
        return s;
    }
  }

  function applyMirror(el) {
    const textTargetId = el.getAttribute('data-mirror-text');
    if (textTargetId) {
      const t = document.getElementById(textTargetId);
      if (t) t.innerText = formatMirrorValue(el.value, el.getAttribute('data-mirror-fmt') || 'raw');
    }
    const upperTargetId = el.getAttribute('data-mirror-upper');
    if (upperTargetId) {
      const t = document.getElementById(upperTargetId);
      if (t) t.value = String(el.value || '').toUpperCase();
    }
  }

  function bindDeclarativeEvents(root) {
    const scope = root || document;
    if (scope.__ouranixUiBound) return;
    scope.__ouranixUiBound = true;

    // Use capture phase for click so `data-stop="1"` prevents parent element listeners
    // (such as pin cards / workflow items with direct addEventListener) from firing.
    scope.addEventListener('click', (event) => {
      const triggerEl = event.target && event.target.closest ? event.target.closest('[data-trigger-click]') : null;
      if (triggerEl) {
        const targetId = triggerEl.getAttribute('data-trigger-click');
        const target = targetId ? document.getElementById(targetId) : null;
        if (target) target.click();
      }

      const el = event.target && event.target.closest ? event.target.closest('[data-click]') : null;
      if (!el) return;
      if (el.getAttribute('data-self') === '1' && event.target !== el) return;
      if (el.getAttribute('data-stop') === '1') event.stopPropagation();
      const fnName = el.getAttribute('data-click');
      const args = parseArgs(el.getAttribute('data-click-args'), el, event);
      invokeGlobal(fnName, args);
    }, true);

    scope.addEventListener('change', (event) => {
      const el = event.target;
      if (!el || !el.getAttribute) return;
      applyMirror(el);
      const fnName = el.getAttribute('data-change');
      if (!fnName) return;
      const args = parseArgs(el.getAttribute('data-change-args'), el, event);
      invokeGlobal(fnName, args);
      if (el.getAttribute('data-clear') === '1') {
        el.value = '';
      }
    });

    scope.addEventListener('input', (event) => {
      const el = event.target;
      if (!el || !el.getAttribute) return;
      applyMirror(el);
      const fnName = el.getAttribute('data-input');
      if (!fnName) return;
      const args = parseArgs(el.getAttribute('data-input-args'), el, event);
      invokeGlobal(fnName, args);
    });

    scope.addEventListener('keydown', (event) => {
      if (event.key !== 'Enter') return;
      const el = event.target;
      if (!el || !el.getAttribute) return;
      const fnName = el.getAttribute('data-enter');
      if (!fnName) return;
      invokeGlobal(fnName, [el, event]);
    });
  }

  window.openUrl = (url, target) => window.open(url, target || '_blank', 'noopener');
  window.OuranixUI = { bindDeclarativeEvents };
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', () => bindDeclarativeEvents(document));
  } else {
    bindDeclarativeEvents(document);
  }
})();
