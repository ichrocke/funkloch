# Routenplanung offline (Machbarkeit und Entwurf)

> **Stand 2026-12-02: nicht weiterverfolgt.** Die Routenplanung wird nicht gebaut (Entscheidung des Projektinhabers), ebenso wenig Adresspakete je Bundesland. Dieses Dokument hält nur das Ergebnis des Machbarkeitstests fest.

Stand 2026-12-02. Nur Untersuchung und Wegwerf-Prototyp, **kein Feature im Workspace**.
Versuchsdateien liegen außerhalb des Repositorys (Scratchpad `…/scratchpad/routing/`).

## Ergebnis in einem Satz

Ja, machbar: ein eigener kleiner Router in Rust auf einem eigenen Graph-Paket
(`.routen`, aus dem Geofabrik-Auszug gebaut, wie `.adressen`) rechnet in Millisekunden,
braucht rund 10 % der Größe des PBF-Auszugs und kommt ohne Kindprozess und ohne
Laufzeitumgebung aus. Routing aus den Vektorkacheln taugt nicht.

## Wege im Vergleich

Belegt sind nur Dinge, die am 2026-12-02 abgerufen oder gemessen wurden.

### (a) Eigener Router in Rust (empfohlen)

Bausteine, Lizenz und Stand laut crates.io-API (abgerufen 2026-12-02):

| Baustein | Lizenz | Stand | Nutzen |
|---|---|---|---|
| `osmpbf` 0.3.8 | MIT OR Apache-2.0 | 2025-10 | PBF lesen (im Workspace schon in `funkloch-adressen`) |
| `rstar` 0.14 | MIT OR Apache-2.0 | 2026-11 | nächster Knoten zu Start/Ziel |
| `petgraph` 0.8.3 | MIT OR Apache-2.0 | 2025-09 | nicht nötig, eigene CSR-Liste ist kleiner und schneller |
| `fast_paths` 1.0.0 | Apache-2.0 (crates.io: MIT/Apache-2.0) | 2024-05, ruhend | Contraction Hierarchies, optional |

Eigener Code: Profile (zu Fuß, Rad, Auto), Einbahn-Regeln, Paketformat, A*.
Aufwand überschaubar, keine Fremdprozesse, ein Programm für alle Plattformen (reines
Rust, wie der Rest). Pflege: Regeln für Zugang, Geschwindigkeit, Einbahn selbst warten.

### (b) Fertige Router als Kindprozess

| Router | Lizenz | Befund (abgerufen 2026-12-02) | Eignung |
|---|---|---|---|
| Valhalla 3.9.3 | MIT (`COPYING`) | C++, Kacheln auf der Platte, Modi Auto/Fuß/Rad, Mobil-Betrieb beschrieben; Windows laut Doku nur teilweise unterstützt („not all functionality is fully supported“); ARM nicht erwähnt. Größe der Routing-Kacheln je Region **nicht belegt** | gut, aber C++-Abhängigkeiten (Boost, Protobuf …), je Plattform bauen, Windows unsicher |
| OSRM v26.11.0 | BSD-2-Clause | C++; Planet (61 GiB PBF, Stand 2021) braucht für Auto 174 bis 230 GiB, zu Fuß etwas mehr, Größe skaliert grob linear mit dem PBF, Daten werden in den RAM geladen. Hochrechnung Deutschland (4,6 GB PBF): grob 10 bis 15 GB, **nicht gemessen**. Als Windows-Datei fand sich nur ein Node-Paket, kein eigenständiges Programm | zu groß, RAM-hungrig, ungeeignet |
| GraphHopper 11.1 | Apache-2.0 | Java, liegt als 47-MB-JAR vor | braucht Java-Laufzeit, widerspricht „ein Programm“ |
| BRouter 1.7.10 | MIT | Java (ZIP 6 MB); fertige `.rd5`-Segmente auf brouter.de, tagesaktuell. Segmente 5°×5°: `E5_N45` 254 MB, `E5_N50` 183 MB, `E10_N45` 200 MB, `E10_N50` 126 MB, `E0_N50` 80 MB; Deutschland braucht vier davon, zusammen etwa 760 MB (die Segmente enthalten auch Nachbarländer) | stark bei Rad/Wandern, aber Java; der Server-Betreiber liefert die Daten (Fremdabhängigkeit) |

