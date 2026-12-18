// Bausteine: aus einer Fähigkeit (Capability) wird ein Bedienelement.
import { h, s, icon, toast, throttle, promptDialog } from './dom.js';
import { store, setValue, holdRender, saveSettings } from './store.js';
import * as KC from './keycodes.js';

const fmt = (v, unit) => `${v}${unit ? (unit === '%' ? ' %' : ' ' + unit) : ''}`;

function holdWhileDragging(el) {
  el.addEventListener('pointerdown', () => {
    holdRender(true);
    window.addEventListener('pointerup', () => holdRender(false), { once: true });
  });
}

export function field(cap, body, { wide = false } = {}) {
  return h('div', { class: `field${wide ? ' wide' : ''}` },
    h('div', { class: 'lab' },
      h('b', {}, cap.label),
      cap.hint ? h('span', {}, cap.hint) : null,
      cap.verified ? null : h('span', { class: 'unverified' }, 'An der Hardware noch ungeprüft')),
    body);
}

export function control(dev, cap, locked) {
  const id = dev.info.id;
  const v = dev.state[cap.key];
  const c = cap.control;
  const off = locked || !cap.writable;
  const send = (val) => setValue(id, cap.key, val);

  switch (c.type) {
    case 'range': {
      const out = h('span', { class: 'val' }, fmt(v ?? c.min, c.unit));
      const pct = (x) => `${((x - c.min) / (c.max - c.min)) * 100}%`;
      const live = throttle(send, 90);
      const input = h('input', { class: 'slider', type: 'range', min: c.min, max: c.max, step: c.step, value: v ?? c.min, disabled: off,
        'aria-label': cap.label, style: { '--p': pct(v ?? c.min) },
        onInput: (e) => { const x = Number(e.target.value); out.textContent = fmt(x, c.unit); e.target.style.setProperty('--p', pct(x)); live(x); } });
      holdWhileDragging(input);
      return field(cap, h('div', { class: 'ctl' }, input, out));
    }
    case 'toggle':
      return field(cap, h('div', { class: 'ctl' }, h('button', { class: 'switch', role: 'switch', 'aria-checked': String(!!v), 'aria-label': cap.label, disabled: off, onClick: () => send(!v) })));
    case 'choice': {
      if (c.options.length > 6) {
        return field(cap, h('div', { class: 'ctl' }, h('select', { class: 'input', disabled: off, 'aria-label': cap.label, onChange: (e) => send(JSON.parse(e.target.value)) },
          c.options.map((o) => h('option', { value: JSON.stringify(o.value), selected: o.value === v }, o.label)))));
      }
      return field(cap, h('div', { class: 'ctl' }, h('div', { class: 'seg', role: 'group', 'aria-label': cap.label },
        c.options.map((o) => h('button', { 'aria-pressed': String(o.value === v), disabled: off, onClick: () => send(o.value) }, o.label)))));
    }
    case 'color':
      return field(cap, h('div', { class: 'ctl' }, h('input', { class: 'swatch', type: 'color', value: v || '#ffffff', disabled: off, 'aria-label': cap.label,
        onChange: (e) => send(e.target.value.toUpperCase()) }), h('span', { class: 'val' }, (v || '').toUpperCase())));
    case 'info':
      return field(cap, h('div', { class: 'ctl' }, h('span', { class: 'val' }, v === undefined || v === null ? '–' : fmt(v, c.unit))));
    case 'battery':
      return field(cap, batteryBlock(dev), { wide: true });
    case 'raw':
      return field(cap, h('div', { class: 'list' }, (v || []).map((r, i) => h('div', { class: 'list-row' }, h('span', { class: 'muted', style: { width: '80px' } }, `Taste ${i + 1}`), h('span', { class: 'mono' }, r)))), { wide: true });
    case 'dpistages':
      return field(cap, dpiEditor(dev, cap, off), { wide: true });
    case 'eq':
      return field(cap, eqEditor(dev, cap, off), { wide: true });
    case 'keymap':
      return field(cap, keymapEditor(dev, off), { wide: true });
    case 'macros':
      return field(cap, macroEditor(dev, off), { wide: true });
    default:
      return field(cap, h('span', { class: 'muted' }, `Unbekannter Typ: ${c.type}`));
  }
}

