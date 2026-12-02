# Suche über alles (Entwurf)

Stand: Entwurf, noch nichts umgesetzt. Ziel: ein Suchfeld, das Inhalte aller
installierten Programme zugleich durchsucht (Wiki, Karte, Notizen, Vorsorge, Brett).

## 1. Ist-Stand

Schon in `FUNKLOCH.md` §6 vorgesehen: `GET /api/search?q=…` → `[{"title","snippet","url"}]`
„für die spätere übergreifende Suche“. Drei Module haben das, zwei nicht.

| Modul (Version) | `/api/search` | Parameter | Antwort / Besonderheiten |
|---|---|---|---|
| Wiki 0.3.2 | ja (`server.rs`, `api_search`) | `q`, `limit` (Std. 20, max. 50 = `MAX_SEARCH_RESULTS`), `nur=titel` (nur Titel, für Vorschläge beim Tippen) | `[{"title","snippet","url"}]`. Reihenfolge: genaue Titel, Titel aus Archiven ohne Index, Volltext (Xapian, `snippet` = Klartext-Auszug), übrige Titel; doppelte URLs entfernt. `url` ist ein Pfad ohne Rechner mit `--base-path`-Präfix (`/wiki/lesen/…`). Ohne Paket: `[]` |
| Karte 0.2.4 | ja (`handle`, `search(url, true)`) | `q` (auf 100 Zeichen gekürzt), `limit`, `bei=lat,lon` | Gleiches Format, `url` = `/karte/?ziel=lat,lon#z/lat/lon`. Eigene Orte zuerst (max. 5), dann Orte, Straßen, Hausnummern. **Ortsverzeichnis im Aufbau: Status 503, Body `[]`, Kopf `Retry-After: 2`.** Koordinaten als Eingabe („52.02, 8.53“, UTM, MGRS) liefern direkt einen Treffer. Daneben `/api/orte` (reicher: `name`, `zoom`, `lon`, `bereit`, `strassen`; nur für die Kartenoberfläche) |
| Notizen 0.1.4 | ja (`server.rs`, `["api","search"]`; `suche.rs`) | `q`, `limit` (Std. 50, 1 bis 5000) | Gleiches Format, `snippet` leer wenn nur der Titel passt. Umlauttolerant (`Müller`/`Mueller`), alle Wörter müssen vorkommen. Liest bei jeder Anfrage die Markdown-Dateien im Datenordner |
| Vorsorge 0.1.1 | **nein** | – | Inhalte: Checklisten (Dateien, `Ablage::listen`/`liste_lesen`, Titel aus `# …`), Vorrat, Funk-Tafeln (Buchstabieralphabet, Frequenzen), Garten, Wasser/Energie. Nur HTML-Seiten (`/checklisten`, `/vorrat`, `/funk/…`, `/garten`) |
| Brett 0.1.1 | **nein** | – | Aushänge (`speicher.rs`, `.txt` je Aushang, 256 KiB-Grenze) und Dateiablage (`ablage.rs`, nur Dateinamen). Nur HTML (`/`, `/aushang`, `/ablage`) |
| KI 0.1.6 | – | – | kein Suchinhalt; nutzt selbst `<wiki>/api/search` (`--wiki-url`, `BUILTIN_HELPERS` in `launch.rs`) |
| Freigabe 0.1.6 | – | – | Proxy; reicht `/wiki/api/search` usw. durch. Eigene Startseite „Funkloch im Netz“ (ohne Skripte) |
| Übersetzer | – | – | in Arbeit (`docs/uebersetzer.md`), kein Suchinhalt |

Gemeinsame Sicherheit der Module: `Host` nur Loopback mit eigenem Port (403 sonst,
Schutz vor DNS-Rebinding); schreibende Anfragen prüfen `Origin`/`Sec-Fetch-Site` und
ein Token (Notizen, Vorsorge, Brett). **`GET /api/search` ist schreibfrei und braucht
kein Token**, nur den richtigen `Host`. Hinter der Freigabe gilt: ohne Zugangscode sind
GET/HEAD/OPTIONS erlaubt, also auch die Suche.

