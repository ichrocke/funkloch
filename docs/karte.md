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
  stderr übersprungen, das Modul startet trotzdem. Dateien mit der Endung `.adressen`
  (auch in einem Ordner) sind keine Karten, sondern Adresspakete für die Suche mit
  Hausnummer (siehe „Hausnummern“); `module.toml`: `accepts_packs = ["pmtiles",
  "adressen"]` (aus `packaging/module.list`).
- Auf stdout steht genau eine Zeile: `{"event":"ready","url":"http://127.0.0.1:<port>/"}`.
  Alle anderen Meldungen gehen nach stderr.
- `GET /health` → `{"status":"ok","version":"…"}`.
- `GET /api/search?q=…[&limit=n]` → Orts- und Straßensuche im einheitlichen Format
  `[{"title","snippet","url","art"}]` (Suchformat 1, `docs/suche.md`; `art` = `ort`, `strasse`,
  `adresse` oder `eigener-ort`; `/health` meldet `"suche": 1`; siehe „Ortssuche“ und „Straßensuche“ unten).
- `--daten <ordner>` (optional, vom Launcher bei `data_dir = true`): Zwischenspeicher
  des Orts- und Straßenverzeichnisses (`<daten>/orte/`). Ohne die Option wird das
  Ortsverzeichnis bei jedem Start im Arbeitsspeicher neu aufgebaut, das
  Straßenverzeichnis nur für kleine Pakete (siehe „Straßensuche“).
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
- `GET /api/orte?q=…` (für die eigene Oberfläche): `{"bereit":true,"strassen":"bereit",
  "treffer":[{"art":"ort","name","zusatz","lon","lat","zoom","url"}, …]}` (Straßen siehe
  unten); während des Aufbaus `{"bereit":false,…}` → die Oberfläche zeigt
  „Ortsverzeichnis wird vorbereitet …“ und fragt jede Sekunde nach.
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
- Zwischenspeicher von Paketen, die nicht mehr geladen werden, werden seit 0.2.1 nach
  dem Aufbau entfernt (siehe „Straßensuche“).

## Straßensuche (seit 0.2.1)

Im selben Suchfeld: „Detmolder Str“ → „Detmolder Straße · Straße in Bielefeld-Sieker“.
Auswahl zeigt die ganze Straße (Ausschnitt auf ihre Ausdehnung) und markiert kurz einen
Punkt auf der Straße. Orte stehen immer vorn, Straßen darunter (mit Trennlinie und dem
Zusatz „Straße in …“; auf schmalen Bildschirmen kurz „in Bielefeld-Sieker“, damit der
Ort sichtbar bleibt). Vollständig offline, Pakete müssen nicht neu gebaut werden.

### Quelle und Zoomstufe

Schicht `roads` der Protomaps-Basemap (v4): Linien mit `name`/`name:de`, `kind`
(`highway`, `major_road`, `minor_road`, `path`, `other`, `rail`, `aeroway` …) und
`kind_detail`. Gezählt (benannte Linien, Bielefeld-Paket):

| Zoom | Kacheln | Objekte | verschiedene Namen | was fehlt |
|---|---|---|---|---|
| 13 | 56 | 1 818 | 206 | alle Wohnstraßen (nur Haupt- und Durchgangsstraßen benannt) |
| 14 | 224 | 12 049 | 3 933 | 5 kleine Straßen (z. B. „Mohrunger Straße“, „Menkeweg“) |
| 15 | 868 | 18 661 | 3 871 | – (weniger Namen nur, weil z14-Kacheln weiter über den Rand reichen) |

NRW: z14 15 455 Kacheln / 107 570 Namen, z15 60 742 Kacheln / 106 999 Namen (+ einige
kleine Straßen, weniger Überhang). **Entscheidung**: Je Paket die höchste Zoomstufe bis 15
(`scan_zoom`), mindestens 14. Bundesländer, Städte: z15; Deutschland (bis z14): z14 –
dort fehlen die ~0,1 % Straßen, die erst auf z15 stehen. Welt (z6), Europa (z10) und DACH
(z13) liefern **keine** Straßen (auf z13 fehlen die Wohnstraßen; lieber gar keine als eine
scheinbar vollständige, aber lückenhafte Straßensuche). Genommen werden benannte Linien
außer `rail`, `aeroway`, Bahnsteigen, Haltestellen, Rastplätzen; dazu Plätze, die nur als
Fläche eingetragen sind (`pois` mit `kind=pedestrian`).

### Zusammenführen (`src/strassen.rs`)

- **Je Kachel**: Linien dekodieren (eigener MVT-Leser, jetzt mit ganzer Geometrie),
  gleichnamige Linien der Kachel, die weniger als 300 m auseinander liegen, zu einem Stück
  zusammenfassen: Ausdehnung, Länge, Mitte (halbe Länge) des längsten Teilstücks.
- **Ort je Stück** (aus dem fertigen Ortsverzeichnis): kleinste Bewertung
  Abstand / Radius, Radius nach Art und Einwohnern (Großstadt 3 km + √Einw./150, Stadt
  1,5 km + …, Dorf 1 km, Stadtteil 1,2 km, Weiler 0,4 km), höchstens 3; Stadtteile zählen
  zu ihrer Stadt (`parent` aus dem Ortsverzeichnis). Ohne passenden Ort: keiner.
- **Straße** = gleicher Name + gleicher Ort + Abstand der Ausdehnungen ≤ 1 km (ohne Ort:
  250 m). „Hauptstraße“ gibt es im Deutschland-Paket 7 208-mal (dazu 39 „Hauptstrasse“) – jede Ortslage einzeln;
  eine Straße durch mehrere Orte (z. B. Herforder Straße: Bielefeld, Leopoldshöhe, Enger,
  Herford) ergibt je Ort einen Treffer. Ein letzter Durchgang führt Stücke zusammen, die
  erst über ein später gelesenes Stück zusammenhängen.
- **Punkt**: die Mitte eines ausreichend langen Stücks (≥ ¼ des längsten, höchstens
  100 m verlangt), die der Mitte der Ausdehnung am nächsten liegt – liegt also auf der
  Straße, nicht daneben und nicht am Ende. **Ortsteil** für die Anzeige („Bielefeld-Sieker“):
  nächster Stadtteil dieser Stadt am Punkt.
