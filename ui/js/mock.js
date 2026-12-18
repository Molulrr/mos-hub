// Demo-Backend: läuft im Browser (Live-Vorschau) und spiegelt die Rust-Schnittstelle.
// Fähigkeiten und Werte entsprechen dem, was die echten Treiber liefern.

const QK61 = [
  [0x29, 0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2D, 0x2E, 0x2A],
  [0x2B, 0x14, 0x1A, 0x08, 0x15, 0x17, 0x1C, 0x18, 0x0C, 0x12, 0x13, 0x2F, 0x30, 0x31],
  [0x39, 0x04, 0x16, 0x07, 0x09, 0x0A, 0x0B, 0x0D, 0x0E, 0x0F, 0x33, 0x34, 0x28, 0x00],
  [0xE1, 0x1D, 0x1B, 0x06, 0x19, 0x05, 0x11, 0x10, 0x36, 0x37, 0x38, 0xE5, 0x00, 0x00],
  [0xE0, 0xE3, 0xE2, 0x2C, 0xE6, 0x5221, 0x65, 0xE4, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
];
const L1 = QK61.map((r, ri) => r.map((c, ci) => {
  if (ri === 0 && ci > 0 && ci < 13) return 0x3A + ci - 1; // F1..F12
  if (ri === 0 && ci === 0) return 0x35;
  if (ri === 0 && ci === 13) return 0x4C;
  if (ri === 1 && ci === 2) return 0x52;
  if (ri === 2 && ci >= 1 && ci <= 3) return [0x50, 0x51, 0x4F][ci - 1];
  if (ri === 4 && ci === 5) return 0x5221;
  return c === 0 ? 0 : 0x01;
}));
const blank = () => QK61.map((r) => r.map((c) => (c === 0 ? 0 : 0x01)));

export const EFFECTS = ['Aus', 'Einfarbig', 'Alphas Mods', 'Verlauf vertikal', 'Verlauf horizontal', 'Atmen', 'Band Sättigung', 'Band Helligkeit',
  'Windrad Sättigung', 'Windrad Helligkeit', 'Spirale Sättigung', 'Spirale Helligkeit', 'Farbzyklus', 'Zyklus links/rechts', 'Zyklus hoch/runter',
  'Regenbogen-Chevron', 'Zyklus innen/außen', 'Zyklus innen/außen dual', 'Zyklus Windrad', 'Zyklus Spirale', 'Doppel-Leuchtfeuer', 'Regenbogen-Leuchtfeuer',
  'Regenbogen-Windräder', 'Regentropfen', 'Jellybean-Tropfen', 'Farbton atmen', 'Farbton Pendel', 'Farbton Welle', 'Tipp-Heatmap', 'Digitaler Regen',
  'Reaktiv einfach', 'Reaktiv', 'Reaktiv breit', 'Reaktiv Multi-Breit', 'Reaktiv Kreuz', 'Reaktiv Multi-Kreuz', 'Reaktiv Nexus', 'Reaktiv Multi-Nexus',
  'Splash', 'Multi-Splash', 'Einfarbig Splash', 'Einfarbig Multi-Splash'];

export function capsFor(kind) {
  const cap = (key, label, group, control, extra = {}) => ({ key, label, group, control, writable: true, verified: true, ...extra });
  if (kind === 'mouse') return [
    cap('dpi', 'DPI-Stufen', 'Leistung', { type: 'dpistages', max_stages: 8, min: 50, max: 26000, step: 50 }, { verified: false }),
    cap('polling', 'Polling-Rate', 'Leistung', { type: 'choice', options: [125, 250, 500, 1000, 2000, 4000].map((v) => ({ value: v, label: `${v} Hz` })) }, { hint: '2000 und 4000 Hz nur mit 4K-Empfänger' }),
    cap('motion_sync', 'Motion Sync', 'Sensor', { type: 'toggle' }, { verified: false }),
    cap('angle_snap', 'Angle Snapping', 'Sensor', { type: 'toggle' }, { verified: false }),
    cap('ripple', 'Ripple Control', 'Sensor', { type: 'toggle' }, { verified: false }),
    cap('debounce', 'Debounce', 'Sensor', { type: 'range', min: 0, max: 20, step: 1, unit: 'ms' }, { verified: false }),
    cap('sensor_mode', 'Sensor-Modus', 'Sensor', { type: 'choice', options: [0, 1, 2].map((v) => ({ value: v, label: `Stufe ${v}` })) }, { verified: false, hint: 'Welche Stufe welchem ATK-Modus entspricht, ist noch ungeprüft' }),
    cap('sleep', 'Schlaf-Timer', 'Energie', { type: 'range', min: 1, max: 60, step: 1, unit: 'min' }, { verified: false }),
    cap('battery', 'Akku', 'Energie', { type: 'battery' }, { writable: false }),
    cap('buttons', 'Tastenbelegung (Rohdaten)', 'Tasten', { type: 'raw' }, { writable: false, verified: false, hint: 'Nur lesen. Das Schreib-Format kennen wir erst nach dem Mitschnitt.' }),
  ];
  if (kind === 'headset') return [
    cap('eq', 'Equalizer', 'Equalizer', { type: 'eq', bands: [20, 50, 125, 250, 500, 1000, 2500, 5000, 10000, 20000], min_db: -6, max_db: 6 }),
    cap('volume', 'Lautstärke', 'Audio & Mikro', { type: 'range', min: 0, max: 21, step: 1, unit: '' }, { verified: false }),
    cap('sidetone', 'Sidetone', 'Audio & Mikro', { type: 'range', min: 0, max: 6, step: 1, unit: '' }),
    cap('noise_gate', 'Noise Gate', 'Audio & Mikro', { type: 'choice', options: [{ value: 0, label: 'Aus' }, { value: 1, label: 'Stufe 1' }, { value: 4, label: 'Stufe 4' }] }),
    cap('chatmix', 'ChatMix (Rohwert)', 'Audio & Mikro', { type: 'info', unit: '' }, { writable: false, verified: false, hint: 'Skala noch ungeprüft' }),
    cap('led', 'LED-Helligkeit', 'Licht', { type: 'range', min: 0, max: 100, step: 1, unit: '%' }),
    cap('battery', 'Akku', 'Audio & Mikro', { type: 'battery' }, { writable: false }),
  ];
  if (kind === 'microphone') return [
    cap('mute', 'Stumm', 'Mikrofon', { type: 'toggle' }, { hint: 'Globales Kürzel steht in den Einstellungen, Standard: Strg+Umschalt+M.' }),
    cap('volume', 'Pegel', 'Mikrofon', { type: 'range', min: 0, max: 100, step: 1, unit: '%' }),
    cap('input', 'Standard-Mikrofon', 'Mikrofon', { type: 'choice', options: [{ value: 'in-fifine', label: 'FIFINE Microphone' }, { value: 'in-a50', label: 'ASTRO A50 Voice' }] }, { hint: 'Gilt für ganz Windows.' }),
    cap('output', 'Ausgabegerät', 'Wiedergabe', { type: 'choice', options: [{ value: 'out-a50', label: 'ASTRO A50 Game' }, { value: 'out-speaker', label: 'Lautsprecher' }] }, { hint: 'Gilt für ganz Windows. Wird pro Profil gespeichert, also auch pro Spiel.' }),
  ];
  if (kind === 'controller') return [
    cap('battery', 'Akku', 'Controller', { type: 'battery' }, { writable: false }),
    cap('lightbar', 'Lichtleiste', 'Controller', { type: 'color' }, { verified: false, hint: 'Schwarz schaltet sie aus.' }),
  ];
  if (kind === 'monitor') return [
    cap('brightness', 'Helligkeit', 'Bild', { type: 'range', min: 0, max: 100, step: 1, unit: '%' }, { hint: 'Über DDC/CI, wie im Monitor-Menü. Wird pro Profil gespeichert.' }),
    cap('contrast', 'Kontrast', 'Bild', { type: 'range', min: 0, max: 100, step: 1, unit: '%' }),
  ];
  return [
    cap('light_effect', 'Effekt', 'Beleuchtung', { type: 'choice', options: EFFECTS.map((l, i) => ({ value: i, label: l })) }, { verified: false }),
    cap('light_brightness', 'Helligkeit', 'Beleuchtung', { type: 'range', min: 0, max: 100, step: 1, unit: '%' }, { verified: false }),
    cap('light_speed', 'Geschwindigkeit', 'Beleuchtung', { type: 'range', min: 0, max: 100, step: 1, unit: '%' }, { verified: false }),
    cap('light_color', 'Farbe', 'Beleuchtung', { type: 'color' }, { verified: false }),
    cap('keymap', 'Belegung', 'Belegung', { type: 'keymap' }, { verified: false }),
    cap('macros', 'Makros', 'Makros', { type: 'macros' }, { verified: false }),
  ];
}

function history(start, hours = 168) {
  const out = []; let v = start; const now = Date.now();
  for (let i = hours * 6; i >= 0; i -= 6) {
    v -= 0.4 + Math.random() * 0.3;
    if (v < 12) v = 100;
    out.push([now - i * 600000, Math.round(v)]);
  }
  return out;
}

function makeDevices() {
  return [
    { info: { id: 'mouse-3554-f58c', kind: 'mouse', name: 'VXE R1 Pro Max', vendor: 'VXE', link: '2,4 GHz · 4K-Empfänger', vid: 0x3554, pid: 0xf58c, firmware: null },
      conn: 'connected',
      state: { battery: 78, charging: false, polling: 1000,
        dpi: { active: 1, stages: [{ dpi: 800, color: '#FF4D6D' }, { dpi: 1600, color: '#5B8CFF' }, { dpi: 3200, color: '#3DDC97' }, { dpi: 6400, color: '#F5C451' }] },
        motion_sync: true, angle_snap: false, ripple: true, debounce: 2, sensor_mode: 1, sleep: 10,
        buttons: ['01 00 00 54', '01 00 00 55', '01 00 00 53', '01 00 00 52', '01 00 00 51', '07 00 00 4E'],
        history: history(96) } },
    { info: { id: 'headset-046d-0b1c', kind: 'headset', name: 'ASTRO A50', vendor: 'Logitech G', model: 'Gen 5', link: 'Basisstation · USB', vid: 0x046d, pid: 0x0b1c, firmware: null },
      conn: 'connected',
      state: { battery: 54, charging: true, chatmix: 6, volume: 14, sidetone: 3, noise_gate: 1, led: 60,
        eq: [3, 2, 0, -1, -2, 0, 2, 4, 3, 1], history: history(80) } },
    { info: { id: 'keyboard-cidoo-qk61', kind: 'keyboard', name: 'QK61 V2', vendor: 'CIDOO', link: 'USB-Kabel · VIA', vid: 0x0000, pid: 0x0000, firmware: 'VIA-Protokoll 12' },
      conn: 'connected',
      state: { light_effect: 27, light_brightness: 80, light_speed: 50, light_color: '#5B8CFF',
        keymap: { protocol: 12, layers: 4, rows: 5, cols: 14, map: [QK61, L1, blank(), blank()] },
        macros: { count: 16, size: 1024, list: [[{ t: 'text', v: 'gg wp' }, { t: 'tap', v: 0x28 }], [{ t: 'down', v: 0xE0 }, { t: 'tap', v: 0x06 }, { t: 'up', v: 0xE0 }], [], []] } } },
    { info: { id: 'microphone', kind: 'microphone', name: 'FIFINE Microphone', vendor: 'FIFINE', link: 'USB · Windows-Audio', vid: 0, pid: 0, firmware: null },
      conn: 'connected', state: { mute: false, volume: 72, input: 'in-fifine', output: 'out-a50' } },
    { info: { id: 'controller-054c-0ce6', kind: 'controller', name: 'DualSense', vendor: 'Sony', link: 'Bluetooth', vid: 0x054C, pid: 0x0CE6, firmware: null },
      conn: 'connected', state: { battery: 65, charging: false, lightbar: '#5B8CFF', history: Array.from({ length: 19 }, (_, i) => [Date.now() - (18 - i) * 600000, 80 - Math.round(i * 15 / 18)]) } },
    { info: { id: 'monitor-0', kind: 'monitor', name: 'Monitor 1', vendor: 'Monitor', link: 'DDC/CI', vid: 0, pid: 0, firmware: null },
      conn: 'connected', state: { brightness: 70, contrast: 50 } },
  ];
}

export function createMock() {
  const listeners = {};
  const emit = (ev, payload) => (listeners[ev] || []).forEach((cb) => cb({ payload }));
  const devices = makeDevices().map((d) => ({ ...d, caps: capsFor(d.info.kind) }));
  // Demo mit ?funk: Tastatur hängt am 2,4-GHz-Empfänger und lässt sich nur anzeigen.
  if (typeof location !== 'undefined' && /funk/.test(location.search + location.hash)) {
    const kb = devices.find((d) => d.info.kind === 'keyboard');
    Object.assign(kb, { caps: [], state: { hint: 'Über den 2,4-GHz-Empfänger nimmt die Tastatur keine Einstellungen an. Zum Ändern kurz per Kabel anschließen: Licht, Belegung und Makros bleiben danach auch kabellos gespeichert.' } });
    Object.assign(kb.info, { name: 'CIDOO QK61 V2', link: '2,4-GHz-Empfänger · nur Anzeige', firmware: null });
  }
  let settings = { version: 1, autostart: true, start_minimized: true, overlay_hotkey: 'Alt+O', low_battery: 20, auto_profiles: true,
    write_mouse: false, write_headset: true, write_keyboard: false, demo_devices: true, auto_update: true, a50_default_audio: true, mic_hotkey: 'Ctrl+Shift+M', onboarded: true,
    eq_presets: [] };
  let profiles = [
    { id: 'default', name: 'Standard', exe: null, values: {} },
    { id: 'valorant', name: 'Valorant', exe: 'valorant.exe', values: { mouse: { polling: 4000 }, headset: { eq: [4, 3, 0, -2, -2, 1, 3, 5, 3, 0] } } },
    { id: 'cs2', name: 'Counter-Strike 2', exe: 'cs2.exe', values: {} },
  ];
  let active = 'valorant';
  const byId = (id) => devices.find((d) => d.info.id === id);

  setInterval(() => {
    for (const d of devices) {
      if (typeof d.state.battery !== 'number') continue;
      d.state.battery = d.state.charging ? Math.min(100, d.state.battery + 1) : Math.max(1, d.state.battery - 1);
      emit('device', { type: 'state', id: d.info.id, patch: { battery: d.state.battery } });
    }
  }, 30000);

  const clone = (x) => JSON.parse(JSON.stringify(x));
  const cmds = {
    snapshot: () => ({ version: '0.2.0', demo: true, devices: clone(devices), settings: clone(settings), profiles: clone(profiles), active }),
    apply: ({ id, key, value }) => {
      const d = byId(id);
      if (!d) throw new Error('Gerät nicht gefunden');
      if (key === 'keymap') d.state.keymap.map[value.layer][value.row][value.col] = value.code;
      else if (key === 'macros') d.state.macros.list = value;
      else d.state[key] = value;
      const p = profiles.find((x) => x.id === active);
      if (p && key !== 'keymap' && key !== 'macros') { (p.values[d.info.kind] ||= {})[key] = value; }
      setTimeout(() => emit('device', { type: 'state', id, patch: { [key]: clone(d.state[key]) } }), 60);
    },
    refresh: () => {},
    save_settings: ({ settings: s }) => { settings = clone(s); return clone(settings); },
    create_profile: ({ name }) => { const p = { id: 'p' + Date.now().toString(36), name, exe: null, values: {} }; profiles.push(p); return clone(p); },
    update_profile: ({ profile }) => { profiles = profiles.map((p) => (p.id === profile.id ? clone(profile) : p)); },
    delete_profile: ({ id }) => { profiles = profiles.filter((p) => p.id !== id); if (active === id) active = 'default'; emit('profile', { active }); },
    activate_profile: ({ id }) => {
      active = id;
      const p = profiles.find((x) => x.id === id);
      for (const d of devices) {
        const vals = p?.values?.[d.info.kind] || {};
        Object.assign(d.state, clone(vals));
        if (Object.keys(vals).length) emit('device', { type: 'state', id: d.info.id, patch: clone(vals) });
      }
      emit('profile', { active });
    },
    export_profiles: () => JSON.stringify({ version: 1, profiles }, null, 2),
    import_profiles: ({ json }) => { const data = JSON.parse(json); profiles = [...profiles, ...data.profiles.filter((p) => !profiles.some((q) => q.id === p.id))]; return clone(profiles); },
    diagnostics: () => ['MoS Hub 0.2.0 (Demo im Browser)', `Zeit: ${new Date().toISOString()}`, '', 'Geräte:',
      ...devices.map((d) => `  ${d.info.id}  ${d.info.vid.toString(16).padStart(4, '0')}:${d.info.pid.toString(16).padStart(4, '0')}  ${d.conn}`),
      '', 'HID-Schnittstellen: im Browser nicht verfügbar', '', 'Einstellungen:', JSON.stringify(settings, null, 2)].join('\n'),
    capture_foreground: () => new Promise((r) => setTimeout(() => r('valorant.exe'), 1200)),
    conflicts: () => [],
    toggle_overlay: () => {},
    check_update: () => new Promise((r) => setTimeout(() => { pending = DEMO_UPDATE; emit('update', pending); r(pending); }, 700)),
    pending_update: () => pending,
    install_update: () => new Promise((resolve) => {
      const total = 2_400_000; let done = 0;
      const t = setInterval(() => {
        done = Math.min(total, done + 120_000);
        emit('update-progress', { phase: 'download', done, total });
        if (done >= total) {
          clearInterval(t);
          emit('update-progress', { phase: 'install', done: 0, total: null });
          setTimeout(() => { pending = null; emit('update-progress', { phase: 'done', done: 0, total: null }); resolve(); }, 1800);
        }
      }, 90);
    }),
  };
  // Im Demo-Modus taucht nach ein paar Sekunden ein Update auf, damit man die Anzeige sieht.
  const DEMO_UPDATE = { version: '0.2.1', current: '0.2.0', notes: 'Demo: So sehen die Release-Notizen aus. Sie kommen aus RELEASE_NOTES.md im Repository.' };
  let pending = null;
  setTimeout(() => { if (!pending) { pending = DEMO_UPDATE; emit('update', pending); } }, 4000);

  return {
    demo: true,
    invoke: async (cmd, args = {}) => {
      if (!cmds[cmd]) throw new Error(`Unbekannter Befehl: ${cmd}`);
      await new Promise((r) => setTimeout(r, 30));
      return cmds[cmd](args);
    },
    listen: async (ev, cb) => { (listeners[ev] ||= []).push(cb); return () => {}; },
    window: { minimize() {}, toggleMaximize() {}, hide() {}, startDragging() {} },
  };
}