**Laufen die Module nur auf Knopfdruck?** Ja. Der Launcher startet jedes Modul als
Kindprozess (`launch.rs`: `--bind 127.0.0.1 --port 0 …`, Wartezeit bis zur
`ready`-Zeile höchstens 20 s, Beenden durch Schließen von stdin, `STOP_GRACE` 3 s). Es
gibt keinen Dauerbetrieb. Ein nicht gestartetes Modul kann der Launcher heute
**nicht** durchsuchen. Startkosten aus den Dokus (`abnahme.md`, `volltext.md`,
`karte.md`): Wiki, Notizen, Freigabe 0,1 bis 0,4 s; Karte 0,2 bis 0,5 s, danach baut
sie das Ortsverzeichnis im Hintergrund auf (Deutschland rund 2 s, alle Pakete rund
11 s, 15 bis 43 MB; mit Straßen laut `karte.md` 6 bis 19 s und gut 30 MB mehr);
Wiki rund 66 MB RSS bei erster Volltextabfrage in 1 bis 5 ms. KI (0,6 bis 1,1 s, Modell
laden 3 GB) wird nie für die Suche gestartet.

**Das heutige Bibliotheksfeld** („In der Bibliothek suchen …“, `toolbar` und
`browse.rs` ab Zeile 1511): filtert nur die **Liste** der installierten Programme und
Pakete nach Namen und Feldern (`outline::build`), links mit Trefferzahl je Programm.
Es sucht keine Inhalte. Strg/Cmd+F fokussiert, Esc leert.

## 2. Architekturvarianten

### A: Launcher fragt Module über die einheitliche Schnittstelle

Der Launcher sendet an jedes laufende Modul `GET /api/search?q=…&limit=…`, sammelt die
Antworten und zeigt sie gruppiert. Für nicht laufende Module startet er sie bei Bedarf
im Hintergrund (ohne Browser zu öffnen) und beendet sie nach Leerlauf wieder.

- Dafür: eine Schnittstelle, die es bei drei Modulen schon gibt; Wissen über
  Datenformate bleibt im jeweiligen Modul (Xapian, Ortsverzeichnis, Umlautfaltung);
  neue Module (Übersetzer-Glossar usw.) machen einfach mit; Treffer-URL stimmt immer.
- Wider: erste Suche nach kaltem Start dauert 0,3 bis 1 s (Wiki, Notizen) bis mehrere
  Sekunden (Karte baut Ortsverzeichnis auf, dazwischen 503); Speicher: Wiki 66 MB und
  Karte 15 bis 150 MB nur wegen einer Suche; Dateizugriffe der Module (Sperren,
  Wache) laufen mit.
- Zusatzpunkte: Modulstart nur für Module mit `suche = true` in `module.toml`
  (Kosten begrenzen); Timeout je Modul (z. B. 1,5 s), langsame stören die anderen nicht.

### B: Launcher liest die Daten selbst

Der Launcher bindet die Bibliotheken ein (`funkloch-zim`/`funkloch-xapian` für Wiki,
Ortsverzeichnis der Karte, Notizen/Vorsorge/Brett-Dateien direkt) und startet nichts.

- Dafür: sofortig, auch ohne Modul; keine Prozesse, keine Ports.
- Wider: der Launcher wächst stark (Xapian-C++, Karten-Index, jedes Dateiformat
  doppelt – einmal im Modul, einmal im Launcher); Formate und Logik laufen auseinander
  (Umlautfaltung, Rangfolge, URLs); Module sind unabhängig versioniert (eigene
  Versionsstände), der Launcher müsste jede Version kennen; Karte baut den
  Ortsverzeichnis-Index erst beim Start auf (kein persistierter Index zum Mitlesen);
  verletzt die Modulgrenze („jedes Modul ist eigenes Programm“). **Nicht empfohlen.**

### C: Suche als Browser-Seite (z. B. in der Freigabe)

Die Freigabe (oder ein kleines neues Modul `funkloch-suche`) liefert eine Seite
`/suche` und fragt die Module per HTTP ab (sie kennt sie als Proxy schon).

- Dafür: geht auch am Handy im Heimnetz; die Freigabe kennt Ports und Präfixe
  (`/wiki`, `/karte`, …); Nur-Lesen/Zugangscode gelten schon.
