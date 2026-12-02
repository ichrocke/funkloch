// Funkloch Übersetzer – Oberfläche. Lädt nichts aus dem Internet; alle Adressen
// sind relativ (<base href>). Die Übersetzung wird nur als Text (textContent)
// angezeigt, nie als HTML. Nichts wird gespeichert; gemerkt werden nur die
// gewählten Sprachen (localStorage). Diktieren/Vorlesen: Ton-Bausteine aus
// static/ton.js (FunklochTon, mit Funkloch Sprache geteilt).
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
const zahl = (n) => n.toLocaleString('de-DE');

const q = new URLSearchParams(location.search);
if (T._debug && (q.get('schema') === 'hell' || q.get('schema') === 'dunkel')) {
  document.documentElement.dataset.schema = q.get('schema');
}

const merken = {
  get(k) { try { return localStorage.getItem('funkloch-uebersetzer-' + k); } catch (_) { return null; } },
  set(k, v) { try { localStorage.setItem('funkloch-uebersetzer-' + k, v); } catch (_) { /* egal */ } },
};

const D = T._sprachen;
const MAX = D.max_zeichen;
const namen = new Map(D.sprachen.map((s) => [s.code, s.name]));
const paare = new Map(D.paare.map((p) => [p.von + '>' + p.nach, p]));
const quelle = $('quelle');
const ziel = $('ziel');
const senden = $('senden');
const abbrechen = $('abbrechen');
const kopieren = $('kopieren');
const zustand = $('zustand');
const vonWahl = $('von');
const nachWahl = $('nach');

let laufend = null; // {controller, auftrag, abgebrochen}
let ergebnis = '';

ziel.dataset.leer = T['ue-ziel-leer'];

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
    d.append(el('summary', null, T['fehler-details']), el('pre', null, detail));
    inhalt.push(d);
  }
  zeigeZustand(inhalt, true);
}

// ---------------------------------------------------------------------------
// Sprachen: nur, was mit den installierten Paketen geht

function option(code) {
  const o = el('option', null, namen.get(code) || code);
  o.value = code;
  return o;
}

function fuelleNach(wunsch) {
  const von = vonWahl.value;
  const ziele = D.sprachen.map((s) => s.code).filter((c) => paare.has(von + '>' + c));
  nachWahl.replaceChildren(...ziele.map(option));
  if (ziele.includes(wunsch)) nachWahl.value = wunsch;
  else if (ziele.includes(von === 'de' ? 'en' : 'de')) nachWahl.value = von === 'de' ? 'en' : 'de';
}

function paar() { return paare.get(vonWahl.value + '>' + nachWahl.value); }

function pruefeSprachen() {
  const p = paar();
  $('pivot').hidden = !(p && p.ueber);
  $('tausch').disabled = !!laufend || !paare.has(nachWahl.value + '>' + vonWahl.value);
  ziel.lang = nachWahl.value;
  quelle.lang = vonWahl.value;
  merken.set('von', vonWahl.value);
  merken.set('nach', nachWahl.value);
  if (vorleseLauf) { vorleser.stopp(); vorleseEnde(); }
  pruefeEingabe();
  tonZustand();
}

function tauschen() {
  if (laufend) return;
  const von = vonWahl.value;
  const nach = nachWahl.value;
  if (!paare.has(nach + '>' + von)) return;
  vonWahl.value = nach;
  fuelleNach(von);
  if (ergebnis) {
    quelle.value = ergebnis;
    setzeErgebnis('');
    $('zeile').textContent = '';
  }
  pruefeSprachen();
}

// ---------------------------------------------------------------------------
// Eingabe

function pruefeEingabe() {
  const n = [...quelle.value].length;
  const zuLang = n > MAX;
  const z = $('zaehler');
  z.textContent = n ? tx('ue-zaehler', { n: zahl(n), max: zahl(MAX) }) : '';
  z.classList.toggle('zaehler-zu-lang', zuLang);
  senden.disabled = !quelle.value.trim() || zuLang || !paar();
  if (zuLang) {
    zeigeZustand([el('p', null, tx('ue-zu-lang', { max: zahl(MAX) }))], true);
    zustand.dataset.art = 'zu-lang';
  } else if (!laufend && zustand.dataset.art === 'zu-lang') {
    zeigeZustand(null);
    zustand.dataset.art = '';
  }
}

