// Funkloch KI – Seite „Übersetzen“. Lädt nichts aus dem Internet; alle Adressen
// sind relativ (<base href>). Die Übersetzung wird nur als Text (textContent)
// angezeigt, nie als HTML. Nichts wird gespeichert; gemerkt werden nur die
// gewählten Sprachen und das Sprachmodell (localStorage, wie im Chat).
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

const q = new URLSearchParams(location.search);
if (T._debug && (q.get('schema') === 'hell' || q.get('schema') === 'dunkel')) {
  document.documentElement.dataset.schema = q.get('schema');
}

const merken = {
  get(k) { try { return localStorage.getItem('funkloch-ki-' + k); } catch (_) { return null; } },
  set(k, v) { try { localStorage.setItem('funkloch-ki-' + k, v); } catch (_) { /* egal */ } },
};

const MAX = T._max_zeichen;
const sprachen = T._sprachen; // [[kürzel, von der Modellkarte genannt?], …]
const karte = new Map(sprachen);
const quelle = $('quelle');
const ziel = $('ziel');
const senden = $('senden');
const abbrechen = $('abbrechen');
const kopieren = $('kopieren');
const zustand = $('zustand');
const modellWahl = $('modell');
const vonWahl = $('von');
const nachWahl = $('nach');

let status = null;
let laufend = null; // {controller, abgebrochen}
let vorgeladen = false;
let ergebnis = '';

ziel.dataset.leer = T['ue-ziel-leer'];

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
  return status;
}

function grafik() { return merken.get('grafikkarte') === 'aus' ? 'aus' : 'auto'; }
function modell() { return modellWahl.value; }

function zeigeZustand(inhalt, warnung) {
  if (!inhalt) { zustand.hidden = true; zustand.replaceChildren(); return; }
  zustand.hidden = false;
  zustand.classList.toggle('warnung', !!warnung);
  zustand.replaceChildren(...inhalt);
}

function zeigeFehler(text, detail) {
  const inhalt = [el('p', null, text)];
  if (detail) {
    const d = el('details');
    d.append(el('summary', null, T['fehler-details']), el('pre', 'wert', detail));
    inhalt.push(d);
  }
  zeigeZustand(inhalt, true);
}

// ---------------------------------------------------------------------------
// Sprachlisten

function fuelleSprachen(wahl, mitAuto) {
  if (mitAuto) {
    const o = el('option', null, T['ue-auto']);
    o.value = 'auto';
    wahl.append(o);
  }
  for (const [titel, istKarte] of [[T['ue-gruppe-karte'], true], [T['ue-gruppe-weitere'], false]]) {
    const g = el('optgroup');
    g.label = titel;
    for (const [code, k] of sprachen) {
      if (k !== istKarte) continue;
      const o = el('option', null, T['sprache-' + code]);
      o.value = code;
      g.append(o);
    }
    wahl.append(g);
  }
}

function pruefeSprachen() {
  const weitere = [vonWahl.value, nachWahl.value].some((c) => c !== 'auto' && karte.get(c) === false);
  $('sprachhinweis').hidden = !weitere;
}

function speichereSprachen() {
  merken.set('ue-von', vonWahl.value);
  merken.set('ue-nach', nachWahl.value);
  pruefeSprachen();
  pruefeEingabe();
}

function tauschen() {
  if (laufend) return;
  const von = vonWahl.value;
  const nach = nachWahl.value;
  // „Sprache erkennen“ lässt sich nicht als Ziel wählen: Dann bleibt eine Standardsprache.
  vonWahl.value = nach;
  nachWahl.value = von !== 'auto' ? von : (nach === 'de' ? 'en' : 'de');
  if (ergebnis) {
    quelle.value = ergebnis;
    setzeErgebnis('');
  }
  speichereSprachen();
}

// ---------------------------------------------------------------------------
// Eingabe