- Wider: ohne Launcher-Oberfläche kein „einfach tippen“; Freigabe müsste Module
  starten können (kann sie nicht – das tut der Launcher) und wird von einem reinen Proxy
  zu einem Sucher (Angriffsfläche, Größe 1,15 MB); Aggregation per Browser-JavaScript
  braucht Cross-Origin-freie Pfade (geht über die Freigabe, nicht über die zufälligen
  Loopback-Ports). Als **Ergänzung zu A** sinnvoll: die Freigabe bietet
  `GET /api/suche?q=` an, das parallel `/<modul>/api/search` der laufenden Module
  aufruft (nur laufende, nichts wird gestartet).

## 3. Empfehlung

**A, ergänzt um C in kleinem Umfang** (später). Begründung: Die Schnittstelle ist schon
da und getestet (Wiki, Karte, Notizen); es fehlen nur Vorsorge und Brett sowie ein
Sammler im Launcher. B ist teuer und fehleranfällig. Die Kaltstart-Kosten werden
begrenzt, indem

1. laufende Module sofort abgefragt werden und das Ergebnis erscheint,
2. nicht laufende Module nur mit Zustimmung gestartet werden: Einstellung „Beim Suchen
   Programme im Hintergrund starten“ (Vorschlag: aus). Ist sie aus, zeigt die Liste
   „Wiki: nicht gestartet – starten und durchsuchen“ als Zeile,
3. gestartete Module bleiben, bis der Launcher sie sowieso beendet (kein eigener
   Timer im ersten Wurf).

### 3.1 Antwortformat (Version 1)

Beibehalten wird das vorhandene Format; keine Umbenennung (`titel`/`auszug` hätten drei
Module und deren Tests zu ändern, ohne Gewinn). Ergänzt wird das **optionale** Feld
`art`. Alte Antworten ohne `art` bleiben gültig.

```
GET <modul>/api/search?q=<text>&limit=<n>
200 application/json; charset=utf-8
[ { "title": "Bielefeld", "snippet": "Großstadt", "url": "/karte/?ziel=…", "art": "ort" }, … ]
```

| Feld | Pflicht | Regeln |
|---|---|---|
| `title` | ja | Klartext, höchstens 200 Zeichen, kein HTML |
| `snippet` | ja (darf `""` sein) | Klartext, höchstens 300 Zeichen, kein HTML; Treffer im Text hervorzuheben ist Sache des Launchers |
| `url` | ja | Pfad mit führendem `/` und `--base-path`-Präfix, ohne Rechner (Launcher setzt die `ready`-Adresse davor, die Freigabe den eigenen Rechner); kein `javascript:`/`//` |
| `art` | nein | kurzer Schlüssel aus fester Liste, z. B. `artikel`, `ort`, `strasse`, `notiz`, `checkliste`, `vorrat`, `tafel`, `aushang`, `datei`; unbekannte Werte zeigt der Launcher ohne Symbol |

- `q`: leer oder nur Leerzeichen → `200 []`; über 200 Zeichen wird gekürzt.
- `limit`: Standard 20, 1 bis 50 (Notizen erlaubt heute bis 5000; für den Sammler gilt 50;
  Wert außerhalb wird begrenzt, nie Fehler).
- Reihenfolge: im Modul nach Relevanz (beste zuerst).
- Fehlerfälle: 503 mit `[]` und `Retry-After: <s>` = „noch nicht bereit“ (so macht es
  die Karte) – der Launcher zeigt „wird vorbereitet“ und fragt nach der Frist einmal
  nochmal; 404 = Modul kennt die Schnittstelle nicht (ältere Version): Programm wird
  übersprungen, nicht als Fehler; anderes/kaputtes JSON/Timeout (1,5 s Verbindung+Antwort,
  Antwort höchstens 256 KiB): Zeile „Wiki antwortet nicht“ in der Liste, übrige
  Ergebnisse bleiben.
- Version: `/health` bleibt; neu dort optional `"suche": 1` (Format-Version). Fehlt es,
  gilt „Modul bietet keine Suche“ – der Launcher fragt nur Module mit `suche`
  (oder, einmalig, wenn `/api/search` mit 200 antwortet). Zusätzlich `suche = true`
  in `module.toml`, damit der Launcher vor dem Start weiß, ob sich ein Start lohnt.
- Nur lesen, kein Token, keine Änderung von Daten; gleiche Host-Prüfung wie überall.

