// Funkloch Karte – Oberfläche. Lädt nichts aus dem Internet: Alle Adressen
// sind relativ zur Seite (<base href> setzt bei Bedarf ein Pfadpräfix davor).
import * as maplibregl from './maplibre-gl.mjs';

const T = JSON.parse(document.getElementById('texte').textContent);
const $ = (id) => document.getElementById(id);
const hinweis = $('hinweis');
const ganz = $('ganz');
const position = $('position');

// Absolute Adresse unter dem Pfadpräfix (MapLibre braucht teils absolute URLs).
const abs = (p) => new URL(p, document.baseURI).href;
const komma = (x, n) => x.toFixed(n).replace('.', ',');

function zeige(text, mitKnopf) {
  hinweis.textContent = text || '';
  hinweis.hidden = !text;
  if (text && mitKnopf) {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'knopf klein';
    b.textContent = T['karte-ganze-karte'];
    b.addEventListener('click', zurGanzenKarte);
    hinweis.append(' ', b);
  }
}

function koordinaten(ll, zoom) {
  const lat = `${komma(Math.abs(ll.lat), 4)}° ${ll.lat >= 0 ? T['karte-nord'] : T['karte-sued']}`;
  const lng = `${komma(Math.abs(ll.lng), 4)}° ${ll.lng >= 0 ? T['karte-ost'] : T['karte-west']}`;
  const z = T['karte-zoomstufe'].replace('{$zoom}', komma(zoom, 1));
  return `${lat}  ${lng}  ${z}`;
}

let info = { karten: [], debug: false };
let aktuell = [];   // angezeigte Pakete
let auswahl = 'leer';
let map = null;
let zeiger = null;  // Mausposition, sonst Kartenmitte

const WELT = [-180, -85, 180, 85];

function ausdehnung(pakete) {
  const teil = pakete.filter((p) => !p.welt);
  if (!teil.length) return WELT;
  return teil.reduce((a, p) => [
    Math.min(a[0], p.bounds[0]), Math.min(a[1], p.bounds[1]),
    Math.max(a[2], p.bounds[2]), Math.max(a[3], p.bounds[3]),
  ], [180, 90, -180, -90]);
}

function schneidet(a, b) {
  return a[0] <= b[2] && a[2] >= b[0] && a[1] <= b[3] && a[3] >= b[1];
}

function modus() {
  const q = new URLSearchParams(location.search).get('schema');
  if (info.debug && (q === 'hell' || q === 'dunkel')) {
    document.documentElement.dataset.schema = q;
    return q;
  }
  return matchMedia('(prefers-color-scheme: dark)').matches ? 'dunkel' : 'hell';
}

async function stil() {
  const r = await fetch(`stil/${encodeURIComponent(auswahl)}/${modus()}.json`);
  if (!r.ok) throw new Error(`stil ${r.status}`);
  const s = await r.json();
  // Relative Adressen im Stil absolut machen (Platzhalter in {} unverändert lassen).
  const i = s.glyphs.indexOf('{');
  s.glyphs = abs(s.glyphs.slice(0, i)) + s.glyphs.slice(i);
  for (const src of Object.values(s.sources)) {
    if (typeof src.url === 'string' && src.url.startsWith('pmtiles://')) {
      src.url = 'pmtiles://' + abs(src.url.slice('pmtiles://'.length));
    }
  }
  return s;
}

function zurGanzenKarte() {
  if (!map) return;
  map.fitBounds(ausdehnung(aktuell), { padding: 24, animate: false });
}

function pruefe() {
  if (!map) return;
  if (!info.karten.length) { zeige(T['karte-kein-paket']); return; }
  const b = map.getBounds();
  const sicht = [b.getWest(), b.getSouth(), b.getEast(), b.getNorth()];
  const sichtbar = aktuell.filter((p) => p.welt || schneidet(sicht, p.bounds));
  if (!sichtbar.length) { zeige(T['karte-ausserhalb'], true); return; }
  const maxz = Math.max(...sichtbar.map((p) => p.maxzoom));
  if (map.getZoom() > maxz + 0.5) { zeige(T['karte-zu-nah']); return; }
  zeige('');
}

function zeigePosition() {
  if (!map) return;
  position.textContent = koordinaten(zeiger || map.getCenter(), map.getZoom());
  $('rein').disabled = map.getZoom() >= map.getMaxZoom() - 0.01;
  $('raus').disabled = map.getZoom() <= map.getMinZoom() + 0.01;
}

function waehle(id) {
  auswahl = id;
  aktuell = id === 'alle' ? info.karten : info.karten.filter((p) => p.id === id);
  const maxz = Math.max(0, ...aktuell.map((p) => p.maxzoom));
  if (map) map.setMaxZoom(Math.min(22, maxz + 3));
}

async function wechsle(id) {
  waehle(id);
  const url = new URL(location.href);
  url.searchParams.set('karte', id);
  url.hash = '';
  history.replaceState(null, '', url);
  map.setStyle(await stil());
  zurGanzenKarte();
  pruefe();
}

