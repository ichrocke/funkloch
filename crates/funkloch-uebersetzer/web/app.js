// Funkloch Übersetzer – Oberfläche. Lädt nichts aus dem Internet; alle Adressen
// sind relativ (<base href>). Die Übersetzung wird nur als Text (textContent)
// angezeigt, nie als HTML. Nichts wird gespeichert; gemerkt werden nur die
// gewählten Sprachen (localStorage).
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
  pruefeEingabe();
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
  if (T._debug && q.get('los')) uebersetzen();
  else quelle.focus();
}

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