- **Speicher beim Aufbau**: Straße 44 Byte (Punkt und Ausdehnung in Mikrograd, Längen als u16;
  die Punkte aller Stücke werden gesammelt und erst am Ende gewählt, damit die
  Reihenfolge der Kacheln nichts ändert), in Blöcken zu 32 768 (kein Umkopieren beim Wachsen);
  Namen in einem Text mit offener Adressierung (4 Byte je Platz). Streamend und parallel
  wie beim Ortsverzeichnis (bis 4 Arbeiter, begrenzte Warteschlange). Obergrenzen:
  8 Mio. Straßen, 4 Mio. Namen, Name ≤ 200 Byte, Linie ≤ 1 Mio. Punkte.

### Index (Datei `<daten>/orte/<paket>.strassen`)

Kennung `FUNKLOCH-STRASSEN-2` + Paketkennung (Name, Größe, Änderungszeit, Zoomstufe),
Kopf mit Abschnitten, CRC-32 über Kopf und Daten. Abschnitte:

| Abschnitt | Inhalt | liegt |
|---|---|---|
| Datensätze | je Straße: Ort, Ortsteil (Nummern), Punkt relativ zum Ort (1e-5°, ~1 m), Ausdehnung um den Punkt (4 × 1e-4°, aufgerundet) – Varints, nach Namen gruppiert | Platte |
| Namen | sortiert, frontkodiert, Blöcke zu 16; je Name Länge seiner Datensätze | Platte |
| Schlüssel | jeder Wortanfang jedes vereinheitlichten Namens ohne Leerzeichen (beide Umlautformen, ohne Füllwörter wie „am“, „der“), sortiert, frontkodiert, Blöcke zu 64; je Schlüssel Namensnummer und Wortnummer | Platte |
| Orte | Name, Art, Einwohner, Punkt der bezogenen Orte und Ortsteile | RAM |
| Blockverzeichnisse | Offsets der Namens- und Schlüsselblöcke, erster Schlüssel je Block | RAM |

Suchen: Binärsuche im ersten Schlüssel je Block (RAM), dann nur die passenden Blöcke,
Namen und Datensätze positionsbasiert lesen (`read_at`/`seek_read`, kein mmap, geht
unter Windows). Beim Öffnen wird die Datei einmal ganz gelesen (Prüfsumme, ~20 ms bei
31 MB im Seitencache). Anderes Paket, andere Zoomstufe, anderes Format, gekürzte oder
veränderte Datei → verworfen und neu gebaut (Hilfsdatei, dann umbenennen). Nach dem
Aufbau werden Zwischenspeicher (`*.orte`, `*.strassen`, `*.tmp`) von Paketen entfernt,
die nicht mehr geladen sind.

**Ohne `--daten`**: Der Index entsteht im Arbeitsspeicher (gleiches Format), aber nur
für Pakete bis zusammen 40 000 Kacheln (auf Zoom 14 umgerechnet) bzw. 16 MB Index
(vorab über die Kachelzahl geschätzt: NRW 15 200 → 5,8 MB, Bayern 28 000 → 6,1 MB,
Deutschland 161 000 → 31 MB). Größere Pakete werden ausgelassen, die Vorschlagsliste sagt dezent „Straßen
großer Kartenpakete fehlen (kein Datenordner)“. Begründung: Deutschland bräuchte bei jedem
Start 6–19 s und gut 30 MB zusätzlich; mit `data_dir = true` (im Cargo.toml des Moduls
gesetzt) übergibt der Launcher `--daten`.

### Suche

- Vereinheitlichung wie bei Orten (klein, ohne Akzente, ß → ss, Trennzeichen → Leerzeichen,
  Umlaute zweifach), dazu am Wortende „straße“/„strasse“/„str.“ → „str“ und „platz“/„pl.“
  → „pl“; das letzte Wort darf ein angefangenes „stra…“/„pla…“ sein. Damit finden
  „detmolder str“, „Detmolder Str.“, „Detmolderstr“, „detmolder stra“ die Detmolder Straße,
  „jahnpl.“ den Jahnplatz. Leerzeichen und Bindestriche zählen nicht.
- „Straße Ort“ und „Straße, Ort“: zusätzlich zur ganzen Eingabe als Straßenname wird an
  den letzten Leerzeichen (bzw. am Komma) in Straße + Ort geteilt; der Ort muss mit einem
  Wortanfang des Ortes oder Ortsteils passen („hauptstr bielefeld“, „hauptstr brackwede“).
- Reihenfolge: ganzer Name vor Anfang, mit Ort eingegrenzt vor ohne, Wortanfang vorn vor
  späterem Wort, dann Nähe zur Kartenmitte (`bei=breite,länge`, Stufen <1, <3, <7, <15 km
  …), dann Ortsgröße (Art, Einwohner), dann genauer Abstand, Alphabet. Ohne Kartenmitte:
  Ortsgröße. Doppel aus mehreren Paketen (und Stücke, die gleich aussähen: gleicher Name,
  Ort und Ortsteil unter 10 km) erscheinen einmal.
- Orte zuerst, dann Straßen; von `limit` (20) bleiben bis zu 5 Plätze für Straßen frei,
  wenn es mehr passende Orte gibt.
- Grenzen je Anfrage (kurze Eingaben wie „am“ träfen sonst Hunderttausende): 60 000
  Schlüssel, 6 000 Namen, 120 000 Datensätze; bei ≤ 3 Zeichen 1 500 Namen / 20 000
  Datensätze. Kandidaten ohne eigene Zeichenketten, nur die besten 4 × `limit` bleiben.

### Schnittstelle

- `/api/orte`: Straßen als `{"art":"strasse","name","zusatz":"Straße in Bielefeld-Sieker",
  "kurz":"in Bielefeld-Sieker","lon","lat","zoom","zmax","bbox":[w,s,o,n],"url"}`
  (`zoom`: passend für ~480 × 320 px, `zmax`: Zoomstufe des Pakets); dazu
  `"strassen":"bereit"|"aufbau"|"teilweise"`. Die Oberfläche übergibt die Kartenmitte
  (`bei=`), passt den Ausschnitt an `bbox` an (höchstens bis `zmax`, darüber würde nur
  vergrößert) und markiert den Punkt. Während des Aufbaus zeigt die Liste unten dezent „Straßen werden
  vorbereitet …“ und fragt alle 3 s nach; Orte gibt es schon.