function setzeErgebnis(text) {
  ergebnis = text;
  ziel.textContent = text;
  kopieren.disabled = !text;
  if (vorleseLauf) { vorleser.stopp(); vorleseEnde(); }
  tonZustand();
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
// Übersetzen

function post(pfad, daten, signal) {
  return fetch(pfad, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', 'X-Funkloch-Uebersetzer': '1' },
    body: JSON.stringify(daten),
    signal,
  });
}

function setzeLaufend(an) {
  senden.hidden = an;
  abbrechen.hidden = !an;
  vonWahl.disabled = nachWahl.disabled = an;
  quelle.readOnly = an;
  pruefeSprachen();
}

function neueKennung() {
  const b = new Uint8Array(8);
  crypto.getRandomValues(b);
  return [...b].map((x) => x.toString(16).padStart(2, '0')).join('');
}

async function uebersetzen() {
  const text = quelle.value;
  if (!text.trim() || laufend || senden.disabled) return;
  zeigeZustand(null);
  setzeErgebnis('');
  laufend = { controller: new AbortController(), auftrag: neueKennung(), abgebrochen: false };
  setzeLaufend(true);
  $('zeile').textContent = [...text].length > 1500 ? T['ue-arbeitet-teile'] : T['ue-arbeitet'];
  try {
    const r = await post('api/uebersetzen', {
      von: vonWahl.value, nach: nachWahl.value, text, auftrag: laufend.auftrag,
    }, laufend.controller.signal);
    let j = null;
    try { j = await r.json(); } catch (_) { /* kein JSON */ }
    if (!r.ok || !j) {
      $('zeile').textContent = '';
      zeigeFehler((j && j.fehler) || T['fehler-anfrage'], j && j.detail);
      return;
    }
    setzeErgebnis(j.text);
    if (j.abgebrochen) $('zeile').textContent = T['ue-abgebrochen'];
    else $('zeile').textContent = tx('ue-fertig-zeit', { sekunden: (j.ms / 1000).toLocaleString('de-DE', { maximumFractionDigits: 1 }) });
  } catch (e) {
    if (laufend.abgebrochen) $('zeile').textContent = T['ue-abgebrochen'];
    else { $('zeile').textContent = ''; zeigeFehler(T['fehler-netz'], String(e)); }
  } finally {
    laufend = null;
    setzeLaufend(false);
  }
}

function stopp() {
  if (!laufend) return;
  laufend.abgebrochen = true;
  // Erst dem Server sagen, dass er aufhören soll (er schickt dann das bisher
  // Übersetzte); die eigene Anfrage nur abbrechen, wenn er nicht antwortet.
  const l = laufend;
  post('api/abbrechen', { auftrag: l.auftrag }).catch(() => {});
  setTimeout(() => { if (laufend === l) l.controller.abort(); }, 3000);
}

function start() {
  if (!D.paare.length) {
    $('leer').hidden = false;
    if (D.unbrauchbar.length) {
      $('unbrauchbar').hidden = false;
      $('unbrauchbar-liste').replaceChildren(...D.unbrauchbar.map((u) => el('li', null, u.datei + ' – ' + u.grund)));
    }
    return;
  }
  $('arbeit').hidden = false;
  const vonCodes = D.sprachen.map((s) => s.code).filter((c) => D.paare.some((p) => p.von === c));
  vonWahl.replaceChildren(...vonCodes.map(option));
  const gemerktVon = merken.get('von');
  vonWahl.value = vonCodes.includes(gemerktVon) ? gemerktVon : (vonCodes.includes('de') ? 'de' : vonCodes[0]);
  fuelleNach(merken.get('nach'));
  // Nur in Debug-Builds (Bildschirmfotos): ?von=…&nach=…&quelle=…[&los=1]
  if (T._debug) {
    if (q.get('von') && vonCodes.includes(q.get('von'))) { vonWahl.value = q.get('von'); fuelleNach(q.get('nach')); }
    if (q.get('quelle')) quelle.value = q.get('quelle');
  }
  pruefeSprachen();
  ladeSprache();
  if (T._debug && q.get('los')) uebersetzen();
  else quelle.focus();
}