async function start() {
  info = await (await fetch('api/karten')).json();
  const karten = info.karten;
  const wunsch = new URLSearchParams(location.search).get('karte');
  let id = karten.length > 1 ? 'alle' : karten.length ? karten[0].id : 'leer';
  if (wunsch && (wunsch === 'alle' || karten.some((p) => p.id === wunsch))) id = wunsch;
  waehle(id);

  if (karten.length > 1) {
    const sel = $('paket');
    const opt = (value, text) => {
      const o = document.createElement('option');
      o.value = value; o.textContent = text; sel.append(o);
    };
    opt('alle', T['karte-alle-pakete']);
    for (const p of karten) opt(p.id, p.name);
    sel.value = id;
    sel.addEventListener('change', () => wechsle(sel.value));
    $('wahl').hidden = false;
  }

  const protocol = new pmtiles.Protocol();
  maplibregl.addProtocol('pmtiles', protocol.tile);

  const optionen = {
    container: 'karte',
    style: await stil(),
    attributionControl: false,
    hash: true,
    maxPitch: 0,
    pitchWithRotate: false,
    touchPitch: false,
    dragRotate: false,
    maxZoom: Math.min(22, Math.max(0, ...aktuell.map((p) => p.maxzoom)) + 3),
  };
  if (!/^#\d/.test(location.hash)) {
    const eine = aktuell.length === 1 ? aktuell[0] : null;
    if (eine && eine.welt && eine.center_zoom > 0) {
      optionen.center = eine.center;
      optionen.zoom = eine.center_zoom;
    } else {
      optionen.bounds = ausdehnung(aktuell);
      optionen.fitBoundsOptions = { padding: 24 };
    }
  }
  try {
    map = new maplibregl.Map(optionen);
  } catch (e) {
    console.error(e);
    zeige(T['karte-kein-webgl']);
    return;
  }
  map.touchZoomRotate.disableRotation();
  map.keyboard.disableRotation();
  map.addControl(new maplibregl.ScaleControl({ maxWidth: 120, unit: 'metric' }), 'bottom-left');

  map.on('move', zeigePosition);
  map.on('moveend', pruefe);
  map.on('mousemove', (e) => { zeiger = e.lngLat; zeigePosition(); });
  map.getCanvasContainer().addEventListener('mouseleave', () => { zeiger = null; zeigePosition(); });
  map.on('load', () => { pruefe(); zeigePosition(); });
  map.on('idle', () => { document.body.dataset.bereit = '1'; });
  map.on('error', (e) => console.warn('Karte:', e.error && e.error.message));

  $('rein').addEventListener('click', () => map.zoomIn());
  $('raus').addEventListener('click', () => map.zoomOut());
  ganz.disabled = !karten.length;
  ganz.addEventListener('click', zurGanzenKarte);

  matchMedia('(prefers-color-scheme: dark)').addEventListener('change', async () => {
    map.setStyle(await stil());
  });
  zeigePosition();
}

// ---------------------------------------------------------------------------
// Orts- und Straßensuche: eigene Vorschlagsliste (wie im Wiki) – schließt zuverlässig,
// scrollt, per Tastatur bedienbar, nur Textzeilen.

let zielMarke = null;
let zielTimer = null;

// Kurze, dezente Markierung des Ziels (Ring in Akzentfarbe, verblasst).
function markiere(lon, lat, name) {
  if (!map) return;
  if (zielMarke) zielMarke.remove();
  clearTimeout(zielTimer);
  const el = document.createElement('div');
  el.className = 'ziel';
  el.setAttribute('role', 'img');
  el.setAttribute('aria-label', T['karte-suche-ziel'].replace('{$name}', name || ''));
  const ring = document.createElement('span');
  ring.className = 'ring';
  el.append(ring);
  zielMarke = new maplibregl.Marker({ element: el }).setLngLat([lon, lat]).addTo(map);
  zielTimer = setTimeout(() => {
    el.classList.add('weg');
    zielTimer = setTimeout(() => { if (zielMarke) { zielMarke.remove(); zielMarke = null; } }, 800);
  }, 8000);
}

function enthalten(p, lon, lat) {
  return p.welt || (lon >= p.bounds[0] && lon <= p.bounds[2] && lat >= p.bounds[1] && lat <= p.bounds[3]);
}

// Zum Ort springen. Zeigt die Auswahl ein Paket ohne diesen Ort, wird auf
// „Alle zusammen“ gewechselt. Die Zoomstufe begrenzt schon der Server auf die
// vorhandenen Daten. Straßen: Ausschnitt auf die ganze Straße, Markierung auf
// dem Punkt der Straße. Adressen: Mitte auf dem Haus, Zoomstufe vom Server
// (17, höchstens zwei Stufen über dem Paket; hier zusätzlich `maxZoom`).
async function springe(t) {
  if (!map) return;
  if (auswahl !== 'alle' && info.karten.length > 1 && !aktuell.some((p) => enthalten(p, t.lon, t.lat))) {
    $('paket').value = 'alle';
    await wechsle('alle');
  }
  const ruhig = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const weit = map.getCenter().distanceTo(new maplibregl.LngLat(t.lon, t.lat)) > 2e6;
  let ziel = { center: [t.lon, t.lat], zoom: Math.min(t.zoom, map.getMaxZoom()) };
  if (t.art === 'strasse' && Array.isArray(t.bbox)) {
    const eng = map.getContainer().clientWidth < 500;
    // Höchstens bis zur Zoomstufe des Pakets (`zmax`), sonst nur vergrößert.
    const cam = map.cameraForBounds([[t.bbox[0], t.bbox[1]], [t.bbox[2], t.bbox[3]]],
      { padding: eng ? 32 : 64, maxZoom: Math.min(t.zmax || t.zoom, 17, map.getMaxZoom()) });
    if (cam) ziel = { center: cam.center, zoom: cam.zoom };
  }
  if (ruhig || weit) map.jumpTo(ziel); else map.flyTo({ ...ziel, duration: 1200 });
  markiere(t.lon, t.lat, t.name);
}