- `/api/search`: Straßen im einheitlichen Format, `snippet` „Straße in …“, `url` mit
  `--base-path`, `?ziel=` auf dem Punkt der Straße, Hash auf die Mitte der Ausdehnung.
  Während des Straßenaufbaus nur Orte (200).

### Messwerte (MacBook, Apple Silicon, Release, 4 Arbeiter, Dateien im Seitencache)

Aufbau = Straßenverzeichnis neu (nach dem Ortsverzeichnis); RSS = ganzer Prozess
(ohne Straßen siehe Messwerte der Ortssuche: Deutschland ~50 MB, alle ~154 MB);
„Index im RAM“ = Orte und Blockverzeichnisse der Straßenindizes; Suche = `/api/orte`
mit Orten und Straßen, 3. Lauf, Spanne über „Detmolder Straße“, „detmolder str“,
„Hauptstraße“, „hauptstr bielefeld“, „Bahnhofstr“, „Mühlenweg“, „Marktplatz“, „am“, „ha“.

| Paket (Zoom) | Kacheln | Straßen | Namen | Aufbau | RSS-Spitze Aufbau | RSS Betrieb* | Index im RAM | Datei | Suche |
|---|---|---|---|---|---|---|---|---|---|
| Bielefeld (z15) | 868 | 4 778 | 3 864 | 0,04 s | 13 MB | 8 MB | 15 KB | 161 KB | 0,5–0,7 ms |
| Bremen (z15) | 953 | 6 896 | 6 040 | 0,05 s | 13 MB | 8 MB | 30 KB | 265 KB | 0,4–0,7 ms |
| NRW (z15) | 60 742 | 228 458 | 106 999 | 1,3 s | 38 MB | 16 MB | 0,9 MB | 5,8 MB | 1,2–4,2 ms |
| Deutschland (z14) | 161 358 | 1 373 276 | 490 343 | 6,3 s | 143 MB | 50 MB | 6,8 MB | 31,5 MB | 3,9–8,1 ms |
| alle 21 (18 mit Straßen) | 821 051 | 2,85 Mio.** | – | 15,5 s | 267 MB | 155 MB | 14,7 MB | 68,8 MB | 9,7–30,6 ms |

\* aus dem Zwischenspeicher gestartet; nach den Suchen +1–5 MB. Öffnen der Indizes
(einschließlich Prüfsumme): 17 ms (Deutschland), 38 ms (alle).
\** Summe über die Pakete; dieselbe Straße steht in Deutschland, Bundesland und Stadt,
die Suche zeigt sie einmal.

Gegen die Richtwerte: Aufbau Deutschland 6,3 s (< 60 s; bei stark ausgelastetem Rechner
bis 19 s gemessen), zusätzlicher RAM im Betrieb 6,8 MB (< 30 MB), Datei 31,5 MB
(< 40 MB), Suche ≤ 8 ms (< 50 ms; alle 21 Pakete ≤ 31 ms). Die RSS-Spitze beim ersten
Aufbau für Deutschland liegt bei ~140 MB (Orte-Aufbau allein ~60 MB; vor der
Speicheroptimierung 181 MB). Ohne Datenordner: NRW wird bei jedem Start in 1,1 s gebaut
und liegt mit 6,7 MB im Arbeitsspeicher (RSS 46 MB, weil die Speicherverwaltung den
Aufbau-Speicher behält); Deutschland wird ausgelassen.

### Grenzen

- **Unbenannte Straßen** (Feldwege, Zufahrten) und Straßen nur mit Nummer (`ref`, z. B.
  „B 61“ ohne Namen) sind nicht suchbar.
- **Zoomstufen**: Deutschland (z14) fehlen die ~0,1 % kleinen Straßen, die erst auf z15
  stehen (gefunden mit Bundesland- oder Stadtpaket); DACH, Europa, Welt: keine Straßen.
- **Ortszuordnung** ohne Gemeindegrenzen (die Pakete haben keine): nächster Ort nach
  Größe. An Gemeindegrenzen und bei eingemeindeten Dörfern kann der Ort danebenliegen; der
  Ortsteil kommt aus dem Ortsverzeichnis und erbt dessen Fehler (Nienhagen gilt dort als
  Stadtteil von Bielefeld). Eine lange Straße innerhalb eines Ortes trägt den Ortsteil ihres
  Punktes.
- **Punkt**: Mitte eines Kachelstücks nahe der Mitte der Ausdehnung, nicht die exakte
  Mitte der Straße.
- Die Zahl der Straßen schwankt zwischen zwei Aufbauten um wenige Einträge (Reihenfolge
  der parallel gelesenen Kacheln beim Zusammenführen).
- Auf macOS behält die Speicherverwaltung nach dem ersten Aufbau freigegebenen Speicher
  eine Weile (gemessen: Deutschland 99–142 MB statt ~50 MB bis zum nächsten Start bzw. bis
  das System ihn zurückholt); aus dem Zwischenspeicher gestartet tritt das nicht auf.

### Hausnummern (seit 0.2.3: Format, Bauwerkzeug, Leser und Suche)

Die Kartenpakete enthalten Hausnummern nur als `addr_housenumber` an Gebäuden (Schicht
`buildings`) – ohne Straßennamen und ohne Adresspunkte ohne Gebäude. Deshalb gibt es ein
**eigenes Adresspaket je Gebiet** (`<gebiet>.adressen`), gebaut aus einem OSM-Auszug
(`.osm.pbf`, Geofabrik) mit `tools/funkloch-adressen`. Lizenz der Daten: ODbL,
„© OpenStreetMap-Mitwirkende“ (steht im Kopf jeder Datei).

