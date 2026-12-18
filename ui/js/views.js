// Screens: Start, Gerät, Profile, Einstellungen, Ersteinrichtung.
import { h, icon, toast, confirmDialog, promptDialog } from './dom.js';
import { api } from './api.js';
import { store, deviceList, setValue, saveSettings, notify, checkUpdate, installUpdate, batteryEta, etaText, KIND_LABEL } from './store.js';
import { control, EQ_PRESETS } from './controls.js';
import { EFFECTS } from './mock.js';

const IMG = { mouse: 'assets/mouse.webp', headset: 'assets/head.webp', keyboard: 'assets/keyboard.webp' };
const STATUS = { connected: 'Verbunden', asleep: 'Ruht', disconnected: 'Getrennt' };
const WRITE_KEY = { mouse: 'write_mouse', headset: 'write_headset', keyboard: 'write_keyboard' };

export const go = (hash) => { location.hash = hash; };

/* Für Geräte ohne eigenes Produktfoto: schlichte Linienzeichnung, bis ein echtes Foto da ist. */
const GLYPH = {
  microphone: '<rect x="44" y="10" width="32" height="56" rx="16"/><path d="M32 50a28 28 0 0 0 56 0M60 78v20M44 100h32"/><path d="M52 26h16M52 36h16M52 46h16" opacity=".5"/>',
  controller: '<path d="M30 40h60c12 0 18 10 20 24l4 22c2 10-10 16-18 8L84 82H36L24 94c-8 8-20 2-18-8l4-22c2-14 8-24 20-24z"/><path d="M34 58h16M42 50v16"/><circle cx="80" cy="54" r="3"/><circle cx="88" cy="62" r="3"/><path d="M50 40l4-8h12l4 8" opacity=".5"/>',
  monitor: '<rect x="10" y="18" width="100" height="62" rx="6"/><path d="M48 100h24M60 80v20"/><path d="M22 70h76" opacity=".35"/>',
};

export function product(dev, small = false) {
  const wide = dev.info.kind === 'keyboard' ? ' wide' : '';
  const box = h('div', { class: `product${small ? ' sm' : ''}${wide}` });
  if (!IMG[dev.info.kind]) {
    box.classList.add('glyph');
    box.innerHTML = `<svg viewBox="0 0 120 110" aria-label="${dev.info.name.replace(/"/g, '')}" role="img">${GLYPH[dev.info.kind] || GLYPH.monitor}</svg>`;
    return box;
  }
  const img = h('img', { src: IMG[dev.info.kind], alt: dev.info.name, draggable: 'false' });
  img.addEventListener('error', () => { box.classList.add('missing'); box.replaceChildren(dev.info.name); });
  box.append(img);
  return box;
}

function heroStats(dev) {
  const st = dev.state;
  const stat = (l, v, unit = '') => ({ l, v: v ?? '–', unit });
  const eta = st.charging ? '' : etaText(batteryEta(st.history));
  const akku = eta ? `Akku · ${eta}` : 'Akku';
  const optLabel = (key) => dev.caps.find((c) => c.key === key)?.control.options?.find((o) => o.value === st[key])?.label;
  if (dev.info.kind === 'microphone') return [stat('Mikrofon', st.mute ? 'stumm' : 'an'), stat('Pegel', st.volume, '%'), stat('Ausgabe', optLabel('output'))];
  if (dev.info.kind === 'controller') return [stat(akku, st.battery, '%'), stat('Verbindung', dev.info.link.split(' · ')[0]), stat('Lichtleiste', st.lightbar ? st.lightbar.toUpperCase() : null)];
  if (dev.info.kind === 'monitor') return [stat('Helligkeit', st.brightness, '%'), stat('Kontrast', st.contrast, '%'), stat('Steuerung', 'DDC/CI')];
  if (st.hint) return [stat('Verbindung', dev.info.link.startsWith('Bluetooth') ? 'Bluetooth' : '2,4 GHz'), stat('Einstellungen', 'per Kabel'), stat('Gespeichert', 'in der Tastatur')];
  if (dev.info.kind === 'mouse') {
    const dpi = st.dpi || { stages: [], active: 0 };
    return [stat(akku, st.battery, '%'), stat(`DPI · Stufe ${dpi.active + 1} von ${dpi.stages.length}`, dpi.stages[dpi.active]?.dpi), stat('Polling-Rate', st.polling, 'Hz')];
  }
  if (dev.info.kind === 'headset') {
    const preset = [...EQ_PRESETS, ...(store.settings.eq_presets || [])].find((p) => st.eq && p.gains.every((g, i) => g === st.eq[i]));
    return [stat(akku, st.battery, '%'), stat('Sidetone', st.sidetone, '/ 6'), stat('Equalizer', preset ? preset.name : 'Eigene Kurve')];
  }
  const used = (st.macros?.list || []).filter((m) => m.length).length;
  return [stat('Lichteffekt', EFFECTS[st.light_effect] ?? st.light_effect), stat('Helligkeit', st.light_brightness, '%'), stat('Makros', used, 'belegt')];
}