function sucheEinrichten() {
  const form = $('suche');
  const input = $('suchfeld');
  const list = $('vorschlaege');
  const meldung = $('suchmeldung');
  const status = $('suchstatus');
  const knopf = $('suchknopf');
  let timer = null;
  let ticket = 0;      // veraltete Antworten verwerfen
  let items = [];
  let active = -1;

  const isOpen = () => !list.hidden;

  function melde(text) {
    meldung.textContent = text || '';
    meldung.hidden = !text;
  }

  function mark(i) {
    const rows = list.children;
    if (active >= 0 && rows[active]) rows[active].setAttribute('aria-selected', 'false');
    active = i;
    if (i >= 0 && rows[i]) {
      rows[i].setAttribute('aria-selected', 'true');
      input.setAttribute('aria-activedescendant', rows[i].id);
      rows[i].scrollIntoView({ block: 'nearest' });
    } else {
      input.removeAttribute('aria-activedescendant');
    }
  }

  function close() {
    ticket++;
    clearTimeout(timer);
    list.hidden = true;
    list.textContent = '';
    items = [];
    active = -1;
    melde('');
    input.setAttribute('aria-expanded', 'false');
    input.removeAttribute('aria-activedescendant');
  }

  // Zeilen: Orte, Straßen (Zusatz „Straße in …“) und Adressen („Adresse in …“)
  // in der Reihenfolge des Servers, Trennlinie beim Wechsel der Art; darunter
  // ggf. dezent „Straßen werden vorbereitet …“.
  function show(hits, strassen) {
    list.textContent = '';
    items = hits;
    active = -1;
    hits.forEach((h, i) => {
      const li = document.createElement('li');
      li.id = `vorschlag-${i}`;
      li.setAttribute('role', 'option');
      li.setAttribute('aria-selected', 'false');
      // Art als Klasse (Orte ohne); Trennlinie, wo die Art wechselt.
      // Adressen: Ausweichtreffer („Nr. 12 nicht gefunden – nächste: 10“)
      // zusätzlich als „ausweich“.
      const klassen = [];
      if (h.art !== 'ort') klassen.push(h.art);
      if (h.art === 'adresse' && h.guete === 'naechste') klassen.push('ausweich');
      if (i > 0 && hits[i - 1].art !== h.art) klassen.push('trenner');
      if (klassen.length) li.className = klassen.join(' ');
      const name = document.createElement('span');
      name.className = 'name';
      name.textContent = h.name;
      const zusatz = document.createElement('span');
      zusatz.className = 'zusatz';
      if (h.kurz) {
        // Schmale Bildschirme: „in Bielefeld-Sieker“ statt „Straße in …“,
        // damit der Ort sichtbar bleibt (umgeschaltet per CSS).
        const voll = document.createElement('span');
        voll.className = 'voll';
        voll.textContent = h.zusatz;
        const kurz = document.createElement('span');
        kurz.className = 'kurz';
        kurz.textContent = h.kurz;
        zusatz.append(voll, kurz);
      } else {
        zusatz.textContent = h.zusatz;
      }
      li.append(name, ' ', zusatz);
      li.title = `${h.name} – ${h.zusatz}`;
      li.addEventListener('mousemove', () => { if (active !== i) mark(i); });
      list.append(li);
    });
    const hinweisText = strassen === 'aufbau' ? T['karte-suche-strassen-vorbereitung']
      : strassen === 'teilweise' ? T['karte-suche-strassen-teilweise'] : '';
    if (hinweisText && hits.length) {
      const li = document.createElement('li');
      li.className = 'hinweiszeile';
      li.setAttribute('role', 'presentation');
      li.textContent = hinweisText;
      list.append(li);
    }
    list.hidden = hits.length === 0;
    list.scrollTop = 0;
    input.setAttribute('aria-expanded', hits.length ? 'true' : 'false');
    const nichts = hinweisText ? `${T['karte-suche-nichts']} ${hinweisText}` : T['karte-suche-nichts'];
    melde(hits.length ? '' : nichts);
    status.textContent = hits.length
      ? T['karte-suche-treffer'].replace('{$anzahl}', hits.length) + (hinweisText ? ` ${hinweisText}` : '')
      : nichts;
  }

  function go(i) {
    const t = items[i];
    if (!t) return;
    close();
    input.value = t.name;
    input.blur();
    if (document.body.classList.contains('suche-offen')) klappe(false);
    springe(t);
    // Eingegebene Koordinate: gleich in allen Schreibweisen zeigen.
    if (t.art === 'koordinate') zeigePunkt(t.lon, t.lat);
  }

  function frage(q, mine) {
    // Kartenmitte: Straßen in der Nähe zuerst.
    const c = map ? map.getCenter() : null;
    const bei = c ? `&bei=${c.lat.toFixed(4)},${c.lng.toFixed(4)}` : '';
    fetch(`api/orte?limit=20&q=${encodeURIComponent(q)}${bei}`)
      .then((r) => (r.ok ? r.json() : { bereit: true, treffer: [] }))
      .then((a) => {
        // Nur anzeigen, wenn das Feld noch aktiv ist und der Text noch stimmt.
        if (mine !== ticket || document.activeElement !== input) return;
        if (!a.bereit) {
          list.hidden = true;
          input.setAttribute('aria-expanded', 'false');
          melde(T['karte-suche-vorbereitung']);
          status.textContent = T['karte-suche-vorbereitung'];
          timer = setTimeout(() => frage(q, mine), 1000);
          return;
        }
        // Auswahl mit Pfeiltasten nicht durch Nachladen verlieren.
        if (active < 0 || !isOpen()) show(a.treffer, a.strassen);
        // Straßen noch im Aufbau: in Ruhe nachfragen, bis sie fertig sind.
        if (a.strassen === 'aufbau') timer = setTimeout(() => frage(q, mine), 3000);
      })
      .catch(() => {});
  }

  input.addEventListener('input', () => {
    clearTimeout(timer);
    const q = input.value.trim();
    if (q.length < 2) { close(); return; }
    const mine = ++ticket;
    timer = setTimeout(() => frage(q, mine), 150);
  });

  input.addEventListener('keydown', (e) => {
    const k = e.key;
    if (k === 'Escape') {
      if (isOpen() || !meldung.hidden) { close(); e.preventDefault(); }
      else if (document.body.classList.contains('suche-offen')) { klappe(false); e.preventDefault(); }
    } else if (k === 'ArrowDown' || k === 'ArrowUp') {
      if (!isOpen() || !items.length) return;
      e.preventDefault();
      const n = items.length;
      mark(k === 'ArrowDown' ? (active + 1) % n : (active <= 0 ? n - 1 : active - 1));
    } else if (k === 'Enter') {
      e.preventDefault();
      // Ohne Auswahl: der erste (wichtigste) Vorschlag.
      if (isOpen() && items.length) go(active >= 0 ? active : 0);
    }
  });

  // Maus/Finger: Fokus im Feld lassen, dann auswählen.
  list.addEventListener('mousedown', (e) => e.preventDefault());
  list.addEventListener('click', (e) => {
    const li = e.target.closest('li[role="option"]');
    if (li) go([...list.children].indexOf(li));
  });
  form.addEventListener('submit', (e) => e.preventDefault());
  input.addEventListener('blur', close);
  document.addEventListener('pointerdown', (e) => {
    if ((isOpen() || !meldung.hidden) && !e.target.closest('.suche')) close();
  });
  window.addEventListener('blur', close);
  window.addEventListener('pageshow', close);

  // Schmale Fenster: Suchfeld über „Suchen“ ein- und ausklappen.
  function klappe(auf) {
    document.body.classList.toggle('suche-offen', auf);
    knopf.setAttribute('aria-expanded', auf ? 'true' : 'false');
    knopf.textContent = auf ? knopf.dataset.zu : knopf.dataset.auf;
    if (auf) input.focus(); else { close(); knopf.focus(); }
  }
  knopf.addEventListener('click', () => klappe(!document.body.classList.contains('suche-offen')));
}