**Zuordnung zur Straßensuche:** Das Adresspaket verweist nicht auf Nummern des
Straßenindex (der wird je Kartenpaket neu gebaut und hat keine stabilen Schlüssel). Die
Suche ordnet über den vereinheitlichten Straßennamen (`strassen::canon(name, false)`,
dieselbe Funktion wie die Straßensuche) und die Lage zu: Gruppen mit gleichem
vereinheitlichtem Namen, deren Ausdehnung die um ~100 m erweiterte Ausdehnung der
gefundenen Straße schneidet; danach jede Adresse einzeln gegen denselben Bereich.

#### Was gesammelt wird (`tools/funkloch-adressen`, Messung an Bremen und Regierungsbezirk Detmold)

- Punkte und Wege mit `addr:housenumber`; Straße aus `addr:street`, sonst `addr:place`,
  sonst aus einer `associatedStreet`-Relation (deren `name`); ohne all das verworfen
  (gezählt). PLZ (`addr:postcode`) und Ort (`addr:city`) sind keine Pflichtfelder (in
  Bremen fehlt die PLZ bei 15 %).
- Position: Punkt selbst; bei Wegen (Gebäuden) der Mittelwert von höchstens 8 gleichmäßig
  verteilten Knoten des Umrisses (spart beim Bau Arbeitsspeicher, liegt im Gebäude).
  Relationen mit Hausnummer (Multipolygon-Gebäude, ~0,1 %) werden noch verworfen und
  gezählt; `addr:interpolation`-Linien ebenso.
- Dubletten (3–5 %, meist Adresspunkt + Gebäude): gleiche Straße, PLZ und Hausnummer
  (klein, ohne Leerzeichen) und weniger als 300 m voneinander entfernt → nur einer bleibt,
  Punkt vor Weg vor Relation.

#### Dateiformat `FUNKLOCH-ADRESSEN-1` (`src/adressen.rs`)

Alle Zahlen als Varint (LEB128), vorzeichenbehaftete als ZigZag; Koordinaten in 1e-5°
(~1 m). Aufbau:

| Teil | Inhalt | liegt |
|---|---|---|
| Kennung | `FUNKLOCH-ADRESSEN-1\n` (20 Byte) | – |
| Kopf | 16 × u64 (little-endian): Offset und Länge von Kopftext, Orten, Verzeichnisblöcken, Blockindex, Adressdaten; Zahl der Adressen, Gruppen, Blöcke, Orte; CRC-32; Dateilänge | RAM |
| Kopftext | UTF-8, Zeilen `schluessel=wert`: `gebiet`, `stand` (Zeitstempel des OSM-Auszugs), `quelle`, `lizenz`, `werkzeug` | RAM |
| Orte | sortierte Liste der Ortsnamen (`addr:city`), frontkodiert | RAM |
| Blockindex | je Verzeichnisblock: erster vereinheitlichter Name, Länge des Blocks | RAM |
| Verzeichnisblöcke | je Block bis 32 Gruppen, sortiert nach (vereinheitlichter Name, Name, PLZ, Ort); Blockkopf: Zahl der Gruppen, Anfang ihrer Adressdaten; je Gruppe: Straßenname wie in OSM (frontkodiert gegen die vorige Gruppe; den vereinheitlichten Namen berechnet der Leser), PLZ als Text, Ortsnummer, Ausdehnung (West/Süd absolut, Breite/Höhe), Zahl der Adressen, Länge der Adressdaten | Platte |
| Adressdaten | je Gruppe hintereinander, nach Hausnummer sortiert: Hausnummer, Position als Differenz zur vorigen (erste zur Südwestecke der Gruppe) | Platte |

- **Gruppe** = (Straßenname, PLZ); ohne PLZ zusätzlich nach Ort getrennt. Der Ort einer
  Gruppe ist der häufigste `addr:city`-Wert ihrer Adressen.
- **Hausnummer**, Kennung in den unteren 2 Bit: `0` Zahl (Differenz zur vorigen Zahl der
  Gruppe), `1` Zahl + Zusatz aus 1–3 Buchstaben (`12a`, `69A`, „12 a“ → `12a`; Differenz
  wie bei `0`, dann der Zusatz), `2` Rohtext (Bereiche `61 - 63`, Listen `1;3`, `58/59`,
  `50a-c`, `Anleger 1`, …, Länge und Text, unverändert). Zahlen bis 999 999.
- **Prüfsumme** CRC-32 über alles hinter dem Kopf und den Kopf ohne das Prüfsummenfeld
  (wie beim Straßenindex); beim Öffnen einmal ganz gelesen.
- **Robustheit:** falsche Kennung, falsche Dateilänge, Abschnitte außerhalb der Datei,
  falsche Prüfsumme → Fehler beim Öffnen. Alle Längen und Anzahlen werden vor dem Anlegen
  von Speicher gegen die Größe ihres Abschnitts geprüft (höchstens 64 MB je Lesezugriff),
  Fehler beim Dekodieren sind Fehler, nie ein Absturz.
- **Arbeitsspeicher des Lesers:** Kopf, Orte und Blockindex – Größenordnung 1 Byte je
  Gruppe für den Index (erster Name je 32 Gruppen, ~20 Byte) plus die Ortsliste:
  Deutschland mit geschätzt 1–2 Mio. Gruppen ≈ 1–2 MB. Eine Abfrage liest nur die Blöcke
  zum Namen und die Adressdaten der passenden Gruppen (`read_at`/`seek_read`, kein mmap).

#### Leser (`funkloch_karte::adressen`)

- `Adressen::oeffnen(pfad)` / `aus_bytes(vec)`; `kopf()`, `anzahl()`, `gruppen_anzahl()`.
- `gruppen(name, bereich)`: Gruppen zum Straßennamen (vereinheitlicht wie die
  Straßensuche), optional nur die, deren Ausdehnung `bereich` [West, Süd, Ost, Nord]
  schneidet; `erweitert(ausdehnung, 100.0)` erweitert die Ausdehnung einer Straße um 100 m.
