# Suche über alles

Stand 2026-12-02: Pakete 1 bis 6 umgesetzt (unveröffentlicht, auf `main`). Alle fünf
Module mit Inhalten bieten `GET /api/search` im Format 1, der Launcher hat oben im
Hauptfenster ein Suchfeld, das die laufenden Programme zugleich durchsucht (Kern
`funkloch_core::sammler`, Oberfläche `crates/funkloch-launcher/src/app/suche.rs`).
Offen: Paket 7 (Freigabe-Suche für Handy und Browser) und der Abnahme-Teil von Paket 8.
Abschnitte 1 bis 3 sind der ursprüngliche Entwurf; was davon wie umgesetzt ist, steht
in **Abschnitt 0**.

## 0. Umgesetzt

### Antworten der Module (Format 1)

| Modul | `url` (mit `--base-path`-Präfix) | Werte von `art` |
|---|---|---|
| Wiki 0.3.3 | `/wiki/lesen/…` | `artikel` |
| Karte 0.2.5 | `/karte/?ziel=lat,lon#z/lat/lon` | `ort`, `strasse`, `eigener-ort` (`adresse` wird entfernt; der Launcher zeigt ihn wie jeden unbekannten Wert ohne Kennzeichen) |
| Notizen 0.1.5 | `/notizen/notiz/<datei>.md` | `notiz` |
| Vorsorge 0.2.0 | `/vorsorge/liste/<id>`, `/vorsorge/vorrat`, `/vorsorge/energie`, `/vorsorge/funk…`, `/vorsorge/garten/kalender` | `checkliste`, `vorrat`, `geraet`, `funk`, `garten` |
| Brett 0.2.0 | `/brett/` (Aushang), `/brett/ablage` (Datei) | `aushang`, `datei` |

Alle melden `"suche": 1` in `/health` und tragen `suche = true` in `module.toml`.
Ohne Freigabe-Angabe fehlt das Präfix; der Launcher startet Module mit
`[freigabe]`-Abschnitt aber immer mit `--base-path`. Die Module nehmen Pfade mit und
ohne Präfix an.

### Sammler (Kern, `funkloch_core::sammler`)

- Gefragt werden nur **laufende** Programme mit `suche = true` in ihrer
  installierten `module.toml` (und startbar, also mit passendem Paket). Basis ist die
  Adresse aus der `ready`-Zeile (`ModuleProcess::url`, z. B. `http://127.0.0.1:53412/`);
  die Anfrage geht an `<basis ohne Pfad>/api/search?q=…&limit=50`.
- Je Programm ein Thread, HTTP über `ureq` (wie `net.rs`, keine neue Abhängigkeit):
  Verbindung höchstens 1 s, ganze Anfrage höchstens 2,5 s, Antwort höchstens 256 KiB,
  keine Weiterleitungen, kein Proxy aus der Umgebung.