/* ---------- Akku mit Verlauf ---------- */
export function batteryBlock(dev) {
  const st = dev.state;
  const hist = st.history || [];
  const W = 900, H = 140;
  let chart = h('p', { class: 'muted' }, 'Noch kein Verlauf. Er füllt sich, während MoS Hub läuft.');
  if (hist.length > 1) {
    const t0 = hist[0][0], t1 = hist[hist.length - 1][0] || t0 + 1;
    const pts = hist.map(([t, p]) => [((t - t0) / (t1 - t0)) * W, H - (p / 100) * (H - 10) - 5]);
    const d = pts.map((p, i) => `${i ? 'L' : 'M'}${p[0].toFixed(1)},${p[1].toFixed(1)}`).join('');
    chart = s('svg', { class: 'chart', viewBox: `0 0 ${W} ${H}`, preserveAspectRatio: 'none', role: 'img', 'aria-label': 'Akkuverlauf der letzten 7 Tage' },
      [25, 50, 75].map((y) => s('line', { x1: 0, x2: W, y1: H - (y / 100) * (H - 10) - 5, y2: H - (y / 100) * (H - 10) - 5 })),
      s('path', { class: 'fillp', d: `${d}L${W},${H}L0,${H}Z` }),
      s('path', { d }));
  }
  return h('div', {},
    h('div', { class: 'ctl', style: { marginBottom: '14px' } },
      h('span', { class: 'display', style: { fontSize: '34px' } }, `${st.battery ?? '–'} %`),
      st.charging ? h('span', { class: 'tag' }, 'lädt') : null,
      h('span', { class: 'muted push' }, 'Letzte 7 Tage')),
    chart);
}

/* ---------- DPI-Stufen ---------- */
function dpiEditor(dev, cap, off) {
  const c = cap.control;
  const val = structuredClone(dev.state.dpi || { active: 0, stages: [] });
  const commit = () => setValue(dev.info.id, 'dpi', structuredClone(val));
  const live = throttle(commit, 120);
  const rows = val.stages.map((st, i) => {
    const num = h('input', { class: 'input num mono', type: 'number', min: c.min, max: c.max, step: c.step, value: st.dpi, disabled: off, 'aria-label': `DPI Stufe ${i + 1}`,
      onChange: (e) => { st.dpi = Math.round(Math.min(c.max, Math.max(c.min, Number(e.target.value))) / c.step) * c.step; commit(); } });
    const slider = h('input', { class: 'slider', type: 'range', min: c.min, max: 6400, step: c.step, value: Math.min(st.dpi, 6400), disabled: off, 'aria-label': `DPI Stufe ${i + 1} Regler`,
      style: { '--p': `${(Math.min(st.dpi, 6400) / 6400) * 100}%` },
      onInput: (e) => { st.dpi = Number(e.target.value); num.value = st.dpi; e.target.style.setProperty('--p', `${(st.dpi / 6400) * 100}%`); live(); } });
    holdWhileDragging(slider);
    return h('div', { class: `dpi-row${i === val.active ? ' active' : ''}` },
      h('button', { class: 'icon-btn', 'aria-label': `Stufe ${i + 1} aktiv setzen`, 'aria-pressed': String(i === val.active), disabled: off, onClick: () => { val.active = i; commit(); } },
        h('span', { class: 'n' }, String(i + 1).padStart(2, '0'))),
      h('input', { class: 'swatch', type: 'color', value: st.color, disabled: off, 'aria-label': `LED-Farbe Stufe ${i + 1}`, onChange: (e) => { st.color = e.target.value.toUpperCase(); commit(); } }),
      slider, num,
      h('button', { class: 'icon-btn', 'aria-label': `Stufe ${i + 1} entfernen`, disabled: off || val.stages.length <= 1,
        onClick: () => { val.stages.splice(i, 1); val.active = Math.min(val.active, val.stages.length - 1); commit(); } }, icon('x')));
  });
  return h('div', { class: 'dpi' }, rows,
    h('div', { class: 'actions' }, h('button', { class: 'btn sm', disabled: off || val.stages.length >= c.max_stages,
      onClick: () => { const last = val.stages[val.stages.length - 1]; val.stages.push({ dpi: Math.min(c.max, (last?.dpi || 800) * 2), color: '#F2F3F5' }); commit(); } }, icon('plus'), 'Stufe hinzufügen'),
      h('span', { class: 'muted', style: { alignSelf: 'center', fontSize: '12px' } }, `Regler bis 6400, darüber per Zahl bis ${c.max}`)));
}

