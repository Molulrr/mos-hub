// Verbindung zum Backend: in der App Tauri, im Browser das Demo-Backend.
import { createMock } from './mock.js';

function createTauri() {
  const T = window.__TAURI__;
  const win = T.window.getCurrentWindow();
  return {
    demo: false,
    invoke: (cmd, args) => T.core.invoke(cmd, args),
    listen: (ev, cb) => T.event.listen(ev, cb),
    window: {
      minimize: () => win.minimize(),
      toggleMaximize: () => win.toggleMaximize(),
      hide: () => win.hide(),
    },
  };
}

const backend = window.__TAURI__ ? createTauri() : createMock();

export const api = {
  demo: backend.demo,
  window: backend.window,
  on: (ev, cb) => backend.listen(ev, (e) => cb(e.payload)),
  snapshot: () => backend.invoke('snapshot'),
  apply: (id, key, value) => backend.invoke('apply', { id, key, value }),
  refresh: (id) => backend.invoke('refresh', { id }),
  saveSettings: (settings) => backend.invoke('save_settings', { settings }),
  createProfile: (name) => backend.invoke('create_profile', { name }),
  updateProfile: (profile) => backend.invoke('update_profile', { profile }),
  deleteProfile: (id) => backend.invoke('delete_profile', { id }),
  activateProfile: (id) => backend.invoke('activate_profile', { id }),
  exportProfiles: () => backend.invoke('export_profiles'),
  importProfiles: (json) => backend.invoke('import_profiles', { json }),
  diagnostics: () => backend.invoke('diagnostics'),
  captureForeground: (delayMs) => backend.invoke('capture_foreground', { delayMs }),
  conflicts: () => backend.invoke('conflicts'),
  toggleOverlay: () => backend.invoke('toggle_overlay'),
  checkUpdate: () => backend.invoke('check_update'),
  installUpdate: () => backend.invoke('install_update'),
  pendingUpdate: () => backend.invoke('pending_update'),
};