// ---------------------------------------------------------------------------
// Koordinaten eines Punkts: Antippen der Karte oder „Kartenmitte“. Umgerechnet
// wird nur im Server (src/koordinaten.rs, getestet) – hier wird nichts gerechnet.

let punktMarke = null;
let punktTicket = 0;
let punktDaten = null;
let mgrsFein = false;
try { mgrsFein = localStorage.getItem('funkloch.karte.mgrs') === '1'; } catch (e) { /* ohne Speicher */ }

function punktMarkeSetzen(lon, lat) {
  if (!punktMarke) {
    const el = document.createElement('div');
    el.className = 'punktmarke';
    el.setAttribute('aria-hidden', 'true');
    punktMarke = new maplibregl.Marker({ element: el });
  }
  punktMarke.setLngLat([lon, lat]).addTo(map);
}

function punktFuellen() {
  const d = punktDaten;
  if (!d) return;
  const werte = { dezimal: d.dezimal, gms: d.gms, utm: d.utm || '', mgrs: (mgrsFein ? d.mgrs1 : d.mgrs10) || '' };
  for (const o of document.querySelectorAll('#koord output')) o.textContent = werte[o.dataset.feld];
  for (const el of document.querySelectorAll('#koord .nur-utm')) el.hidden = !d.utm;
  $('punkt-kurz').textContent = d.dezimal;
  $('koord-polar').hidden = !d.hinweis;
  $('koord-polar').textContent = d.hinweis || '';
  $('mgrs-10').setAttribute('aria-pressed', mgrsFein ? 'false' : 'true');
  $('mgrs-1').setAttribute('aria-pressed', mgrsFein ? 'true' : 'false');
}

async function zeigePunkt(lon, lat) {
  if (!map) return;
  // Länge nach dem Weiterdrehen der Welt wieder auf −180…180.
  lon = ((lon + 180) % 360 + 360) % 360 - 180;
  const mine = ++punktTicket;
  punktMarkeSetzen(lon, lat);
  $('koord-meldung').textContent = '';
  const r = await fetch(`api/koordinaten?lat=${lat.toFixed(7)}&lon=${lon.toFixed(7)}`);
  if (mine !== punktTicket || !r.ok) return;
  punktDaten = await r.json();
  punktFuellen();
  if (!$('mess').hidden) return;  // Beim Messen keine Punkt-Tafel.
  tafelZeigen('punkt');
  blattPadding();
  sichtbarHalten(lon, lat);
}

function punktSchliessen() {
  punktTicket++;
  $('punkt').hidden = true;
  document.body.classList.remove('tafel-offen');
  if (punktMarke) punktMarke.remove();
}

// In die Zwischenablage; ohne sicheren Kontext (Heimnetz über http) über ein
// verstecktes Textfeld.
async function kopiere(text) {
  try {
    if (navigator.clipboard && window.isSecureContext) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch (e) { /* weiter mit dem Notweg */ }
  const ta = document.createElement('textarea');
  ta.value = text;
  ta.setAttribute('readonly', '');
  ta.className = 'unsichtbar';
  document.body.append(ta);
  ta.select();
  let ok = false;
  try { ok = document.execCommand('copy'); } catch (e) { ok = false; }
  ta.remove();
  return ok;
}

function punktEinrichten() {
  $('punkt-zu').addEventListener('click', punktSchliessen);
  $('mitte').addEventListener('click', () => {
    const c = map.getCenter();
    zeigePunkt(c.lng, c.lat);
  });
  for (const [id, fein] of [['mgrs-10', false], ['mgrs-1', true]]) {
    $(id).addEventListener('click', () => {
      mgrsFein = fein;
      try { localStorage.setItem('funkloch.karte.mgrs', fein ? '1' : '0'); } catch (e) { /* egal */ }
      punktFuellen();
    });
  }
  $('koord').addEventListener('click', async (e) => {
    const b = e.target.closest('button.kopie');
    if (!b) return;
    const o = document.querySelector(`#koord output[data-feld="${b.dataset.feld}"]`);
    const ok = await kopiere(o.textContent);
    $('koord-meldung').textContent = ok ? T['karte-koord-kopiert'] : T['karte-koord-nicht-kopiert'];
  });
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && !$('punkt').hidden && !e.target.closest('.suche')) punktSchliessen();
  });
  map.on('click', (e) => {
    if (werkzeugKlick && werkzeugKlick(e)) return;
    if (!$('ortform').hidden) return;  // Formular nicht durch einen Fehltipp verlieren.
    zeigePunkt(e.lngLat.lng, e.lngLat.lat);
  });
}

// Andere Werkzeuge (Messen) können Klicks auf die Karte übernehmen.
let werkzeugKlick = null;

// ---------------------------------------------------------------------------
// Messen: Punkte antippen → Teilstrecken mit Entfernung und Richtung, Summe.
// Gerechnet wird im Server (src/messen.rs); hier nur Linie und Anzeige.

let messPunkte = [];   // [lon, lat]
let messTicket = 0;

const akzent = () => getComputedStyle(document.documentElement).getPropertyValue('--accent').trim() || '#c05621';
const grund = () => getComputedStyle(document.documentElement).getPropertyValue('--bg').trim() || '#ffffff';