/* ---------- Equalizer ---------- */
export const EQ_PRESETS = [
  { name: 'Neutral', gains: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0] },
  { name: 'Shooter', gains: [-3, -2, -1, 0, 1, 2, 4, 5, 3, 1] },
  { name: 'Musik', gains: [4, 3, 1, 0, -1, 0, 1, 2, 3, 3] },
  { name: 'Film', gains: [5, 4, 2, 0, 0, 1, 2, 2, 1, 0] },
  { name: 'Stimme', gains: [-4, -3, -1, 1, 3, 4, 3, 1, -1, -2] },
];

function eqEditor(dev, cap, off) {
  const c = cap.control;
  const gains = [...(dev.state.eq || c.bands.map(() => 0))];
  const W = 900, H = 260, PAD = 34;
  const x = (i) => PAD + (i * (W - 2 * PAD)) / (c.bands.length - 1);
  const y = (db) => PAD / 2 + ((c.max_db - db) / (c.max_db - c.min_db)) * (H - PAD * 1.5);
  const toDb = (py) => Math.round((c.max_db - ((py - PAD / 2) / (H - PAD * 1.5)) * (c.max_db - c.min_db)) * 2) / 2;
  const pathD = () => {
    const p = gains.map((g, i) => [x(i), y(g)]);
    let d = `M${p[0][0]},${p[0][1]}`;
    for (let i = 0; i < p.length - 1; i++) {
      const p0 = p[i - 1] || p[i], p1 = p[i], p2 = p[i + 1], p3 = p[i + 2] || p2;
      d += `C${p1[0] + (p2[0] - p0[0]) / 6},${p1[1] + (p2[1] - p0[1]) / 6} ${p2[0] - (p3[0] - p1[0]) / 6},${p2[1] - (p3[1] - p1[1]) / 6} ${p2[0]},${p2[1]}`;
    }
    return d;
  };
  const curve = s('path', { class: 'curve', d: pathD() });
  const area = s('path', { class: 'area', d: `${pathD()}L${x(gains.length - 1)},${y(0)}L${x(0)},${y(0)}Z` });
  const labels = [];
  const commit = () => setValue(dev.info.id, 'eq', [...gains]);
  const live = throttle(commit, 120);
  const redraw = () => {
    curve.setAttribute('d', pathD());
    area.setAttribute('d', `${pathD()}L${x(gains.length - 1)},${y(0)}L${x(0)},${y(0)}Z`);
    knobs.forEach((k, i) => k.setAttribute('cy', y(gains[i])));
    labels.forEach((l, i) => { l.textContent = `${gains[i] > 0 ? '+' : ''}${gains[i]}`; });
  };
  const svg = s('svg', { viewBox: `0 0 ${W} ${H}`, role: 'img', 'aria-label': 'Equalizer-Kurve' });
  const knobs = gains.map((g, i) => {
    const k = s('circle', { class: 'knob', cx: x(i), cy: y(g), r: 9, tabindex: off ? -1 : 0, role: 'slider', 'aria-label': `${c.bands[i]} Hz`,
      'aria-valuemin': c.min_db, 'aria-valuemax': c.max_db, 'aria-valuenow': g });
    if (!off) {
      k.addEventListener('pointerdown', (e) => {
        k.setPointerCapture(e.pointerId); k.classList.add('on'); holdRender(true);
        const move = (ev) => {
          const pt = svg.createSVGPoint(); pt.x = ev.clientX; pt.y = ev.clientY;
          const sp = pt.matrixTransform(svg.getScreenCTM().inverse());
          gains[i] = Math.max(c.min_db, Math.min(c.max_db, toDb(sp.y)));
          redraw(); live();
        };
        const up = () => { k.classList.remove('on'); k.removeEventListener('pointermove', move); holdRender(false); commit(); };
        k.addEventListener('pointermove', move);
        k.addEventListener('pointerup', up, { once: true });
      });
      k.addEventListener('keydown', (e) => {
        const d = e.key === 'ArrowUp' ? 0.5 : e.key === 'ArrowDown' ? -0.5 : 0;
        if (!d) return;
        e.preventDefault();
        gains[i] = Math.max(c.min_db, Math.min(c.max_db, gains[i] + d)); redraw(); live();
      });
    }
    return k;
  });
  const fq = (f) => (f >= 1000 ? `${f / 1000}k` : `${f}`);
  svg.append(
    ...[c.max_db, c.max_db / 2, -c.max_db / 2, c.min_db].map((db) => s('line', { class: 'grid', x1: PAD, x2: W - PAD, y1: y(db), y2: y(db) })),
    s('line', { class: 'zero', x1: PAD, x2: W - PAD, y1: y(0), y2: y(0) }),
    ...c.bands.map((f, i) => s('text', { class: 'ax', x: x(i), y: H - 4, 'text-anchor': 'middle' }, fq(f))),
    ...[c.max_db, 0, c.min_db].map((db) => s('text', { class: 'ax', x: 0, y: y(db) + 4 }, `${db > 0 ? '+' : ''}${db}`)),
    area, curve, ...knobs);

  const presets = [...EQ_PRESETS, ...(store.settings.eq_presets || [])];
  const same = (a, b) => a.every((v, i) => v === b[i]);
  const current = presets.find((p) => same(p.gains, gains));
  return h('div', { style: { display: 'flex', flexDirection: 'column', gap: '14px' } },
    h('div', { class: 'ctl' },
      h('div', { class: 'seg', role: 'group', 'aria-label': 'EQ-Presets' },
        presets.map((p) => h('button', { 'aria-pressed': String(p === current), disabled: off, onClick: () => { gains.splice(0, 10, ...p.gains); redraw(); commit(); } }, p.name))),
      h('button', { class: 'btn sm ghost', disabled: off, onClick: async () => {
        const name = await promptDialog('Eigenes Preset', 'Name für das Preset');
        if (!name) return;
        saveSettings({ eq_presets: [...(store.settings.eq_presets || []).filter((p) => p.name !== name), { name, gains: [...gains] }] });
        toast(`Preset „${name}“ gespeichert`);
      } }, icon('plus'), 'Als Preset speichern')),
    h('div', { class: 'eq' }, svg),
    h('div', { class: 'ctl mono', style: { fontSize: '12px', justifyContent: 'space-between' } },
      c.bands.map((f, i) => { const l = h('span', {}, `${gains[i] > 0 ? '+' : ''}${gains[i]}`); labels.push(l); return h('span', { class: 'muted' }, `${fq(f)} `, l); })));
}

