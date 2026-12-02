# Funkloch – Offline-Wissensstation mit Launcher

> Ein Projekt des **Chaosinstituts** (https://chaosinstitut.de).
> Geplante Projektseite: https://funkloch.chaosinstitut.de
>
> Diese Datei ist das Projekt-Briefing für Claude Code.
> Start z. B. mit: `Lies FUNKLOCH.md und setze Meilenstein 0 und 1 um.`

**Funkloch** – Wissen, das auch dort funktioniert, wo nichts mehr geht.

## 1. Vision

Eine plattformübergreifende Offline-Wissensstation, inspiriert von Project NOMAD
(https://www.projectnomad.us), aber:

- **ohne Docker**, läuft nativ auf **Windows, macOS (Intel + Apple Silicon) und Linux**
- **deutschsprachig zuerst** (Oberfläche und Inhalte), später mehrsprachig
- aufgebaut als **Launcher** nach dem Vorbild des ArtCraft Launchers:
  Man installiert einen kleinen Launcher und lädt darüber **Module** (Programme)
  und **Pakete** (Inhalte) nach.
- **Offline-first, aber online-freundlich:** Ist Internet da, lädt man darüber bequem
  Inhalte und Updates. Fällt es weg, läuft alles Installierte weiter.
  Installation und Weitergabe zusätzlich per USB-Stick und im lokalen Netz.

### Namensschema

| Teil | Name | Binary |
|---|---|---|
| Launcher | Funkloch | `funkloch` |
| Wikipedia/ZIM-Leser | Funkloch Wiki | `funkloch-wiki` |
| Kartenviewer | Funkloch Karte | `funkloch-karte` |
| später: KI-Chat | Funkloch KI | `funkloch-ki` |
| später: Notizen | Funkloch Notizen | `funkloch-notizen` |
| Schwarzes Brett und Dateiablage im Heimnetz (noch nicht im Katalog) | Funkloch Brett | `funkloch-brett` |
| Checklisten, Vorräte, Rechner (noch nicht im Katalog) | Funkloch Vorsorge | `funkloch-vorsorge` |
| Offline-Übersetzer, Bergamot/Mozilla-Modelle (Modulliste und Release-Workflow, im Katalog ab dem nächsten Release; `docs/uebersetzer.md`) | Funkloch Übersetzer | `funkloch-uebersetzer` |
| Spracheingabe (whisper.cpp) und Vorlesen (sherpa-onnx, Piper-Stimmen, eSpeak NG als getrenntes GPL-Programm; Modulliste und Release-Workflow, im Katalog ab dem nächsten Release; `docs/sprache.md`) | Funkloch Sprache | `funkloch-sprache` |
| Paket-Werkzeug (CLI) | – | `funkloch-pack` |

Im Stil der anderen Chaosinstitut-Projekte: kostenlos, werbefrei, ohne Account, offline-fähig.

## 2. Begriffe

| Begriff | Bedeutung |
|---|---|
| **Launcher** | Native Rust-App. Zeigt den Katalog, installiert/aktualisiert/startet Module, verwaltet Pakete. Enthält selbst keine Inhalte. |
| **Modul** | Eigenständiges Programm (ein Binary pro Plattform), z. B. Wikipedia-Leser, Kartenviewer. |
| **Paket** | Inhaltsdatei(en) für ein Modul, z. B. `wikipedia-de` (ZIM), `karte-deutschland` (PMTiles). |
| **Katalog** | Signierte JSON-Datei, die alle verfügbaren Module und Pakete beschreibt. |
| **Quelle** | Ort, von dem der Katalog kommt: HTTPS-URL, lokaler Ordner (USB-Stick) oder später ein Gerät im LAN. |

## 3. Harte Regeln (nicht verhandelbar)

1. **Kein Docker, kein Node.js/Python zur Laufzeit.** Alles sind native Rust-Binaries.
2. **Online nutzen, aber nie davon abhängen.** Solange Internet da ist, soll der Launcher es
   ausdrücklich nutzen: Katalog aktualisieren, neue Module/Pakete laden, Updates installieren,
   automatisch nach neuen Versionen schauen (abschaltbar). Aber: Alles, was **einmal installiert**
   ist, muss mit gezogenem Netzwerkkabel vollständig funktionieren. Deshalb gilt für die
   Programme selbst: keine CDNs, keine externen Fonts/Skripte — jede Web-Ressource
   (JS, CSS, Fonts, Karten-Glyphs/Sprites) wird mitgeliefert. Fällt das Netz während eines
   Downloads aus, wird später fortgesetzt; nichts darf dabei kaputtgehen.
3. **Keine Telemetrie.** Netzwerkzugriffe dienen nur Katalog, Downloads und Updates.
   Die Oberfläche zeigt jederzeit an, ob online oder offline.
4. **Jeder Download wird per SHA-256 geprüft**, der Katalog per Signatur (Ed25519).
   Unvollständige oder falsche Dateien werden nie als „installiert“ markiert.
5. **Oberfläche auf Deutsch**, Texte aber von Anfang an aus Sprachdateien laden
   (nicht hart im Code), damit später weitere Sprachen leicht ergänzt werden können.
6. Code-Qualität: `cargo fmt`, `cargo clippy -- -D warnings` und `cargo test` müssen
   nach jedem Meilenstein grün sein.

## 4. Architektur

```
┌──────────────────────────────┐
│ Launcher (Rust, egui/eframe) │  ← native GUI, verwaltet alles
└──────────────┬───────────────┘
               │ startet als Prozess, übergibt Port + Pfade
   ┌───────────┼─────────────────┐
   ▼           ▼                 ▼
 Modul       Modul             Modul (später)
 funkloch-wiki  funkloch-karte        ki-chat, notizen, …
 (lokaler    (lokaler
  HTTP-       HTTP-
  Server)     Server)
   │           │
   └──── Browser/Webview zeigt die Oberfläche (localhost oder LAN)
```

**Warum Module als lokale HTTP-Server?**
- ZIM-Inhalte sind HTML, Karten laufen mit MapLibre GL JS → beides braucht ohnehin einen Browser.
- Andere Geräte im WLAN (Handy, Tablet) können dann ohne Installation mitlesen.
- Module bleiben unabhängig voneinander und vom Launcher (eigene Versionen, eigene Releases).
  **Festgelegt (2026-11-30):** Jedes Programm hat seine eigene Version im `Cargo.toml`
  seines Crates; der Release-Tag `vX.Y.Z` ist die Launcher-Version. Jedes Modul bestimmt
  selbst (`[package.metadata.funkloch] min_launcher`), welchen Launcher es mindestens braucht.
  Ein Modul mit geändertem Inhalt bekommt eine neue Version (prüft `scripts/versionen-pruefen.sh`),
  ein unverändertes behält seine und wird nicht als Update angeboten.

### 4.1 Cargo-Workspace (Vorschlag)

```
funkloch/
├── Cargo.toml              # Workspace
├── crates/
│   ├── funkloch-core/      # Gemeinsame Typen: Katalog, Manifest, Signaturprüfung,
│   │                       # Download mit Resume + SHA-256, Pfade, Plattform-Erkennung
│   ├── funkloch-launcher/  # GUI (egui/eframe), Binary-Name: `funkloch`
│   ├── funkloch-wiki/      # Modul: ZIM-Dateien ausliefern + Suche
│   └── funkloch-karte/     # Modul: PMTiles ausliefern + MapLibre-Oberfläche
├── i18n/
│   └── de.ftl              # Sprachdateien (Fluent-Format)
├── catalog/
│   ├── catalog.example.json
│   └── schema.json         # JSON-Schema für den Katalog
├── tools/
│   └── funkloch-pack/      # CLI: Pakete bauen, Prüfsummen berechnen, Katalog signieren,
│                           # USB-Stick-Ordner erzeugen
└── .github/workflows/      # CI + Release-Builds für alle Plattformen
```

### 4.2 Plattform-Kennungen

`linux-x86_64`, `linux-aarch64`, `macos-universal` (oder `macos-x86_64`/`macos-aarch64`),
`windows-x86_64`. Der Launcher erkennt die eigene Plattform automatisch und wählt das passende Binary.

**Vulkan-Varianten (Grafikkarte, ab Launcher 0.3.3):** Ein Modul darf zusätzlich
`linux-x86_64-vulkan`, `linux-aarch64-vulkan` und `windows-x86_64-vulkan` anbieten
(gedacht für Funkloch KI; nur bei Modulen, nicht beim Launcher, nicht für macOS). Die
normale Variante muss es daneben weiter geben: Launcher bis 0.3.x suchen nur die genauen
Kennungen und nehmen sie. Neue Launcher nehmen die Vulkan-Variante, wenn der Katalog eine
für die eigene Plattform anbietet und ein Vulkan-Loader vorhanden ist (`vulkan-1.dll` im
Windows-Systemordner bzw. `libvulkan.so.1` in den üblichen Bibliotheksordnern; es wird
nur nach der Datei gesehen, nichts geladen). Ist die installierte Version schon die
Vulkan-Variante, bleibt es beim Update dabei (sie enthält alle Prozessor-Teile und läuft
auch ohne Loader) – ein Stick pendelt so nicht zwischen den Varianten. Zwischen zwei
Versionen wird nie wegen der Variante neu geladen. Umgebungsvariable
`FUNKLOCH_GRAFIKKARTE`: `aus` (nie Vulkan), `an` (immer, wenn angeboten), sonst `auto`.
Daneben gibt es im Launcher unter Einstellungen „Grafikkarte für die KI“ (nur Windows und
Linux; `settings.gpu` in `state.json`: `auto` (Standard) oder `off`). Rangfolge: Umgebungsvariable
(`an`/`aus`) vor der Einstellung vor `auto`; ist die Variable gesetzt, ist die Einstellung
ausgegraut. Bei `off` startet der Launcher Funkloch KI zusätzlich mit `FUNKLOCH_GRAFIKKARTE=aus`,
das Modul rechnet dann sofort auf dem Prozessor. Ein Wechsel lädt nichts neu: Eine installierte
Vulkan-Variante bleibt bis zum nächsten Versions-Update liegen.
Warum ein Zusatz an der Kennung statt eines eigenen Feldes: Der Parser lehnt unbekannte
Kennungen und Felder nicht ab (seit 0.1.0), und Stick-Spiegel kopieren damit auch bei alten
Launchern alle Varianten mit.

### 4.3 Datenverzeichnis

Über das Crate `directories` plattformgerecht ermitteln, vom Nutzer änderbar
(Inhalte können sehr groß werden → z. B. externe Festplatte):

```
<datenverzeichnis>/
├── state.json                     # Was ist installiert, welche Version, welche Quellen
├── catalog/                       # Zuletzt geladener, verifizierter Katalog
├── modules/<modul-id>/<version>/  # Binaries + module.toml
├── packs/<paket-id>/<version>/    # Inhaltsdateien
├── moduldaten/<modul-id>/         # Eigene Daten der Programme (Notizen, Vorsorge, eigene Orte, Brett …)
├── sicherungen/                   # Kopien vor dem Wiederherstellen (die letzten drei)
└── downloads/                     # Temporär, mit .part-Dateien für Resume (nach 30 Tagen gelöscht)
```

**Eigene Daten** (`moduldaten/`) bleiben beim Aktualisieren und Entfernen eines Moduls
erhalten. Einstellungen → „Eigene Daten sichern“ schreibt sie samt unkritischen
Einstellungen (ohne Zugangscode der Freigabe) in eine unverschlüsselte ZIP-Datei,
„Wiederherstellen“ spielt sie zurück; Programme und Inhalte gehören nicht dazu, und
auch „Auf USB-Stick weitergeben“ nimmt eigene Daten nicht mit. Siehe `docs/sicherung.md`.

**Aufräumen** (Einstellungen → „Aufräumen“): Ein Update löscht die alte Version selbst;
was trotzdem liegen bleibt (alte Versionen, Reste in `downloads/` und vom Wiederherstellen,
Zwischenspeicher der Karte, unbekannte Ordner in `modules/`/`packs/`), zeigt der Abschnitt
in Gruppen mit Größe und löscht es nach Rückfrage. Aktive Versionen, laufende Programme,
`moduldaten/`, `sicherungen/` und alles außerhalb des Datenordners bleiben. Siehe
`docs/aufraeumen.md`.

Installation immer **atomar**: in `downloads/` laden → prüfen → per Rename an den Zielort verschieben.

## 5. Katalogformat

`catalog.json` plus Signaturdatei `catalog.json.sig` (Ed25519, z. B. per `ed25519-dalek`
oder kompatibel zu minisign). Der öffentliche Schlüssel ist im Launcher eingebaut.

**URLs dürfen relativ sein.** Relativ zur Katalogdatei aufgelöst → derselbe Katalog
funktioniert auf GitHub und auf einem USB-Stick.

**USB-Stick (Spiegel), umgesetzt 2026-12-01:** Die veröffentlichten Kataloge nutzen
absolute Adressen, und der Launcher kann nicht signieren. Ein Stick enthält deshalb den
unveränderten, signierten Katalog und daneben `dateien/<sha256>` (plus die
Launcher-Archive mit Originalnamen in `Funkloch installieren/`). Bei lokalen Quellen
sucht der Launcher jede Datei zuerst dort und prüft sie wie jede andere (SHA-256);
fehlt sie, gilt die Adresse im Katalog. Ein älterer Katalog stuft kein Programm zurück.
Einzelheiten: `docs/stick.md`.

```json
{
  "schema": 1,
  "generated": "2026-12-01T12:00:00Z",
  "name": "Funkloch Hauptkatalog",
  "modules": [
    {
      "id": "funkloch-wiki",
      "name": { "de": "Funkloch Wiki", "en": "Funkloch Wiki" },
      "description": { "de": "Liest Wikipedia und andere ZIM-Archive offline." },
      "version": "0.1.0",
      "min_launcher": "0.1.0",
      "builds": {
        "linux-x86_64":    { "url": "modules/funkloch-wiki-0.1.0-linux-x86_64.tar.gz", "sha256": "…", "size": 4200000 },
        "macos-universal": { "url": "modules/funkloch-wiki-0.1.0-macos-universal.tar.gz", "sha256": "…", "size": 8100000 },
        "windows-x86_64":  { "url": "modules/funkloch-wiki-0.1.0-windows-x86_64.zip", "sha256": "…", "size": 4500000 }
      }
    }
  ],
  "packs": [
    {
      "id": "wikipedia-de-mini",
      "module": "funkloch-wiki",
      "name": { "de": "Wikipedia Deutsch (Mini)" },
      "version": "2026-11",
      "language": "de",
      "files": [
        { "url": "packs/wikipedia_de_all_mini_2026-11.zim", "sha256": "…", "size": 0 }
      ],
      "license": "CC BY-SA 4.0",
      "source": "https://download.kiwix.org/zim/wikipedia/",
      "attribution": "Inhalte: Wikipedia-Autorinnen und -Autoren"
    },
    {
      "id": "karte-deutschland",
      "module": "funkloch-karte",
      "name": { "de": "Karte Deutschland" },
      "version": "2026-11",
      "files": [
        { "url": "packs/deutschland-2026-11.pmtiles", "sha256": "…", "size": 0 }
      ],
      "license": "ODbL 1.0",
      "source": "https://protomaps.com / OpenStreetMap",
      "attribution": "© OpenStreetMap-Mitwirkende"
    }
  ]
}
```

**Gruppen und „enthält“ (optional, ab Launcher nach 0.2.2):** Jedes Paket darf
`group` (lokalisiert, z. B. `{ "de": "Bundesländer" }`), `order` (Ganzzahl),
`group_note` (lokalisiert, ein Satz über der Gruppe) und `contains` (Liste von
Paket-IDs, deren Inhalt es vollständig mit abdeckt; transitiv) tragen. Der Launcher
gliedert die Inhalte eines Programms danach; Gruppen stehen nach dem kleinsten
`order`, Pakete darin nach `order`, dann Name; ohne Gruppe unter „Weitere“.
Unbekannte IDs in `contains` werden übergangen, Selbst- und Kreisbezüge machen den
Katalog ungültig. Gröbere Karten „enthalten“ genauere nicht (dafür `group_note`).
Ältere Launcher ignorieren die Felder (der Parser lehnt unbekannte Felder nicht ab).

**Dateiname aus dem Fragment (ab Launcher 0.3.8):** Eine Datei wird unter dem letzten
Pfadteil ihrer Adresse abgelegt (`packs/<id>/<version>/<name>`). Trägt die Adresse keinen
brauchbaren Namen (fremder Speicher, z. B. Mozillas `<uuid>.zst`), legt ein Fragment
`#datei=<name>` ihn fest; es geht nicht an den Server. Ältere Launcher nehmen den
Pfadteil. Genutzt von den Sprachpaketen des Übersetzers (`docs/uebersetzer.md`, „Modul“).

Bitte dazu ein **JSON-Schema** (`catalog/schema.json`) und Tests anlegen, die das Beispiel validieren.
Lizenz- und Namensnennungsangaben werden im Launcher und in den Modulen angezeigt (Pflicht bei CC BY-SA, CC BY-NC-SA und ODbL).

## 6. Modul-Schnittstelle

Jedes Modulpaket enthält eine `module.toml`:

```toml
id = "funkloch-wiki"
version = "0.1.0"
executable = "funkloch-wiki"          # unter Windows automatisch .exe
accepts_packs = ["zim"]            # Dateitypen, die das Modul verarbeitet
needs_packs = true                 # optional, Standard true; false = startet ohne Inhaltspaket
data_dir = false                   # optional, Standard false; true = bekommt --daten <ordner>
suche = false                      # optional, Standard false; true = bietet GET /api/search (Format 1)
uses = [{ module = "funkloch-wiki", arg = "--wiki-url" }]   # optional: Helfer-Modul (s. u.)

[freigabe]                         # optional: im Heimnetz freigebbar (docs/freigabe.md)
pfad = "wiki"                      # Pfadsegment unter der Freigabe: a–z, 0–9, -; nicht
                                   # "dateien", "health", "anmelden"
name = "Funkloch Wiki"             # Anzeigename (höchstens 80 Zeichen)
schreibt = false                   # optional, Standard false; true = ändert Daten
```

- Unbekannte Felder werden ignoriert (ältere Launcher lesen neuere `module.toml`).
- `needs_packs = false`: „Starten“ geht auch ohne installiertes Paket (z. B. Notizen).
- `data_dir = true`: Der Launcher hängt `--daten <datenverzeichnis>/moduldaten/<id>` an
  und legt den Ordner an. Er liegt bewusst nicht unter `modules/<id>/<version>/`:
  Aktualisieren und Entfernen des Moduls lassen die Daten stehen (der Launcher sagt das
  im Info-Bereich und beim Entfernen).
- `[freigabe]`: Fehlt der Abschnitt, gelten eingebaute Vorgaben für schon ausgelieferte
  Module: `funkloch-karte` ab 0.2.0 → `karte`/„Funkloch Karte“, `funkloch-wiki` ab 0.2.1 →
  `wiki`/„Funkloch Wiki“ (Wiki-Testbuilds 0.2.0 nahmen nur Pfade ohne Präfix an).

- `uses`: Das Modul kann andere Module als Helfer nutzen. Läuft der Helfer beim Start des
  Moduls, hängt der Launcher `<arg> <ready-Adresse des Helfers>` an (Adresse ohne
  `--base-path`-Präfix; Pfade mit und ohne Präfix gehen). `arg` beginnt mit `--` (a–z, 0–9, `-`),
  nicht `--bind/--port/--pack/--lang/--daten/--base-path`. Eingebaute Vorgabe ohne das Feld:
  `funkloch-ki` → `funkloch-wiki` mit `--wiki-url`, `funkloch-uebersetzer` → `funkloch-sprache`
  mit `--sprache-url` (Diktieren und Vorlesen). Startet oder stoppt der Helfer später, läuft
  das Modul unverändert weiter; die Bibliothekszeile sagt, ob es nachschlägt, und der
  Info-Bereich bietet „Neu starten, um Wikipedia zu nutzen“ an. Leichte Helfer
  (`launch::start_alongside`, derzeit nur Funkloch Sprache) startet der Launcher beim Start
  des Moduls ohne Browserfenster mit, wenn sie installiert sind und Pakete haben.

**Start durch den Launcher:**

```
funkloch-wiki --bind 127.0.0.1 --port 0 \
           --pack <pfad/zu/paket1> --pack <pfad/zu/paket2> \
           --lang de
```

- `--port 0` = Modul sucht sich einen freien Port.
- Sobald das Modul bereit ist, schreibt es **genau eine Zeile JSON auf stdout**:
  `{"event":"ready","url":"http://127.0.0.1:53412/"}`
- Der Launcher öffnet diese URL im Standardbrowser.
- Pflicht-Endpunkt `GET /health` → `200 {"status":"ok","version":"0.1.0"}`.
- Optional (für die übergreifende Suche, `docs/suche.md`): `GET /api/search?q=…[&limit=n]`
  → einheitliches JSON (Format 1) `[{ "title": "…", "snippet": "…", "url": "…", "art": "…" }]`;
  `art` ist optional (z. B. `artikel`, `ort`, `strasse`, `eigener-ort`, `notiz`, `checkliste`, `aushang`),
  `limit` 1 bis 50 (Standard 20), `q` höchstens 200 Zeichen. Wer es anbietet, meldet in `/health`
  `"suche": 1` und setzt `suche = true` in `module.toml` (wird aus
  `[package.metadata.funkloch] suche = true` in `Cargo.toml` erzeugt). Wiki, Karte,
  Notizen, Vorsorge und Brett bieten es an.
- Beenden: Launcher beendet den Prozess sauber (SIGTERM bzw. unter Windows Prozess-Beenden);
  das Modul darf keine Daten verlieren.
  **Umgesetzt (M2):** Der Launcher startet Module mit einer Pipe als stdin und schließt sie
  zum Beenden; ist stdin eine Pipe, beendet sich das Modul an deren Ende von selbst (nach
  3 s Gnadenfrist beendet der Launcher hart). So bleibt auch nach einem Absturz des
  Launchers kein verwaister Server zurück. Wartezeit auf die `ready`-Zeile: 20 s.
  Der Launcher öffnet nur `http://`-Adressen auf 127.0.0.1/localhost aus der `ready`-Zeile.
- Optional `--base-path <pfad>` (Standard `/`, z. B. `/wiki`): Das Modul wird weiter unter `/`
  angesprochen (ein Reverse-Proxy entfernt das Präfix und setzt `Host` auf 127.0.0.1:<port>),
  aber alle vom Modul erzeugten Adressen (Links, Formulare, `Location`, Ressourcen, `url` in
  `/api/search`) beginnen mit dem Präfix. `ready`-Zeile und `/health` bleiben unverändert.
  `/api/search` liefert `url` als Pfad ohne Rechner (z. B. `/wiki/lesen/…`).
- **Module mit `[freigabe]`** (oder eingebauter Vorgabe) startet der Launcher **immer**
  mit `--base-path /<pfad>`, auch wenn die Freigabe aus ist – so lässt sie sich zuschalten,
  ohne die Module neu zu starten. Voraussetzung: Das Modul versteht Pfade mit **und** ohne
  Präfix (der Launcher öffnet weiterhin die `ready`-Adresse ohne Präfix). Wer `[freigabe]`
  in `module.toml` schreibt, sichert das zu.
- Freigabe im lokalen Netz: **Entschieden (2026-11-30):** Kein Schalter im Launcher; das
  übernimmt ein eigenes Freigabe-Modul als Reverse-Proxy (siehe `--base-path`). Module
  prüfen `Host` streng (127.0.0.1/localhost) gegen DNS-Rebinding.
  **Umgesetzt (Launcher):** Ist `funkloch-freigabe` installiert, zeigt die Bibliothek
  „Im Heimnetz freigeben“ (beim ersten Mal mit Erklärung) und startet
  `funkloch-freigabe --bind 0.0.0.0 --port <port> --lang de --dienst <pfad>=<name>=<url>…
  [--ordner <pfad>]` (Zugangscode: Umgebungsvariable `FUNKLOCH_FREIGABE_CODE`; nur eine
  installierte Freigabe vor 0.1.1 bekommt noch `--code <text>`) für alle laufenden freigebbaren Module. Ändert sich
  die Liste (Modul gestartet/beendet) oder eine Einstellung, startet der Launcher die
  Freigabe neu (alte erst beenden, dann gleicher Port). Module mit `schreibt = true`
  gibt der Launcher mit Freigabe ab 0.1.3 auch ohne Zugangscode frei, aber nur lesend
  (`--schreibend <pfad>`: andere Geräte dürfen nur GET/HEAD/OPTIONS, das Modul bekommt
  `X-Funkloch-Nur-Lesen: 1`); mit älterer Freigabe erscheinen sie nur mit Zugangscode. Einstellungen in `state.json` unter
  `settings.freigabe` (`port`, Standard 8080; `code`, im Klartext; `ordner`; `explained`).
  Die `ready`-Zeile der Freigabe nennt in `url`/`urls` Heimnetz-Adressen; der Launcher
  zeigt sie nur an (mit QR-Code) und öffnet selbst nur die Loopback-Adresse aus `urls`.

## 7. Module im Detail

### 7.1 `funkloch-wiki`
- Liest ZIM-Dateien (Kiwix-Format) und liefert Artikel per HTTP aus.
- **Erste Aufgabe:** Rust-Optionen für ZIM evaluieren und kurz dokumentieren
  (reine Rust-Crates vs. FFI-Anbindung an `libzim`). Kriterien: Unterstützung von
  zstd-komprimierten Clustern (aktuelle ZIMs), Volltextsuche (Xapian-Index in der ZIM)
  oder Titelsuche als Minimum, Cross-Compiling für alle Zielplattformen.
- Startseite: Liste aller geladenen Pakete, Titelsuche, Zufallsartikel.
- Für Tests eine kleine ZIM-Datei verwenden (z. B. eine der kleinen Test-ZIMs von Kiwix),
  nicht die komplette Wikipedia.
- **Entschieden (M2, siehe `docs/zim.md`):** eigener ZIM-Leser in reinem Rust (libzim/Xapian
  sind GPL), Titelsuche über den Titelindex. **Seit 0.3.0 (Entscheidung 2026-12-01, siehe
  `docs/volltext.md`):** zusätzlich Volltextsuche über den Xapian-Index der Archive (nur
  xapian-core, statisch; das Modul steht dadurch unter GPL-3.0-or-later, Launcher und andere
  Module nicht). Artikel erscheinen in einem
  `iframe` unter einer schmalen Kopfleiste (CSS von Archiv und Oberfläche bleiben getrennt).
  Skripte der Archive sind aus (CSP `script-src 'none'` + `sandbox`); Wikipedia-Artikel bleiben
  ohne sie lesbar. Inhalte bekommen eine CSP, die jeden Abruf außerhalb des Moduls verbietet.
  Seit 0.3.2 hängt der Server ein eigenes kleines Stylesheet in die Artikel (nur Farben und
  Schriften, abschaltbar über „Original-Darstellung“), siehe `docs/zim.md`.
- Inhaltspakete stehen in `catalog/catalog.base.json` und zeigen direkt auf
  download.kiwix.org; Inhalte liegen weder im Repository noch in unseren Releases.

### 7.2 `funkloch-karte`
- Liefert PMTiles-Dateien per HTTP-Range aus (Crate `pmtiles` prüfen) oder als Tile-Endpunkt.
- Frontend: **MapLibre GL JS, lokal eingebettet** (z. B. via `include_bytes!`/`rust-embed`),
  inklusive Style, Glyphs (Schriften) und Sprites → **nichts aus dem Internet laden**.
- Funktionen MVP: Karte anzeigen, zoomen, Ortssuche ist optional/später.
- Für Entwicklung: kleinen Kartenausschnitt (z. B. eine Stadt) per `pmtiles extract` erzeugen.

### 7.3 Später (nicht im MVP)
- `funkloch-ki`: llama.cpp über Rust-Bindings (Metal auf macOS, CUDA/Vulkan/CPU sonst)
  **oder** Anbindung an ein vorhandenes Ollama/LM Studio (OpenAI-kompatible API).
  Später RAG über die installierten Pakete.
- `funkloch-notizen`: einfache Markdown-Notizen, lokal gespeichert.
- `funkloch-brett`: schwarzes Brett und Dateiablage für das Heimnetz (über die Freigabe, siehe docs/brett.md).
  In `packaging/module.list` eingetragen (Pfad `brett`, schreibend), mit Launcher-Symbol und in der
  Abnahme; noch nicht im Katalog.
- `funkloch-vorsorge`: Checklisten, Vorräte, Wasser- und Energie-Rechner (docs/vorsorge.md). Wie das
  Brett in der Modulliste (Pfad `vorsorge`, schreibend), mit Launcher-Symbol und in der Abnahme;
  noch nicht im Katalog.
- Paket `notfallvorsorge-de`: deutschsprachige Notfall- und Erste-Hilfe-Infos
  (Lizenzen vorher prüfen!).

## 8. Launcher (GUI)

Technik: `eframe`/`egui`, ein natives Fenster, kein Web-View.

Ansichten:
1. **Bibliothek:** installierte Module + Pakete, Button „Starten“, Speicherverbrauch.
2. **Katalog:** verfügbare Module/Pakete mit Größe, Lizenz, Sprache; „Installieren“/„Aktualisieren“.
   Vor dem Download: Gesamtgröße und freien Speicherplatz anzeigen.

Katalog und Bibliothek sind gleich aufgebaut (umgesetzt 2026-12-01): links eine schmale
Programmliste (Name ohne „Funkloch“, Zahl der Inhalte, Marke installiert/läuft/Update),
rechts nur das gewählte Programm – Kopf mit Hauptaktion und Info, darunter die Inhalte
in Gruppen (Katalogfeld `group`, standardmäßig eingeklappt; bis fünf Inhalte oder eine
Gruppe: ohne Gliederung). Ein Suchfeld über beiden Spalten („Programme und Pakete suchen“, Strg/Cmd+F, Esc leert); mit
Suche zeigt die Liste Trefferzahlen, oben „Alle Treffer“, Gruppen klappen auf. Mehrere
Quellen werden zusammengeführt: je ID gilt der gültige Eintrag mit der höchsten Version,
bei Gleichstand der von einem Stick, auf dem die Dateien liegen, sonst die zuerst genannte
Quelle. Pakete mit `contains`: „auch in … enthalten“, „Schon enthalten“ (Installieren nur
noch über Info), nach dem Installieren eines größeren Pakets ein Hinweis auf überflüssige
kleinere (nie automatisch löschen). Der Freigabe-Bereich (Adresse, QR-Code) steht in der
Bibliothek beim Programm „Freigabe“.
3. **Downloads:** Fortschritt, Pausieren/Fortsetzen (HTTP-Range-Resume), Fehler verständlich auf Deutsch.
4. **Quellen:** Katalog-URL(s) und lokale Ordner (USB-Stick) hinzufügen/entfernen.
5. **Einstellungen:** Datenverzeichnis, Sprache, LAN-Freigabe an/aus.

Suche über alles (umgesetzt 2026-12-02, `docs/suche.md`): Suchfeld oben im Hauptfenster
auf jeder Seite (Strg/Cmd+K). Der Launcher fragt die laufenden Programme mit
`suche = true` parallel über `GET /api/search` (Kern `funkloch_core::sammler`: nur
Loopback, 2,5 s, 256 KiB, `url` nur als relativer Pfad) und zeigt die Treffer nach
Programm gruppiert (Notizen, Vorsorge, Brett, Karte, Wiki; je 5, dann „Alle N“).
Nicht laufende Programme: „starten und durchsuchen“ (ohne Browserfenster); Einstellung
„Für die Suche Programme im Hintergrund starten“ (Standard aus).

Aufbau (Design „Topografie“): Seitenleiste links mit Logo, den Bereichen Bibliothek,
Katalog, Bereitschaft, USB-Stick, Quellen und Einstellungen (Strich-Symbole, `icons.rs`) und unten dem
Verbindungszustand und der Launcher-Version; bei schmalem Fenster nur Symbole. Schriften
Barlow, Barlow Condensed und JetBrains Mono sind eingebettet (SIL OFL 1.1,
`crates/funkloch-launcher/assets/schriften/`, Lizenztexte unter Einstellungen → Schriften).
Farben weiter nur aus `design/theme.toml`; Seitenleiste, Akzent als Textfarbe und
Höhenlinien leitet `style/topo.rs` daraus ab. Das Theme kennt zwei Akzentrollen:
`accent` für Text, Symbole und den aktiven Bereich, die optionalen `accent_fill` und
`on_accent_fill` für Hauptknöpfe und Balken (fehlen sie, gilt `accent`/`on_accent`).
Module mit Web-Oberfläche betten dieselben Schriften ein; jedes Modul-Archiv nennt sie in seiner
`THIRD-PARTY-LICENSES.txt` mit Urhebern, Quelle und vollem OFL-Text. Spalte 6 der
`packaging/module.list` nimmt nur eine Anhangdatei: Freigabe, Notizen und KI zeigen auf
`packaging/licenses/schriften-modul.txt` (erzeugt von `schriften-modul.sh`), Brett, Vorsorge und
Karte führen die Schriften in ihrer eigenen Anhangdatei, Wiki hinten in
`crates/funkloch-xapian/THIRD-PARTY.txt`.
Abschnittstitel stehen überall in Festbreite und Großbuchstaben (`style::section_label`).

Bereitschaft: Seite „Käme ich offline zurecht?“ – ein Satz als Gesamtaussage, darunter
Nachschlagen, Karten, Notfall-Paket, KI, Notizen, Schwarzes Brett, Vorsorge und Übersetzen (zusätzlich; Brett, Vorsorge und Übersetzer nur, wenn installiert oder wenn der geladene Katalog sie anbietet, sonst fehlt der Punkt; beim Brett steht dabei, dass es für andere Geräte die Freigabe und einen Zugangscode braucht, der Übersetzer ohne Sprachpaket ist ein Hinweis), Weitergeben, Speicher,
Aktualität und „Ohne Internet startbar“, jeweils mit Zustand (in Ordnung / Hinweis / fehlt /
zusätzlich als Zeichen und Wort) und Knopf zur passenden Stelle. Berechnet von
`funkloch_core::bereitschaft::pruefen` aus `state.json`, dem geladenen Katalog (darf
fehlen) und Messwerten; Wiki-, Karten- und KI-Pakete erkennt sie am Feld `module`, das
Notfall-Paket an der Kennung `notfall…`, die Weltübersicht ohne Straßen an `karte-welt`.
Kein Netzabruf, keine Prüfsummenläufe (nur: sind die Dateien da?).

Weitergabe per USB-Stick: In der Bibliothek „Auf USB-Stick weitergeben …“ oder über
„USB-Stick“ in der Seitenleiste: Zielordner wählen, Auswahl (vorbelegt: alles Installierte)
mit „Benötigt X von Y frei“, Fortschritt mit Abbrechen, Zusammenfassung. Startet
Funkloch selbst von einem Stick, bietet es ihn als Quelle an (`docs/stick.md`).

Einzelinstanz: Auf demselben Datenverzeichnis läuft nur ein Launcher (Dateisperre
`funkloch.lock`; löst sich bei Absturz von selbst; zweiter Start: „Funkloch läuft schon.“).
Vor dem Installieren eines Pakets mit einer Datei über 4 GiB prüft der Launcher das
Dateisystem des Datenverzeichnisses; bei FAT/FAT32 warnt der Bestätigungsdialog und sperrt
„Ja, installieren“ (Erkennung schlägt fehl → keine Sperre).

## 9. Meilensteine

Jeden Meilenstein vollständig abschließen (Build + Tests grün), dann kurz zusammenfassen, was erledigt ist und was offen bleibt.

- **M0 – Gerüst:** Workspace, Crates, CI (fmt, clippy, test auf Linux/macOS/Windows), README, Lizenz (MIT OR Apache-2.0).
- **M1 – Katalog & Installation aus lokalem Ordner:** Katalog-Typen + Schema, Signatur erzeugen/prüfen
  (`funkloch-pack sign`), Installation von Modulen und Paketen aus einem lokalen Ordner, SHA-256-Prüfung,
  atomare Installation, `state.json`. Launcher-GUI mit Bibliothek + Katalog.
- **M2 – Wissensleser:** `funkloch-wiki` mit Titelsuche und Artikelanzeige; Start aus dem Launcher.
- **M3 – Kartenviewer:** `funkloch-karte` mit eingebettetem MapLibre, vollständig offline.
- **M4 – Online-Downloads:** Katalog von HTTPS-URL, Downloads mit Resume, Fortschritt, Speicherplatzprüfung.
- **M5 – Releases:** GitHub-Actions-Releases für alle Plattformen, `funkloch-pack` erzeugt fertigen
  USB-Stick-Ordner (Launcher für alle Plattformen + Katalog + ausgewählte Pakete).
  **Umgesetzt (2026-12-01):** `funkloch-pack stick` und im Launcher „Auf USB-Stick
  weitergeben …“ (dieselbe Funktion `funkloch_core::stick::write`; `docs/stick.md`).
- **M6 – LAN-Weitergabe:** Launcher kann seinen Katalog + Dateien im LAN anbieten,
  Erkennung per mDNS (Crate `mdns-sd` prüfen); andere Launcher können davon installieren.
- **Danach:** KI-Modul, Notizen, übergreifende Suche, Notfallpaket, weitere Sprachen.

## 10. Bekannte Stolpersteine

- **macOS:** Binaries müssen signiert/notarisiert sein, sonst blockiert Gatekeeper.
  Für den Anfang dokumentieren, wie man unsignierte Builds öffnet; Signierung später in CI.
  Vom Launcher heruntergeladene Module können das Quarantäne-Attribut bekommen → behandeln.
- **Windows:** SmartScreen-Warnungen bei unsignierten Binaries; Pfadlängen; `.exe`-Endung.
- **Große Dateien:** Wikipedia-ZIMs haben zig GB → Streaming-Hash beim Download,
  nie komplett in den RAM laden; Dateisysteme wie FAT32 (4-GB-Grenze) auf USB-Sticks erkennen und warnen.
- **Lizenzen:** Wikipedia (CC BY-SA), OpenStreetMap (ODbL) → Namensnennung anzeigen.
  Keine Inhalte ins Repo aufnehmen, deren Weitergabe nicht erlaubt ist.

## 11. Offene Fragen (bei Bedarf beim Nutzer nachfragen)

- ~~Wo wird der Katalog gehostet?~~ **Entschieden (2026-11-30):** über GitHub
  (Releases des Repos `ichrocke/funkloch`).
- ~~Self-Update des Launchers?~~ **Entschieden (2026-11-30):** Ja. Der Launcher
  aktualisiert sich selbst über GitHub Releases (HTTPS, kein installiertes `git` nötig).
  Der Launcher steht dazu wie ein Modul mit Builds pro Plattform im signierten Katalog;
  es gelten dieselben Prüfungen (Ed25519-Signatur, SHA-256, atomarer Austausch).
  Umsetzung mit M4/M5.
- Welche deutschen Inhaltspakete kommen in die erste Version?