// ---------------------------------------------------------------------------
// Diktieren und Vorlesen über Funkloch Sprache. Der Browser spricht nur mit dem
// Übersetzer (api/sprache/…); der reicht an Funkloch Sprache weiter. Ohne
// Funkloch Sprache sind die Knöpfe ausgegraut, und ein Hinweis sagt, warum.

const Ton = window.FunklochTon;
const diktieren = $('diktieren');
const vorlesen = $('vorlesen');
const diktatStatus = $('diktat-status');
const vorleseStatus = $('vorlese-status');
const uhr = $('uhr');
let SP = null; // Antwort von api/sprache/faehigkeiten
let aufnahme = null; // laufende Mikrofon-Aufnahme
let diktatLaeuft = false; // Umwandeln/Hochladen/Erkennen
let vorleseLauf = 0; // Nummer des laufenden Vorlesens (0 = keins)
let gespraech = false; // Gesprächsmodus an?
let autoVorlesen = false; // nach dem nächsten Diktat die Übersetzung vorlesen
let gespraechSeite = null; // 'a' oder 'b' während einer Gesprächs-Aufnahme
let seiten = null; // feste Sprachen der beiden Gesprächsseiten {a, b}
const vorleser = Ton.vorleser();

function hinweis(id, text, warn) {
  const h = $(id);
  h.textContent = text || '';
  h.hidden = !text;
  h.classList.toggle('warn', !!warn);
}

async function ladeSprache() {
  try {
    const r = await fetch('api/sprache/faehigkeiten', { cache: 'no-store' });
    SP = r.ok ? await r.json() : { verbunden: false, grund: 'weg' };
  } catch (_) {
    SP = { verbunden: false, grund: 'weg' };
  }
  tonZustand();
}

// Kann in der Sprache diktiert werden? → null oder Grund (Text)
function diktatGrund(code = vonWahl.value) {
  const se = SP.faehigkeiten.spracheingabe;
  if (!se.programm) return T['ue-diktat-programm-fehlt'];
  if (!se.bereit) return T['ue-diktat-kein-modell'];
  if (!se.sprachen.some((s) => s.code === code)) return tx('ue-diktat-sprache', { sprache: namen.get(code) || code });
  return null;
}

// Vorlesen in der Sprache (Standard: Zielsprache)? → {grund, warn, stimme}
function vorleseZustand(code = nachWahl.value) {
  const v = SP.faehigkeiten.vorlesen;
  const name = namen.get(code) || code;
  if (!v.eingebaut) return { grund: T['ue-vorlesen-nicht-eingebaut'] };
  const s = v.sprachen.find((x) => x.code === code);
  if (!s) return { grund: tx('ue-vorlesen-gibt-keine', { sprache: name }) };
  if (s.status === 'nicht-verfuegbar') return { grund: s.grund || tx('ue-vorlesen-gibt-keine', { sprache: name }) };
  if (s.status !== 'bereit' || !s.stimmen.length) return { grund: tx('ue-vorlesen-keine-stimme', { sprache: name }) };
  const stimme = s.stimmen[0];
  if (stimme.braucht_espeak && !v.espeak) return { grund: T['ue-vorlesen-espeak'] };
  // Qualitätshinweis der Stimme (z. B. Arabisch „Beta“) übernehmen.
  return { grund: null, warn: stimme.hinweis || '', stimme: stimme.stimme };
}