/* ---------- Tastatur-Belegung ---------- */
let kbLayer = 0;
let kbSel = null;

export function keyboardArt({ mini = false, map = null, protocol = 12, layer = 0, onKey = null, sel = null } = {}) {
  const rows = map || KC.UNITS_60.map((r) => r.map(() => 0x04));
  const units = rows.length === 5 && rows[0].length === 14 ? KC.UNITS_60 : null;
  return h('div', { class: `kb${mini ? ' mini' : ''}`, 'aria-hidden': mini ? 'true' : null },
    rows.map((r, ri) => h('div', { class: 'r' }, r.map((code, ci) => {
      const u = units ? units[ri][ci] : 1;
      if (units && u === undefined) return null;
      const cls = `key${mini && ri === 0 && ci === 0 ? ' esc' : ''}${code === 0x01 ? ' trans' : ''}${sel && sel[0] === ri && sel[1] === ci ? ' sel' : ''}`;
      if (mini) return h('div', { class: cls, style: { '--u': u } });
      return h('button', { class: cls, style: { '--u': u }, 'aria-label': `Zeile ${ri + 1}, Taste ${ci + 1}: ${KC.label(code, protocol) || 'leer'}`,
        onClick: () => onKey && onKey(ri, ci) }, KC.label(code, protocol));
    }))));
}