function quickActions(dev) {
  const id = dev.info.id, st = dev.state;
  if (st.hint) return [];
  const tab = (t) => () => go(`#/device/${id}/${encodeURIComponent(t)}`);
  if (dev.info.kind === 'mouse') return [
    ['Nächste DPI-Stufe', () => { const d = structuredClone(st.dpi); d.active = (d.active + 1) % d.stages.length; setValue(id, 'dpi', d); }],
    [`Motion Sync ${st.motion_sync ? 'aus' : 'an'}`, () => setValue(id, 'motion_sync', !st.motion_sync)],
    ['Tastenbelegung', tab('Tasten')],
  ];
  if (dev.info.kind === 'microphone') return [
    [st.mute ? 'Mikrofon an' : 'Stumm schalten', () => setValue(id, 'mute', !st.mute)],
    ['Wiedergabe', tab('Wiedergabe')],
  ];
  if (dev.info.kind === 'controller') return dev.caps.some((c) => c.key === 'lightbar')
    ? [['Lichtleiste aus', () => setValue(id, 'lightbar', '#000000')], ['Lichtleiste blau', () => setValue(id, 'lightbar', '#5B8CFF')]]
    : [];
  if (dev.info.kind === 'monitor') return [
    ['Helligkeit 30 %', () => setValue(id, 'brightness', 30)],
    ['Helligkeit 80 %', () => setValue(id, 'brightness', 80)],
  ];
  if (dev.info.kind === 'headset') return [
    ['Nächstes EQ-Preset', () => {
      const all = [...EQ_PRESETS, ...(store.settings.eq_presets || [])];
      const i = all.findIndex((p) => st.eq && p.gains.every((g, j) => g === st.eq[j]));
      setValue(id, 'eq', [...all[(i + 1) % all.length].gains]);
    }],
    [`Noise Gate ${st.noise_gate ? 'aus' : 'an'}`, () => setValue(id, 'noise_gate', st.noise_gate ? 0 : 1)],
    ['Equalizer', tab('Equalizer')],
  ];
  return [
    [st.light_brightness ? 'Licht aus' : 'Licht an', () => { if (st.light_brightness) { dev._lastBright = st.light_brightness; setValue(id, 'light_brightness', 0); } else setValue(id, 'light_brightness', dev._lastBright || 80); }],
    ['Nächster Effekt', () => setValue(id, 'light_effect', ((st.light_effect || 0) + 1) % EFFECTS.length)],
    ['Makros', tab('Makros')],
  ];
}

function statusLine(dev) {
  const extra = dev.info.kind === 'headset' && dev.state.charging ? ' · lädt' : '';
  return h('span', { class: `status ${dev.conn}` }, `${STATUS[dev.conn]}${dev.conn === 'connected' ? ' · ' + dev.info.link.split(' · ')[0] : ''}${extra}`);
}