function tonZustand() {
  if (!SP || !D.paare.length) return;
  $('diktat-leiste').hidden = false;
  $('vorlese-leiste').hidden = false;
  if (!SP.verbunden) {
    const text = (SP.grund === 'fehlt' ? T['ue-sprache-fehlt'] : T['ue-sprache-weg']) + (SP.fern ? ' ' + T['ue-sprache-fern'] : '');
    hinweis('sprache-hinweis', text);
    hinweis('diktat-hinweis', '');
    hinweis('vorlese-hinweis', '');
    diktieren.disabled = vorlesen.disabled = true;
    diktieren.title = vorlesen.title = text;
    $('gespraech-an').hidden = true;
    $('gespraech').hidden = true;
    return;
  }
  hinweis('sprache-hinweis', '');
  gespraechZustand();
  const dg = diktatGrund();
  diktieren.disabled = !!gespraechSeite || (!aufnahme && (!!dg || !!laufend || diktatLaeuft));
  diktieren.title = dg || (Ton.mikrofon() ? '' : T['ue-diktat-datei']);
  hinweis('diktat-hinweis', dg);
  const vz = vorleseZustand();
  vorlesen.disabled = !vorleseLauf && (!!vz.grund || !ergebnis || !!laufend);
  vorlesen.title = vz.grund || '';
  hinweis('vorlese-hinweis', vz.grund || vz.warn, !vz.grund && !!vz.warn);
}

// ---- Gesprächsmodus: Seite a spricht die beim Einschalten gewählte Quellsprache, Seite b die Zielsprache.
// Tippen → Aufnahme → noch einmal tippen → erkennen, übersetzen, vorlesen. Spricht
// die andere Seite, werden die Sprachen vorher getauscht.

// Geht ein Gespräch, in dem `sprechen` gesprochen und `hoeren` vorgelesen wird?
function seiteGrund(sprechen, hoeren) {
  if (!paare.has(sprechen + '>' + hoeren)) return tx('ue-gespraech-kein-paar', { von: namen.get(sprechen) || sprechen, nach: namen.get(hoeren) || hoeren });
  return diktatGrund(sprechen) || vorleseZustand(hoeren).grund;
}

function gespraechZustand() {
  const von = vonWahl.value;
  const nach = nachWahl.value;
  // Die Seiten behalten ihre Sprache, auch wenn beim Sprechen getauscht wird.
  if (!seiten || !((seiten.a === von && seiten.b === nach) || (seiten.a === nach && seiten.b === von))) seiten = { a: von, b: nach };
  const { a, b } = seiten;
  const ga = seiteGrund(a, b);
  const gb = seiteGrund(b, a);
  // Der Modus lohnt nur, wenn wenigstens eine Seite geht.
  $('gespraech-an').hidden = !!(ga && gb);
  if (ga && gb && gespraech) gespraechUmschalten(false);
  $('gespraech').hidden = !gespraech;
  for (const [seite, code, grund] of [['a', a, ga], ['b', b, gb]]) {
    const k = $('seite-' + seite);
    const nimmtAuf = gespraechSeite === seite && !!aufnahme;
    k.disabled = !nimmtAuf && (!!grund || !!gespraechSeite || !!laufend || diktatLaeuft || !!aufnahme);
    k.title = grund || '';
    k.classList.toggle('laeuft', nimmtAuf);
    $('seite-' + seite + '-text').textContent = nimmtAuf ? T['ue-diktat-stopp'] : tx('ue-gespraech-sprechen', { sprache: namen.get(code) || code });
  }
}

function gespraechUmschalten(an) {
  gespraech = an;
  $('gespraech-an').setAttribute('aria-pressed', String(an));
  $('gespraech').hidden = !an;
}

async function gespraechSprechen(seite) {
  if (gespraechSeite) { if (aufnahme) aufnahme.stop(); return; }
  if (vorleseLauf) { vorleser.stopp(); vorleseEnde(); }
  // Spricht die Seite gerade nicht die Quellsprache: erst die Sprachen tauschen.
  const sprechen = seiten[seite];
  const hoeren = seiten[seite === 'a' ? 'b' : 'a'];
  if (vonWahl.value !== sprechen) {
    vonWahl.value = sprechen;
    fuelleNach(hoeren);
    pruefeSprachen();
  }
  quelle.value = '';
  setzeErgebnis('');
  $('zeile').textContent = '';
  pruefeEingabe();
  autoVorlesen = true;
  gespraechSeite = seite;
  await diktatStarten();
  if (!aufnahme) gespraechSeite = null; // keine Aufnahme (Datei-Auswahl oder Fehler)
  tonZustand();
}