Neue Treffer aus **Vorsorge**: Titel und Inhalt von Checklisten (`checkliste`, URL
`/vorsorge/checklisten/<id>`), Vorratseinträge (`vorrat`), Tafeln und Seiten (Funk:
Buchstabieralphabet, Morse, Frequenzen; Garten: Kalender) über eine feste, kleine
Liste von Seitentiteln mit Stichwörtern (`tafel`). **Brett**: Aushänge (Text als
`snippet`, Name des Verfassers im Titel) und Dateinamen der Ablage (`datei`, URL `/brett/ablage`).

### 3.2 Rangfolge über Module hinweg

Relevanzwerte der Module sind nicht vergleichbar (Xapian, Präfix, Fließtext). Darum:
**gruppiert nach Programm**, nicht gemischt. Reihenfolge der Gruppen: Programme mit
genau passendem Titel zuerst (Titel gleich `q`, ohne Groß/klein), sonst feste Reihenfolge
Notizen, Vorsorge, Brett, Karte, Wiki (eigene Inhalte vor Nachschlagewerken). Je Gruppe
5 Treffer und „Alle N anzeigen“ (bis 50). Kein Mischen, kein Punktesystem im ersten Wurf.

### 3.3 Oberfläche im Launcher

- Ein **Suchfeld oben im Hauptfenster**, immer sichtbar, Hinweis „Alles durchsuchen …“;
  Strg/Cmd+K (und Strg/Cmd+Umschalt+F) fokussiert. Das bestehende Feld in der
  Bibliothek („In der Bibliothek suchen …“, Strg/Cmd+F) bleibt, sucht weiter nur
  Programme und Pakete, und heißt künftig deutlicher „Programme und Pakete suchen“,
  damit nichts verwechselt wird.
- Eingabe: Abfrage startet nach 250 ms Pause oder mit Enter; Anfragen laufen in
  Arbeitsthreads (`worker.rs`), alte werden verworfen.
- Ergebnis als Liste unter dem Feld (oder eigene Seite „Suche“): Kopfzeile je Programm
  (Name, Trefferzahl, Zustand „läuft/nicht gestartet/bereitet vor“), darunter Titel und
  einzeiliger Auszug mit `art`-Symbol.
- Tastatur: Pfeil auf/ab wählt, Enter öffnet, Esc leert/verlässt, Tab springt zur
  nächsten Gruppe.
- Öffnen: Modul läuft → `<ready-Adresse><url ohne führenden Doppelpunkt>` im Browser
  (`browser.rs`, nur Loopback). Läuft es nicht → starten, auf `ready` warten, dann
  öffnen. Fehlt das Paket (z. B. Wiki ohne ZIM): Gruppe zeigt „Kein Paket
  installiert – Katalog öffnen“; Modul-Fehler zeigt die bekannte Meldung des Launchers.
- Leere Suche: Hinweis, was durchsucht wird; keine Chronik (nichts wird gespeichert).

### 3.4 Browser (spätere Stufe)

Die Freigabe-Startseite bekommt ein Suchfeld (GET-Formular, ohne Skripte) auf
`/suche?q=…`: Die Freigabe fragt parallel `/<dienst>/api/search` der **laufenden**
Dienste ab und gibt eine HTML-Seite aus (gleiche Gruppierung). Nichts wird gestartet;
nicht laufende Dienste sind aufgeführt als „nicht gestartet (am Rechner starten)“.
Zugangscode/Nur-Lesen wie bisher.

## 4. Arbeitspakete

Alle Module halten die Konvention „Versionsanhebung bei Änderung“
(`scripts/versionen-pruefen.sh`, `module.toml`, Crate-Version, CHANGELOG, Doku).

