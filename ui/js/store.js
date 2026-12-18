// Zentraler Zustand. Rust ist die Quelle der Wahrheit, hier liegt nur die Kopie für die Anzeige.
import { api } from './api.js';
import { toast as rawToast } from './dom.js';

const toast = (...a) => { if (!document.getElementById('overlay')) rawToast(...a); };

const subs = new Set();
let pending = false;
let busy = 0; // > 0 während der Nutzer etwas zieht: Neuzeichnen wird verschoben

export const store = {
  version: '',
  demo: false,
  devices: new Map(),
  settings: {},
  profiles: [],
  active: 'default',
  selected: null,
  /** Gefundenes Update { version, current, notes } oder null */
  update: null,
  /** Fortschritt { phase: 'download' | 'install', done, total } oder null */
  updateProgress: null,
};

export function subscribe(fn) { subs.add(fn); return () => subs.delete(fn); }

export function notify() {
  if (busy) { pending = true; return; }
  pending = false;
  queueMicrotask(() => subs.forEach((fn) => fn(store)));
}

export function holdRender(on) {
  busy = Math.max(0, busy + (on ? 1 : -1));
  if (!busy && pending) notify();
}

export const KIND_ORDER = { mouse: 0, headset: 1, keyboard: 2, microphone: 3, controller: 4, monitor: 5 };
export const KIND_LABEL = { mouse: 'Maus', headset: 'Headset', keyboard: 'Tastatur', microphone: 'Mikrofon', controller: 'Controller', monitor: 'Monitor' };

/** Restlaufzeit in Stunden aus dem Akkuverlauf [[ms, %], …]. Gleiche Regel wie in Rust (mos_core::battery_eta). */
export function batteryEta(hist, now = Date.now()) {
  if (!Array.isArray(hist) || hist.length < 2) return null;
  let start = 0;
  for (let i = hist.length - 1; i > 0; i--) if (hist[i][1] > hist[i - 1][1]) { start = i; break; }
  const seg = hist.slice(start);
  const [t0, p0] = seg[0], [t1, p1] = seg[seg.length - 1];
  const hours = (t1 - t0) / 3600000;
  if (hours < 0.5 || p0 < p1 + 3 || now - t1 > 6 * 3600000) return null;
  return p1 / ((p0 - p1) / hours);
}

export function etaText(hours) {
  if (hours == null) return '';
  return hours >= 1.5 ? `noch etwa ${Math.round(hours)} Std.` : `noch etwa ${Math.max(10, Math.round((hours * 60) / 10) * 10)} Min.`;
}

export function deviceList() {
  const all = [...store.devices.values()];
  // Steckt die Tastatur per Kabel und zusätzlich ihr Empfänger, nur die steuerbare zeigen.
  const hasLive = (kind) => all.some((d) => d.info.kind === kind && !d.state.hint);
  return all.filter((d) => !(d.state.hint && hasLive(d.info.kind))).sort((a, b) => KIND_ORDER[a.info.kind] - KIND_ORDER[b.info.kind]);
}

export async function init() {
  const snap = await api.snapshot();
  store.version = snap.version;
  store.demo = snap.demo;
  store.settings = snap.settings;
  store.profiles = snap.profiles;
  store.active = snap.active;
  for (const d of snap.devices) store.devices.set(d.info.id, d);
  store.selected = deviceList()[0]?.info.id ?? null;

  api.on('device', (ev) => {
    if (ev.type === 'added') {
      store.devices.set(ev.info.id, { info: ev.info, caps: ev.caps, state: ev.state, conn: ev.conn });
      if (!store.selected) store.selected = ev.info.id;
      toast(`${ev.info.name} verbunden`);
    } else if (ev.type === 'removed') {
      const d = store.devices.get(ev.id);
      if (d) { d.conn = 'disconnected'; toast(`${d.info.name} getrennt`, 'bad'); }
    } else if (ev.type === 'conn') {
      const d = store.devices.get(ev.id);
      if (d) d.conn = ev.conn;
    } else if (ev.type === 'state') {
      const d = store.devices.get(ev.id);
      if (d) Object.assign(d.state, ev.patch);
    } else if (ev.type === 'error') {
      toast(ev.message, 'bad');
    }
    notify();
  });
  api.on('profile', (ev) => { store.active = ev.active; notify(); });
  api.on('profiles', (list) => { store.profiles = list; notify(); });

  api.pendingUpdate().then((u) => { if (u) { store.update = u; notify(); } }).catch(() => {});
  api.on('update', (u) => { store.update = u; notify(); });
  let lastDraw = 0;
  api.on('update-progress', (p) => {
    if (p.phase === 'done') { store.update = null; store.updateProgress = null; toast('Demo: Das Update wäre jetzt installiert'); notify(); return; }
    store.updateProgress = p;
    // Download-Häppchen kommen sehr oft: höchstens alle 150 ms neu zeichnen.
    const now = performance.now();
    if (p.phase !== 'download' || now - lastDraw > 150 || p.done === p.total) { lastDraw = now; notify(); }
  });
}

/** Manuell nach einem Update suchen. */
export async function checkUpdate() {
  try {
    const u = await api.checkUpdate();
    store.update = u;
    notify();
    if (!u) toast(`Du hast die neueste Version (${store.version})`);
  } catch (e) { toast(String(e?.message || e), 'bad'); }
}

/** Update laden und installieren. MoS Hub beendet sich dabei und startet neu. */
export async function installUpdate() {
  if (store.updateProgress) return;
  store.updateProgress = { phase: 'download', done: 0, total: null };
  notify();
  try { await api.installUpdate(); }
  catch (e) { store.updateProgress = null; toast(String(e?.message || e), 'bad'); notify(); }
}

/** Wert sofort anzeigen und an das Gerät schicken. Rust bündelt schnelle Änderungen. */
export async function setValue(id, key, value) {
  const d = store.devices.get(id);
  if (!d) return;
  const prev = d.state[key];
  if (key !== 'keymap') d.state[key] = value;
  try {
    await api.apply(id, key, value);
  } catch (e) {
    d.state[key] = prev;
    toast(String(e?.message || e), 'bad');
    notify();
  }
}

export async function saveSettings(patch) {
  const next = { ...store.settings, ...patch };
  store.settings = next;
  notify();
  try { store.settings = await api.saveSettings(next); }
  catch (e) { toast(String(e?.message || e), 'bad'); }
  notify();
}