Quellen: `api.github.com` (Lizenz, Releases), `raw.githubusercontent.com/valhalla/valhalla/master/COPYING`,
`valhalla.github.io/valhalla/`, `github.com/Project-OSRM/osrm-backend/wiki/Disk-and-Memory-Requirements`,
`brouter.de/brouter/segments4/`. Eine Auslieferung von Linux x86_64/aarch64, macOS
universal und Windows x86_64 als *ein* Programm ist nur bei (a) ohne Zusatzaufwand gegeben.

### (c) Routing aus den Vektorkacheln

Geprüft am Paket `karte-bielefeld-2026-11.pmtiles` (Protomaps-Basiskarte 4.15.2, Planetiler 0.10.2).
Layer `roads` hat die Felder: `kind`, `kind_detail` (z. B. residential, footway, steps),
`oneway`, `access`, `service`, `is_tunnel`, `is_bridge`, `is_link`, `name`, `ref`,
`sort_rank`, `min_zoom`.

- Kachel 15/17160/10820: 183 Straßenobjekte, davon 47 mit `oneway=yes`, 7 mit `access=no`. Kachel 13/4290/2705: 80 Objekte, **kein** `oneway`. Einbahn-Information gibt es also nur in den hohen Zoomstufen.
- Es fehlen: `maxspeed`, `surface`, `junction` (Kreisverkehr), `bicycle`/`foot`-Zugang, Abbiegebeschränkungen, OSM-Wege-ID.
- Geometrien sind an Kachelgrenzen geschnitten, vereinfacht und zu `MultiLineString`en verschmolzen; Knoten an Kreuzungen müssen aus Koordinatengleichheit erraten werden. Kreuzungen und Brücken/Tunnel (nicht verbunden) sind unsicher.

Fazit: kein verlässliches Routing, Rad- und Zeitberechnung nicht ohne Raten. Verworfen.

## Prototyp (Wegwerf, Rust, im Scratchpad)

`…/scratchpad/routing/proto/` (osmpbf + rstar + fast_paths). Baut aus `.osm.pbf` Kreuzungsknoten
und Segmente (Zwischenpunkte als Geometrie), speichert eine Datei, lädt sie, schnappt Start/Ziel
auf den nächsten Kreuzungsknoten der größten Zusammenhangskomponente, rechnet Dijkstra und A*
(und optional CH), schreibt GeoJSON.

Regeln: zu Fuß ohne Autobahn, Einbahn ignoriert, 5 km/h. Rad 15 km/h, Einbahn beachtet
(außer `oneway:bicycle=no`/Gegenrichtung). Auto nach Straßenklasse oder `maxspeed`, Einbahn,
Kreisverkehr, `motor_vehicle=no`/`access=private` ausgeschlossen. Keine Ampeln, keine
Abbiegekosten, keine Steigungen.

### Messwerte (MacBook, Apple Silicon, Release)

| Auszug (Geofabrik 2026-11-30/12-01) | PBF | Bauzeit | Bau-RAM | Graph roh | xz -9 | zstd -19 | Kreuzungen | Segmente |
|---|---|---|---|---|---|---|---|---|
| Bremen | 21,3 MB | 0,7 s | 62 MB | 2,12 MB | 1,45 MB | – | 97 746 | 125 761 |
| Reg.-Bez. Detmold | 137,5 MB | 4,6 s | 244 MB | 13,9 MB | 9,8 MB | 10,7 MB | 572 285 | 726 712 |

Graph = rund 10 % des PBF roh, rund 7 % komprimiert; alle drei Profile in einer Datei.
Laden der Datei: 5 ms (Bremen), 21 ms (Detmold). Aufbau der Profil-Listen und Suchbaum:
10 bis 100 ms. Speicher beim Routen: 84 bis 117 MB (Bremen), 133 bis 183 MB (Detmold).

### Beispielrouten (Rechenzeit = nur Suche, A*)

