# Funkloch Karte (`funkloch-karte`)

Offline-Kartenviewer für PMTiles-Kartenpakete. Ein Programm (Rust, ohne tokio),
das einen kleinen HTTP-Server startet und eine eingebettete Oberfläche mit
MapLibre GL JS ausliefert. Nach dem Start wird **nichts** aus dem Internet
geladen; die Content-Security-Policy verbietet es zusätzlich.

## Aufruf (Modul-Schnittstelle, FUNKLOCH.md §6)

```
funkloch-karte --bind 127.0.0.1 --port 0 --pack <datei-oder-ordner> … --lang de [--base-path /karte] [--daten <ordner>]
```

- `--pack` mehrfach; eine `.pmtiles`-Datei oder ein Ordner (alle `.pmtiles` darin,
  ohne Unterordner). Kaputte oder unvollständige Dateien werden mit Meldung auf
  stderr übersprungen, das Modul startet trotzdem.
- Auf stdout steht genau eine Zeile: `{"event":"ready","url":"http://127.0.0.1:<port>/"}`.
  Alle anderen Meldungen gehen nach stderr.
- `GET /health` → `{"status":"ok","version":"…"}`.
- `GET /api/search?q=…[&limit=n]` → Ortssuche im einheitlichen Format
  `[{"title","snippet","url"}]` (siehe „Ortssuche“ unten).
- `--daten <ordner>` (optional, vom Launcher bei `data_dir = true`): Zwischenspeicher
  des Ortsverzeichnisses. Ohne die Option wird das Verzeichnis bei jedem Start im
  Arbeitsspeicher neu aufgebaut.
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

## Ortssuche

Suchfeld „Ort suchen“ in der Kopfleiste (schmale Fenster: hinter der Schaltfläche
„Suchen“). Man tippt z. B. „Biele“, bekommt Vorschläge (Name, Art, ggf. „Dorf bei …“,
„Stadtteil von …“, abweichender Hauptname), wählt einen aus, und die Karte springt dorthin.
Vollständig offline; die vorhandenen Kartenpakete müssen dafür **nicht** neu gebaut werden.

### Woher die Orte kommen

Die Protomaps-Basemap (v4) hat eine Schicht `places` mit Punkten: `name`, `name:de` (und
weitere Sprachen), `kind` (`country`, `region`, `locality`, `macrohood`, `neighbourhood`),
`kind_detail` (`city`, `town`, `village`, `hamlet`, `suburb`, `quarter`, `neighbourhood`,
`isolated_dwelling`, `farm`, `locality` = Flurname, `allotments`), `population`,
`population_rank`, `min_zoom`, `wikidata`. Welche Orte auf welcher Zoomstufe stehen
(gemessen, Deutschland-Paket, Orte im Paketgebiet):

| Zoom | Kacheln | Orte | neu dazu |
|---|---|---|---|
| ≤ 6 | wenige | Länder, Großstädte | |
| 7–9 | 18–206 | + Städte (`town`) | ~2 500 |
| 10–11 | 739–2 796 | + Dörfer, Ortsteile, erste Weiler | ~37 600 |
| 12 | 10 699 | + Weiler, Höfe, Stadtteile, Viertel, Flurnamen | ~157 000 |
| 13 | 41 363 | fast vollständig | ~171 000 |
| 14 | 161 358 | +0,5 % (fast nur Flurnamen) | ~171 700 |

Deshalb liest das Modul **alle Zoomstufen bis 13** (`SCAN_MAX_ZOOM`). Was darüber
hinzukäme, sind fast ausschließlich Flurnamen („Auf dem Bergfeld …“); bei NRW fehlen so
~1 000 von 37 000 Einträgen, bei Bielefeld keiner.

### Verfahren (`src/pmtiles.rs`, `src/packs.rs`, `src/mvt.rs`, `src/orte.rs`)

- **PMTiles v3 selbst lesen**: Wurzel- und Blattverzeichnisse (gzip, Varints,
  Kachelnummern als Delta, `run_length` 0 = Blattverweis), Hilbert-Kachelnummern ↔ z/x/y.
  Blätter außerhalb der gesuchten Zoomstufen werden übersprungen. Obergrenzen:
  Verzeichnis entpackt ≤ 32 MiB, Kachel ≤ 16 MiB (komprimiert und entpackt), Anzahl
  Einträge gegen Datenlänge geprüft, Verschachtelung ≤ 3, Bereiche gegen Dateilänge,
  alle Additionen mit Überlaufprüfung. Kaputte Verzeichnisse → Fehler für dieses Paket,
  kaputte Kacheln → werden gezählt und übersprungen. Keine Panik.