- `adressen(&gruppe)`: alle Adressen einer Gruppe.
- `suchen(&gruppen, "12", bereich)`: Rangfolge `Genau` („12“) vor `GleicheZahl` („12a“) vor
  `Enthalten` (Bereich „10-14“, Liste „11;12“, „58/59“, „50a-c“, „Anleger 1“); gibt es
  davon nichts, je Gruppe die nächstliegende Nummer als `Naechste(abstand)` (gleiche
  Straßenseite – gerade/ungerade – bevorzugt). Eine Abfrage für „12“ mit Zusatz („12 a“)
  findet „12a“ genau und „12“ als `GleicheZahl`.
- Angebunden in `src/hausnummern.rs` (siehe „Suche mit Hausnummer“).

#### Suche mit Hausnummer (`src/hausnummern.rs`)

**Adresspaket finden:** Der Launcher übergibt jede Datei eines installierten Pakets,
deren Endung das Modul annimmt, als `--pack`. `hausnummern::trennen` nimmt die
`.adressen`-Dateien heraus; ein eigener Thread öffnet sie nacheinander (Prüfsumme
über die ganze Datei, Regierungsbezirk Detmold 10–16 ms). Mehrere Adresspakete
(Gebiete) gleichzeitig gehen; eine unbrauchbare Datei wird mit Grund auf stderr
gemeldet („Adresspaket „x“ übersprungen, Hausnummernsuche dafür nicht möglich: …“),
alles andere läuft weiter. Bis das Öffnen fertig ist, sucht die Suche ohne Hausnummern.

**Eingabe zerlegen** (`zerlegen`): „Straße Nr“ oder „Straße Nr, [PLZ] Ort“. Die
Hausnummer ist das letzte Stück vor dem Komma bzw. am Ende und beginnt mit einer Ziffer
(höchstens sechs Ziffern, kein Punkt am Ende): „Musterstraße 12“, „Musterstr. 12a“,
„Musterstraße 12 a, Bielefeld“ (→ „12a“), „Am Markt 3-5“, „Am Markt 3 - 5“, „12/1“; ein
„Nr.“ davor fällt weg; eine vier- oder fünfstellige Zahl am Anfang des Ortsteils gilt
als PLZ („…, 33602 Bielefeld“). Keine Deutung bei „12 Musterstraße“ (Zahl vorn),
„Straße des 17. Juni“ (Zahl mitten im Namen, „17.“ ist eine Ordnungszahl), nur einer
Zahl oder einem Straßenteil mit weniger als zwei Buchstaben („B 61“).

**Suchen** (`suchen`): Die bisherige Suche mit der ganzen Eingabe läuft immer. Gibt es
eine Deutung und ein Adresspaket, fragt die Hausnummernsuche zusätzlich die
Straßensuche nach dem Straßenteil (mit Ort, falls angegeben; 8 Straßen). Passen
Straßen mit ganzem Namen, zählen nur diese, sonst angefangene Namen am Wortanfang
(„detmolder 12“), nie spätere Wörter („Weg“ in „Van-Randenborgh-Weg“). Je Straßenstück:
Ausdehnung um 100 m erweitert, Gruppen gleichen vereinheitlichten Namens darin (mit
PLZ nur passende oder solche ohne PLZ), `suchen(gruppen, nummer, bereich)`. So landet
„Hauptstraße 12“ in Bielefeld und in Herford je bei der Straße ihres Ortes.

- Güte: `Genau` („12“) vor `GleicheZahl` („12a“ für 12, „12“ für 12a) vor `Enthalten`
  („10-14“, „11;12“), höchstens 4 je Straßenstück; dieselbe Nummer unter 30 m
  Abstand (zwei Stücke oder zwei Pakete) nur einmal.
- **Ausweichtreffer** (`Naechste`): nur bei ganzem Straßennamen und nur, wenn es an
  derselben Straße (Name + Ort) keinen besseren Treffer gibt; dann der nächstliegende
  über alle Stücke (Abstand, gleiche Straßenseite, kleinere Nummer). In der Liste:
  „Jahnplatz 11“ / „Nr. 99 nicht gefunden – nächste: 11, 33602 Bielefeld“.
- Straßen mit ganzem Namen ohne jede Adresse in der Nähe erscheinen als Straße
  (wie ohne Hausnummer, nur dass die Nummer die Straße nicht mehr versteckt).
- Ohne Adresspaket ändert sich nichts (Test gegen die alte Zusammenstellung).

**Reihenfolge** (`zusammenstellen`, `limit` gilt für alles): Ohne Adresstreffer wie
bisher (Orte, dann Straßen, bis zu 5 Plätze für Straßen). Mit Adressen an Straßen mit
ganzem Namen: zuerst Straßen, deren Name der ganzen Eingabe entspricht („Weg 4“ als
echter Straßenname), dann diese Adressen, dann Orte; Adressen an angefangenen Namen
stehen nach den Orten vor den Straßen; ganz hinten Ausweichtreffer und Straßen ohne
Adressen (nicht doppelt).

**Schnittstelle:** `/api/orte` liefert Adressen als
`{"art":"adresse","name":"Detmolder Straße 12","zusatz":"Adresse in 33604 Bielefeld",
"kurz":"in 33604 Bielefeld","lon","lat","zoom":17,"zmax","url","strasse","nummer",
"gesucht","guete":"genau"|"gleiche-zahl"|"enthalten"|"naechste"}` (Ausweichtreffer
ohne `kurz`; ohne PLZ/Ort im Adresspaket der Ort der Straße). `zoom`: 17, höchstens
zwei Stufen über der höchsten Zoomstufe des Pakets (Vektordaten bleiben beim
Vergrößern scharf, die Oberfläche begrenzt zusätzlich auf ihr Maximum = Paket + 3).
`/api/search`: `title` „Detmolder Straße 12“, `snippet` wie `zusatz`, `url` mit Hash
auf das Haus und `?ziel=` für die Markierung. Der `name` ist die **gefundene** Nummer
(beim Ausweichtreffer also „Jahnplatz 11“).

**Quellenhinweis:** „© OpenStreetMap-Mitwirkende“ in der Karte und der Abschnitt
„Kartendaten“ der Lizenzseite decken auch die Adressen ab (dieselbe Quelle, ODbL).
Die Lizenzseite zeigt zusätzlich je geladenem Adresspaket Dateiname, Gebiet,
Datenstand (aus dem Kopf, z. B. 30.11.2026) und Lizenzangabe.