- Schutz: Basis nur `http://127.0.0.1:<port>` oder `http://[::1]:<port>` (sonst
  Fehler „Adresse“). Jeder Treffer: `url` muss mit `/` beginnen, kein `//`, kein `\`,
  keine Steuer- oder Leerzeichen, höchstens 2048 Zeichen; die Zieladresse
  (Basis + Pfad, über `Url::join`) muss auf denselben Rechner und Port zeigen – sonst
  fällt der Treffer weg (gezählt als „verworfen“). `title`/`snippet` werden eine
  Zeile Klartext (Steuerzeichen → Leerzeichen, Richtungszeichen entfernt) und auf
  200/300 Zeichen gekürzt; leerer Titel → verworfen. `art` gilt nur als Schlüssel aus
  `a-z`, `0-9`, `-` (bis 32 Zeichen). Höchstens 50 Treffer je Programm. HTML wird
  nirgends gerendert (egui zeigt Text).
- Status: 200 → Treffer; 503 → „noch nicht bereit“ mit Frist aus `Retry-After`
  (1 bis 30 s, sonst 2 s); 404 → „kennt die Suche nicht“ (Gruppe fällt weg); anderer
  Status, kaputtes JSON, zu große Antwort, Zeitlimit, keine Verbindung → Gruppe mit
  Fehler. Nie ein Absturz.
- Reihenfolge der Gruppen fest: Notizen, Vorsorge, Brett, Karte, Wiki, dann andere
  (nach Kennung). Der im Entwurf erwogene Vorrang für genau passende Titel ist
  **nicht** umgesetzt – eigene Inhalte stehen immer oben.
- `Sammler` nummeriert die Anfragen; Antworten einer älteren Nummer werden beim
  Abholen verworfen. `sammeln()` ist die blockierende Fassung (Tests, Beispiel
  `cargo run -p funkloch-core --example sammler -- <text> <modul>=<adresse> …`).

### Oberfläche (Launcher)

- Suchfeld oben im Hauptfenster auf jeder Seite, Hinweis „Alles durchsuchen …
  (Strg+K)“ (macOS „Cmd+K“). Strg/Cmd+K setzt den Fokus. Leer und fokussiert: eine
  Zeile, welche Programme durchsucht werden. Gesucht wird 250 ms nach dem letzten
  Tastendruck oder sofort mit Enter; steht Text im Feld, zeigt der Hauptbereich die
  Trefferliste statt der Seite. Esc oder „Leeren“ schließt.
- Trefferliste: je Programm Kopf (Name, Trefferzahl), darunter je Treffer Titel,
  Auszug (eine Zeile, gekürzt) und rechts das Kennzeichen der Art als Text (Artikel,
  Ort, Straße, Eigener Ort, Notiz, Checkliste, Vorrat, Gerät, Funk, Garten, Aushang,
  Datei; unbekannte Arten ohne Kennzeichen). Zunächst 5 Treffer, dann „Alle N
  anzeigen“. Pfeiltasten wählen (Treffer, „Alle anzeigen“, „starten und
  durchsuchen“), Enter öffnet, Klick ebenso. Öffnen: Browser auf die Zieladresse
  (`browser.rs`, wie beim normalen Starten).
- Zustände: sucht · Treffer · „Nichts gefunden für …“ (und „Keine Treffer in …“ für
  Programme ohne Treffer, wenn andere welche haben) · „<Programm> ist nicht gestartet
  – starten und durchsuchen“ · „<Programm> wird gestartet …“ · „<Programm> bereitet
  die Suche noch vor …“ (503; nach der Frist wird noch einmal gefragt, höchstens 15
  Mal) · „<Programm> antwortet nicht (<Grund>)“.
- „starten und durchsuchen“ startet das Programm **ohne Browserfenster**; sobald es
  läuft, wird es gefragt. Ebenso wird ein Programm gefragt, das während einer Suche
  von Hand gestartet wird oder mit neuer Adresse neu startet.
- Einstellung **„Für die Suche Programme im Hintergrund starten“** (Einstellungen →
  Suche, `state.json` `settings.suche_starten`, Standard aus; wird in Sicherungen
  mitgenommen). An: Jede neue Suche startet fehlende suchfähige Programme selbst,
  ohne Browserfenster. Sie laufen weiter, bis man sie beendet oder Funkloch schließt.
- Das Feld in der Bibliothek heißt jetzt „Programme und Pakete suchen …“ und sucht
  weiter nur in der Liste (Strg/Cmd+F).
- Bildschirmfotos: `--zustand suche-treffer|suche-nicht-gestartet|suche-keine|suche-leer`
  (künstliche Antworten).
- Nicht umgesetzt: Tab springt zur nächsten Gruppe; „Kein Paket installiert –
  Katalog öffnen“ (Programme ohne passendes Paket werden einfach nicht gefragt);
  Hervorheben der Fundstelle im Auszug.

## 1. Ist-Stand

Schon in `FUNKLOCH.md` §6 vorgesehen: `GET /api/search?q=…` → `[{"title","snippet","url"}]`
„für die spätere übergreifende Suche“. Drei Module haben das, zwei nicht.

| Modul (Version) | `/api/search` | Parameter | Antwort / Besonderheiten |
|---|---|---|---|
| Wiki 0.3.2 | ja (`server.rs`, `api_search`) | `q`, `limit` (Std. 20, max. 50 = `MAX_SEARCH_RESULTS`), `nur=titel` (nur Titel, für Vorschläge beim Tippen) | `[{"title","snippet","url"}]`. Reihenfolge: genaue Titel, Titel aus Archiven ohne Index, Volltext (Xapian, `snippet` = Klartext-Auszug), übrige Titel; doppelte URLs entfernt. `url` ist ein Pfad ohne Rechner mit `--base-path`-Präfix (`/wiki/lesen/…`). Ohne Paket: `[]` |
| Karte 0.2.4 | ja (`handle`, `search(url, true)`) | `q` (auf 100 Zeichen gekürzt), `limit`, `bei=lat,lon` | Gleiches Format, `url` = `/karte/?ziel=lat,lon#z/lat/lon`. Eigene Orte zuerst (max. 5), dann Orte, Straßen. **Ortsverzeichnis im Aufbau: Status 503, Body `[]`, Kopf `Retry-After: 2`.** Koordinaten als Eingabe („52.02, 8.53“, UTM, MGRS) liefern direkt einen Treffer. Daneben `/api/orte` (reicher: `name`, `zoom`, `lon`, `bereit`, `strassen`; nur für die Kartenoberfläche) |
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
| `art` | nein | kurzer Schlüssel aus fester Liste (tatsächliche Werte siehe Abschnitt 0: `artikel`, `ort`, `strasse`, `eigener-ort`, `notiz`, `checkliste`, `vorrat`, `geraet`, `funk`, `garten`, `aushang`, `datei`); unbekannte Werte zeigt der Launcher ohne Kennzeichen |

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

Neue Treffer aus **Vorsorge** (Entwurf; umgesetzt mit anderen Routen und Arten, siehe Abschnitt 0): Titel und Inhalt von Checklisten (`checkliste`, URL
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
