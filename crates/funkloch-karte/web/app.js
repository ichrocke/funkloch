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

start().catch((e) => {
  console.error(e);
  zeige(T['karte-fehler']);
});