- **Eigener MVT-Leser** (~250 Zeilen): findet nur die Schicht `places`, liest Schlüssel,
  Werte, Eigenschaften und den ersten Punkt. Kleiner als eine Protobuf-Abhängigkeit;
  `flate2` war schon da. Keine neue Abhängigkeit.
- **Streamend und parallel**: Ein Thread läuft durch die Verzeichnisse und reicht
  Stapel von 64 Kacheln über eine begrenzte Warteschlange (2 Stapel je Arbeiter) an
  bis zu 4 Arbeiter-Threads (halbe CPU-Zahl), die je eine Kachel lesen, entpacken und
  dekodieren. Speicher: eine Kachel je Arbeiter plus die Orte.
- **Dubletten**: Derselbe Ort steht in vielen Kacheln, Zoomstufen und Paketen. Gleicher
  Anzeigename + Abstand unter einer Schwelle (Großstadt 25 km, Stadt 5 km, sonst 1,5 km,
  plus Rasterungenauigkeit der Zoomstufe; Länder immer) = ein Ort. Die Koordinate aus der
  höchsten Zoomstufe gewinnt; Einwohner = Maximum.
- **Name**: `name:de`, sonst `name`; ein abweichender Hauptname wird mit angezeigt und ist
  ebenfalls suchbar („Brüssel · Bruxelles - Brussel“).
- **Datenreichweite je Ort** (`zmax`): innerhalb der Paketausdehnung die höchste
  Zoomstufe des Pakets, außerhalb die Zoomstufe, auf der der Ort gefunden wurde. Der Sprung
  geht auf eine Zoomstufe je Art (Land 5, Großstadt 11, Stadt 12, Dorf/Stadtteil 13,
  Weiler/Ortsteil 14, sonst 15), höchstens `zmax`. So zoomt ein Treffer aus der
  Weltübersicht (Paris) nur bis 6.
- **Unterscheidung**: nächste größere Stadt im Umkreis („Dorf bei Bielefeld“, „Stadtteil
  von Köln“); Städte bekommen die Angabe nur, wenn es einen gleichnamigen Ort gibt
  („Neustadt · Stadt bei Lübeck“ / „… bei Freiburg im Breisgau“).

### Suche

- Vergleich auf vereinheitlichtem Text: klein, ohne Akzente, ß → ss, Satz- und
  Trennzeichen → Leerzeichen. Jeder Name steht zweimal im Index, mit ä → a und mit
  ä → ae; die Anfrage wird ebenso zweifach geprüft. Damit finden „Köln“, „Koeln“, „koln“
  Köln, ohne dass „Neuenk…“ Neunkirchen findet. (Nicht gefunden wird „Bad Oyn“ für „Bad
  Oeynhausen“ – dort steht im Namen wirklich „oe“.)
- Präfix eines Wortanfangs; Leerzeichen und Bindestriche zählen nicht („bad oeyn“,
  „Bad-Oeyn“, „badoeyn“, „oeynh“ finden Bad Oeynhausen; „hausen“ nicht).
- Reihenfolge: Bedeutung der Art (Land/Großstadt, Stadt, Dorf/Stadtteil, Weiler/Ortsteil,
  Viertel/Hof, Flurname), dann ganzer Name vor Teil, Einwohner, Wortanfang vor späterem
  Wort, Alphabet. Höchstens 20 Treffer (`limit`, max. 50). Lineare Suche über alle
  Schlüssel: ~10 ms bei 600 000 Orten.

### Schnittstelle

- `GET /api/search?q=…` (§6): `[{"title":"Bielefeld","snippet":"Großstadt",
  "url":"/karte/?ziel=52.01910,8.53100#11/52.01910/8.53100"}]`. `url` beginnt mit dem
  `--base-path`. Während des Aufbaus: **503** mit `Retry-After: 2` und `[]`.