| Auszug | Profil | Start → Ziel | Luftlinie | Route | Zeit | Rechenzeit |
|---|---|---|---|---|---|---|
| Bremen | zu Fuß | Hauptbahnhof → Universität | 3,72 km | 4,29 km | 51,5 min | 0,34 ms (Dijkstra 1,5 ms) |
| Bremen | Rad | dito | 3,72 km | 4,47 km | 17,9 min | 0,16 ms |
| Bremen | Auto | dito | 3,70 km | 4,74 km | 6,1 min | 0,51 ms |
| Bremen | Auto | Vegesack → Flughafen | 17,3 km | 25,5 km | 20,5 min | 2,1 ms |
| Bremen | zu Fuß | Vegesack → Flughafen | 17,3 km | 21,5 km | 258 min | 1,9 ms |
| Bremen | Auto | Markt → Weserstadion | 2,25 km | 2,96 km | 4,1 min | 0,19 ms |
| Detmold | Auto | Bielefeld Mitte → Detmold (51.936, 8.876) | 25,4 km | 29,2 km | 30,8 min | 9,5 ms |
| Detmold | zu Fuß | dito | 25,4 km | 27,6 km | 331 min | 4,5 ms |
| Detmold | Auto | Bielefeld Mitte → Paderborn | 37,2 km | 48,0 km | 32,4 min | 9,2 ms |

Start und Ziel sind grob gewählte Koordinaten, keine Adressen; Zeiten sind Modellwerte,
nicht gegen einen anderen Router geprüft.

### Plausibilität

- Umwegfaktor Route/Luftlinie 1,09 bis 1,24 (Fuß) bzw. 1,15 bis 1,47 (Auto); Vegesack–Flughafen 1,47 liegt an der Weser/Autobahnführung, nicht geprüft.
- Einbahn: Auto-Hin- und Rückweg unterscheiden sich (Bahnhof→Uni 4738 m, zurück 4295 m; Stadion→Markt 2860 m statt 2962 m), zu Fuß sind sie gleich lang (4289 m beide Richtungen). Eine Streckenprüfung gegen die Karte (Sichtprüfung der GeoJSON-Dateien) steht aus.
- Dijkstra, A* und CH liefern dieselben Kosten (z. B. 3638 bzw. 30879 Zehntelsekunden).
- CH (`fast_paths`): Query 0,4 bis 0,5 ms, aber Vorberechnung 0,15 bis 1,2 s allein für Bremen und serialisiert 10 bis 20 MB (bincode, unkomprimiert) – das Vielfache des Basisgraphen. Für Bundesländer unnötig, A* reicht (Detmold unter 10 ms).

## Hochrechnung der Paketgrößen

Faktor aus den beiden Messungen: roher Graph rund 10 % des PBF (10,0 % und 10,1 %), xz rund 7 %.
Geofabrik-Größen von `download.geofabrik.de/europe/germany.html`, abgerufen 2026-12-02.

| Gebiet | PBF | Graph roh (ca.) | komprimiert (ca.) | Bauzeit (ca.) |
|---|---|---|---|---|
| Bremen | 20,3 MB | 2 MB | 1,5 MB | 1 s (gemessen) |
| Saarland | 52,7 MB | 5 MB | 4 MB | 2 s |
| Sachsen | 258 MB | 26 MB | 18 MB | 9 s |
| Nordrhein-Westfalen | 876 MB | 88 MB | 62 MB | 30 s |
| Bayern | 820 MB | 82 MB | 57 MB | 30 s |
| Deutschland | 4,6 GB | 460 MB | 320 MB | 2,5 bis 3 min |

Hochrechnung linear, nicht gemessen. Der Prototyp baut mit Hash-Tabellen und braucht dafür
rund 1,8 Bytes RAM je PBF-Byte (Detmold 244 MB): für NRW etwa 1,6 GB, für Deutschland etwa
8 GB. Ein Werkzeug fürs Paket sollte stattdessen sortierte Felder nutzen.

Zur Laufzeit braucht der Prototyp in Detmold 130 bis 180 MB;
für NRW wären das 1 bis 1,5 GB, für Deutschland gesamt etwa 6 GB. Zu viel für kleine Rechner:
deshalb **je Bundesland oder Regierungsbezirk laden**, nicht Deutschland am Stück, und Profil-Listen
kompakter halten (Bogen 16 auf 8 Bytes, Profil nur bei Bedarf bauen).

## Entwurf: Einbau in Funkloch Karte