function pruefeEingabe() {
  const n = [...quelle.value].length;
  const zuLang = n > MAX;
  const z = $('zaehler');
  z.textContent = n ? tx('ue-zaehler', { n: n.toLocaleString('de-DE'), max: MAX.toLocaleString('de-DE') }) : '';
  z.classList.toggle('zaehler-zu-lang', zuLang);
  $('teile-hinweis').hidden = n <= 1500;
  senden.disabled = !quelle.value.trim() || zuLang || vonWahl.value === nachWahl.value || !modell();
  if (zuLang) zeigeZustand([el('p', null, tx('ue-zu-lang', { max: MAX.toLocaleString('de-DE') }))], true);
  else if (!laufend && zustand.dataset.art === 'zu-lang') zeigeZustand(null);
  zustand.dataset.art = zuLang ? 'zu-lang' : '';
}

function setzeErgebnis(text) {
  ergebnis = text;
  ziel.textContent = text;
  kopieren.disabled = !text;
}

async function kopiere(text) {
  try { await navigator.clipboard.writeText(text); return; } catch (_) { /* z. B. ohne HTTPS */ }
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
// Laden des Sprachmodells (wie im Chat)

let ramAntwort = null;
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

function ladeanzeige(sekunden) {
  const lang = sekunden >= 8 ? ' ' + T['ki-laedt-lange'] : '';
  zeigeZustand([el('p', null, T['ki-laedt'] + lang + ' ' + tx('ki-laedt-zeit', { sekunden }))]);
}

async function sicherGeladen() {
  const id = modell();
  let s = await holeStatus();
  if (s.zustand.art === 'bereit' && s.zustand.modell === id) return true;
  if (!(s.zustand.art === 'laedt' && s.zustand.modell === id)) {
    let r = await api('api/laden', { modell: id, trotzdem: false, grafikkarte: grafik() });
    if (r.j && r.j.warnung) {
      if (!(await frageRam(r.j.text))) return false;
      r = await api('api/laden', { modell: id, trotzdem: true, grafikkarte: grafik() });
    }
    if (!r.ok) { zeigeFehler((r.j && r.j.fehler) || T['fehler-start']); return false; }
  }
  for (;;) {
    s = await holeStatus();
    const z = s.zustand;
    if (z.art === 'bereit' && z.modell === id) { zeigeZustand(null); return true; }
    if (z.art === 'fehler') { zeigeFehler(z.text, z.detail); return false; }
    if (laufend && laufend.abgebrochen) return false;
    ladeanzeige(z.sekunden || 0);
    await new Promise((r) => setTimeout(r, 500));
  }
}

// Modell schon laden, während getippt wird.
async function vorladen() {
  if (vorgeladen || laufend || !modell()) return;
  vorgeladen = true;
  const s = await holeStatus();
  const z = s.zustand;
  if ((z.art === 'bereit' || z.art === 'laedt') && z.modell === modell()) return;
  const m = (s.modelle || []).find((x) => x.id === modell());
  if (m && m.passt !== 'ok') return; // Warnung erst beim Übersetzen zeigen
  await api('api/laden', { modell: modell(), trotzdem: false, grafikkarte: grafik() });
}

// ---------------------------------------------------------------------------
// Übersetzen

function setzeLaufend(an) {
  senden.hidden = an;
  abbrechen.hidden = !an;
  for (const e of [vonWahl, nachWahl, modellWahl, $('tausch')]) e.disabled = an;
  quelle.readOnly = an;
}

async function uebersetzen() {
  const text = quelle.value;
  if (!text.trim() || laufend || !modell() || senden.disabled) return;
  zeigeZustand(null);
  setzeErgebnis('');
  laufend = { controller: new AbortController(), abgebrochen: false };
  setzeLaufend(true);
  $('zeile').textContent = '';
  let fehlerGezeigt = false;
  try {
    if (!(await sicherGeladen())) return;
    $('zeile').textContent = T['ue-schreibt'];
    const r = await fetch('api/uebersetzen', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'X-Funkloch-KI': '1' },
      body: JSON.stringify({ modell: modell(), von: vonWahl.value, nach: nachWahl.value, text }),
      signal: laufend.controller.signal,
    });
    if (!r.ok) {
      let j = null;
      try { j = await r.json(); } catch (_) { /* egal */ }
      zeigeFehler((j && j.fehler) || T['fehler-anfrage'], j && j.detail);
      return;
    }
    const leser = r.body.getReader();
    const dec = new TextDecoder();
    let rest = '';
    let geplant = false;
    const malen = () => {
      if (geplant) return;
      geplant = true;
      requestAnimationFrame(() => {
        geplant = false;
        ziel.textContent = ergebnis;
        ziel.scrollTop = ziel.scrollHeight;
      });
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
          ergebnis += e.t;
          malen();
        } else if (e.art === 'ende') {
          if (e.grund === 'laenge') $('zeile').textContent = T['ue-gekuerzt'];
          else if (e.grund === 'abgebrochen') $('zeile').textContent = T['ki-abgebrochen'];
          else $('zeile').textContent = T['ue-fertig'];
        } else if (e.art === 'fehler') {
          fehlerGezeigt = true;
          zeigeFehler(e.text, e.detail);
        }
      }
    }
  } catch (e) {
    if (!laufend.abgebrochen) zeigeFehler(T['fehler-netz'], String(e));
  } finally {
    if (laufend.abgebrochen && !fehlerGezeigt) {
      $('zeile').textContent = T['ki-abgebrochen'];
      zeigeZustand(null);
    }
    ziel.textContent = ergebnis;
    kopieren.disabled = !ergebnis;
    laufend = null;
    setzeLaufend(false);
    pruefeEingabe();
  }
}