- `GET /api/orte?q=…` (für die eigene Oberfläche): `{"bereit":true,"treffer":[{"name",
  "zusatz","lon","lat","zoom","url"}]}`; während des Aufbaus `{"bereit":false,…}` → die
  Oberfläche zeigt „Ortsverzeichnis wird vorbereitet …“ und fragt jede Sekunde nach.
- Kartenansicht per Adresse: `#zoom/breite/länge` (MapLibre-Hash, war schon da);
  `?ziel=breite,länge` markiert das Ziel kurz (Ring in Akzentfarbe, ~8 s, ohne
  Animation bei `prefers-reduced-motion`) und wird danach aus der Adresse entfernt.
- Ist ein einzelnes Paket ausgewählt, das den Ort nicht enthält, wechselt die Ansicht auf
  „Alle zusammen“.
- Vorschlagsliste wie im Wiki: eigene Liste (kein `<datalist>`), ARIA combobox/listbox,
  Pfeiltasten, Enter (ohne Auswahl: erster Treffer), Esc (zweimal: auf dem Handy Suche
  zuklappen), Klick daneben/Fokusverlust schließt, höchstens gut 8 Zeilen sichtbar,
  danach Scrollen. Nur Textzeilen, Farben nur über `var(--…)`, CSP unverändert.

### Messwerte (MacBook, Apple Silicon, Release, 4 Arbeiter, Dateien im Seitencache)

| Paket | Größe | Orte | Aufbau neu | aus Zwischenspeicher | Index im RAM | Zwischenspeicher | RSS-Spitze |
|---|---|---|---|---|---|---|---|
| Bielefeld | 23 MB | 656 | 0,05 s | < 0,02 s | < 1 MB | 12 KB | 10 MB |
| Bremen | 23 MB | 783 | 0,02 s | < 0,02 s | < 1 MB | 14 KB | 10 MB |
| Welt (z0–6) | 45 MB | 6 217 | 0,1 s | < 0,02 s | < 1 MB | 132 KB | 12 MB |
| NRW | 883 MB | 44 051 | 0,4 s | < 0,02 s | 3 MB | 615 KB | 21 MB |
| Deutschland (z0–14) | 2,5 GB | 215 858 | 1,9 s | 0,3 s | 15 MB | 3,0 MB | 51 MB |
| Europa (z0–10) | 1,4 GB | 299 447 | 3,0 s | 0,3 s | 21 MB | 4,6 MB | 69 MB |
| alle 23 Pakete | 11 GB | 604 244 | 10,6 s | 0,9 s | 43 MB | 16 MB | 154 MB |

(RSS = ganzer Prozess; ohne Ortsverzeichnis ~10–13 MB.) Einfädig braucht Deutschland
gut 5 s; bei kaltem Seitencache kommt das Lesen der 1,7 GB Kacheldaten (z0–13) dazu.

**Entscheidung**: Aufbau beim Start **im Hintergrund**, zwischengespeichert, wenn
`--daten` da ist (`<daten>/orte/<paket>.orte`: Kennung aus Dateiname, Größe, Änderungszeit
und `SCAN_MAX_ZOOM`, dann gzip; ändert sich das Paket oder ist die Datei kaputt, wird neu
gebaut). Ohne `--daten` ist der Neuaufbau für einzelne Pakete billig genug (≤ 3 s) und
das Modul funktioniert genauso. Die Karte ist während des Aufbaus sofort bedienbar (eigener
Thread; geprüft: Zoom-Knopf reagiert, `/api/search` antwortet 503).

### Grenzen

- Bundesländer/Regionen: In den Paketen (Protomaps-Build 2026-11) gibt es keine Punkte
  mit `kind=region` – nicht suchbar. Länder nur aus den niedrigen Zoomstufen (Name und
  Mittelpunkt aus Natural Earth).
- Orte, die erst ab Zoom 14 in den Kacheln stehen (≈ 0,5–2,5 %, fast nur Flurnamen),
  fehlen. Postleitzahlen und Ortsteile ohne eigenen OSM-Punkt fehlen ebenfalls.
- Detailpakete enthalten auf niedrigen Zoomstufen Kacheln weit über ihr Gebiet hinaus;
  daher findet z. B. das Bielefeld-Paket allein auch Paris (Sprung dann nur bis Zoom ~5).
