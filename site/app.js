// Download-Seite: Version, Größe und Änderungen kommen live aus den GitHub-Releases.
// Gibt es noch kein Release oder ist GitHub nicht erreichbar, bleiben die Links auf /releases/latest.
const REPO = 'Molulrr/mos-hub';
const $ = (sel) => document.querySelectorAll(sel);

const esc = (s) => s.replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
const inline = (s) => esc(s).replace(/\*\*(.+?)\*\*/g, '<b>$1</b>').replace(/`(.+?)`/g, '<code>$1</code>');
const mb = (bytes) => `${(bytes / 1048576).toLocaleString('de-DE', { maximumFractionDigits: 1 })} MB`;
const date = (iso) => new Date(iso).toLocaleDateString('de-DE', { day: 'numeric', month: 'long', year: 'numeric' });

function ago(iso) {
  const days = Math.round((Date.now() - new Date(iso)) / 86400000);
  if (days < 1) return 'heute';
  if (days === 1) return 'gestern';
  return new Intl.RelativeTimeFormat('de', { numeric: 'auto' }).format(-days, 'day');
}

/** Release-Text (Markdown light): Listen und Absätze, Überschriften fallen weg. */
function notes(md) {
  const out = [];
  let list = [];
  const flush = () => { if (list.length) out.push(`<ul>${list.join('')}</ul>`); list = []; };
  for (const raw of (md || '').split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith('#')) { flush(); continue; }
    const li = line.match(/^[-*]\s+(.*)$/);
    if (li) list.push(`<li>${inline(li[1])}</li>`);
    else { flush(); out.push(`<p>${inline(line)}</p>`); }
  }
  flush();
  return out.join('') || '<p class="muted">Keine Notizen.</p>';
}

async function loadReleases() {
  const box = $('.js-releases')[0];
  try {
    const r = await fetch(`https://api.github.com/repos/${REPO}/releases?per_page=6`, { headers: { Accept: 'application/vnd.github+json' } });
    if (!r.ok) throw new Error(String(r.status));
    const list = (await r.json()).filter((x) => !x.draft && !x.prerelease);
    if (!list.length) throw new Error('leer');

    const latest = list[0];
    const setup = latest.assets.find((a) => /-setup\.exe$/i.test(a.name));
    const version = latest.tag_name.replace(/^v/, '');
    if (setup) {
      $('.js-download').forEach((a) => { a.href = setup.browser_download_url; });
      $('.js-file').forEach((c) => { c.textContent = setup.name; });
    }
    $('.js-dl-label')[0].textContent = `Herunterladen · v${version}`;
    $('.js-meta')[0].textContent = [setup && mb(setup.size), 'x64', `aktualisiert ${ago(latest.published_at)}`].filter(Boolean).join('  ·  ');

    box.innerHTML = list.map((rel, i) => `
      <article class="release">
        <div>
          <div class="v">${esc(rel.tag_name)}</div>
          <div class="d">${date(rel.published_at)}</div>
          ${i === 0 ? '<span class="latest">Aktuelle Version</span>' : ''}
        </div>
        <div>${notes(rel.body)}</div>
      </article>`).join('');
  } catch {
    $('.js-meta')[0].textContent = 'x64  ·  Version und Größe stehen auf GitHub';
    box.innerHTML = `<p class="muted">Die Liste kommt direkt von GitHub und lädt gerade nicht. <a href="https://github.com/${REPO}/releases" style="color:var(--accent)">Releases auf GitHub öffnen</a></p>`;
  }
}

/** Bühne: ein Gerät nach dem anderen, Tabs schalten um. */
function stage() {
  const order = ['headset', 'mouse', 'keyboard'];
  let current = 'headset';
  let timer;
  const show = (dev) => {
    current = dev;
    $('.product').forEach((p) => p.classList.toggle('is-active', p.dataset.dev === dev));
    $('.tabs button').forEach((b) => b.setAttribute('aria-selected', String(b.dataset.dev === dev)));
    $('.panel').forEach((p) => { p.hidden = p.dataset.dev !== dev; });
  };
  const auto = () => { clearInterval(timer); timer = setInterval(() => show(order[(order.indexOf(current) + 1) % order.length]), 5000); };
  $('.tabs button').forEach((b) => b.addEventListener('click', () => { show(b.dataset.dev); clearInterval(timer); }));
  if (!matchMedia('(prefers-reduced-motion: reduce)').matches) auto();
}

const bar = $('.top')[0];
addEventListener('scroll', () => bar.classList.toggle('scrolled', scrollY > 8), { passive: true });

stage();
loadReleases();