// Eigene Ebenen brauchen einen fertig geladenen Kartenstil. `isStyleLoaded()` ist in MapLibre
// auch dann falsch, wenn nur noch Kacheln nachladen; statt dann stumm nichts zu zeichnen, wird
// die Zeichenfunktion nachgeholt, sobald die Karte ruht.
const wartend = new Set();
function stilBereit(nachholen) {
  if (!map) return false;
  if (map.isStyleLoaded()) return true;
  if (!wartend.has(nachholen)) {
    wartend.add(nachholen);
    map.once('idle', () => { wartend.delete(nachholen); nachholen(); });
  }
  return false;
}

function messEbenen() {
  if (!stilBereit(messZeichnen) || map.getSource('messen')) return;
  map.addSource('messen', { type: 'geojson', data: { type: 'FeatureCollection', features: [] } });
  map.addLayer({ id: 'messen-linie-grund', type: 'line', source: 'messen', filter: ['==', '$type', 'LineString'],
    paint: { 'line-color': grund(), 'line-width': 6 }, layout: { 'line-cap': 'round', 'line-join': 'round' } });
  map.addLayer({ id: 'messen-linie', type: 'line', source: 'messen', filter: ['==', '$type', 'LineString'],
    paint: { 'line-color': akzent(), 'line-width': 3, 'line-dasharray': [2, 1] }, layout: { 'line-cap': 'round', 'line-join': 'round' } });
  map.addLayer({ id: 'messen-punkte', type: 'circle', source: 'messen', filter: ['==', '$type', 'Point'],
    paint: { 'circle-radius': 5, 'circle-color': akzent(), 'circle-stroke-color': grund(), 'circle-stroke-width': 2 } });
}

function messZeichnen() {
  messEbenen();
  const src = map && map.getSource('messen');
  if (!src) return;
  const f = messPunkte.map((p) => ({ type: 'Feature', geometry: { type: 'Point', coordinates: p }, properties: {} }));
  if (messPunkte.length > 1) {
    f.push({ type: 'Feature', geometry: { type: 'LineString', coordinates: messPunkte }, properties: {} });
  }
  src.setData({ type: 'FeatureCollection', features: f });
}

async function messRechnen() {
  const mine = ++messTicket;
  messZeichnen();
  const liste = $('strecken');
  $('mess-zurueck').disabled = !messPunkte.length;
  if (messPunkte.length < 2) {
    liste.textContent = '';
    $('mess-summe').textContent = messPunkte.length === 1 ? T['karte-messen-ein-punkt'] : '';
    return;
  }
  const q = messPunkte.map(([lon, lat]) => `${lat.toFixed(7)},${lon.toFixed(7)}`).join(';');
  const r = await fetch(`api/messen?punkte=${encodeURIComponent(q)}`);
  if (mine !== messTicket || !r.ok) return;
  const d = await r.json();
  liste.textContent = '';
  d.teile.forEach((t, i) => {
    const li = document.createElement('li');
    li.textContent = T['karte-messen-teil'].replace('{$nr}', i + 1).replace('{$entfernung}', t.text)
      .replace('{$grad}', t.grad).replace('{$richtung}', t.richtung);
    liste.append(li);
  });
  liste.lastChild.scrollIntoView({ block: 'nearest' });
  $('mess-summe').textContent = T['karte-messen-summe'].replace('{$entfernung}', d.summe.text);
}

function messPunkt(lon, lat) {
  if (messPunkte.length >= 200) return;
  lon = ((lon + 180) % 360 + 360) % 360 - 180;
  messPunkte.push([lon, lat]);
  messRechnen();
  sichtbarHalten(lon, lat);
}

function messenAn(an) {
  $('messen').setAttribute('aria-pressed', an ? 'true' : 'false');
  $('mess').hidden = !an;
  document.body.classList.toggle('messen-an', an);
  document.body.classList.toggle('tafel-offen', an);
  if (an) {
    tafelZeigen('mess');
    document.body.classList.add('tafel-offen');
    werkzeugKlick = (e) => { messPunkt(e.lngLat.lng, e.lngLat.lat); return true; };
    map.getCanvas().style.cursor = 'crosshair';
    messRechnen();
    $('mess-hier').focus();
  } else {
    werkzeugKlick = null;
    map.getCanvas().style.cursor = '';
    messPunkte = [];
    messRechnen();
    $('messen').focus();
  }
}

function messenEinrichten() {
  $('messen').addEventListener('click', () => messenAn($('mess').hidden));
  $('mess-fertig').addEventListener('click', () => messenAn(false));
  $('mess-hier').addEventListener('click', () => { const c = map.getCenter(); messPunkt(c.lng, c.lat); });
  $('mess-zurueck').addEventListener('click', () => { messPunkte.pop(); messRechnen(); });
  document.addEventListener('keydown', (e) => {
    if ($('mess').hidden || e.target.closest('.suche')) return;
    if (e.key === 'Escape') messenAn(false);
    else if ((e.ctrlKey || e.metaKey) && e.key === 'z') { e.preventDefault(); messPunkte.pop(); messRechnen(); }
  });
  // Neuer Stil (hell/dunkel, anderes Paket): Ebenen neu anlegen.
  map.on('style.load', () => { if (messPunkte.length) messZeichnen(); });
}

// ---------------------------------------------------------------------------
// Eigene Orte: Liste, Marken auf der Karte, Speichern/Ändern/Entfernen, GPX.
// Namen und Notizen sind fremde Eingaben: nur über textContent / als Daten
// in die Karte, nie als HTML.

const TOKEN = (document.querySelector('meta[name="funkloch-token"]') || {}).content || '';
let eigene = { verfuegbar: false, schreiben: false, orte: [] };
let ortformZiel = null;   // { id } beim Ändern, { lat, lon } beim Neuanlegen