function stopp() {
  if (!laufend) return;
  laufend.abgebrochen = true;
  if (ramAntwort) { zeigeZustand(null); ramAntwort(false); }
  laufend.controller.abort();
  api('api/abbrechen', {}).catch(() => {});
}

async function start() {
  fuelleSprachen(vonWahl, true);
  fuelleSprachen(nachWahl, false);
  const gut = (w, v, standard) => { w.value = [...w.options].some((o) => o.value === v) ? v : standard; };
  gut(vonWahl, merken.get('ue-von'), 'de');
  gut(nachWahl, merken.get('ue-nach'), 'en');
  pruefeSprachen();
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
  if (!liste.length) {
    zeigeZustand([el('p', null, status.fern
      ? (status.fern_fehler ? status.fern_fehler.text : tx('ki-leer-fern', { adresse: status.fern }))
      : T['ki-leer'])], true);
    quelle.disabled = true;
  }
  // Nur in Debug-Builds: ?quelle=…&ergebnis=… füllt die Felder (Bildschirmfotos).
  if (T._debug && q.get('quelle')) quelle.value = q.get('quelle');
  if (T._debug && q.get('ergebnis')) { setzeErgebnis(q.get('ergebnis')); $('zeile').textContent = T['ue-fertig']; }
  pruefeEingabe();
  quelle.focus();
}

senden.addEventListener('click', uebersetzen);
abbrechen.addEventListener('click', stopp);
quelle.addEventListener('input', () => { pruefeEingabe(); vorladen(); });
quelle.addEventListener('keydown', (e) => {
  if (e.key === 'Enter' && (e.ctrlKey || e.metaKey) && !e.isComposing) { e.preventDefault(); uebersetzen(); }
});
vonWahl.addEventListener('change', speichereSprachen);
nachWahl.addEventListener('change', speichereSprachen);
$('tausch').addEventListener('click', tauschen);
$('leeren').addEventListener('click', () => {
  if (laufend) return;
  quelle.value = '';
  setzeErgebnis('');
  $('zeile').textContent = '';
  pruefeEingabe();
  quelle.focus();
});
kopieren.addEventListener('click', async () => {
  await kopiere(ergebnis);
  kopieren.textContent = T['ki-kopiert'];
  setTimeout(() => { kopieren.textContent = T['ki-kopieren']; }, 1500);
});
modellWahl.addEventListener('change', () => { merken.set('modell', modell()); vorgeladen = false; });
start();
