// QMK/VIA-Keycodes für die Belegungs-Ansicht.
// Ab VIA-Protokoll 12 gelten die neuen QMK-Codes (MO = 0x5220, Makro = 0x7700),
// davor die alten (MO = 0x5100, Makro = 0x5F12).

const BASIC = { 0x00: '', 0x01: '▽', 0x28: 'Enter', 0x29: 'Esc', 0x2A: 'Rück', 0x2B: 'Tab', 0x2C: 'Space',
  0x2D: '-', 0x2E: '=', 0x2F: '[', 0x30: ']', 0x31: '\\', 0x32: '#', 0x33: ';', 0x34: "'", 0x35: '`',
  0x36: ',', 0x37: '.', 0x38: '/', 0x39: 'Caps', 0x46: 'Druck', 0x47: 'Rollen', 0x48: 'Pause',
  0x49: 'Einfg', 0x4A: 'Pos1', 0x4B: 'Bild↑', 0x4C: 'Entf', 0x4D: 'Ende', 0x4E: 'Bild↓',
  0x4F: '→', 0x50: '←', 0x51: '↓', 0x52: '↑', 0x64: '<', 0x65: 'Menü',
  0xA8: 'Stumm', 0xA9: 'Laut+', 0xAA: 'Laut−', 0xAB: '⏭', 0xAC: '⏮', 0xAE: '⏯',
  0xE0: 'Strg', 0xE1: 'Shift', 0xE2: 'Alt', 0xE3: 'Win', 0xE4: 'Strg R', 0xE5: 'Shift R', 0xE6: 'AltGr', 0xE7: 'Win R' };
for (let i = 0; i < 26; i++) BASIC[0x04 + i] = String.fromCharCode(65 + i);
for (let i = 0; i < 9; i++) BASIC[0x1E + i] = String(i + 1);
BASIC[0x27] = '0';
for (let i = 0; i < 12; i++) BASIC[0x3A + i] = `F${i + 1}`;
for (let i = 0; i < 12; i++) BASIC[0x68 + i] = `F${i + 13}`;

export function ranges(protocol) {
  const modern = protocol >= 12;
  return { mo: modern ? 0x5220 : 0x5100, tg: modern ? 0x5260 : 0x5300, macro: modern ? 0x7700 : 0x5F12 };
}

export function label(code, protocol = 12) {
  if (code in BASIC) return BASIC[code];
  const r = ranges(protocol);
  if (code >= r.mo && code < r.mo + 32) return `MO(${code - r.mo})`;
  if (code >= r.tg && code < r.tg + 32) return `TG(${code - r.tg})`;
  if (code >= r.macro && code < r.macro + 32) return `M${code - r.macro}`;
  return '0x' + code.toString(16).toUpperCase().padStart(4, '0');
}

export function groups(protocol = 12) {
  const r = ranges(protocol);
  const seq = (a, n) => Array.from({ length: n }, (_, i) => a + i);
  return [
    ['Buchstaben', seq(0x04, 26)],
    ['Zahlen', seq(0x1E, 10)],
    ['Funktion', seq(0x3A, 12)],
    ['Steuerung', [0x29, 0x2B, 0x39, 0x2C, 0x28, 0x2A, 0x4C, 0x49, 0x4A, 0x4D, 0x4B, 0x4E, 0x4F, 0x50, 0x51, 0x52, 0x46, 0x65]],
    ['Zeichen', [0x2D, 0x2E, 0x2F, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x64]],
    ['Modifier', seq(0xE0, 8)],
    ['Medien', [0xA8, 0xA9, 0xAA, 0xAB, 0xAC, 0xAE]],
    ['Ebenen', [...seq(r.mo, 4), ...seq(r.tg, 4)]],
    ['Makros', seq(r.macro, 16)],
    ['Sonstiges', [0x01, 0x00]],
  ];
}

// Breiten (in Tasten-Einheiten) für eine 60-%-Matrix mit 5 × 14.
export const UNITS_60 = [
  [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2],
  [1.5, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1.5],
  [1.75, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2.25],
  [2.25, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2.75],
  [1.25, 1.25, 1.25, 6.25, 1.25, 1.25, 1.25, 1.25],
];

/** Text-Makro <-> Schritte. Syntax: Text, {ENTER} tippen, {+SHIFT} drücken, {-SHIFT} loslassen, {100} Pause in ms. */
const NAME_TO_CODE = Object.fromEntries(Object.entries(BASIC).filter(([, v]) => v).map(([k, v]) => [v.toUpperCase(), Number(k)]));
Object.assign(NAME_TO_CODE, { ENTER: 0x28, ESC: 0x29, TAB: 0x2B, SPACE: 0x2C, BACKSPACE: 0x2A, DEL: 0x4C, CTRL: 0xE0, SHIFT: 0xE1, ALT: 0xE2, WIN: 0xE3 });

export function macroToText(steps) {
  return steps.map((st) => {
    if (st.t === 'text') return st.v;
    if (st.t === 'delay') return `{${st.v}}`;
    const n = (BASIC[st.v] || '0x' + st.v.toString(16)).toUpperCase();
    return st.t === 'down' ? `{+${n}}` : st.t === 'up' ? `{-${n}}` : `{${n}}`;
  }).join('');
}

export function textToMacro(text) {
  const steps = [];
  const re = /\{([^}]*)\}|([^{]+)/g;
  let m;
  while ((m = re.exec(text))) {
    if (m[2]) { steps.push({ t: 'text', v: m[2] }); continue; }
    const tok = m[1].trim().toUpperCase();
    if (/^\d+$/.test(tok)) { steps.push({ t: 'delay', v: Number(tok) }); continue; }
    const kind = tok[0] === '+' ? 'down' : tok[0] === '-' ? 'up' : 'tap';
    const name = kind === 'tap' ? tok : tok.slice(1);
    const code = name.startsWith('0X') ? parseInt(name, 16) : NAME_TO_CODE[name];
    if (code === undefined) throw new Error(`Unbekannte Taste: {${m[1]}}`);
    steps.push({ t: kind, v: code });
  }
  return steps;
}
