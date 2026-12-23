const { invoke } = window.__TAURI__.core;
const $ = id => document.getElementById(id);
let formats = [], file = null, folder = null, timer;
const active = s => ['wacht', 'bijwerken', 'downloaden', 'omzetten'].includes(s);
const labels = { wacht: 'In de wachtrij', bijwerken: 'YouTube-onderdeel bijwerken', downloaden: 'Downloaden',
  omzetten: 'Omzetten', klaar: 'Klaar', geannuleerd: 'Geannuleerd' };

function fail(text) { $('error').textContent = text || ''; $('error').hidden = !text; }
function chosen() { return formats.find(f => f.id === new FormData($('form')).get('format')); }
function showOptions() {
  const f = chosen();
  if (!f) return;
  $('hint').textContent = `${f.id.toUpperCase()}: ${f.hint}`;
  $('heightBox').hidden = f.kind !== 'video' || f.id === 'gif';
  $('bitrateBox').hidden = !f.bitrate;
}
function setFile(path) {
  file = path || null;
  fail();
  $('fileName').textContent = file ? file.split(/[\\/]/).pop() : 'Slepen naar dit venster kan ook.';
  $('unpick').hidden = !file;
  $('url').disabled = !!file;
}
function setFolder(path) {
  folder = path;
  $('folder').textContent = path;
}
function size(b) {
  return b < 1e6 ? `${Math.max(1, Math.round(b / 1e3))} kB` : `${(b / 1e6).toLocaleString('nl', { maximumFractionDigits: 1 })} MB`;
}
function el(tag, props) { return Object.assign(document.createElement(tag), props); }

const rows = new Map();
function row(job) {
  let r = rows.get(job.id);
  if (!r) {
    r = { li: el('li', {}), title: el('div', { className: 'title' }), status: el('div', { className: 'status' }),
      bar: el('progress', { max: 1 }), show: el('button', { type: 'button', className: 'primary', textContent: 'Tonen in map' }),
      del: el('button', { type: 'button' }) };
    const text = el('div', {}), actions = el('div', { className: 'actions' });
    text.append(r.title, r.status);
    actions.append(r.show, r.del);
    r.li.append(text, actions, r.bar);
    r.show.onclick = () => invoke('reveal', { id: job.id }).then(() => fail(), fail);
    r.del.onclick = async () => { await invoke('remove_job', { id: job.id }); refresh(); };
    rows.set(job.id, r);
    $('jobs').prepend(r.li);
  }
  const busy = active(job.state), pct = Math.round(job.progress * 100);
  r.title.textContent = job.title;
  r.status.textContent = job.format.toUpperCase() + ' · ' + (job.error || labels[job.state]
    + (busy && pct ? ` ${pct}%` : '') + (job.size ? ` · ${size(job.size)}` : ''));
  r.status.classList.toggle('bad', !!job.error);
  r.bar.hidden = !busy;
  r.bar.setAttribute('aria-label', `Voortgang van ${job.title}`);
  if (job.progress) r.bar.value = job.progress; else r.bar.removeAttribute('value');
  r.show.hidden = job.state !== 'klaar';
  r.del.textContent = busy ? 'Annuleren' : 'Uit lijst';
}
async function refresh() {
  clearTimeout(timer);
  const jobs = await invoke('list_jobs');
  jobs.forEach(row);
  for (const [id, r] of rows) if (!jobs.some(j => j.id === id)) { r.li.remove(); rows.delete(id); }
  $('queue').hidden = !jobs.length;
  clearTimeout(timer);
  if (jobs.some(j => active(j.state))) timer = setTimeout(refresh, 400);
}

$('pick').onclick = async () => { const path = await invoke('pick_file'); if (path) setFile(path); };
$('unpick').onclick = () => setFile(null);
$('pickFolder').onclick = async () => {
  const path = await invoke('pick_folder');
  if (path) { setFolder(path); localStorage.setItem('folder', path); fail(); }
};
$('form').onchange = showOptions;
$('form').onsubmit = async e => {
  e.preventDefault();
  fail();
  const url = $('url').value.trim();
  if (!file && !url) { fail('Plak een YouTube-link of kies een bestand.'); $('url').focus(); return; }
  try {
    await invoke('start', { url: file ? null : url, file, format: chosen().id, folder,
      height: Number($('height').value), bitrate: Number($('bitrate').value) });
    setFile(null);
    $('url').value = '';
    await refresh();
    $('queue').scrollIntoView({ block: 'nearest' });
  } catch (error) { fail(String(error)); }
};

(async () => {
  const { listen } = window.__TAURI__.event;
  listen('tauri://drag-enter', () => document.body.classList.add('drag'));
  listen('tauri://drag-leave', () => document.body.classList.remove('drag'));
  listen('tauri://drag-drop', e => { document.body.classList.remove('drag'); if (e.payload.paths[0]) setFile(e.payload.paths[0]); });
  setFolder(localStorage.getItem('folder') || await invoke('default_folder'));
  formats = await invoke('list_formats');
  for (const f of formats) {
    const label = el('label', { title: f.hint });
    label.append(el('input', { type: 'radio', name: 'format', value: f.id, checked: f.id === 'mp4' }),
      el('span', { textContent: f.id.toUpperCase() }));
    $(f.kind).append(label);
  }
  showOptions();
  refresh();
})();