function connNote(dev) {
  if (dev.state.hint) return h('div', { class: 'note' }, h('div', { class: 'grow' }, h('b', {}, 'Nur Anzeige. '), dev.state.hint));
  if (dev.conn === 'asleep') {
    const what = { mouse: 'Beweg die Maus kurz', headset: 'Schalte das Headset ein oder nimm es von der Basis', keyboard: 'Steck die Tastatur per Kabel an' }[dev.info.kind];
    return h('div', { class: 'note warn' }, h('div', { class: 'grow' }, h('b', {}, 'Das Gerät antwortet gerade nicht. '), `${what}. Die Verbindung bleibt bestehen, es wird nichts getrennt.`));
  }
  if (dev.conn === 'disconnected') return h('div', { class: 'note warn' }, h('div', { class: 'grow' }, h('b', {}, 'Getrennt. '), 'Der USB-Empfänger oder das Kabel wurde abgezogen. Sobald es wieder steckt, verbindet sich MoS Hub von selbst.'));
  return null;
}

/* ---------- Start: die Bühne ---------- */
export function homeView() {
  const list = deviceList();
  if (!list.length) return notFoundView();
  const dev = store.devices.get(store.selected) || list[0];
  const idx = list.indexOf(dev) + 1;
  return [
    h('div', { class: 'eyebrow' }, h('span', {}, `${String(idx).padStart(2, '0')} / ${String(list.length).padStart(2, '0')} · ${KIND_LABEL[dev.info.kind]}`), statusLine(dev)),
    h('h1', { class: 'h-hero' }, dev.info.name),
    h('div', { class: 'lede' }, `${dev.info.vendor}${dev.info.model ? ' ' + dev.info.model : ''} · ${dev.info.link} · Profil ${store.profiles.find((p) => p.id === store.active)?.name || '–'}`),
    connNote(dev) ? h('div', { style: { marginTop: '18px' } }, connNote(dev)) : null,
    h('div', { class: 'stage', style: { opacity: dev.conn === 'connected' ? 1 : 0.45 } }, product(dev), h('div', { class: 'floor', 'aria-hidden': 'true' })),
    h('div', { class: 'stats' }, heroStats(dev).map((st) => h('div', { class: 'stat' }, h('div', { class: 'l' }, st.l), h('div', { class: 'v' }, String(st.v), st.unit ? h('small', {}, ' ' + st.unit) : null)))),
    h('div', { class: 'actions' },
      quickActions(dev).map(([label, fn]) => h('button', { class: 'btn', disabled: dev.conn !== 'connected', onClick: fn }, label)),
      h('button', { class: 'btn primary push', onClick: () => go(`#/device/${dev.info.id}`) }, 'Einstellungen öffnen')),
  ];
}

function notFoundView() {
  return [h('div', { class: 'empty' },
    h('h2', {}, 'Noch kein Gerät gefunden'),
    h('p', {}, 'MoS Hub sucht laufend nach deiner Maus, dem Headset und der Tastatur.'),
    h('ol', {},
      h('li', {}, 'Steck den USB-Empfänger der Maus oder die Basisstation des Headsets an.'),
      h('li', {}, 'Die Tastatur per Kabel oder über ihren 2,4-GHz-Empfänger anschließen. Einstellen lässt sie sich nur per Kabel.'),
      h('li', {}, 'Schließ G HUB und ATK HUB. Sonst sprechen zwei Programme mit demselben Gerät.')),
    h('div', { class: 'actions' },
      h('button', { class: 'btn', onClick: () => api.refresh('*') }, 'Erneut suchen'),
      h('button', { class: 'btn primary', onClick: () => go('#/settings/diagnose') }, 'Diagnose öffnen')))];
}