// ---- Diktieren

async function diktatStarten() {
  if (aufnahme) { aufnahme.stop(); return; }
  if (diktieren.disabled || diktatLaeuft) return;
  zeigeZustand(null);
  if (!Ton.mikrofon()) { $('diktat-datei').click(); return; }
  diktieren.disabled = true;
  const se = SP.faehigkeiten.spracheingabe;
  const rec = await Ton.aufnehmen({
    maxSekunden: se.max_sekunden,
    tick: (s) => { uhr.textContent = Math.floor(s / 60) + ':' + String(s % 60).padStart(2, '0'); },
    fehler: (k, meldung) => zeigeFehler(k === 'verweigert' ? T['ue-mikro-verweigert'] : T['ue-mikro-fehlt'], meldung),
    fertig: (blob) => {
      aufnahme = null;
      gespraechSeite = null;
      diktieren.classList.remove('laeuft');
      $('diktieren-text').textContent = T['ue-diktieren'];
      uhr.hidden = true;
      diktatStatus.textContent = '';
      if (blob.size) diktat(blob);
      else tonZustand();
    },
  });
  diktieren.disabled = false;
  if (!rec) { gespraechSeite = null; autoVorlesen = false; tonZustand(); return; }
  aufnahme = rec;
  uhr.hidden = false;
  if (!gespraechSeite) {
    diktieren.classList.add('laeuft');
    $('diktieren-text').textContent = T['ue-diktat-stopp'];
  }
  tonZustand();
  diktatStatus.textContent = T['ue-nimmt-auf'];
}

async function diktat(blob) {
  const se = SP.faehigkeiten.spracheingabe;
  diktatLaeuft = true;
  tonZustand();
  quelle.readOnly = true;
  diktatStatus.textContent = T['ue-stt-umwandeln'];
  let erkannt = null;
  try {
    const v = await Ton.vorbereiten(blob, se.max_sekunden);
    if (v.zuLang) { zeigeFehler(tx('fehler-audio-lang', { min: Math.round(se.max_sekunden / 60) })); return; }
    if (v.body.size > se.max_mb * 1024 * 1024) { zeigeFehler(tx('fehler-audio-gross', { max: se.max_mb })); return; }
    diktatStatus.textContent = T['ue-stt-hochladen'];
    const r = await fetch('api/sprache/stt?' + new URLSearchParams({ sprache: vonWahl.value }), {
      method: 'POST',
      headers: { 'Content-Type': v.typ, 'X-Funkloch-Uebersetzer': '1' },
      body: v.body,
    });
    if (!r.ok) {
      let j = null;
      try { j = await r.json(); } catch (_) { /* kein JSON */ }
      zeigeFehler((j && j.fehler) || T['fehler-anfrage'], (j && j.detail) || 'HTTP ' + r.status);
      return;
    }
    let fertig = false;
    await Ton.ndjson(r, (e) => {
      if (e.art === 'status') diktatStatus.textContent = T['ue-stt-' + e.status] || '';
      else if (e.art === 'fehler') { fertig = true; zeigeFehler(e.text || T['fehler-anfrage'], e.detail); }
      else if (e.art === 'ergebnis') { fertig = true; erkannt = e; }
    });
    if (!fertig) zeigeFehler(T['fehler-sprache-antwort']);
  } catch (e) {
    zeigeFehler(T['fehler-netz'], String(e));
  } finally {
    diktatLaeuft = false;
    quelle.readOnly = false;
    diktatStatus.textContent = '';
    tonZustand();
  }
  const vorlesenDanach = autoVorlesen;
  autoVorlesen = false;
  if (!erkannt) return;
  if (erkannt.stille || !erkannt.text.trim()) { zeigeZustand([el('p', null, T['ue-stille'])], true); return; }
  const text = erkannt.text.trim();
  quelle.value = quelle.value.trim() ? quelle.value.replace(/\s+$/, '') + '\n' + text : text;
  pruefeEingabe();
  diktatStatus.textContent = tx('ue-erkannt', {
    sekunden: erkannt.sekunden.toLocaleString('de-DE', { maximumFractionDigits: 1 }),
    dauer: (erkannt.ms / 1000).toLocaleString('de-DE', { maximumFractionDigits: 1 }),
  });
  await uebersetzen();
  if (vorlesenDanach && ergebnis) vorlesenStarten(ergebnis);
}

