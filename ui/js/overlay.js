// Kleines Fenster, immer im Vordergrund: Akkus, DPI, Profil.
import { h } from './dom.js';
import { store, init, subscribe, deviceList } from './store.js';

const root = document.getElementById('overlay');

function render() {
  const profile = store.profiles.find((p) => p.id === store.active);
  root.replaceChildren(
    h('div', { class: 'ov-head' }, h('span', { class: 'display', style: { color: 'var(--text)', fontSize: '13px' } }, 'MoS·Hub'), h('span', {}, profile ? profile.name : '')),
    ...deviceList().map((d) => {
      const bat = typeof d.state.battery === 'number' ? d.state.battery : null;
      const right = d.conn !== 'connected' ? (d.conn === 'asleep' ? 'ruht' : 'getrennt')
        : d.info.kind === 'mouse' ? `${d.state.dpi?.stages?.[d.state.dpi.active]?.dpi ?? '–'} DPI`
        : bat !== null ? `${bat} %` : 'Kabel';
      const low = bat !== null && bat <= (store.settings.low_battery || 20) && !d.state.charging;
      return h('div', { class: 'ov-row' },
        h('span', { style: { fontWeight: 600, fontSize: '13px' } }, d.info.name, d.info.kind === 'mouse' && bat !== null ? h('span', { class: 'muted', style: { fontWeight: 400 } }, `  ${bat} %`) : null),
        h('span', { class: 'mono', style: { fontSize: '12px', textAlign: 'right' } }, right),
        h('span', { class: `meter${low ? ' low' : ''}` }, h('span', { style: { width: `${bat ?? 100}%`, background: low ? null : 'var(--accent)' } })));
    }));
}

init().then(() => { subscribe(render); render(); });