/* ---------- Geräteseite ---------- */
export function deviceView(id, tabName) {
  const dev = store.devices.get(id);
  if (!dev) return notFoundView();
  const groups = [...new Set(dev.caps.map((c) => c.group))];
  const tab = groups.includes(tabName) ? tabName : groups[0];
  // Mikrofon, Controller und Monitor laufen über Standard-Schnittstellen: dafür gibt es keinen Schreibschutz.
  const wkey = WRITE_KEY[dev.info.kind];
  const locked = (wkey && !store.settings[wkey]) || dev.conn !== 'connected';
  return [
    h('div', { class: 'dev-head' },
      h('div', {},
        h('div', { class: 'eyebrow' }, h('a', { href: '#/', style: { display: 'inline-flex', gap: '6px', alignItems: 'center' } }, icon('back', 14), 'Start'), statusLine(dev)),
        h('h1', { class: 'h-page' }, dev.info.name),
        h('div', { class: 'lede' }, `${dev.info.vendor} · ${dev.info.link}${dev.info.firmware ? ' · ' + dev.info.firmware : ''}`)),
      product(dev, true)),
    connNote(dev) ? h('div', { style: { marginTop: '18px' } }, connNote(dev)) : null,
    !dev.caps.length || !wkey ? null : !store.settings[wkey]
      ? h('div', { class: 'note warn', style: { marginTop: '18px' } },
        h('div', { class: 'grow' }, h('b', {}, 'Nur lesen. '), `Das Schreiben an ${dev.info.kind === 'keyboard' ? 'die Tastatur' : 'die Maus'} ist noch aus, bis wir das Protokoll an deiner Hardware bestätigt haben. Werte werden angezeigt, aber nicht verändert.`),
        h('button', { class: 'btn sm', onClick: async () => {
          if (await confirmDialog('Schreiben erlauben?', 'Änderungen gehen dann direkt in den Speicher des Geräts. Das Protokoll ist für dieses Gerät noch nicht an echter Hardware getestet.', 'Erlauben')) saveSettings({ [wkey]: true });
        } }, 'Schreiben erlauben'))
      : null,
    !dev.caps.length ? null : h('div', { class: 'tabs', role: 'tablist' }, groups.map((g) => h('button', { role: 'tab', 'aria-selected': String(g === tab), onClick: () => go(`#/device/${id}/${encodeURIComponent(g)}`) }, g))),
    !dev.caps.length ? null : h('div', { class: 'panel', role: 'tabpanel' }, dev.caps.filter((c) => c.group === tab).map((c) => control(dev, c, locked))),
  ];
}