**Gemessen** (Bielefeld-Kartenpaket + `detmold-regbez.adressen`, Debug-Build,
`/api/orte`, zweiter Aufruf): mit Hausnummer 0,7–1,9 ms, ohne Hausnummer 0,7–0,9 ms
(alter Stand 0,6–0,9 ms); Ergebnisse ohne Hausnummer gleich wie vorher.

**Grenzen:**
- Nur so gut wie OpenStreetMap: fehlende Hausnummern ergeben einen Ausweichtreffer
  oder nur die Straße; falsch geschriebene `addr:street` passen nicht zur Straße der Karte.
- Die Straße muss im Straßenverzeichnis stehen (Kartenpaket mit Zoom ≥ 14; „Karte
  Deutschland“ genügt, Übersichtskarten nicht) – Adressen ohne passende benannte
  Straße der Karte (z. B. `addr:place`) sind so nicht auffindbar.
- Ohne Adresspaket gibt es keine Hausnummern (die Kartenpakete selbst haben keine
  Straßennamen an den Hausnummern).
- „Weg 4“: Ist „Weg 4“ eine echte Straße, steht sie vorn; zusätzlich können Adressen
  „Weg… 4“ an Straßen erscheinen, die mit „Weg“ anfangen.
- Hausnummernbereiche in der Eingabe („3-5“) werden als Text verglichen; sonst zählt
  die erste Zahl (→ „Am Markt 3“ als gleiche Zahl).

#### Bauwerkzeug `tools/funkloch-adressen`

```sh
cargo run --release -p funkloch-adressen -- bauen bremen-latest.osm.pbf bremen.adressen
cargo run --release -p funkloch-adressen -- pruefen bremen.adressen [--anzahl 1000]
cargo run --release -p funkloch-adressen -- pruefen bremen.adressen --suche "Obernstraße" 12
```

Eigenes Crate, damit die Abhängigkeit `osmpbf` (MIT OR Apache-2.0, reines Rust) nicht in
das Karten-Modul gelangt; Format und Namensvereinheitlichung nutzt es aus dem
Bibliotheksteil von `funkloch-karte`. Zwei Durchgänge über die PBF-Datei (parallel je
Block), Bericht auf stderr (gelesen, verworfen und warum, Dubletten), gleiche Eingabe
ergibt eine byte-gleiche Datei. Der Datenstand kommt aus dem PBF-Kopf
(`osmosis_replication_timestamp`).

#### Messwerte (MacBook, Apple Silicon, Release, Geofabrik-Auszüge vom 30.11.2026)

| | Bremen | Reg.-Bez. Detmold |
|---|---|---|
| PBF | 21 MB | 137 MB |
| Adressen geschrieben (Dubletten verworfen) | 147 174 (4 574) | 583 747 (19 094) |
| verworfen: Relationen / ohne Straße | 165 / 148 | 350 / 142 |
| Gruppen / Straßennamen | 6 270 / 4 498 | 34 082 / 19 324 |
| Datei | 724 KB = 4,9 Byte je Adresse | 3,07 MB = 5,3 Byte je Adresse |
| davon Adressdaten / Verzeichnis | 3,7 B je Adresse / 28 B je Gruppe | 3,7 B je Adresse / 26 B je Gruppe |
| Bauzeit / Arbeitsspeicher (max. RSS) | 0,4 s / 133 MB | 1,0 s / 291 MB |
| Öffnen mit Prüfsumme | 0,1 ms | 0,4 ms (Seitencache) |
| Leser im Speicher (Blockindex, Orte) | ~5 KB | ~27 KB |
| 1000 zufällige Abfragen (Gruppen + Hausnummer) | 14 ms (14 µs je Abfrage) | 19 ms (19 µs je Abfrage) |
| Prozess `pruefen` gesamt (max. RSS) | 7,5 MB | 7,6 MB |

Hochgerechnet auf Deutschland (~20 Mio. Adressen): Datei ~100–110 MB, Leser ~1–2 MB im
Speicher, Öffnen mit Prüfsumme einmal ~0,1 s im Seitencache. Der Bau braucht grob
200–250 Byte je Adresse (Detmold), für Deutschland also ~5 GB – auf einem Rechner mit
wenig Speicher besser je Bundesland bauen.

#### Grenzen

- Gruppen ohne PLZ und ohne Ort können weit verstreut liegen (Detmold: „Detmolder
  Straße“ ohne PLZ, 12 Adressen über 50 km). Die Suche prüft deshalb jede Adresse
  einzeln gegen den Bereich um die gefundene Straße.
- Relationen mit Hausnummer (Multipolygon-Gebäude) fehlen noch (Bremen 165, Detmold 350).
- Die Zuordnung hängt an `canon(name, false)`: ändert sich die Vereinheitlichung der
  Straßensuche, müssen die Adresspakete neu gebaut werden (Blockindex und Sortierung).

## Koordinaten (seit 0.2.3, `src/koordinaten.rs`)

Ein Klick/Tipp auf die Karte (oder der Knopf mit dem Fadenkreuz für die Kartenmitte)
öffnet die Tafel „Punkt“: Dezimalgrad, Grad-Minuten-Sekunden, UTM und MGRS/UTMREF
(10 m oder 1 m, gemerkt im Browser), jeweils mit „Kopieren“ (ohne sicheren Kontext,
also im Heimnetz über `http://`, über ein verstecktes Textfeld). `?punkt=lat,lon` in der
Adresse öffnet die Tafel gleich für diesen Punkt. Gerechnet wird **nur im Server**; die
Oberfläche rechnet nichts selbst.

- **Projektion:** Transversale Mercator nach den Krüger-Reihen in der Form von Karney
  (2011, „Transverse Mercator with an accuracy of a few nanometers“, Gl. 7–11, 35, 36),
  bis n⁶ wie GeographicLib; Rückweg der konformen Breite per Newton (Gl. 19–21).
  WGS84, k₀ = 0,9996, Ost +500 000 m, Süd +10 000 000 m.
- **UTM-Text:** `32U 468092 5763531` – der Buchstabe ist das Breitenband (C–M Süd, N–X Nord),
  Werte auf ganze Meter abgeschnitten.
