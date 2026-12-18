// Kleine DOM-Helfer ohne Framework.
const SVG_NS = 'http://www.w3.org/2000/svg';

function build(el, attrs, kids) {
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v === false || v === null || v === undefined) continue;
    if (k.startsWith('on') && typeof v === 'function') el.addEventListener(k.slice(2).toLowerCase(), v);
    else if (k === 'value') el.value = v;
    else if (k === 'checked') el.checked = !!v;
    else if (k === 'style' && typeof v === 'object') {
      for (const [sk, sv] of Object.entries(v)) {
        if (sv === null || sv === undefined) continue;
        if (sk.startsWith('--')) el.style.setProperty(sk, String(sv)); else el.style[sk] = sv;
      }
    }
    else if (k === 'ref' && typeof v === 'function') v(el);
    else el.setAttribute(k === 'className' ? 'class' : k, v === true ? '' : String(v));
  }
  for (const kid of kids.flat(Infinity)) {
    if (kid === null || kid === undefined || kid === false) continue;
    el.append(kid instanceof Node ? kid : document.createTextNode(String(kid)));
  }
  return el;
}

/** HTML-Element: h('div', { class: 'x', onClick }, 'Text', child) */
export const h = (tag, attrs, ...kids) => build(document.createElement(tag), attrs, kids);

/** SVG-Element */
export const s = (tag, attrs, ...kids) => build(document.createElementNS(SVG_NS, tag), attrs, kids);

export function icon(name, size = 16) {
  const paths = {
    x: 'M4 4l8 8M12 4l-8 8',
    plus: 'M8 3v10M3 8h10',
    min: 'M3 8h10',
    max: 'M3.5 3.5h9v9h-9z',
    back: 'M10 3L5 8l5 5',
    copy: 'M5 5h8v8H5zM3 11V3h8',
    play: 'M5 3l8 5-8 5z',
    down: 'M8 3v8M4 8l4 4 4-4M3 14h10',
    up: 'M8 13V5M4 8l4-4 4 4M3 2h10',
  };
  return s('svg', { width: size, height: size, viewBox: '0 0 16 16', 'aria-hidden': 'true' },
    s('path', { d: paths[name] || '', fill: 'none', stroke: 'currentColor', 'stroke-width': 1.5, 'stroke-linecap': 'round', 'stroke-linejoin': 'round' }));
}

export function toast(msg, kind = '') {
  let box = document.querySelector('.toasts');
  if (!box) { box = h('div', { class: 'toasts', 'aria-live': 'polite' }); document.body.append(box); }
  const t = h('div', { class: `toast ${kind}` }, msg);
  box.append(t);
  setTimeout(() => t.remove(), 3600);
}

export function confirmDialog(title, text, okLabel = 'OK') {
  return new Promise((resolve) => {
    const d = h('dialog', {},
      h('h2', {}, title),
      h('p', { class: 'muted' }, text),
      h('div', { class: 'actions', style: { marginTop: '20px', justifyContent: 'flex-end' } },
        h('button', { class: 'btn', onClick: () => { d.close(); resolve(false); } }, 'Abbrechen'),
        h('button', { class: 'btn primary', onClick: () => { d.close(); resolve(true); } }, okLabel)));
    d.addEventListener('close', () => d.remove());
    document.body.append(d);
    d.showModal();
  });
}

/** Ruft fn höchstens alle ms Millisekunden auf, der letzte Aufruf gewinnt. */
export function throttle(fn, ms) {
  let last = 0, timer = null, args = null;
  return (...a) => {
    args = a;
    const now = Date.now();
    if (now - last >= ms) { last = now; fn(...args); }
    else { clearTimeout(timer); timer = setTimeout(() => { last = Date.now(); fn(...args); }, ms - (now - last)); }
  };
}

export function promptDialog(title, label, value = '') {
  return new Promise((resolve) => {
    const input = h('input', { class: 'input', value, 'aria-label': label, style: { width: '100%' } });
    const done = (v) => { d.close(); resolve(v); };
    const d = h('dialog', {},
      h('h2', {}, title),
      h('label', { class: 'muted', style: { display: 'block', margin: '8px 0' } }, label),
      input,
      h('div', { class: 'actions', style: { marginTop: '20px', justifyContent: 'flex-end' } },
        h('button', { class: 'btn', onClick: () => done(null) }, 'Abbrechen'),
        h('button', { class: 'btn primary', onClick: () => done(input.value.trim() || null) }, 'Speichern')));
    input.addEventListener('keydown', (e) => { if (e.key === 'Enter') done(input.value.trim() || null); });
    d.addEventListener('close', () => d.remove());
    document.body.append(d);
    d.showModal();
    input.focus();
  });
}