/* ---------- Profile ---------- */
export function profilesView() {
  const addInput = h('input', { class: 'input grow', placeholder: 'Name, z. B. Apex Legends', 'aria-label': 'Name des neuen Profils' });
  const add = async () => {
    const name = addInput.value.trim();
    if (!name) return;
    const p = await api.createProfile(name);
    store.profiles = [...store.profiles, p];
    notify();
  };
  const fileInput = h('input', { type: 'file', accept: 'application/json,.json', class: 'hidden', onChange: async (e) => {
    const f = e.target.files[0];
    if (!f) return;
    try { store.profiles = await api.importProfiles(await f.text()); notify(); toast('Profile importiert'); }
    catch (err) { toast(`Import fehlgeschlagen: ${err.message || err}`, 'bad'); }
  } });
  return [
    h('div', { class: 'eyebrow' }, h('span', {}, 'Profile'), h('span', { class: 'status' }, store.settings.auto_profiles ? 'Automatischer Wechsel an' : 'Automatischer Wechsel aus')),
    h('h1', { class: 'h-page' }, 'Ein Profil pro Spiel'),
    h('div', { class: 'lede' }, 'Was du änderst, während ein Profil aktiv ist, wird darin gespeichert. Mit einer Programmdatei wechselt MoS Hub automatisch, sobald das Spiel im Vordergrund ist.'),
    h('div', { class: 'section-title' }, 'Deine Profile'),
    h('div', { class: 'list' }, store.profiles.map((p) => {
      const on = p.id === store.active;
      const kinds = Object.keys(p.values || {}).filter((k) => Object.keys(p.values[k]).length).map((k) => KIND_LABEL[k]);
      const exe = h('input', { class: 'input mono', value: p.exe || '', placeholder: p.id === 'default' ? 'gilt immer sonst' : 'spiel.exe', disabled: p.id === 'default', 'aria-label': `Programmdatei für ${p.name}`, style: { width: '200px' },
        onChange: (e) => api.updateProfile({ ...p, exe: e.target.value.trim() || null }).then(() => { p.exe = e.target.value.trim() || null; }) });
      return h('div', { class: `list-row${on ? ' on' : ''}` },
        h('div', { class: 'grow' }, h('div', { style: { fontWeight: 600 } }, p.name), h('div', { class: 'muted', style: { fontSize: '12px' } }, kinds.length ? `Speichert Werte für ${kinds.join(', ')}` : 'Noch keine eigenen Werte')),
        exe,
        p.id === 'default' ? null : h('button', { class: 'btn sm', onClick: async (e) => {
          const b = e.currentTarget; b.disabled = true; b.textContent = 'Wechsle jetzt ins Spiel … 5 s';
          const name = await api.captureForeground(5000);
          b.disabled = false; b.textContent = 'Erfassen';
          if (name) { await api.updateProfile({ ...p, exe: name }); p.exe = name; notify(); toast(`${p.name} reagiert jetzt auf ${name}`); }
        } }, 'Erfassen'),
        on ? h('span', { class: 'tag', style: { width: '90px', textAlign: 'center' } }, 'Aktiv') : h('button', { class: 'btn sm', style: { width: '90px' }, onClick: () => api.activateProfile(p.id) }, 'Aktivieren'),
        h('button', { class: 'icon-btn', 'aria-label': `${p.name} umbenennen`, onClick: async () => {
          const name = await promptDialog('Profil umbenennen', 'Neuer Name', p.name);
          if (name) { await api.updateProfile({ ...p, name }); p.name = name; notify(); }
        } }, '✎'),
        p.id === 'default' ? h('span', { style: { width: '36px' } }) : h('button', { class: 'icon-btn', 'aria-label': `${p.name} löschen`, onClick: async () => {
          if (await confirmDialog(`${p.name} löschen?`, 'Die gespeicherten Werte dieses Profils gehen verloren.', 'Löschen')) { await api.deleteProfile(p.id); store.profiles = store.profiles.filter((q) => q.id !== p.id); notify(); }
        } }, icon('x')));
    })),
    h('div', { class: 'actions', style: { marginTop: '16px' } }, addInput, h('button', { class: 'btn primary', onClick: add }, icon('plus'), 'Profil anlegen')),
    h('div', { class: 'section-title' }, 'Sichern und übertragen'),
    h('div', { class: 'actions' },
      h('button', { class: 'btn', onClick: async () => {
        const json = await api.exportProfiles();
        const a = h('a', { href: URL.createObjectURL(new Blob([json], { type: 'application/json' })), download: 'mos-hub-profile.json' });
        a.click(); URL.revokeObjectURL(a.href);
      } }, icon('down'), 'Exportieren'),
      h('button', { class: 'btn', onClick: () => fileInput.click() }, icon('up'), 'Importieren'), fileInput),
  ];
}

/* ---------- Einstellungen ---------- */
function row(label, hint, ctl) {
  return h('div', { class: 'field' }, h('div', { class: 'lab' }, h('b', {}, label), hint ? h('span', {}, hint) : null), h('div', { class: 'ctl' }, ctl));
}
const sw = (key, label) => h('button', { class: 'switch', role: 'switch', 'aria-label': label, 'aria-checked': String(!!store.settings[key]), onClick: () => saveSettings({ [key]: !store.settings[key] }) });