- **MGRS:** 100-km-Quadrate nach dem „AA“-Schema (WGS84), Ziffern abgeschnitten; einstellige
  Zonen ohne führende Null (`4QFJ…`), gelesen werden beide Formen. Beim Lesen zählt die
  Mitte des Rasterfelds.
- **Ausnahmen:** 32V (3–12° O zwischen 56° und 64° N) und Spitzbergen (31X, 33X, 35X, 37X)
  sind umgesetzt. **Polargebiete** (südlich 80° S, nördlich 84° N, dort gilt UPS) nicht:
  Die Tafel zeigt dort nur Grad und einen Hinweis; UTM/MGRS-Eingaben dorthin gelten nicht.
- **Eingabe im Suchfeld:** „52.0215, 8.5350“, „52,0215 8,5350“, „-33.86 151.21“,
  „52.02 N 8.53 O“, „52°01'17.4"N 8°32'06"E“ (auch ′ ″, O für Ost, Minuten mit
  Nachkommastellen), „32U 468123 5763456“, „32UMC6812363456“ / „32U MC 68123 63456“. Der
  Treffer steht allein in der Liste (Art `koordinate`), auch solange das Ortsverzeichnis
  noch aufgebaut wird. Zwei ganze Zahlen ohne Halbkugel („12 34“) gelten nicht als
  Koordinate.
- **Schnittstelle:** `GET /api/koordinaten?lat=…&lon=…` →
  `{"lat","lon","dezimal","gms","utm","mgrs10","mgrs1"}`, im Polargebiet statt `utm`/`mgrs*`
  ein `hinweis`; 400 bei fehlenden oder ungültigen Werten.
- **Tests:** Referenzwerte mit Quelle im Test `koordinaten::tests::referenzwerte`
  (geodesy-Testdaten von C. Veness mit mm-Werten und den IBM-„coordconvert“-Werten,
  movable-type.co.uk, proj4js/mgrs, GeographicLib GeoConvert), dazu Rundreisen über die
  ganze Welt (UTM < 1 cm, MGRS innerhalb des Rasterfelds) und Zonen-Ausnahmen.

## Messen (seit 0.2.3, `src/messen.rs`)

Knopf mit dem Lineal: Punkte antippen (oder mit der Tastatur die Karte verschieben und
„Kartenmitte als Punkt“; ein Fadenkreuz zeigt die Mitte). Die Tafel listet jede
Teilstrecke mit Entfernung und Richtung („1. 1,40 km · Richtung 47° (NO)“) und die Summe;
„Rückgängig“ (auch Strg/Cmd+Z) nimmt den letzten Punkt weg, „Fertig“ oder Escape beendet
und löscht die Linie. `?messen=lat,lon;lat,lon` öffnet eine Messung mit diesen Punkten.

- **Rechnung im Server:** `GET /api/messen?punkte=lat,lon;lat,lon;…` (höchstens 200 Punkte)
  → `{"teile":[{"m","text","grad","richtung"}],"summe":{"m","text"}}`.
- **Formeln:** Großkreis auf der Kugel mit R₁ = 6 371 008,8 m (IUGG), Haversine; Richtung
  als Anfangsrichtung des Großkreises (Aviation Formulary von E. Williams). Abweichung
  zum Ellipsoid höchstens etwa 0,5 %.
- **Anzeige:** unter 100 m auf 1 m, unter 1 km auf 5 m, darüber 3 gültige Stellen in km,
  ab 1000 km ganze km. Richtung in ganzen Grad (0–359) und 16 Himmelsrichtungen (N, NNO, …).
- **Rechtweisend:** 0° ist geografisch Nord. Die Tafel sagt, dass ein Magnetkompass um die
  örtliche Missweisung abweicht; einen Wert dafür nennt die Karte bewusst nicht.
- **Tests:** E. Williams LAX→JFK (0,623585 rad, Kurs 1,150035 rad), C. Veness
  Cambridge→Paris (404 279 m bei R = 6371 km, 156,2°, zurück 337,9°), Sonderfälle
  (Datumsgrenze, Gegenpunkt, Himmelsrichtungen).

## Eigene Orte (seit 0.2.3, `src/eigene_orte.rs`)

Punkte mit Name (höchstens 80 Zeichen) und Notiz (höchstens 500 Zeichen), z. B.
Treffpunkt, Wasserstelle, Lager. Anlegen über die Tafel „Punkt“ („Als eigenen Ort
speichern“), Liste über den Knopf mit der Stecknadel (Springen, Ändern, Entfernen),
Anzeige als Punkte mit Namen auf der Karte, in der Suche vorn (Art `eigen`, höchstens
fünf). Offizielle Sammelpunkte kennt die Karte nicht; dafür sind die eigenen Orte da.

- **Ablage:** `<daten>/eigene-orte.geojson` – eine GeoJSON-FeatureCollection, eingerückt,
  je Ort `properties` mit `id`, `name`, `notiz`; von Hand änderbar (Einträge ohne `id`
  bekommen eine). Gespeichert wird sofort und atomar (Temp-Datei, dann Umbenennen).
  Lässt sich die Datei nicht lesen (kein JSON, Punkt ohne Koordinate oder Namen), bleibt
  sie **unverändert**, die Oberfläche meldet es und Speichern ist gesperrt (409).
  Ohne `--daten` gibt es keine eigenen Orte (Knopf ausgeblendet).
- **Schnittstelle:** `GET /api/eigene-orte` → `{"verfuegbar","schreiben","orte":[…]}`
  (ggf. `kaputt`); `GET /api/eigene-orte.gpx` (Download); `POST /api/eigene-orte` mit
  JSON `{"aktion":"neu"|"aendern"|"entfernen", …}`; `POST /api/eigene-orte/gpx` mit
  der GPX-Datei als Inhalt.
