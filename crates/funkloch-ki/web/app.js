// Funkloch KI – Oberfläche. Lädt nichts aus dem Internet: Alle Adressen sind
// relativ zur Seite (<base href> setzt bei Bedarf ein Pfadpräfix davor).
// Text des Sprachmodells wird NIE als HTML eingesetzt: Die einfache
// Formatierung (Absätze, Listen, Code, fett) baut format() mit DOM-Knoten
// und textContent selbst.
'use strict';

const T = JSON.parse(document.getElementById('texte').textContent);
const $ = (id) => document.getElementById(id);
const tx = (key, vars) => {
  let s = T[key] || key;
  for (const [k, v] of Object.entries(vars || {})) s = s.split(`{$${k}}`).join(String(v));
  return s;
};
const el = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
};

const verlauf = $('verlauf');
const spalte = $('spalte');
const leer = $('leer');
const frage = $('frage');
const senden = $('senden');
const abbrechen = $('abbrechen');
const zustand = $('zustand');
const modellWahl = $('modell');
const stilWahl = $('stil');
const grafikWahl = $('grafik');

// Nur in Debug-Builds: ?schema=hell|dunkel erzwingt einen Modus (Bildschirmfotos).
const q = new URLSearchParams(location.search);
if (T._debug && (q.get('schema') === 'hell' || q.get('schema') === 'dunkel')) {
  document.documentElement.dataset.schema = q.get('schema');
}

const merken = {
  get(k) { try { return localStorage.getItem('funkloch-ki-' + k); } catch (_) { return null; } },
  set(k, v) { try { localStorage.setItem('funkloch-ki-' + k, v); } catch (_) { /* egal */ } },
};

let status = null;      // letzte Antwort von api/status
let gespraech = [];     // [{rolle:'du'|'ki', text, modell, el}]
let laufend = null;     // {controller}
let vorgeladen = false;

async function api(pfad, daten) {
  const opt = daten === undefined ? {} : {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', 'X-Funkloch-KI': '1' },
    body: JSON.stringify(daten),
  };
  const r = await fetch(pfad, opt);
  let j = null;
  try { j = await r.json(); } catch (_) { /* kein JSON */ }
  return { ok: r.ok, status: r.status, j };
}

async function holeStatus() {
  const r = await api('api/status');
  status = r.j;
  // Hinweis, wenn die Grafikkarte gescheitert ist und der Prozessor rechnet.
  $('grafik-hinweis').hidden = !(status && status.grafikkarte && status.grafikkarte.rueckfall);
  return status;
}

function modell() { return modellWahl.value; }
function grafik() { return grafikWahl.value; }
function modellName(id) {
  const m = (status && status.modelle || []).find((x) => x.id === id);
  return m ? m.name : id;
}

// ---------------------------------------------------------------------------
// Sichere, einfache Formatierung

function inline(text, ziel) {
  const re = /(\*\*[^*\n]+\*\*|__[^_\n]+__|`[^`\n]+`|\*[^*\s\n][^*\n]*\*)/g;
  let pos = 0;
  for (const m of text.matchAll(re)) {
    if (m.index > pos) ziel.append(text.slice(pos, m.index));
    const t = m[0];
    if (t.startsWith('**') || t.startsWith('__')) ziel.append(el('strong', null, t.slice(2, -2)));
    else if (t.startsWith('`')) ziel.append(el('code', null, t.slice(1, -1)));
    else ziel.append(el('em', null, t.slice(1, -1)));
    pos = m.index + t.length;
  }
  if (pos < text.length) ziel.append(text.slice(pos));
}