let report = '';
export function settingsView(section) {
  const st = store.settings;
  const out = h('textarea', { class: 'report', readonly: true, 'aria-label': 'Diagnose-Bericht', value: report, style: { display: report ? 'block' : 'none' } });
  const bat = h('span', { class: 'val' }, `${st.low_battery} %`);
  const content = [
    h('div', { class: 'eyebrow' }, h('span', {}, 'Einstellungen'), h('span', { class: 'muted' }, `MoS Hub ${store.version}${store.demo ? ' · Demo' : ''}`)),
    h('h1', { class: 'h-page' }, 'Einstellungen'),

    h('div', { class: 'section-title' }, 'App'),
    row('Mit Windows starten', 'Startet unsichtbar im Tray, sobald du dich anmeldest', sw('autostart', 'Mit Windows starten')),
    row('Minimiert starten', 'Beim Autostart nur das Tray-Icon zeigen', sw('start_minimized', 'Minimiert starten')),
    row('Overlay-Kürzel', 'Zum Beispiel Alt+O oder Ctrl+Shift+F9', h('input', { class: 'input mono', value: st.overlay_hotkey, 'aria-label': 'Overlay-Kürzel', style: { width: '200px' },
      onChange: (e) => saveSettings({ overlay_hotkey: e.target.value.trim() }) })),
    row('Mikrofon-Kürzel', 'Schaltet das Mikrofon stumm und wieder an. Stumm zeigt das Tray-Icon mit rotem Punkt.', h('input', { class: 'input mono', value: st.mic_hotkey || '', 'aria-label': 'Mikrofon-Kürzel', style: { width: '200px' },
      onChange: (e) => saveSettings({ mic_hotkey: e.target.value.trim() }) })),
    row('Hinweis bei niedrigem Akku', 'Eine Windows-Benachrichtigung, einmal pro Ladung', [
      h('input', { class: 'slider', type: 'range', min: 5, max: 50, step: 5, value: st.low_battery, 'aria-label': 'Akku-Grenze', style: { '--p': `${((st.low_battery - 5) / 45) * 100}%` },
        onInput: (e) => { bat.textContent = `${e.target.value} %`; e.target.style.setProperty('--p', `${((e.target.value - 5) / 45) * 100}%`); },
        onChange: (e) => saveSettings({ low_battery: Number(e.target.value) }) }), bat]),
    row('Profile automatisch wechseln', 'Je nachdem, welches Spiel im Vordergrund ist', sw('auto_profiles', 'Profile automatisch wechseln')),

    h('div', { class: 'section-title' }, 'Geräte'),
    row('An das Headset schreiben', 'Protokoll an deiner A50 bestätigt', sw('write_headset', 'An das Headset schreiben')),
    row('An die Maus schreiben', 'Erst einschalten, wenn die Lesewerte stimmen', sw('write_mouse', 'An die Maus schreiben')),
    row('An die Tastatur schreiben', 'Erst einschalten, wenn die Lesewerte stimmen', sw('write_keyboard', 'An die Tastatur schreiben')),
    row('ASTRO A50 als Standard-Audiogerät', 'Setzt den Game-Kanal der A50 in Windows als Standard, sobald das Headset an ist', sw('a50_default_audio', 'ASTRO A50 als Standard-Audiogerät')),
    row('Demo-Geräte zeigen', 'Für Tests ohne Hardware. Gilt nach einem Neustart der App.', sw('demo_devices', 'Demo-Geräte zeigen')),

    h('div', { class: 'section-title', id: 'updates' }, 'Updates'),
    row('Automatisch nach Updates suchen', 'Beim Start und alle 6 Stunden. Installiert wird erst, wenn du klickst.', sw('auto_update', 'Automatisch nach Updates suchen')),
    row(`Installiert: Version ${store.version}`, store.update ? `Neu auf GitHub: Version ${store.update.version}` : 'Quelle: github.com/Molulrr/mos-hub',
      store.update
        ? h('button', { class: 'btn primary sm', disabled: !!store.updateProgress, onClick: () => installUpdate() }, icon('down', 14), store.updateProgress ? 'Läuft …' : 'Jetzt aktualisieren')
        : h('button', { class: 'btn sm', onClick: (e) => { e.currentTarget.disabled = true; checkUpdate(); } }, 'Jetzt prüfen')),
    store.update?.notes ? h('div', { class: 'note' }, h('div', { class: 'grow notes' }, h('b', {}, `Neu in ${store.update.version}`), h('div', {}, store.update.notes))) : null,

    h('div', { class: 'section-title', id: 'diagnose' }, 'Diagnose'),
    h('div', { class: 'note' }, h('div', { class: 'grow' }, 'Der Bericht enthält Version, Einstellungen, alle gefundenen HID-Schnittstellen und die letzten Log-Zeilen. Keine persönlichen Daten.'),
      h('button', { class: 'btn sm', onClick: async () => { report = await api.diagnostics(); out.value = report; out.style.display = 'block'; } }, 'Bericht erstellen'),
      h('button', { class: 'btn sm', onClick: async () => { if (!report) report = await api.diagnostics(); await navigator.clipboard.writeText(report); toast('Bericht kopiert'); } }, icon('copy', 14), 'Kopieren')),
    out,
  ];
  if (section === 'diagnose' || section === 'updates') setTimeout(() => document.getElementById(section)?.scrollIntoView({ behavior: 'smooth' }), 50);
  return content;
}