function tafelZeigen(id) {
  if (id !== 'mess' && !$('mess').hidden) messenAn(false);
  for (const t of ['punkt', 'eigene', 'ortform']) if (t !== id) $(t).hidden = true;
  if (id !== 'punkt' && punktMarke) punktMarke.remove();
  $('eigene-knopf').setAttribute('aria-pressed', id === 'eigene' ? 'true' : 'false');
  if (id) $(id).hidden = false;
  document.body.classList.toggle('tafel-offen', !!id);
}

async function schreibe(pfad, inhalt, typ) {
  const r = await fetch(pfad, {
    method: 'POST',
    // Ohne „same-origin“ schickt der Browser wegen der Referrer-Policy
    // `no-referrer` bei POST `Origin: null`, und der Server lehnt ab.
    referrerPolicy: 'same-origin',
    headers: { 'Content-Type': typ, 'X-Funkloch-Token': TOKEN },
    body: inhalt,
  });
  let d = {};
  try { d = await r.json(); } catch (e) { d = {}; }
  if (!r.ok) throw new Error(d.fehler || T['karte-eigene-anfrage']);
  return d;
}

function eigeneEbenen() {
  if (!stilBereit(eigeneZeichnen) || map.getSource('eigene')) return;
  map.addSource('eigene', { type: 'geojson', data: { type: 'FeatureCollection', features: [] } });
  map.addLayer({ id: 'eigene-punkte', type: 'circle', source: 'eigene',
    paint: { 'circle-radius': 6, 'circle-color': akzent(), 'circle-stroke-color': grund(), 'circle-stroke-width': 2 } });
  map.addLayer({ id: 'eigene-namen', type: 'symbol', source: 'eigene',
    layout: { 'text-field': ['get', 'name'], 'text-font': ['Noto Sans Medium'], 'text-size': 13,
      'text-offset': [0, 1.1], 'text-anchor': 'top', 'text-optional': true },
    paint: { 'text-color': akzent(), 'text-halo-color': grund(), 'text-halo-width': 1.5 } });
}

function eigeneZeichnen() {
  eigeneEbenen();
  const src = map && map.getSource('eigene');
  if (!src) return;
  src.setData({ type: 'FeatureCollection', features: eigene.orte.map((o) => ({
    type: 'Feature', geometry: { type: 'Point', coordinates: [o.lon, o.lat] }, properties: { id: o.id, name: o.name },
  })) });
}

function eigeneListe() {
  const ul = $('eigene-liste');
  ul.textContent = '';
  for (const o of eigene.orte) {
    const li = document.createElement('li');
    const hin = document.createElement('button');
    hin.type = 'button';
    hin.className = 'ort-name';
    const n = document.createElement('span');
    n.className = 'name';
    n.textContent = o.name;
    hin.append(n);
    if (o.notiz) {
      const z = document.createElement('span');
      z.className = 'notiz';
      z.textContent = o.notiz;
      hin.append(z);
    }
    hin.addEventListener('click', () => springe({ art: 'eigen', lon: o.lon, lat: o.lat, zoom: 16, name: o.name }));
    li.append(hin);
    if (eigene.schreiben) {
      const k = document.createElement('span');
      k.className = 'ort-knoepfe';
      const aendern = document.createElement('button');
      aendern.type = 'button';
      aendern.className = 'knopf klein';
      aendern.textContent = T['karte-eigene-aendern'];
      aendern.addEventListener('click', () => ortformOeffnen({ id: o.id }, o.name, o.notiz, o.lat, o.lon));
      const weg = document.createElement('button');
      weg.type = 'button';
      weg.className = 'knopf klein';
      weg.textContent = T['karte-eigene-entfernen'];
      weg.addEventListener('click', async () => {
        if (!confirm(T['karte-eigene-entfernen-frage'].replace('{$name}', o.name))) return;
        try {
          await schreibe('api/eigene-orte', JSON.stringify({ aktion: 'entfernen', id: o.id }), 'application/json');
          await eigeneLaden();
          $('eigene-meldung').textContent = T['karte-eigene-entfernt'];
        } catch (e) { $('eigene-meldung').textContent = e.message; }
      });
      k.append(aendern, weg);
      li.append(k);
    }
    ul.append(li);
  }
  $('eigene-leer').hidden = eigene.orte.length > 0;
}

async function eigeneLaden() {
  const r = await fetch('api/eigene-orte');
  if (!r.ok) return;
  eigene = await r.json();
  $('eigene-knopf').hidden = !eigene.verfuegbar;
  for (const el of document.querySelectorAll('.nur-schreiben')) el.hidden = !eigene.schreiben;
  $('eigene-nurlesen').hidden = eigene.schreiben || !!eigene.kaputt;
  $('eigene-kaputt').hidden = !eigene.kaputt;
  $('eigene-kaputt').textContent = eigene.kaputt || '';
  $('eigene-hinweis').textContent = T['karte-eigene-hinweis'].replace('{$datei}', 'eigene-orte.geojson');
  eigeneListe();
  eigeneZeichnen();
}

function ortformOeffnen(ziel, name, notiz, lat, lon) {
  ortformZiel = ziel;
  $('ortform-name').value = name || '';
  $('ortform-notiz').value = notiz || '';
  $('ortform-pos').textContent = `${komma(Math.abs(lat), 5)}° ${lat >= 0 ? T['karte-nord'] : T['karte-sued']}  ${komma(Math.abs(lon), 5)}° ${lon >= 0 ? T['karte-ost'] : T['karte-west']}`;
  $('ortform-meldung').textContent = '';
  tafelZeigen('ortform');
  $('ortform-name').focus();
}

