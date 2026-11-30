# Funkloch Karte (`funkloch-karte`)

Offline-Kartenviewer für PMTiles-Kartenpakete. Ein Programm (Rust, ohne tokio),
das einen kleinen HTTP-Server startet und eine eingebettete Oberfläche mit
MapLibre GL JS ausliefert. Nach dem Start wird **nichts** aus dem Internet
geladen; die Content-Security-Policy verbietet es zusätzlich.

## Aufruf (Modul-Schnittstelle, FUNKLOCH.md §6)

```
funkloch-karte --bind 127.0.0.1 --port 0 --pack <datei-oder-ordner> … --lang de [--base-path /karte]
```

- `--pack` mehrfach; eine `.pmtiles`-Datei oder ein Ordner (alle `.pmtiles` darin,
  ohne Unterordner). Kaputte oder unvollständige Dateien werden mit Meldung auf
  stderr übersprungen, das Modul startet trotzdem.
- Auf stdout steht genau eine Zeile: `{"event":"ready","url":"http://127.0.0.1:<port>/"}`.
  Alle anderen Meldungen gehen nach stderr.
- `GET /health` → `{"status":"ok","version":"…"}`.
- Beenden: SIGTERM/SIGINT (Windows: Strg+C/Konsolen-Schließen) → Ende mit Code 0.
  Außerdem beendet sich das Modul, wenn **stdin eine Pipe ist und geschlossen wird**
  (Launcher abgestürzt) und unter Unix, wenn der Elternprozess verschwindet.
  Für den Launcher heißt das: stdin entweder als Pipe offen halten, solange das
  Modul laufen soll (empfohlen, funktioniert auch unter Windows), oder
  `Stdio::null()`/geerbt lassen – dann greift nur die Signal-/Elternprozess-Logik.
  Achtung: Eine Pipe, deren Schreibende sofort fallen gelassen wird, beendet das
  Modul sofort.
- Host-Prüfung (DNS-Rebinding): Erlaubt sind nur `localhost` und Loopback-Adressen
  mit dem richtigen Port; bei `--bind 0.0.0.0` zusätzlich IP-Adressen, nie Namen.
  Sonst 403.

### Hinter einem Reverse-Proxy (`--base-path`)

Für ein späteres Freigabe-Modul, das alle Module unter Pfadpräfixen anbietet
(z. B. `http://funkloch.local:8080/karte/…`):

- Alle Adressen in Seiten, Stil und Skripten sind **relativ**; die Seiten tragen
  `<base href="/karte/">`. Absolute Adressen, die MapLibre braucht (Glyphen,
  `pmtiles://…`), setzt das Skript zur Laufzeit aus `document.baseURI` zusammen.
- Der Proxy entfernt das Präfix; das Modul nimmt aber auch Adressen **mit**
  Präfix an (so funktioniert die `ready`-URL weiterhin direkt im Browser).
- `ready`-Zeile und `/health` bleiben unverändert. Die Host-Prüfung bleibt streng:
  Der Proxy muss den Host-Kopf auf `127.0.0.1:<port>` setzen.
- Antworten haben immer `Content-Length` (nie chunked), Range-Antworten
  `Content-Range`; es gibt keine Annahmen über wiederverwendete Verbindungen.
- Geprüft mit einem Test-Proxy (neue Upstream-Verbindung pro Anfrage) und
  Headless-Chrome: Karte rendert, keine Anfrage verlässt das Gerät.

## Architekturentscheidung: Range-Auslieferung statt Kachel-Endpunkt

Das Modul liefert die PMTiles-Dateien **per HTTP-Range** aus; das Frontend liest
Verzeichnis und Kacheln selbst mit pmtiles.js (Protokoll `pmtiles://` in MapLibre).

Geprüft wurde die Alternative, Kacheln serverseitig mit dem Crate `pmtiles`
auszuliefern (`/{z}/{x}/{y}.mvt`). Vorteile wären weniger Anfragen pro Kachel
und Kachel-URLs für andere Programme. Dagegen spricht: Das Crate ist auf async
(tokio) ausgelegt, wir bräuchten zusätzlich Verzeichnis-Parsing, Caching und
Dekompression im Server – mehr Code, mehr Abhängigkeiten, größeres Binary. Die
Range-Variante braucht nur Dateizugriff: positionsbasiertes Lesen
(`read_at`/`seek_read`, also ohne gemeinsamen Dateizeiger, auch unter Windows),
`u64`-Offsets (Dateien > 4 GB, getestet mit einer 5-GiB-Sparse-Datei), korrekte
206/416, `ETag`, `If-Range`, `If-None-Match`, `HEAD`. Der Server liest selbst nur
den 127-Byte-Kopf (Ausdehnung, Zoomstufen, Kacheltyp) und die Metadaten
(Namensnennung).