function format(text) {
  const frag = document.createDocumentFragment();
  const zeilen = text.replace(/\r\n?/g, '\n').split('\n');
  let absatz = null;
  let liste = null;
  let i = 0;
  const ende = () => { absatz = null; liste = null; };
  while (i < zeilen.length) {
    const z = zeilen[i];
    const zaun = z.match(/^\s*(```|~~~)/);
    if (zaun) {
      ende();
      const code = [];
      i++;
      while (i < zeilen.length && !zeilen[i].trim().startsWith(zaun[1])) code.push(zeilen[i++]);
      i++;
      const pre = el('pre');
      pre.append(el('code', null, code.join('\n')));
      frag.append(pre);
      continue;
    }
    if (!z.trim()) { ende(); i++; continue; }
    if (/^\s*([-*_])\s*\1\s*\1[\s\1]*$/.test(z)) { ende(); frag.append(el('hr')); i++; continue; }
    if (/^\s*\|.*\|\s*$/.test(z)) {
      ende();
      const t = [];
      while (i < zeilen.length && /^\s*\|.*\|\s*$/.test(zeilen[i])) t.push(zeilen[i++].trim());
      frag.append(el('pre', 'tabelle', t.join('\n')));
      continue;
    }
    const titel = z.match(/^\s*#{1,6}\s+(.*)$/);
    if (titel) {
      ende();
      const p = el('p', 'titel');
      const s = el('strong');
      inline(titel[1].replace(/\s*#+\s*$/, ''), s);
      p.append(s);
      frag.append(p);
      i++;
      continue;
    }
    const punkt = z.match(/^(\s*)([-*•+])\s+(.*)$/);
    const nummer = z.match(/^(\s*)(\d{1,3})[.)]\s+(.*)$/);
    if (punkt || nummer) {
      const art = punkt ? 'ul' : 'ol';
      const m = punkt || nummer;
      if (!liste || liste.tagName.toLowerCase() !== art) {
        absatz = null;
        liste = el(art);
        if (nummer && nummer[2] !== '1') liste.start = Number(nummer[2]);
        frag.append(liste);
      }
      const li = el('li', m[1].length >= 2 ? 'tief' : null);
      inline(m[3], li);
      liste.append(li);
      i++;
      continue;
    }
    if (liste && /^\s{2,}\S/.test(z)) {
      // Fortsetzung eines Listenpunkts
      const li = liste.lastElementChild;
      li.append(el('br'));
      inline(z.trim(), li);
      i++;
      continue;
    }
    liste = null;
    if (!absatz) { absatz = el('p'); frag.append(absatz); } else absatz.append(el('br'));
    inline(z, absatz);
    i++;
  }
  return frag;
}

// ---------------------------------------------------------------------------
// Verlauf

function amEnde() {
  return verlauf.scrollHeight - verlauf.scrollTop - verlauf.clientHeight < 80;
}
function nachUnten() { verlauf.scrollTop = verlauf.scrollHeight; }

function beitrag(rolle, text, modellId) {
  leer.hidden = true;
  const unten = amEnde();
  const a = el('article', 'beitrag ' + rolle);
  const wer = el('h2', 'wer', rolle === 'du' ? T['ki-du'] : T['ki-ki']);
  if (rolle === 'ki' && modellId) wer.append(el('span', 'wert', modellName(modellId)));
  const inhalt = el('div', 'inhalt');
  if (rolle === 'du') inhalt.textContent = text;
  a.append(wer, inhalt);
  spalte.append(a);
  const b = { rolle, text, modell: modellId, el: a, inhalt };
  gespraech.push(b);
  if (unten || rolle === 'du') nachUnten();
  return b;
}

function zeigeText(b) {
  const unten = amEnde();
  b.inhalt.replaceChildren(format(b.text));
  if (unten) nachUnten();
}

function statuszeile(b, text, zeit) {
  let s = b.el.querySelector('.status:not(.hinweis)');
  if (!text) { if (s) s.remove(); return; }
  const unten = amEnde();
  if (!s) { s = el('p', 'status'); b.el.append(s); }
  s.replaceChildren(text);
  if (zeit != null) s.append(' ', el('span', 'wert', tx('ki-laedt-zeit', { sekunden: zeit })));
  if (unten) nachUnten();
}

function fehler(b, text, detail) {
  statuszeile(b, null);
  const f = el('div', 'fehlertext');
  f.append(el('p', null, text));
  if (detail) {
    const d = el('details');
    d.append(el('summary', null, T['fehler-details']), el('pre', null, detail));
    f.append(d);
  }
  b.el.append(f);
  b.fehler = true;
  nachUnten();
}

function werkzeug(b) {
  const w = el('div', 'werkzeug');
  const k = el('button', 'verweis', T['ki-kopieren']);
  k.type = 'button';
  k.addEventListener('click', async () => {
    await kopiere(b.text);
    k.textContent = T['ki-kopiert'];
    setTimeout(() => { k.textContent = T['ki-kopieren']; }, 1500);
  });
  w.append(k);
  b.el.append(w);
}

// Artikel, die als Kontext mitgegeben wurden, als Links unter der Antwort.
function quellen(b) {
  if (!b.quellen || !b.quellen.length) return;
  const ul = el('ul', 'quellen');
  ul.append(el('li', null, T['ki-quellen']));
  for (const q of b.quellen) {
    const li = el('li');
    if (/^https?:[/][/]/.test(q.url)) {
      const a = el('a', null, q.titel);
      a.href = q.url;
      a.target = '_blank';
      a.rel = 'noopener noreferrer';
      li.append(a);
    } else {
      li.textContent = q.titel;
    }
    ul.append(li);
  }
  b.el.append(ul);
}

async function kopiere(text) {
  try {
    await navigator.clipboard.writeText(text);
    return;
  } catch (_) { /* z. B. im lokalen Netz ohne HTTPS */ }
  const t = el('textarea');
  t.value = text;
  t.setAttribute('readonly', '');
  t.style.position = 'fixed';
  t.style.opacity = '0';
  document.body.append(t);
  t.select();
  try { document.execCommand('copy'); } catch (_) { /* nichts zu tun */ }
  t.remove();
}

// ---------------------------------------------------------------------------
// Laden, Fragen, Abbrechen

function zeigeZustand(inhalt, warnung) {
  if (!inhalt) { zustand.hidden = true; zustand.replaceChildren(); return; }
  zustand.hidden = false;
  zustand.classList.toggle('warnung', !!warnung);
  zustand.replaceChildren(...inhalt);
}

// Fragt nach, wenn der Arbeitsspeicher knapp ist. Ergebnis: true = laden.
let ramAntwort = null;  // offene Nachfrage (Abbrechen beantwortet sie mit „nein“)
function frageRam(text) {
  return new Promise((ende) => {
    const fertig = (ja) => { ramAntwort = null; ende(ja); };
    ramAntwort = fertig;
    const ja = el('button', 'knopf', T['ram-trotzdem']);
    const nein = el('button', 'knopf haupt', T['ram-lieber-nicht']);
    ja.type = nein.type = 'button';
    const k = el('div', 'knoepfe');
    k.append(nein, ja);
    zeigeZustand([el('p', null, text), k], true);
    nein.focus();
    ja.addEventListener('click', () => { zeigeZustand(null); fertig(true); });
    nein.addEventListener('click', () => { zeigeZustand(null); fertig(false); });
  });
}

// Sorgt dafür, dass das gewählte Modell geladen ist. b = Beitrag für die Anzeige.
async function sicherGeladen(b) {
  const id = modell();
  let s = await holeStatus();
  if (s.zustand.art === 'bereit' && s.zustand.modell === id) return true;
  if (!(s.zustand.art === 'laedt' && s.zustand.modell === id)) {
    let r = await api('api/laden', { modell: id, trotzdem: false, grafikkarte: grafik() });
    if (r.j && r.j.warnung) {
      if (b) statuszeile(b, null);
      if (!(await frageRam(r.j.text))) return false;
      if (b) statuszeile(b, T['ki-laedt'], 0);
      r = await api('api/laden', { modell: id, trotzdem: true, grafikkarte: grafik() });
    }
    if (!r.ok) {
      if (b) fehler(b, (r.j && r.j.fehler) || T['fehler-start']);
      return false;
    }
  }
  for (;;) {
    s = await holeStatus();
    const z = s.zustand;
    if (z.art === 'bereit' && z.modell === id) { if (b) statuszeile(b, null); return true; }
    if (z.art === 'fehler') { if (b) fehler(b, z.text, z.detail); return false; }
    if (laufend && laufend.abgebrochen) return false;
    if (b) {
      const lang = (z.sekunden || 0) >= 8 ? ' ' + T['ki-laedt-lange'] : '';
      statuszeile(b, T['ki-laedt'] + lang, z.sekunden || 0);
    }
    await new Promise((r) => setTimeout(r, 500));
  }
}

function setzeLaufend(an) {
  senden.disabled = an;
  abbrechen.hidden = !an;
  senden.hidden = an;
}

async function fragen() {
  const text = frage.value.trim();
  if (!text || laufend || !modell()) return;
  frage.value = '';
  zeigeZustand(null);
  beitrag('du', text);
  const b = beitrag('ki', '', modell());
  laufend = { controller: new AbortController(), abgebrochen: false };
  setzeLaufend(true);
  try {
    statuszeile(b, T['ki-schreibt']);
    if (!(await sicherGeladen(b))) {
      if (!b.fehler) {
        // Laden abgelehnt: Frage zurück ins Eingabefeld.
        b.el.remove();
        gespraech.pop();
        const du = gespraech.pop();
        du.el.remove();
        frage.value = text;
        if (!gespraech.length) leer.hidden = false;
      }
      return;
    }
    statuszeile(b, T['ki-schreibt']);
    await antworte(b);
  } catch (e) {
    if (!laufend.abgebrochen) fehler(b, T['fehler-netz'], String(e));
  } finally {
    if (laufend.abgebrochen && !b.fehler) {
      statuszeile(b, T['ki-abgebrochen']);
    }
    if (b.text && !b.fehler) werkzeug(b);
    laufend = null;
    setzeLaufend(false);
    frage.focus();
  }
}

async function antworte(b) {
  const nachrichten = gespraech
    .filter((x) => x !== b && x.text && !x.fehler)
    .map((x) => ({ rolle: x.rolle, text: x.text }));
  const r = await fetch('api/chat', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', 'X-Funkloch-KI': '1' },
    body: JSON.stringify({ modell: b.modell, nachrichten, stil: stilWahl.value, wiki: !!(status && status.wiki && $('wiki').checked) }),
    signal: laufend.controller.signal,
  });
  if (!r.ok) {
    let j = null;
    try { j = await r.json(); } catch (_) { /* egal */ }
    fehler(b, (j && j.fehler) || T['fehler-anfrage'], j && j.detail);
    return;
  }
  const leser = r.body.getReader();
  const dec = new TextDecoder();
  let rest = '';
  let geplant = false;
  const malen = () => {
    if (geplant) return;
    geplant = true;
    requestAnimationFrame(() => { geplant = false; zeigeText(b); });
  };
  for (;;) {
    const { value, done } = await leser.read();
    if (done) break;
    rest += dec.decode(value, { stream: true });
    let n;
    while ((n = rest.indexOf('\n')) >= 0) {
      const zeile = rest.slice(0, n);
      rest = rest.slice(n + 1);
      if (!zeile.trim()) continue;
      let e;
      try { e = JSON.parse(zeile); } catch (_) { continue; }
      if (e.art === 'text') {
        if (!b.text) statuszeile(b, null);
        b.text += e.t;
        malen();
      } else if (e.art === 'denkt') {
        statuszeile(b, T['ki-denkt']);
      } else if (e.art === 'hinweis') {
        const h = el('p', 'status hinweis', T[e.schluessel] || e.schluessel);
        b.el.insertBefore(h, b.inhalt);
      } else if (e.art === 'quellen') {
        b.quellen = e.liste;
        quellen(b);
      } else if (e.art === 'ende') {
        zeigeText(b);
        if (e.grund === 'laenge') statuszeile(b, T['ki-gekuerzt']);
        else if (e.grund === 'abgebrochen') statuszeile(b, T['ki-abgebrochen']);
        else statuszeile(b, null);
      } else if (e.art === 'fehler') {
        zeigeText(b);
        fehler(b, e.text, e.detail);
      }
    }
  }
}

function stopp() {
  if (!laufend) return;
  laufend.abgebrochen = true;
  if (ramAntwort) { zeigeZustand(null); ramAntwort(false); }
  laufend.controller.abort();
  api('api/abbrechen', {}).catch(() => {});
}

function neu() {
  stopp();
  gespraech = [];
  spalte.replaceChildren(leer);
  leer.hidden = false;
  zeigeZustand(null);
  frage.focus();
}

function speichern() {
  if (!gespraech.length) return;
  const d = new Date();
  const zwei = (n) => String(n).padStart(2, '0');
  const datum = `${d.getFullYear()}-${zwei(d.getMonth() + 1)}-${zwei(d.getDate())}`;
  const zeilen = [T['ki-datei-kopf'] + ' – ' + datum.split('-').reverse().join('.')];
  const modelle = [...new Set(gespraech.filter((x) => x.modell).map((x) => modellName(x.modell)))];
  if (modelle.length) zeilen.push(tx('ki-datei-modell', { modell: modelle.join(', ') }));
  zeilen.push(T['ki-datei-hinweis'], '');
  for (const x of gespraech) {
    if (!x.text) continue;
    zeilen.push((x.rolle === 'du' ? T['ki-du'] : T['ki-ki']) + ':', x.text);
    if (x.quellen && x.quellen.length) {
      zeilen.push(T['ki-quellen'], ...x.quellen.map((q) => `- ${q.titel} (${q.url})`));
    }
    zeilen.push('');
  }
  const blob = new Blob([zeilen.join('\n')], { type: 'text/plain;charset=utf-8' });
  const a = el('a');
  a.href = URL.createObjectURL(blob);
  a.download = `funkloch-ki-${datum}.txt`;
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
}

// Modell schon laden, während getippt wird (spart Wartezeit bei der ersten Frage).
async function vorladen() {
  if (vorgeladen || laufend || !modell()) return;
  vorgeladen = true;
  const s = await holeStatus();
  const z = s.zustand;
  if ((z.art === 'bereit' || z.art === 'laedt') && z.modell === modell()) return;
  const m = (s.modelle || []).find((x) => x.id === modell());
  if (m && m.passt !== 'ok') return; // Warnung erst beim Senden zeigen
  await api('api/laden', { modell: modell(), trotzdem: false, grafikkarte: grafik() });
}

// Grafikkarte umgestellt: Läuft schon ein Modell, mit der neuen Einstellung
// neu starten (der Server erkennt, ob sich wirklich etwas ändert).
async function grafikGeaendert() {
  merken.set('grafikkarte', grafik());
  if (laufend) return;
  const s = await holeStatus();
  const z = s.zustand;
  if ((z.art === 'bereit' || z.art === 'laedt') && z.modell) {
    await api('api/laden', { modell: z.modell, trotzdem: true, grafikkarte: grafik() });
  }
}

async function start() {
  try {
    await holeStatus();
  } catch (_) {
    zeigeZustand([el('p', null, T['fehler-netz'])], true);
    return;
  }
  const liste = status.modelle || [];
  for (const m of liste) {
    const o = el('option', null, m.name);
    o.value = m.id;
    modellWahl.append(o);
  }
  const gemerkt = merken.get('modell');
  const aktiv = status.zustand && status.zustand.modell;
  if (aktiv && liste.some((m) => m.id === aktiv)) modellWahl.value = aktiv;
  else if (gemerkt && liste.some((m) => m.id === gemerkt)) modellWahl.value = gemerkt;
  $('modell-wahl').hidden = liste.length < 2;
  $('wiki-wahl').hidden = !status.wiki;
  if (status.wiki) $('wiki').checked = merken.get('wiki') !== 'nein';
  const stil = merken.get('stil');
  if (stil && [...stilWahl.options].some((o) => o.value === stil)) stilWahl.value = stil;
  // Grafikkarte: nur beim eigenen llama-server (nicht bei einem fremden Server).
  const g = status.grafikkarte;
  $('grafik-wahl').hidden = !g || !liste.length;
  if (g && g.aus_erzwungen) {
    grafikWahl.value = 'aus';
    grafikWahl.disabled = true;
    grafikWahl.title = T['ki-grafik-erzwungen'];
  } else if (merken.get('grafikkarte') === 'aus') {
    grafikWahl.value = 'aus';
  }
  if (!liste.length) {
    leer.textContent = status.fern
      ? (status.fern_fehler ? status.fern_fehler.text : tx('ki-leer-fern', { adresse: status.fern }))
      : T['ki-leer'];
    frage.disabled = true;
    senden.disabled = true;
    return;
  }
  if (status.fern) leer.textContent = tx('ki-fern', { adresse: status.fern });
  frage.focus();
}

$('form').addEventListener('submit', (e) => { e.preventDefault(); fragen(); });
frage.addEventListener('keydown', (e) => {
  if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); fragen(); }
});
frage.addEventListener('input', () => { vorladen(); });
abbrechen.addEventListener('click', stopp);
$('neu').addEventListener('click', neu);
$('speichern').addEventListener('click', speichern);
modellWahl.addEventListener('change', () => { merken.set('modell', modell()); vorgeladen = false; });
stilWahl.addEventListener('change', () => merken.set('stil', stilWahl.value));
grafikWahl.addEventListener('change', () => { grafikGeaendert(); });
$('wiki').addEventListener('change', () => merken.set('wiki', $('wiki').checked ? 'ja' : 'nein'));
start();