function eigeneEinrichten() {
  $('eigene-knopf').addEventListener('click', () => {
    if ($('eigene').hidden) { tafelZeigen('eigene'); eigeneLaden(); } else tafelZeigen(null);
  });
  $('eigene-zu').addEventListener('click', () => tafelZeigen(null));
  $('punkt-speichern').addEventListener('click', () => {
    if (punktDaten) ortformOeffnen({ lat: punktDaten.lat, lon: punktDaten.lon }, '', '', punktDaten.lat, punktDaten.lon);
  });
  $('ortform-abbrechen').addEventListener('click', () => tafelZeigen(ortformZiel && ortformZiel.id ? 'eigene' : null));
  $('ortform-form').addEventListener('submit', async (e) => {
    e.preventDefault();
    const name = $('ortform-name').value.trim();
    if (!name) { $('ortform-meldung').textContent = T['karte-eigene-name-fehlt']; return; }
    const notiz = $('ortform-notiz').value;
    const anfrage = ortformZiel.id
      ? { aktion: 'aendern', id: ortformZiel.id, name, notiz }
      : { aktion: 'neu', name, notiz, lat: ortformZiel.lat, lon: ortformZiel.lon };
    try {
      await schreibe('api/eigene-orte', JSON.stringify(anfrage), 'application/json');
      tafelZeigen('eigene');
      await eigeneLaden();
      $('eigene-meldung').textContent = T['karte-eigene-gespeichert'];
    } catch (err) { $('ortform-meldung').textContent = err.message; }
  });
  $('gpx-datei').addEventListener('change', async () => {
    const f = $('gpx-datei').files[0];
    $('gpx-datei').value = '';
    if (!f) return;
    if (f.size > 1024 * 1024) { $('eigene-meldung').textContent = T['karte-eigene-gpx-zu-gross']; return; }
    try {
      const d = await schreibe('api/eigene-orte/gpx', f, 'application/gpx+xml');
      await eigeneLaden();
      $('eigene-meldung').textContent = T['karte-eigene-importiert'].replace('{$neu}', d.neu).replace('{$weg}', d.uebersprungen);
    } catch (err) { $('eigene-meldung').textContent = err.message; }
  });
  document.addEventListener('keydown', (e) => {
    if (e.key !== 'Escape' || e.target.closest('.suche')) return;
    if (!$('ortform').hidden) tafelZeigen(ortformZiel && ortformZiel.id ? 'eigene' : null);
    else if (!$('eigene').hidden) tafelZeigen(null);
  });
  map.on('style.load', eigeneZeichnen);
  map.on('load', eigeneZeichnen);
  eigeneLaden();
}

// ---------------------------------------------------------------------------
// Nützliche Punkte: Ebene über den Kartendaten (Schicht `pois` der Protomaps-
// Kacheln, Feld `kind`). Trinkwasser und Unterstände stehen nur in der höchsten
// Zoomstufe der Pakete (15), Krankenhäuser schon ab 11 (gemessen am Paket Bielefeld).

const NUETZLICH = [
  // [Art, OSM-Arten, Farbe, Zeichen]
  ['wasser', ['drinking_water', 'water_point'], '#1f6fb2', 'W'],
  ['kranken', ['hospital', 'clinic'], '#c62828', '+'],
  ['apotheke', ['pharmacy'], '#2e7d32', 'A'],
  ['feuerwehr', ['fire_station'], '#d84315', 'F'],
  ['polizei', ['police'], '#283593', 'P'],
  ['unterstand', ['shelter'], '#6d4c41', 'U'],
];
let nuetzlichAn = false;
try { nuetzlichAn = localStorage.getItem('funkloch.karte.nuetzlich') === '1'; } catch (e) { /* ohne Speicher */ }

function nuetzlichEbenen() {
  if (!stilBereit(nuetzlichZeigen)) return;
  const quellen = Object.entries(map.getStyle().sources)
    .filter(([, s]) => s.type === 'vector').map(([id]) => id);
  const farbe = ['match', ['get', 'kind']];
  const zeichen = ['match', ['get', 'kind']];
  for (const [, arten, f, z] of NUETZLICH) { farbe.push(arten, f); zeichen.push(arten, z); }
  farbe.push('#000000');
  zeichen.push('');
  const alle = NUETZLICH.flatMap((n) => n[1]);
  quellen.forEach((q, i) => {
    const id = `nuetzlich-${i}`;
    if (map.getLayer(`${id}-kreis`)) return;
    const filter = ['all', ['==', ['geometry-type'], 'Point'], ['in', ['get', 'kind'], ['literal', alle]]];
    map.addLayer({ id: `${id}-kreis`, type: 'circle', source: q, 'source-layer': 'pois', minzoom: 11, filter,
      paint: { 'circle-radius': 8, 'circle-color': farbe, 'circle-stroke-color': '#ffffff', 'circle-stroke-width': 1.5 } });
    map.addLayer({ id: `${id}-zeichen`, type: 'symbol', source: q, 'source-layer': 'pois', minzoom: 11, filter,
      layout: { 'text-field': zeichen, 'text-font': ['Noto Sans Medium'], 'text-size': 11,
        'text-allow-overlap': true, 'text-ignore-placement': true },
      paint: { 'text-color': '#ffffff' } });
  });
}

function nuetzlichZeigen() {
  $('nuetzlich').setAttribute('aria-pressed', nuetzlichAn ? 'true' : 'false');
  $('legende').hidden = !nuetzlichAn;
  document.body.classList.toggle('legende-offen', nuetzlichAn);
  if (!stilBereit(nuetzlichZeigen)) return;
  if (nuetzlichAn) nuetzlichEbenen();
  for (const l of map.getStyle().layers) {
    if (l.id.startsWith('nuetzlich-')) map.setLayoutProperty(l.id, 'visibility', nuetzlichAn ? 'visible' : 'none');
  }
}

function nuetzlichEinrichten() {
  // Farben der Legende stehen in app.css (gleiche Werte wie NUETZLICH).
  // ?nuetzlich=1 schaltet die Ebene ein (Link zum Weitergeben).
  if (new URLSearchParams(location.search).get('nuetzlich') === '1') nuetzlichAn = true;
  $('nuetzlich').addEventListener('click', () => {
    nuetzlichAn = !nuetzlichAn;
    try { localStorage.setItem('funkloch.karte.nuetzlich', nuetzlichAn ? '1' : '0'); } catch (e) { /* egal */ }
    nuetzlichZeigen();
  });
  // Nach jedem Stilwechsel (hell/dunkel, anderes Paket) neu anlegen.
  map.on('style.load', nuetzlichZeigen);
  map.on('load', nuetzlichZeigen);
  nuetzlichZeigen();
}