// ---- Vorlesen

function vorleseEnde() {
  vorleseLauf = 0;
  vorlesen.classList.remove('laeuft');
  $('vorlesen-text').textContent = T['ue-vorlesen'];
  vorleseStatus.textContent = '';
  tonZustand();
}

async function holeTon(text, sprache, stimme) {
  const r = await post('api/sprache/tts', { text, sprache, stimme });
  if (!r.ok) {
    let j = null;
    try { j = await r.json(); } catch (_) { /* kein JSON */ }
    throw { text: (j && j.fehler) || T['fehler-anfrage'], detail: (j && j.detail) || 'HTTP ' + r.status };
  }
  return r.blob();
}

// Liest `text` in der Zielsprache vor; endet nach dem letzten Stück oder bei Stopp.
async function vorlesenStarten(text) {
  if (vorleseLauf) { vorleser.stopp(); vorleseEnde(); return; }
  const vz = vorleseZustand();
  if (vz.grund || !text.trim()) return;
  const teile = Ton.stuecke(text);
  if (!teile.length) return;
  zeigeZustand(null);
  const mein = vorleseLauf = Date.now();
  vorlesen.classList.add('laeuft');
  $('vorlesen-text').textContent = T['ue-vorlesen-stopp'];
  vorlesen.disabled = false;
  vorleseStatus.textContent = T['ue-bereitet-vor'];
  const sprache = nachWahl.value;
  try {
    await vorleser.lesen(teile, (x) => holeTon(x, sprache, vz.stimme), (i, n) => {
      if (vorleseLauf === mein) vorleseStatus.textContent = n > 1 ? tx('ue-liest-teil', { i: i + 1, n }) : T['ue-liest'];
    });
  } catch (e) {
    if (vorleseLauf === mein) zeigeFehler(e.kennung === 'abspielen' ? T['fehler-abspielen'] : (e.text || T['fehler-netz']), e.detail || (e.message ? String(e.message) : ''));
  } finally {
    if (vorleseLauf === mein) vorleseEnde();
  }
}

diktieren.addEventListener('click', () => { autoVorlesen = false; diktatStarten(); });
$('gespraech-an').addEventListener('click', () => { gespraechUmschalten(!gespraech); tonZustand(); });
$('seite-a').addEventListener('click', () => gespraechSprechen('a'));
$('seite-b').addEventListener('click', () => gespraechSprechen('b'));
$('diktat-datei').addEventListener('change', (e) => {
  const f = e.target.files && e.target.files[0];
  e.target.value = '';
  if (f) diktat(f);
});
vorlesen.addEventListener('click', () => vorlesenStarten(ergebnis));

senden.addEventListener('click', uebersetzen);
abbrechen.addEventListener('click', stopp);
quelle.addEventListener('input', pruefeEingabe);
quelle.addEventListener('keydown', (e) => {
  if (e.key === 'Enter' && (e.ctrlKey || e.metaKey) && !e.isComposing) { e.preventDefault(); uebersetzen(); }
  if (e.key === 'Escape' && laufend) { e.preventDefault(); stopp(); }
});
vonWahl.addEventListener('change', () => { fuelleNach(nachWahl.value); pruefeSprachen(); });
nachWahl.addEventListener('change', pruefeSprachen);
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
  kopieren.textContent = T['ue-kopiert'];
  setTimeout(() => { kopieren.textContent = T['ue-kopieren']; }, 1500);
});
start();
