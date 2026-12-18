// Einstieg: Fensterrahmen, Seitenleiste, Router.
import { h, icon, toast } from './dom.js';
import { api } from './api.js';
import { store, init, subscribe, deviceList, saveSettings, installUpdate, KIND_LABEL } from './store.js';
import { homeView, deviceView, profilesView, settingsView, onboarding, go } from './views.js';

const root = document.getElementById('app');

function titlebar() {
  return h('div', { class: 'titlebar' },
    h('div', { class: 'drag', 'data-tauri-drag-region': true }, store.demo ? h('span', { class: 'demo-badge' }, 'Demo-Geräte') : null),
    h('div', { class: 'win' },
      h('button', { 'aria-label': 'Minimieren', onClick: () => api.window.minimize() }, icon('min', 12)),
      h('button', { 'aria-label': 'Maximieren', onClick: () => api.window.toggleMaximize() }, icon('max', 12)),
      h('button', { class: 'close', 'aria-label': 'In den Tray schließen', onClick: () => api.window.hide() }, icon('x', 12))));
}

function sidebar(route) {
  const list = deviceList();
  return h('aside', { class: 'side' },
    h('div', { class: 'wordmark' }, 'MoS', h('i', {}, '·'), 'Hub'),
    h('div', {},
      h('div', { class: 'side-label' }, 'Geräte'),
      h('div', { class: 'dev-list' }, list.length ? list.map((d) => {
        const current = (route.name === 'home' && d.info.id === store.selected) || (route.name === 'device' && route.id === d.info.id);
        const bat = typeof d.state.battery === 'number' ? d.state.battery : null;
        const low = bat !== null && bat <= (store.settings.low_battery || 20) && !d.state.charging;
        return h('button', { class: 'dev-btn', 'aria-current': String(current), onClick: () => { store.selected = d.info.id; route.name === 'home' ? render() : go('#/'); } },
          h('span', { class: 'row' }, h('span', { class: 'name' }, d.info.name), h('span', { class: `dot ${d.conn}`, title: d.conn })),
          h('span', { class: 'row sub' }, h('span', {}, KIND_LABEL[d.info.kind]),
            h('span', {}, d.conn !== 'connected' ? (d.conn === 'asleep' ? 'ruht' : 'getrennt') : bat !== null ? `${bat} %${d.state.charging ? ' · lädt' : ''}` : subLabel(d))),
          h('span', { class: `meter${low ? ' low' : ''}` }, h('span', { style: { width: `${bat ?? 100}%`, background: bat === null ? '#3A3F49' : null } })));
      }) : h('p', { class: 'muted', style: { padding: '0 12px', fontSize: '13px' } }, 'Suche läuft …'))),
    h('nav', { class: 'nav', 'aria-label': 'Hauptmenü' },
      h('a', { href: '#/profiles', 'aria-current': route.name === 'profiles' ? 'page' : null }, 'Profile'),
      h('button', { onClick: () => api.toggleOverlay().catch((e) => toast(String(e), 'bad')) }, 'Overlay', h('kbd', {}, store.settings.overlay_hotkey || '')),
      h('a', { href: '#/settings', 'aria-current': route.name === 'settings' ? 'page' : null }, 'Einstellungen')),
    updateCard(),
    h('div', { class: 'profile-card' },
      h('label', { class: 'muted', for: 'profile-select', style: { fontSize: '12px' } }, 'Aktives Profil'),
      h('div', { class: 'row' },
        h('select', { id: 'profile-select', onChange: (e) => api.activateProfile(e.target.value) },
          store.profiles.map((p) => h('option', { value: p.id, selected: p.id === store.active }, p.name))),
        h('span', { class: 'tag' }, store.settings.auto_profiles ? 'automatisch' : 'manuell'))));
}

/** Rechte Angabe unter dem Gerätenamen, wenn es keinen Akku gibt. */
function subLabel(d) {
  if (d.state.hint) return d.info.link.startsWith('Bluetooth') ? 'Bluetooth' : '2,4 GHz';
  if (d.info.kind === 'microphone') return d.state.mute ? 'stumm' : 'an';
  if (d.info.kind === 'monitor') return typeof d.state.brightness === 'number' ? `${d.state.brightness} %` : 'DDC/CI';
  return 'Kabel';
}

function updateCard() {
  const u = store.update;
  if (!u) return null;
  const p = store.updateProgress;
  const pct = p?.phase === 'download' && p.total ? Math.min(100, Math.round((p.done / p.total) * 100)) : null;
  const text = !p ? 'Bereit zur Installation'
    : p.phase === 'install' ? 'Wird installiert, MoS Hub startet gleich neu'
    : `Wird geladen${pct !== null ? ` · ${pct} %` : ' …'}`;
  return h('div', { class: 'update-card', role: 'status' },
    h('div', { class: 'row' }, h('b', {}, `Version ${u.version}`), h('span', { class: 'tag' }, 'Update')),
    h('span', { class: 'muted' }, text),
    p ? h('span', { class: `meter${pct === null ? ' busy' : ''}` }, h('span', { style: { width: `${p.phase === 'install' ? 100 : pct ?? 35}%` } }))
      : h('button', { class: 'btn primary sm', onClick: () => installUpdate() }, icon('down', 14), 'Jetzt aktualisieren'));
}

function parseRoute() {
  const parts = location.hash.replace(/^#\/?/, '').split('/').map(decodeURIComponent);
  if (parts[0] === 'device') return { name: 'device', id: parts[1], tab: parts[2] };
  if (parts[0] === 'profiles') return { name: 'profiles' };
  if (parts[0] === 'settings') return { name: 'settings', section: parts[1] };
  return { name: 'home' };
}

let mainScroll = 0;
function render() {
  const route = parseRoute();
  const prevMain = root.querySelector('.main');
  if (prevMain) mainScroll = prevMain.scrollTop;
  const view = route.name === 'device' ? deviceView(route.id, route.tab)
    : route.name === 'profiles' ? profilesView()
    : route.name === 'settings' ? settingsView(route.section)
    : homeView();
  const main = h('main', { class: 'main' }, view);
  // replaceChildren macht aus null den Text "null", deshalb nur echte Knoten übergeben.
  root.replaceChildren(...[h('div', { class: 'app' }, titlebar(), h('div', { class: 'body' }, sidebar(route), main)),
    store.settings.onboarded ? null : onboarding(() => saveSettings({ onboarded: true }))].filter(Boolean));
  const key = route.name + (route.id || '') + (route.tab || '');
  if (key === lastRoute) main.scrollTop = mainScroll;
  lastRoute = key;
}
let lastRoute = '';

window.addEventListener('hashchange', () => { mainScroll = 0; render(); });
document.addEventListener('contextmenu', (e) => { if (!store.demo) e.preventDefault(); });

init().then(() => { subscribe(render); render(); }).catch((e) => {
  root.replaceChildren(h('div', { class: 'empty', style: { height: '100vh' } }, h('h2', {}, 'MoS Hub konnte nicht starten'), h('p', { class: 'mono' }, String(e?.message || e))));
});