// Adresse mit ?ziel=lat,lon (Links aus /api/search): Ziel kurz markieren,
// dann den Parameter entfernen (die Position steht im Hash).
function zielAusAdresse() {
  const url = new URL(location.href);
  // ?punkt=lat,lon: diesen Punkt gleich mit Koordinaten zeigen (Link zum Weitergeben).
  const p = url.searchParams.get('punkt');
  if (p) {
    url.searchParams.delete('punkt');
    history.replaceState(null, '', url);
    const [lat, lon] = p.split(',').map(Number);
    if (Number.isFinite(lat) && Number.isFinite(lon) && Math.abs(lat) <= 90 && Math.abs(lon) <= 180) zeigePunkt(lon, lat);
  }
  // ?messen=lat,lon;lat,lon: Messung mit diesen Punkten öffnen (Link zum Weitergeben).
  const m = url.searchParams.get('messen');
  if (m !== null) {
    url.searchParams.delete('messen');
    history.replaceState(null, '', url);
    const pkt = m.split(';').map((s) => s.split(',').map(Number))
      .filter(([la, lo]) => Number.isFinite(la) && Number.isFinite(lo) && Math.abs(la) <= 90 && Math.abs(lo) <= 180);
    messenAn(true);
    const los = () => { for (const [la, lo] of pkt.slice(0, 200)) messPunkte.push([lo, la]); messRechnen(); };
    los();  // Linie folgt, sobald der Kartenstil geladen ist (style.load).
  }
  const z = url.searchParams.get('ziel');
  if (!z) return;
  url.searchParams.delete('ziel');
  history.replaceState(null, '', url);
  const [lat, lon] = z.split(',').map(Number);
  if (Number.isFinite(lat) && Number.isFinite(lon) && Math.abs(lat) <= 90 && Math.abs(lon) <= 180) {
    map.once('idle', () => markiere(lon, lat, ''));
  }
}

// ---------------------------------------------------------------------------
// Tafeln und Legende: einklappen, und die Karte rechnet ihren freien Bereich
// ohne sie (Padding), damit gesetzte Punkte und Sprünge nicht darunter landen.

const SCHMAL = '(max-width: 700px)';
let blattTicket = 0;

// Rand der Karte, den ein offenes Blatt verdeckt: schmal unten (Blatt über die ganze
// Breite), breit links (Tafeln); die Legende rechts unten lässt die Mitte frei.
function blattPadding() {
  if (!map) return;
  const b = $('karte').getBoundingClientRect();
  if (!b.width || !b.height) return;
  const schmal = matchMedia(SCHMAL).matches;
  const p = { top: 0, bottom: 0, left: 0, right: 0 };
  for (const el of document.querySelectorAll('.tafel, .legende')) {
    if (el.hidden || getComputedStyle(el).display === 'none') continue;
    const r = el.getBoundingClientRect();
    if (schmal) p.bottom = Math.max(p.bottom, Math.ceil(b.bottom - r.top));
    else if (el.classList.contains('tafel')) p.left = Math.max(p.left, Math.ceil(r.right - b.left));
  }
  p.bottom = Math.min(p.bottom, Math.floor(b.height * 0.6));
  p.left = Math.min(p.left, Math.floor(b.width * 0.6));
  const alt = map.getPadding();
  const bereich = $('karte').parentElement.style;
  bereich.setProperty('--rand-l', p.left + 'px');
  bereich.setProperty('--rand-u', p.bottom + 'px');
  if (['top', 'bottom', 'left', 'right'].every((k) => Math.abs((alt[k] || 0) - p[k]) < 1)) return;
  // Sicht beibehalten: die Mitte so wählen, dass nichts verrutscht.
  const mitte = map.unproject([(b.width + p.left - p.right) / 2, (b.height + p.top - p.bottom) / 2]);
  map.jumpTo({ center: mitte, padding: p });
}

// Liegt der Punkt außerhalb des freien Bereichs (z. B. unter dem Blatt), in dessen Mitte holen.
function sichtbarHalten(lon, lat) {
  if (!map) return;
  const b = $('karte').getBoundingClientRect();
  const p = map.getPadding();
  const q = map.project([lon, lat]);
  const rand = 24;
  const innen = q.x >= p.left + rand && q.x <= b.width - p.right - rand
    && q.y >= p.top + rand && q.y <= b.height - p.bottom - rand;
  if (innen) return;
  const ruhig = matchMedia('(prefers-reduced-motion: reduce)').matches;
  map.easeTo({ center: [lon, lat], duration: ruhig ? 0 : 400 });
}

function einklappEinrichten() {
  for (const knopf of document.querySelectorAll('.einklapp')) {
    const blatt = knopf.closest('.tafel, .legende');
    // Die Legende beginnt auf schmalen Bildschirmen eingeklappt (nur der Titel), ebenso auf niedrigen Fenstern.
    if (blatt.id === 'legende' && (matchMedia(SCHMAL).matches || innerHeight < 760)) {
      blatt.classList.add('eingeklappt');
      knopf.setAttribute('aria-expanded', 'false');
    }
    knopf.addEventListener('click', () => {
      const auf = knopf.getAttribute('aria-expanded') !== 'true';
      knopf.setAttribute('aria-expanded', auf ? 'true' : 'false');
      blatt.classList.toggle('eingeklappt', !auf);
      blattPadding();
    });
  }
  // Größe und Sichtbarkeit der Blätter beobachten (Tafel auf/zu, Inhalt wächst, Drehen des Geräts).
  const ro = new ResizeObserver(() => { const t = ++blattTicket; requestAnimationFrame(() => { if (t === blattTicket) blattPadding(); }); });
  for (const el of document.querySelectorAll('.tafel, .legende')) ro.observe(el);
  ro.observe($('karte'));
  blattPadding();
}

start().then(() => {
  sucheEinrichten();
  if (map) { einklappEinrichten(); punktEinrichten(); messenEinrichten(); eigeneEinrichten(); nuetzlichEinrichten(); zielAusAdresse(); }
}).catch((e) => {
  console.error(e);
  zeige(T['karte-fehler']);
});