- **Schutz der Schreibwege** (wie Funkloch Notizen): `Host`-Prüfung wie bisher;
  `Origin` muss zu `Host` bzw. `X-Forwarded-Host` passen (ohne `Origin`:
  `Sec-Fetch-Site` same-origin); dazu das Sitzungs-Token aus der Seite im Kopf
  `X-Funkloch-Token` (eigener Kopf: fremde Seiten bräuchten dafür eine CORS-Freigabe,
  die es nicht gibt). Die Seite schickt POST mit `referrerPolicy: same-origin`, sonst
  käme wegen `Referrer-Policy: no-referrer` `Origin: null`. JSON nur mit
  `Content-Type: application/json` (415 sonst). Anfrage-Inhalt höchstens 1 MiB + 64 KiB
  (413). Kopf `X-Funkloch-Nur-Lesen: 1` der Freigabe → alle Schreibwege 403, Liste mit
  `schreiben: false`, Bedienelemente zum Ändern ausgeblendet.
- **Freigabe:** `[freigabe] schreibt = true` (vorher `false`). Folge: Über das Heimnetz
  ohne Zugangscode lässt die Freigabe nur GET/HEAD/OPTIONS durch – die Karte selbst
  braucht sonst kein POST, Kartenbild, Suche, Koordinaten und Messen gehen weiter;
  eigene Orte sind dort nur lesbar. Die Startseite der Freigabe kennzeichnet die Karte
  dann wie Notizen als „ohne Code nur lesen“.
- **GPX:** Export als GPX 1.1 mit `wpt`, `name`, `desc` (maskiert). Import: höchstens
  1 MiB und 2000 Wegpunkte; einfacher eigener Leser ohne XML-Bibliothek – nur `<wpt
  lat lon>` mit `<name>` und `<desc>` (ersatzweise `<cmt>`), Routen/Spuren werden
  übergangen. Dateien mit `<!DOCTYPE` oder `<!ENTITY` werden abgelehnt (keine externen
  Entitäten, kein „Billion Laughs“); nur die fünf XML-Entitäten und Zeichenreferenzen
  werden ersetzt, eingebettete Tags fallen weg. Gleicher Name an gleicher Stelle wird
  beim Import übersprungen.
- **Fremde Eingaben:** Steuer- und Richtungszeichen fallen weg, Längen begrenzt; die
  Oberfläche setzt Namen und Notizen nur als Text (`textContent`, Kartenbeschriftung).
- **Tests:** `eigene_orte::tests` (Datei, kaputte Datei, GPX hin und zurück, fremde und
  bösartige GPX) und `tests/eigene_orte.rs` (echtes Programm: Token, Herkunft, Nur-Lesen,
  415/413/409/404, Import, Export).

## Tafeln auf kleinen Bildschirmen (seit 0.2.3, nur Oberfläche)

Unter 700 px Breite (`@media` in `web/app.css`) sitzen die Tafeln (Punkt, Messen, Eigene
Orte) und die Legende als Blatt am unteren Rand der Karte, volle Breite, höchstens 40 % der
Höhe, innen scrollbar; die Fußleiste mit Position und Quellenhinweis bleibt darunter sichtbar.
Es ist höchstens eine Tafel offen, die Legende weicht ihr. Jede Tafel hat einen Knopf
(`.einklapp`, `aria-expanded`, 44 px) und klappt auf die Kopfzeile ein; die Legende beginnt
dort eingeklappt. Breit bleiben die Tafeln links unten (40 Einheiten breit), die Legende
rechts unten. `blattPadding()` in `web/app.js` setzt das Kartenpadding (`map.jumpTo({ padding })`,
MapLibre 6) auf den verdeckten Rand, ohne dass die Karte verrutscht; `sichtbarHalten()` holt
Punkte, die darunter liegen würden, in die Mitte des freien Bereichs. Das Fadenkreuz beim
Messen und „Kartenmitte als Punkt“ gelten für die Mitte des freien Bereichs.

## Nützliche Punkte (seit 0.2.3, nur Oberfläche)

Schaltbare Ebene (Knopf mit dem Tropfen, im Browser gemerkt, `?nuetzlich=1`) mit Legende:
Trinkwasser (`drinking_water`, `water_point`), Krankenhaus/Klinik (`hospital`, `clinic`),
Apotheke, Feuerwehr, Polizei, Unterstand (`shelter`) – farbige Kreise mit einem Buchstaben.
Daten: Schicht `pois`, Feld `kind` der Protomaps-Kacheln (© OpenStreetMap), keine eigene
Aufbereitung. Gemessen am Paket Bielefeld (2026-11, Zoom 0–15), Anzahl je Zoomstufe:

| Art | ab Zoom | in Zoom 15 |
|---|---|---|
| `drinking_water` | 15 | 27 |
| `water_point` | 15 | 6 |
| `hospital` | 11 | 10 |
| `clinic` | 12 | 28 |
| `pharmacy` | 14 | 92 |
| `fire_station` | 13 | 53 |
| `police` | 12 | 33 |
| `shelter` | 15 | 35 |

Trinkwasser und Unterstände stehen also nur in der höchsten Stufe und erscheinen erst nah
herangezoomt (darüber vergrößert MapLibre Stufe 15). `shelter` umfasst auch Wartehäuschen
(die Kacheln unterscheiden `shelter_type` nicht); die Legende sagt das. Offizielle
Sammel- oder Notfalltreffpunkte gibt es in den Daten nicht – dafür die eigenen Orte.
Nicht eingebaut: Brunnen (`fountain`, meist kein Trinkwasser) und Quellen (`spring`,
Wasser nicht geprüft).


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
Metadaten (Namensnennung); für Orts- und Straßenverzeichnis zusätzlich Verzeichnisse
und Kacheln (siehe „Ortssuche“, „Straßensuche“).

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
Größe des Release-Binaries (macOS arm64): ca. 2,3 MB (2 223 072 Byte mit Ortssuche,
2 339 168 Byte mit Straßensuche).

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
- **Testkanal:** entfällt; alles läuft über die normalen Releases.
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
- **Straßensuche** (umgesetzt in 0.2.1, siehe oben). Hausnummern seit 0.2.3 (siehe
  oben); offen: Adresspakete bauen und in die Kartenpakete des Katalogs aufnehmen
  (als zweite Datei `karte-<gebiet>-<stand>.adressen` im selben Paket), Relationen mit
  Hausnummer, Gemeindegrenzen für eine genauere Ortszuordnung.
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