function keymapEditor(dev, off) {
  const km = dev.state.keymap;
  if (!km) return h('p', { class: 'muted' }, 'Belegung wird gelesen …');
  kbLayer = Math.min(kbLayer, km.layers - 1);
  const wrap = h('div', { style: { display: 'flex', flexDirection: 'column', gap: '16px' } });
  const draw = () => {
    const map = km.map[kbLayer];
    const pick = (code) => {
      if (!kbSel) return;
      const [row, col] = kbSel;
      map[row][col] = code;
      setValue(dev.info.id, 'keymap', { layer: kbLayer, row, col, code });
      draw();
    };
    wrap.replaceChildren(
      h('div', { class: 'ctl' },
        h('div', { class: 'seg', role: 'group', 'aria-label': 'Ebene' },
          Array.from({ length: km.layers }, (_, i) => h('button', { 'aria-pressed': String(i === kbLayer), onClick: () => { kbLayer = i; kbSel = null; draw(); } }, `Ebene ${i}`))),
        h('span', { class: 'muted push', style: { fontSize: '12px' } }, `VIA-Protokoll ${km.protocol} · Matrix ${km.rows} × ${km.cols}`)),
      keyboardArt({ map, protocol: km.protocol, sel: kbSel, onKey: (r, c) => { kbSel = [r, c]; draw(); } }),
      kbSel
        ? h('div', { class: 'picker', role: 'group', 'aria-label': 'Neue Belegung wählen' },
          KC.groups(km.protocol).flatMap(([name, codes]) => [h('h4', {}, name),
            ...codes.map((code) => h('button', { disabled: off, onClick: () => pick(code) }, KC.label(code, km.protocol) || 'leer'))]))
        : h('p', { class: 'muted' }, 'Taste anklicken, dann die neue Belegung wählen. ▽ heißt „durchlässig“: Es gilt die Belegung der Ebene darunter.'));
  };
  draw();
  return wrap;
}

/* ---------- Makros ---------- */
function macroEditor(dev, off) {
  const m = dev.state.macros;
  if (!m) return h('p', { class: 'muted' }, 'Makros werden gelesen …');
  const texts = Array.from({ length: Math.min(m.count, Math.max(4, m.list.length)) }, (_, i) => KC.macroToText(m.list[i] || []));
  const inputs = [];
  const rows = texts.map((t, i) => {
    const inp = h('input', { class: 'input', value: t, disabled: off, placeholder: 'z. B. gg wp{ENTER}', 'aria-label': `Makro M${i}` });
    inputs.push(inp);
    return h('div', { class: 'macro' }, h('span', { class: 'mono muted' }, `M${i}`), inp,
      h('button', { class: 'icon-btn', 'aria-label': `Makro M${i} leeren`, disabled: off, onClick: () => { inp.value = ''; } }, icon('x')));
  });
  const save = () => {
    try {
      const list = inputs.map((i) => KC.textToMacro(i.value));
      setValue(dev.info.id, 'macros', list);
      toast('Makros an die Tastatur gesendet');
    } catch (e) { toast(e.message, 'bad'); }
  };
  return h('div', {},
    h('div', { class: 'note', style: { marginBottom: '8px' } }, h('div', { class: 'grow' },
      h('b', {}, 'Schreibweise: '), 'Text wird getippt. ', h('span', { class: 'mono' }, '{ENTER}'), ' tippt eine Taste, ',
      h('span', { class: 'mono' }, '{+CTRL}'), ' / ', h('span', { class: 'mono' }, '{-CTRL}'), ' drückt und lässt los, ',
      h('span', { class: 'mono' }, '{100}'), ' wartet 100 ms. Ein Makro legst du in der Belegung auf eine Taste (Gruppe „Makros“).')),
    rows,
    h('div', { class: 'actions', style: { marginTop: '16px' } },
      h('button', { class: 'btn primary', disabled: off, onClick: save }, 'Makros speichern'),
      h('span', { class: 'muted', style: { alignSelf: 'center', fontSize: '12px' } }, `${m.count} Plätze · ${m.size} Byte Speicher`)));
}