/* ---------- Ersteinrichtung ---------- */
let onbStep = 0;
let conflicts = null;
export function onboarding(close) {
  if (conflicts === null) { conflicts = []; api.conflicts().then((c) => { conflicts = c; notify(); }).catch(() => {}); }
  const steps = [
    () => [h('h1', { class: 'h-page' }, 'Willkommen bei MoS Hub'),
      h('p', { class: 'lede' }, 'Eine App für Maus, Headset und Tastatur. Sie ersetzt G HUB und ATK HUB.'),
      conflicts.length
        ? h('div', { class: 'note warn' }, h('div', { class: 'grow' }, h('b', {}, 'Bitte schließen: '), conflicts.join(', '), '. Zwei Programme am selben Gerät stören sich gegenseitig.'))
        : h('div', { class: 'note' }, h('div', { class: 'grow' }, 'G HUB und ATK HUB laufen nicht. Gut so.'))],
    () => [h('h1', { class: 'h-page' }, 'Deine Geräte'),
      h('div', { class: 'list' }, deviceList().length
        ? deviceList().map((d) => h('div', { class: 'list-row' }, h('span', { class: `dot ${d.conn}` }), h('span', { class: 'grow' }, d.info.name), h('span', { class: 'muted' }, STATUS[d.conn])))
        : h('div', { class: 'list-row muted' }, 'Noch nichts gefunden. Das ist kein Problem, Geräte erscheinen, sobald sie stecken.'))],
    () => [h('h1', { class: 'h-page' }, 'Fast fertig'),
      row('Mit Windows starten', 'Unsichtbar im Tray', sw('autostart', 'Mit Windows starten')),
      row('Profile automatisch wechseln', 'Je nach Spiel im Vordergrund', sw('auto_profiles', 'Profile automatisch wechseln'))],
  ];
  return h('div', { class: 'onb' }, h('div', { class: 'onb-card' },
    h('div', { class: 'steps', 'aria-hidden': 'true' }, steps.map((_, i) => h('span', { class: i <= onbStep ? 'on' : '' }))),
    steps[onbStep](),
    h('div', { class: 'actions' },
      onbStep > 0 ? h('button', { class: 'btn', onClick: () => { onbStep--; notify(); } }, 'Zurück') : null,
      h('button', { class: 'btn primary push', onClick: () => { if (onbStep < steps.length - 1) { onbStep++; notify(); } else close(); } }, onbStep < steps.length - 1 ? 'Weiter' : 'Los geht’s'))));
}