**Paket** `<gebiet>.routen` im Paketordner neben `.pmtiles` und `.adressen`, Werkzeug
`tools/funkloch-routen` (gleiches Muster wie `funkloch-adressen`: `bauen`, `pruefen`),
Kopf mit Magic, Format, Prüfsumme, Quelle und Stand, Lizenz ODbL (abgeleitete Datenbank,
Namensnennung wie bei der Karte). Inhalt wie im Prototyp (Knoten, Segmente mit Flags,
Geschwindigkeit, Länge, Geometrie als Delta-Varint); zusätzlich Straßennamen und Klasse je
Segment für die Wegbeschreibung.

**Leser und Rechnen** in `funkloch_karte` (neues Modul `routing.rs`): Datei per Speicherabbild
oder Einlesen, A* mit Profil, Schnittstelle `GET /api/route?von=lat,lon&nach=lat,lon&profil=fuss|rad|auto`
liefert GeoJSON mit Länge, Zeit und Schritten.

**Oberfläche**
- Start und Ziel: aus der Suche (Ort, Straße, Hausnummer), durch Antippen der Karte oder aus eigenen Orten; Standortknopf als Start nur, wo es einen Standort gibt.
- Linie als Layer auf der Karte, Kopfzeile mit Länge und Zeit, Umschalter Fuß/Rad/Auto.
- Wegbeschreibung als Text: ja, einfache Fassung (Straßenwechsel, Abbiegerichtung nach Winkel, „nach 300 m rechts in …“), keine Sprachausgabe.
- Export als GPX (Spur) und als Gespeicherte Strecke in den eigenen Orten.

**Grenzen**
- Keine Verkehrslage, keine Baustellen, keine Ampel- und Abbiegekosten; Zeiten sind Schätzwerte (Auto zu optimistisch bei Stadtverkehr).
- Abbiegeverbote (Relationen) im ersten Wurf nicht beachtet.
- Fähren, Höhenprofil und Steigungen nicht enthalten (Höhen kämen aus einem Höhenpaket, eigenes Thema).
- Grenzüberschreitende Strecken nur, wo beide Pakete vorliegen; Bundeslandgrenzen brauchen überlappende Auszüge oder ein Paket „Deutschland“ mit mehr RAM.
- Schnappen auf den nächsten Kreuzungsknoten, nicht auf den Wegpunkt: Start mitten in einer langen Straße ist bis zu einem Straßenstück ungenau.

## Arbeitspakete

1. **Werkzeug `funkloch-routen`**: Prototyp-Bau in den Workspace, Format `FUNKLOCH-ROUTEN-1`, Prüfsumme, sparsamer Bau (sortierte Felder statt Hash-Tabellen), Tests an Bremen.
2. **Leser und Router** in `funkloch-karte`: Laden, Profile, A*, Schnappen, Komponentenprüfung, Unit-Tests (Einbahn, Zugang).
3. **Schnittstelle** `/api/route` samt Paketerkennung (`.routen` neben `.pmtiles`) und GeoJSON mit Schritten.
4. **Oberfläche**: Start/Ziel aus Suche/Antippen/eigenen Orten, Linie, Kopfzeile, Profilumschalter.
5. **Wegbeschreibung und GPX-Export**.
6. **Pakete und Doku**: Anbindung an `karten-bauen.sh` / Katalog, Messwerte für ein Bundesland, `docs/karte.md`, Änderungsprotokoll.

## Offene Risiken

- Qualität der Regeln (Zugang, Geschwindigkeit, Wege für Rad) nicht gegen einen anderen Router verglichen; Sichtprüfung auf der Karte fehlt.
- Größte Hochrechnungen (RAM, Bauzeit für NRW und Deutschland) nicht gemessen; ein Test mit NRW ist vor dem Bau sinnvoll.
- Lange Strecken in großen Gebieten: A* mit schwacher Heuristik (Auto) kann in einem Bundesland deutlich über 10 ms liegen; CH wäre dann nötig (Paket wächst stark) oder eine Straßenhierarchie.
- Größe von Valhalla-Kacheln, Windows- und ARM-Lauf von Valhalla, OSRM-Größe für Deutschland: nicht belegt.
- ODbL-Pflichten für ein weitergegebenes `.routen`-Paket wie bei `.adressen` klären.
- Haftung/Hinweis: „Planungshilfe, ersetzt keine Ortskenntnis“ in der Oberfläche.