- Gleichnamige Großstädte (Birmingham GB/US) haben keine Unterscheidung (kein Land je Ort).
- Die Umlaut-Toleranz gilt in eine Richtung: „ö“ in der Eingabe findet „oe“ im Namen und
  umgekehrt, aber „o“ findet kein „oe“.
- Zwischenspeicher von Paketen, die nicht mehr geladen werden, bleiben liegen (klein).

### Nächster Schritt: Straßensuche (eingeschätzt, nicht umgesetzt)

Mit demselben Verfahren machbar: Die Schicht `roads` hat `name` (und `name:de`) ab Zoom
~12, vollständig auf der höchsten Stufe. Gemessen (z14, ein Eintrag je Name und z12-Kachel
≈ 5–10 km): **NRW 233 000 Einträge / 109 000 Namen, 1,1 s; Deutschland 1,4 Mio. Einträge
/ 500 000 Namen, 7,3 s einfädig (~2 s mit 4 Threads)**. Index etwa 6–7× so groß wie das
Ortsverzeichnis: ~90–100 MB RAM für Deutschland in der jetzigen Form, Zwischenspeicher
~20 MB gzip. Sinnvoll erst mit kompakterem Index (sortierte Schlüssel statt Zeichenketten
je Eintrag, Treffer nach Ort gruppieren: „Hauptstraße · Bielefeld“) und Nachladen nur auf
Anfrage. Hausnummern: nur `addr_housenumber` an Gebäuden, ohne Straßennamen – eine
Adresssuche bräuchte eine räumliche Zuordnung zur nächsten Straße (ungenau) oder ein
eigenes Adresspaket beim Paketbau.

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
206/416, `ETag`, `If-Range`, `If-None-Match`, `HEAD`. Für die Auslieferung liest
der Server selbst nur den 127-Byte-Kopf (Ausdehnung, Zoomstufen, Kacheltyp) und die
Metadaten (Namensnennung); für das Ortsverzeichnis zusätzlich Verzeichnisse und Kacheln
(siehe „Ortssuche“).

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
| eigene Oberfläche (`web/`) | – | MIT OR Apache-2.0 | 27 KB | – |

Schriften: zwei Schnitte (Regular für alles, Medium für große Orte und Länder),
je sechs Unicode-Bereiche: 0–255 (Latin-1, Deutsch), 256–511 und 512–767
(Latin Extended A/B: Polnisch, Tschechisch, Rumänisch …), 768–1023 (Griechisch),
1024–1279 (Kyrillisch), 8192–8447 (Satzzeichen wie – „ “ …). Nicht mitgeliefert
(z. B. Vietnamesisch, Arabisch): Der Server antwortet mit einer leeren Glyphen-Datei,
diese Zeichen fehlen dann. Chinesisch/Japanisch/Koreanisch zeichnet MapLibre mit
der Systemschrift. Kursiv (für Gewässer üblich) wurde zugunsten der Größe weggelassen.
Größe des Release-Binaries (macOS arm64): ca. 2,2 MB (2 223 072 Byte mit Ortssuche).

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

Kartendaten gehören nicht ins Repo. Für Tests erzeugen die Tests synthetische
PMTiles-Dateien: nur Kopf + Füllbytes (Range-Auslieferung, kaputtes Paket) bzw. mit
echten Verzeichnissen (auch Blattverzeichnis) und handgebauten Vektorkacheln (Ortssuche).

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

- **Ortssuche** (umgesetzt, siehe oben). Für den Zwischenspeicher fehlt noch die
  Einbindung: `[package.metadata.funkloch] data_dir = true` im Cargo.toml des Moduls,
  damit `make-module.sh` `data_dir = true` in `module.toml` schreibt und der Launcher
  `--daten <datenverzeichnis>/moduldaten/funkloch-karte` übergibt. Ohne das läuft alles,
  nur ohne Zwischenspeicher. (Bewusst noch nicht gesetzt: Mit `data_dir = true` weist
  der Launcher im Info-Bereich und beim Entfernen auf liegenbleibende Moduldaten hin –
  das sollte zusammen mit dem Launcher entschieden werden. Ältere Launcher ignorieren das
  Feld; das Modul läuft dann ohne `--daten`.)
- **Straßensuche**: siehe „Nächster Schritt“ oben.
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