HTTP: `tiny_http` (MIT/Apache-2.0, synchron, 8 Threads). Mehrere Byte-Spannen in
einer Anfrage werden bewusst nicht unterstützt (dann 200 mit ganzer Datei, wie
RFC 9110 erlaubt) – pmtiles.js fragt immer nur eine Spanne an.

## Design und Kartenstil

- Seitenfarben: CSS-Variablen aus `design/theme.toml` über dieselbe Funktion wie
  die Webseite (`funkloch_core::theme::css`). Hell/Dunkel über
  `prefers-color-scheme`; nur in Debug-Builds erzwingt `?schema=hell|dunkel` einen Modus.
- Kartenstil: wird zur Laufzeit erzeugt (`/stil/<paket|alle|leer>/<hell|dunkel>.json`,
  `src/stil.rs`), passend zum Schichtschema der Protomaps-Basemaps v4 (`earth`,
  `landcover`, `landuse`, `water`, `roads`, `buildings`, `boundaries`, `places`).
  Land, Schrift, Nebenschrift, Grenzen und Schriftumrandung kommen aus dem Theme;
  ein Design-Tausch färbt also die Karte mit um. Nur Kartenfarben, die das Theme
  nicht hat (Wasser, Wald, Grün, Gebäude, Straßenklassen, Bahn, Fläche ohne Daten),
  stehen in `crates/funkloch-karte/kartenfarben.toml`.
  Der Stil ist eigener Code; vom Protomaps-Projekt (Stile BSD-3-Clause) wird nur
  das Schema (Schicht- und Feldnamen) übernommen.
- Bewusst schlicht: keine POI-Symbole, keine Gemeindegrenzen, keine Hausnummern.

### Mehrere Pakete übereinander

Sind mehrere Pakete geladen, zeigt die Auswahl „Alle zusammen“ (Standard) und
jedes Paket einzeln. „Alle zusammen“ zeichnet Pakete mit kleiner Höchstzoomstufe
(Übersicht, z. B. Welt bis Zoom 6) unten und Detailpakete darüber; ein Detailpaket
erscheint erst ab der Zoomstufe über der Übersicht, damit seine groben Kacheln
(Ausschnitte enthalten auf kleinen Zoomstufen große Gebiete) die Übersicht nicht
verdecken. Bekannte Grenze: Am Kachelrand eines Detailpakets können Namen der
Übersicht abgeschnitten werden. Geprüft mit Deutschland bis Zoom 7 + Bielefeld bis Zoom 15.

## Eingebettete Fremdbestandteile

Alle unverändert unter `crates/funkloch-karte/assets/`, Herkunft und SHA-256 in
`assets/QUELLEN.toml` (ein Test prüft die Prüfsummen), Lizenztexte gesammelt in
`assets/THIRD-PARTY.txt` (angezeigt unter `/lizenzen`). Beim Bauen gzip-komprimiert
eingebettet und komprimiert ausgeliefert.

| Bestandteil | Version | Lizenz | roh | gzip |
|---|---|---|---|---|
| MapLibre GL JS (`maplibre-gl.mjs`, `-worker.mjs`, `.css`) | 6.19.0 | BSD-3-Clause | 1 728 KB | 466 KB |
| pmtiles.js (enthält fflate 0.8, MIT) | 4.5.0 | BSD-3-Clause + MIT | 20 KB | 8 KB |
| Noto Sans Regular + Medium, Glyphen-PBF | basemaps-assets `028c18f` | OFL-1.1 | 1 133 KB | 655 KB |
| eigene Oberfläche (`web/`) | – | MIT OR Apache-2.0 | 12 KB | – |

Schriften: zwei Schnitte (Regular für alles, Medium für große Orte und Länder),
je sechs Unicode-Bereiche: 0–255 (Latin-1, Deutsch), 256–511 und 512–767
(Latin Extended A/B: Polnisch, Tschechisch, Rumänisch …), 768–1023 (Griechisch),
1024–1279 (Kyrillisch), 8192–8447 (Satzzeichen wie – „ “ …). Nicht mitgeliefert
(z. B. Vietnamesisch, Arabisch): Der Server antwortet mit einer leeren Glyphen-Datei,
diese Zeichen fehlen dann. Chinesisch/Japanisch/Koreanisch zeichnet MapLibre mit
der Systemschrift. Kursiv (für Gewässer üblich) wurde zugunsten der Größe weggelassen.
Größe des Release-Binaries (macOS arm64): ca. 2,1 MB.

Version 6 von MapLibre ist ESM-only; der Worker wird als Modul-Worker von derselben
Herkunft geladen (`worker-src 'self'`, `blob:` nur als Notweg erlaubt).

## Kartenausschnitt bauen

Werkzeug: `pmtiles` (go-pmtiles, BSD-3-Clause; `brew install pmtiles`). Aktuelle
Protomaps-Builds: <https://maps.protomaps.com/builds/>.