| Nr. | Paket | Dateien | Version | Tests | Abhängig |
|---|---|---|---|---|---|
| 1 | **Vorsorge: `/api/search`** | `crates/funkloch-vorsorge/src/server.rs`, neues `suche.rs`, `ablage.rs`, `docs/vorsorge.md` | Vorsorge 0.1.1 → 0.2.0 | Einheitentests (Checkliste, Vorrat, Tafel, leere Anfrage, limit, Umlaute), `tests/modul.rs` | – |
| 2 | **Brett: `/api/search`** | `crates/funkloch-brett/src/server.rs`, neues `suche.rs`, `docs/brett.md` | Brett 0.1.1 → 0.2.0 | Aushang/Datei finden, Pfad mit/ohne Präfix | – |
| 3 | **Format 1: `art` und `/health.suche`** bei Wiki, Karte, Notizen; Notizen `limit` auf 50 | `funkloch-wiki/src/server.rs`, `funkloch-karte/src/server.rs`, `funkloch-notizen/src/server.rs`, Docs (`volltext.md`, `karte.md`, `notizen.md`), `FUNKLOCH.md` §6 | Wiki 0.3.3, Karte 0.2.5, Notizen 0.1.5 | bestehende Suchtests erweitern (`art`), `/health` | – |
| 4 | **`suche = true` in `module.toml`** (Feld im Manifest, Vorlage, Release-Skript) | `crates/funkloch-core/src/manifest.rs`, `module.toml` je Modul, `packaging/module/make-module.sh`, `Cargo.toml`-Metadaten | Core (Workspace) | Manifest-Tests, `versionen-pruefen.sh` | nach 1–3 (Versionen) oder zugleich |
| 5 | **Launcher-Kern: Sammler** (`core/suche.rs`): parallel abfragen, Timeouts, 503/404-Regeln, Gruppierung, Rangfolge; reines Rust, `ureq`, Attrappen-Server | `crates/funkloch-core/src/suche.rs`, `lib.rs` | Workspace | Tests mit Attrappen (langsam, kaputt, 503, 404, zu groß) | nach 4 (Feld), Format schon bekannt |
| 6 | **Launcher-Oberfläche**: Suchfeld, Liste, Tastatur, Starten und Öffnen, Einstellung „im Hintergrund starten“, Bibliotheksfeld umbenennen, i18n-Texte | `crates/funkloch-launcher/src/app/suche.rs` (neu), `app.rs`, `browse.rs`, `worker.rs`, `i18n`-Dateien | Launcher 0.3.8 | Test mit Attrappen (`tests/`), Bildschirmfoto (`shot.rs`) | nach 5 |
| 7 | **Freigabe: `/suche`** (HTML, nur laufende Dienste) und Suchfeld auf der Startseite | `crates/funkloch-freigabe/src/…`, `docs/freigabe.md` | Freigabe 0.1.6 → 0.1.7 | Test: Zugangscode, Nur-Lesen, ausgefallener Dienst | nach 1–3, nicht von 5/6 |
| 8 | **Abnahme und Doku**: `abnahme.rs` ruft `/api/search` aller Module; `docs/suche.md` aktualisieren, Webseite/CHANGELOG | `crates/funkloch-core/examples/abnahme.rs`, `CHANGELOG.md`, `docs/suche.md` | – | Abnahmelauf | nach 1–7 |

**Parallel möglich:** 1, 2 und 3 sind voneinander unabhängig (verschiedene Crates) und
auch von 4/5; 5 (Kern, mit Attrappen) kann parallel zu 1–3 entstehen, braucht aber
Paket 4 für das Feld (sonst vorläufig „alle Module mit `/health.suche` oder 200 auf
`/api/search`“). 6 folgt auf 5. 7 ist unabhängig von 5 und 6. Kleinste Schnitte, oft
committen: Reihenfolge 3, 1, 2 → 4 → 5 → 6 → 7 → 8.

## 5. Offene Fragen

1. **Nicht laufende Programme durchsuchen?** Vorschlag: Standard aus. Nur laufende Module
   werden abgefragt; für den Rest erscheint „nicht gestartet – starten und durchsuchen“.
   Einstellung „Beim Suchen im Hintergrund starten“ wählbar (spart Speicher, schnell ok).
2. **Antwortformat:** `title/snippet/url` behalten (wie heute in drei Modulen) und nur
   `art` ergänzen, statt auf deutsche Feldnamen umzustellen? Vorschlag: behalten.
3. **Gruppiert oder gemischt?** Vorschlag: gruppiert nach Programm, eigene Inhalte
   (Notizen, Vorsorge, Brett) vor Karte und Wiki.
4. **Wo sitzt das Suchfeld?** Vorschlag: oben im Hauptfenster, immer sichtbar
   (Strg/Cmd+K); das Bibliotheksfeld bleibt und wird umbenannt.
5. **Browser/Handy gleich mitbauen?** Vorschlag: erst Launcher (Pakete 1 bis 6), die
   Freigabe-Suche (Paket 7) danach als eigene Version.