```
pmtiles extract https://build.protomaps.com/20261128.pmtiles bielefeld.pmtiles \
  --bbox=8.40,51.95,8.62,52.08 --maxzoom=15        # ca. 15–23 MB
pmtiles extract https://build.protomaps.com/20261128.pmtiles deutschland-z7.pmtiles \
  --bbox=5.8,47.2,15.1,55.1 --maxzoom=7            # ca. 5 MB, Übersicht
pmtiles show bielefeld.pmtiles                     # Kopf und Metadaten prüfen
```

Kartendaten gehören nicht ins Repo. Für Tests erzeugen die Tests eine synthetische
PMTiles-Datei (nur Kopf + Füllbytes).

Namensnennung: Daten © OpenStreetMap-Mitwirkende (ODbL 1.0); die Schicht `landcover`
(Zoom 0–7) stammt aus ESA WorldCover (CC BY 4.0), Übersichtsdaten aus Natural Earth
(gemeinfrei). Die Fußzeile zeigt immer „© OpenStreetMap-Mitwirkende · weitere Quellen
und Lizenzen“; `/lizenzen` nennt alles vollständig sowie die `attribution` aus den
Metadaten jedes geladenen Pakets (als Text, HTML entfernt und maskiert).

## Einbindung (erledigt, Stand Auslieferung)

- **module.toml** wird von `packaging/module/make-module.sh` erzeugt
  (`id = "funkloch-karte"`, `executable = "funkloch-karte"`,
  `accepts_packs = ["pmtiles"]`), kein Vorlagen-File im Crate nötig.
- **Release-Workflow** (`.github/workflows/release.yml`): baut `funkloch-karte`
  für Linux x86_64/aarch64, macOS (universell, ad hoc signiert und geprüft) und
  Windows und packt `funkloch-karte-<plattform>.tar.gz` bzw. `.zip` (feste Namen
  ohne Version) mit `module.toml`, `LICENSE-*` und `THIRD-PARTY-LICENSES.txt`.
  Letztere = `cargo about`-Ausgabe für die Rust-Abhängigkeiten plus
  `assets/THIRD-PARTY.txt` (MapLibre, pmtiles.js, Noto Sans). Eintrag im Katalog
  über `funkloch-pack module` mit `min_launcher` = Release-Version.
- **Testkanal** (`scripts/test-release-mac.sh`): Kartenmodul (macOS) ist drin.
- **Launcher**: `funkloch-core::launch::start` startet Module mit stdin/stdout/stderr
  als Pipes und hält die stdin-Pipe bis `stop()` offen; das passt zur Beendigungs-
  Logik der Karte (geprüft, keine Änderung im Kern nötig).
- **Noch offen**: Kartenpakete im Katalog (`catalog/catalog.base.json`, je
  `"module": "funkloch-karte"`, Dateien `*.pmtiles`, `"license": "ODbL 1.0"`,
  `"attribution": "© OpenStreetMap-Mitwirkende"`); `--base-path` setzt nur das
  spätere Freigabe-Modul.
- **deny.toml**: keine Änderung nötig. Neu im Lockfile sind nur `tiny_http`,
  `ascii`, `chunked_transfer`, `httpdate` und `ctrlc` (alle MIT/Apache-2.0;
  `ctrlc` schreibt die alte Form `MIT/Apache-2.0`, die cargo-deny als ODER liest).

## Offene Punkte

- **Ortssuche**: Protomaps-Kacheln enthalten Namen nur in den jeweils sichtbaren
  Kacheln. Für eine Suche bräuchte es einen Ortsindex pro Paket, z. B. beim
  Paketbau aus der `places`-Schicht (oder aus OSM-Daten) eine kleine Datei
  (Name, Art, Einwohnerzahl, Koordinate; sortiert, ggf. gzip) neben dem `.pmtiles`.
  Das Modul lädt sie, sucht per Präfix/Normalisierung (Umlaute, ß) und bietet
  `GET /api/search?q=…` im einheitlichen Format (§6) an; die Oberfläche bekommt
  ein Suchfeld mit Trefferliste und springt per `flyTo`. Ohne Index ginge nur
  eine Suche über bereits geladene Kacheln – zu unvollständig für Laien.
- **Höhenlinien/Relief**: bräuchten ein eigenes Höhenpaket (Raster-DEM als
  PMTiles, z. B. aus Copernicus GLO-30, Lizenz prüfen) und `raster-dem`/`hillshade`
  im Stil; Höhenlinien per `maplibre-contour` (BSD-3) wären möglich, kosten aber Größe.
- **POI-Symbole**: Die Protomaps-Sprites (abgeleitet von MIT-lizenzierten
  tangrams/icons) wären möglich, wurden für einen schlichten, kleinen Start
  weggelassen.
- Kursive Schrift für Gewässernamen, Hausnummern, Einbahnstraßen-Pfeile.
- Abgeschnittene Namen an Kachelrändern bei „Alle zusammen“ (siehe oben).
- Nicht auf echten Geräten geprüft: Windows, Linux, Touch-Gesten auf einem Handy
  (nur Handy-Emulation in Headless-Chrome), Safari/Firefox.
