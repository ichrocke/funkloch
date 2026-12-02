# Funkloch

**Funkloch** ist eine Offline-Wissensstation: Du installierst einen kleinen Launcher und lädst darüber Programme (Module) und Inhalte (Pakete) wie Wikipedia oder Karten herunter. Danach funktioniert alles auch ohne Internet.

- kostenlos
- werbefrei
- ohne Account
- offline nutzbar, ohne Docker, ohne Telemetrie

Ein Projekt des [Chaosinstituts](https://chaosinstitut.de). Geplante Projektseite: https://funkloch.chaosinstitut.de

## Status

Frühe Entwicklung. Der Launcher lässt sich installieren und aktualisiert sich selbst. Die Module **Funkloch Wiki**, **Funkloch Karte** und **Funkloch Freigabe** sind da.

## Funkloch Karte (Karten ohne Internet)

1. Im Launcher unter **Katalog** „Funkloch Karte“ installieren.
2. Dazu ein Kartenpaket (`.pmtiles`) installieren, sobald der Katalog welche anbietet. Eigene Pakete lassen sich auch über eine Quelle (Ordner) einbinden.
3. In der **Bibliothek** bei Funkloch Karte auf **Starten** klicken. Die Karte öffnet sich in deinem Browser und lädt nichts aus dem Internet.

Die Kartendaten stehen unter der ODbL 1.0 (© OpenStreetMap-Mitwirkende); die Namensnennung zeigt die Karte unten und unter „weitere Quellen und Lizenzen“. Technik und Kartenpakete selbst bauen: [docs/karte.md](docs/karte.md).

## Funkloch Wiki (Wikipedia ohne Internet)

1. Im Launcher unter **Katalog** „Funkloch Wiki“ installieren.
2. Dazu ein Inhaltspaket installieren, zum Beispiel **„Wikipedia Deutsch – Probe“** (136 MB, zum Ausprobieren) oder **„Wikipedia Deutsch – Wichtigste Artikel (ohne Bilder)“** (1,3 GB, empfohlen). Die Pakete kommen direkt von Kiwix (download.kiwix.org).
3. In der **Bibliothek** bei Funkloch Wiki auf **Starten** klicken. Die Seite öffnet sich in deinem Browser.

Oben gibt es ein Suchfeld: Beim Tippen schlägt es Artikel vor, deren Titel mit dem Eingegebenen beginnt. Nach „Suchen“ zeigt es die passenden Titel und darunter Artikel, in deren Text die Wörter vorkommen, mit einem kurzen Auszug (Groß- und Kleinschreibung egal, auch andere Wortformen wie „Haus“ und „Häuser“). Die Suche im ganzen Text nutzt den Suchindex, den die Kiwix-Archive mitbringen; Archive ohne Index (z. B. das Notfall-Paket) werden nach Titeln durchsucht. Die Wikipedia-Inhalte stehen unter CC BY-SA 4.0 (Wikipedia-Autorinnen und -Autoren); der Hinweis steht unter jedem Artikel. Funkloch Wiki lädt beim Lesen nichts aus dem Internet.

## Notfall-Paket (Entwurf)

Für Funkloch Wiki gibt es ein selbst geschriebenes **Notfall-Paket**: kurze Anleitungen zu Erster Hilfe, Vorsorge (Stromausfall, Wasser, Hochwasser, Hitze …) und Checklisten zum Abhaken. **Es ist ein Entwurf und noch nicht fachlich geprüft**; jede Seite sagt das oben. Es ersetzt keinen Erste-Hilfe-Kurs und keine ärztliche Hilfe. Die Texte liegen als Markdown in [inhalte/notfall/](inhalte/notfall/) (Lizenz CC BY 4.0, siehe [inhalte/notfall/LIZENZ.md](inhalte/notfall/LIZENZ.md)); `sh scripts/notfall-bauen.sh` baut daraus das ZIM-Archiv und ein Druck-PDF nach `inhalte-ausgabe/`. Technik: [docs/notfall.md](docs/notfall.md).

## Auf einem USB-Stick weitergeben

In der **Bibliothek** auf **„Auf USB-Stick weitergeben …“** klicken, den Stick (oder einen Ordner darauf) wählen und ankreuzen, was mit soll – vorbelegt ist alles, was du installiert hast. Funkloch schreibt sich selbst für Windows, macOS und Linux, die Programme und die Inhalte auf den Stick. Programme lädt es dafür aus dem Internet; installierte Inhalte kopiert es. Bricht das Schreiben ab, geht es beim nächsten Mal weiter.

Wer den Stick bekommt, öffnet den Ordner **„Funkloch installieren“**, entpackt das Archiv für sein System (steht in `LIESMICH.txt`), startet Funkloch und wählt unter **Quellen** den Stick. Im Katalog steht dann „Auf dem Stick“ – installieren geht ohne Internet. Alles wird wie sonst geprüft (Signatur und SHA-256). Für Fortgeschrittene: `funkloch-pack stick --help`; Technik: [docs/stick.md](docs/stick.md).

Hinweis für USB-Sticks: Große Pakete (über 4 GB, z. B. „Alle Artikel“) passen nicht auf Sticks mit dem Dateisystem FAT32.

Unter Linux öffnet „Ordner wählen …“ (bei den Quellen) das Auswahlfenster über das XDG-Desktop-Portal (bei GNOME und KDE vorhanden) oder `zenity`. Fehlt beides, gibst Du den Pfad einfach ein.

## Geplante Module

| Teil | Name | Programm |
|---|---|---|
| Launcher | Funkloch | `funkloch` |
| Wikipedia/ZIM-Leser | Funkloch Wiki | `funkloch-wiki` |
| Kartenviewer | Funkloch Karte | `funkloch-karte` |
| Heimnetz-Freigabe | Funkloch Freigabe | `funkloch-freigabe` |
| KI-Chat | Funkloch KI | `funkloch-ki` |
| Notizen | Funkloch Notizen | `funkloch-notizen` |
| Schwarzes Brett und Dateiablage im Heimnetz (noch nicht im Katalog) | Funkloch Brett | `funkloch-brett` |
| Vorsorge: Checklisten, Vorräte, Rechner (noch nicht im Katalog) | Funkloch Vorsorge | `funkloch-vorsorge` |
| Offline-Übersetzer, Mozilla-Modelle (ab dem nächsten Release im Katalog; macOS ab 11) | Funkloch Übersetzer | `funkloch-uebersetzer` |
| Spracheingabe und Vorlesen, offline (ab dem nächsten Release im Katalog; Stimmen für de, en, fr, es, it, pl, uk, ru, ar – Arabisch als Beta) | Funkloch Sprache | `funkloch-sprache` |
| Paket-Werkzeug (Kommandozeile) | – | `funkloch-pack` |

## Aus dem Quellcode bauen

Du brauchst [Rust](https://rustup.rs) (stable). Dann:

```
cargo build --release
```

Die fertigen Programme liegen danach in `target/release/`. Unter Linux brauchst Du für die Oberfläche eventuell zusätzliche Systempakete (z. B. `libxkbcommon-dev`, `libwayland-dev`, `libgtk-3-dev`).

## Design anpassen

Das Aussehen von Launcher und Webseite steht nur in `design/theme.toml`
(Farben für hell und dunkel, Schriftgrößen, Abstände). Zum Ändern:

1. `design/theme.toml` bearbeiten (oder gegen ein anderes Design austauschen).
2. Webseiten-Variablen neu erzeugen:
   `cargo run -p funkloch-pack -- theme-css design/theme.toml > site/theme.css`
3. Launcher neu bauen (`cargo build --release -p funkloch-launcher`).

`cargo test` prüft, dass die Datei gültig ist, die Textfarben genug Kontrast haben
(WCAG AA, 4,5:1) und `site/theme.css` zur Datei passt.

**Übergang zum Design „Topografie“:** Die Webseite hat schon das neue Design. Ihre
Farben, Schriften und Maße stehen vorerst als CSS-Variablen oben in `site/style.css`;
`site/theme.css` wird erzeugt und geprüft, aber von der Webseite nicht mehr
eingebunden. Launcher und Module nutzen `design/theme.toml` (seit Dezember 2026 mit den Farben von „Topografie“).
Beim Umbau von Launcher und Modulen kommen die neuen Werte nach `design/theme.toml`:
Dafür braucht die Datei neue Schlüssel (getrennte Akzentrollen: Fläche `#FF8A3D`,
Text/Symbol hell `#A84300`, Linie hell `#D9641A`; Hauptknopf; zweite Nebentextfarbe;
Höhenlinien; Überschrift-Schrift; zwei Eckenrundungen), die `funkloch-core/src/theme.rs`
(`deny_unknown_fields`) und `theme::css` kennen müssen. Danach liest die Webseite
wieder `site/theme.css`. Die Schriften der Webseite (Barlow, Barlow Condensed,
JetBrains Mono, SIL OFL 1.1) liegen in `site/schriften/`. Bilder der Oberfläche ohne
Bildschirm: `cargo run -p funkloch-launcher --features screenshot -- --debug-screenshot bild.png --theme dunkel --ansicht katalog`.

## Installieren und aktualisieren

Du installierst Funkloch **einmal von Hand**. Danach aktualisiert es sich mit einem Klick selbst.

Die Programme sind vorerst **nicht signiert** (das kostet Geld bei Apple und Microsoft). Deshalb warnt dein System beim ersten Start. Das ist bei Funkloch erwartet – bestätige die Warnung einmal, wie unten beschrieben.

### Windows

1. [funkloch-windows-x86_64.zip](https://github.com/ichrocke/funkloch/releases/latest/download/funkloch-windows-x86_64.zip) herunterladen und entpacken (Rechtsklick → „Alle extrahieren“), z. B. in `Dokumente\Funkloch`.
2. `funkloch.exe` doppelt anklicken.
3. Beim ersten Start warnt SmartScreen: auf **„Weitere Informationen“** und dann **„Trotzdem ausführen“** klicken.

### macOS (Intel und Apple Silicon)

1. [funkloch-macos-universal.zip](https://github.com/ichrocke/funkloch/releases/latest/download/funkloch-macos-universal.zip) herunterladen und doppelt anklicken. Es entsteht `Funkloch.app`.
2. `Funkloch.app` in den Ordner **Programme** ziehen und dort doppelt anklicken.
3. macOS meldet, dass es die App nicht prüfen kann: Meldung schließen, dann **Systemeinstellungen → Datenschutz & Sicherheit** öffnen, ganz nach unten scrollen und bei Funkloch auf **„Dennoch öffnen“** klicken.

Wichtig: Starte Funkloch aus dem Ordner „Programme“, nicht direkt aus „Downloads“ – sonst kann es sich nicht selbst aktualisieren.

### Linux (x86_64 und ARM, z. B. Raspberry Pi)

1. [funkloch-linux-x86_64.tar.gz](https://github.com/ichrocke/funkloch/releases/latest/download/funkloch-linux-x86_64.tar.gz) bzw. [funkloch-linux-aarch64.tar.gz](https://github.com/ichrocke/funkloch/releases/latest/download/funkloch-linux-aarch64.tar.gz) herunterladen.
2. Entpacken und das Programm z. B. nach `~/.local/bin/` legen: `tar -xzf funkloch-linux-*.tar.gz && mv funkloch ~/.local/bin/`
3. `funkloch` starten. Für einen Eintrag im Startmenü `funkloch.desktop` nach `~/.local/share/applications/` kopieren.

### Aktualisieren

Funkloch schaut beim Start im Hintergrund nach, ob es eine neue Version gibt (abschaltbar unter **Einstellungen**). Gibt es eine, erscheint oben **„Neue Version … ist da“** – ein Klick auf **„Jetzt aktualisieren“** genügt. Funkloch lädt die neue Version, prüft sie (Signatur und SHA-256), tauscht sich aus und startet neu. Geht etwas schief, bleibt die alte Version unverändert.

Ohne Internet passiert nichts: Funkloch zeigt dann still „Offline“ an, alles Installierte läuft weiter. Funkloch sendet keine Daten über dich – es lädt nur den Katalog und die Dateien, die du installierst.

Die Prüfsummen aller Dateien stehen in `SHA256SUMS` beim jeweiligen [Release](https://github.com/ichrocke/funkloch/releases/latest).

## Für Maintainer: Release erstellen

Ein Release baut der Workflow `.github/workflows/release.yml` automatisch:

1. **Versionen erhöhen** (siehe „Versionen“ unten): mindestens die Launcher-Version in `crates/funkloch-launcher/Cargo.toml` (`version = "0.2.0"`), dazu jedes Modul, das sich seit dem letzten Release geändert hat. Danach `scripts/versionen-pruefen.sh --release` ausführen, `cargo build` laufen lassen (aktualisiert `Cargo.lock`) und in `CHANGELOG.md` den Abschnitt „[Unveröffentlicht]“ in „[0.2.0] – Datum“ umbenennen. Committen und pushen.
2. **Tag setzen und pushen:** `git tag v0.2.0 && git push origin v0.2.0` – der Tag bezeichnet die **Launcher-Version** und muss genau `v` + die Version in `crates/funkloch-launcher/Cargo.toml` sein, sonst bricht der Workflow ab.
3. **Workflow abwarten:** Er baut für Linux (x86_64, aarch64), macOS (universell, als `Funkloch.app`) und Windows, erzeugt `catalog.json` mit Größen und SHA-256, signiert ihn mit dem Secret `FUNKLOCH_SIGNING_KEY`, prüft die Signatur gegen den im Launcher eingebauten Release-Schlüssel und legt das GitHub-Release an.

**Probelauf ohne Veröffentlichung:** Jeder Lauf von `release.yml`, der nicht von einem Tag `v*` kommt – ein Push auf den Zweig `release-probe` (`git push -f origin HEAD:release-probe`) oder „Run workflow“ in GitHub –, baut alles wie ein echtes Release und erzeugt den Katalog, überspringt aber die Prüfung „Tag = Launcher-Version“ (die Versionsprüfung meldet nur Warnungen), signiert nichts (das Secret wird nicht benutzt) und legt kein Release an. Archive (`dist-<plattform>`) und der unsignierte Katalog (`probe-katalog`) hängen 7 Tage als Artefakte am Lauf (`gh run download <nummer>`). Vor jedem Release mit neuen Modulen oder geänderten Paketierskripten empfohlen.

Voraussetzung: Das Repository-Secret `FUNKLOCH_SIGNING_KEY` enthält den geheimen Release-Schlüssel (`funkloch-ed25519-secret:…`), passend zum öffentlichen Schlüssel in `crates/funkloch-core/src/trusted_keys.rs`. Der geheime Schlüssel gehört nie ins Repository.

Die Dateinamen sind fest (ohne Version), damit Links wie `https://github.com/ichrocke/funkloch/releases/latest/download/funkloch-windows-x86_64.zip` immer auf die neueste Version zeigen: `funkloch-linux-x86_64.tar.gz`, `funkloch-linux-aarch64.tar.gz`, `funkloch-macos-universal.zip`, `funkloch-windows-x86_64.zip`, die Module `funkloch-wiki-<plattform>.tar.gz`, `funkloch-karte-<plattform>.tar.gz` und `funkloch-freigabe-<plattform>.tar.gz` und `funkloch-ki-<plattform>.tar.gz` (Windows `.zip`; bei der KI unter macOS `macos-aarch64` und `macos-x86_64` statt `macos-universal`, unter Linux und Windows zusätzlich die Vulkan-Varianten `funkloch-ki-linux-x86_64-vulkan.tar.gz`, `funkloch-ki-linux-aarch64-vulkan.tar.gz`, `funkloch-ki-windows-x86_64-vulkan.zip`), dazu `catalog.json`, `catalog.json.sig` und `SHA256SUMS`.

Module im Release:

- **Zentrale Modulliste `packaging/module.list`:** eine Zeile je Modul (Crate, Kürzel, Anzeigename, Katalogbeschreibung, Pakettypen, zusätzliche Lizenzdatei, eigenes Paketierskript, macOS-Art). Release-Workflow, `scripts/versionen-pruefen.sh` und `packaging/modul-info.py` lesen sie; im Workflow steckt keine Modulliste mehr. **Ein neues Modul hinzufügen:** Crate anlegen (eigene `version`, `[package.metadata.funkloch] min_launcher`, ggf. `needs_packs = false` (startet ohne Inhaltspaket), `data_dir = true` (Launcher übergibt `--daten <datenverzeichnis>/moduldaten/<id>`) und `[package.metadata.funkloch.freigabe]`) und eine Zeile in `packaging/module.list` ergänzen, mehr nicht. Bringt das Modul mehr mit als sein Programm (Beispiel Funkloch KI: `llama-server` samt Bibliotheken), trägt Spalte 7 sein eigenes Paketierskript ein (Aufruf `<skript> <version> <plattform> <programm> <lizenzen.txt> <zielordner>`, Beispiel `packaging/ki/make-ki-module.sh`), und Spalte 8 `je-architektur` bewirkt, dass macOS zwei Archive (`macos-aarch64`, `macos-x86_64`) statt eines universellen bekommt. `modul_packen` und `modul_dateien` in `packaging/module/liste.sh` kapseln beides für den Workflow.
- **Funkloch KI:** `packaging/ki/make-ki-module.sh` packt `funkloch-ki` zusammen mit `llama/` (`llama-server`, Bibliotheken, `LIZENZEN.txt`, `VERSION.txt`). Die Dateien lädt `packaging/ki/llama-holen.sh` beim Packen von GitHub (gepinnter llama.cpp-Tag, SHA-256 je Plattform im Skript, Abbruch bei Abweichung; nichts davon liegt im Repository, der Workflow cached sie je Plattform und Tag). Ein neuer llama.cpp-Stand = Tag und Prüfsummen in `llama-holen.sh` ändern, `crates/funkloch-ki/Cargo.toml` erhöhen. Archive: `funkloch-ki-linux-x86_64.tar.gz`, `…-linux-aarch64.tar.gz`, `…-macos-aarch64.tar.gz`, `…-macos-x86_64.tar.gz`, `…-windows-x86_64.zip`, dazu die Vulkan-Varianten (Grafikkarte) `…-linux-x86_64-vulkan.tar.gz`, `…-linux-aarch64-vulkan.tar.gz`, `…-windows-x86_64-vulkan.zip` (Katalogschlüssel `<kennung>-vulkan`). Welche Module Vulkan-Varianten bekommen, steht in `MODUL_VULKAN` in `packaging/module/liste.sh`; das Paketierskript des Moduls muss die Plattform `<kennung>-vulkan` kennen, und `funkloch-pack module` verlangt daneben immer die normale Variante derselben Plattform. Die Lizenztexte von llama.cpp und seinen Bibliotheken stehen in `llama/LIZENZEN.txt`, die der Rust-Bibliotheken in `THIRD-PARTY-LICENSES.txt`. Sprachmodelle sind Pakete (`"module": "funkloch-ki"`, Endung `.gguf`) in `catalog/catalog.base.json`; Auswahl und fertige Einträge: [docs/ki.md](docs/ki.md).
- **Funkloch Übersetzer:** Der Workflow baut je Plattform das Hilfsprogramm `bergamot-worker` aus gepinnten Quellen (`packaging/uebersetzer/bergamot-bauen.sh`, Windows mit MSVC; Zwischenspeicher nur bei exakt gleichem Stand von Quell-Pins, Patches, Bauskript und Worker-Quelltext), übersetzt zur Probe einen deutschen Satz (Modelle SHA-256-gepinnt aus `modelle-liste.txt`) und packt dann mit `packaging/uebersetzer/make-uebersetzer-module.sh` (`FUNKLOCH_BERGAMOT_WORKER_DIR/<plattform>/`). macOS je Architektur (`macos-aarch64`, `macos-x86_64`, je ~8 MB Worker), Mindest-macOS des Workers 11.0 – auf älteren Macs meldet das Modul das beim Übersetzen. Lizenzen: `THIRD-PARTY-LICENSES.txt` (Rust, Schriften, Verweis) und `bergamot/LIZENZEN.txt` (Bergamot, Marian und Co.). Sprachpakete erzeugt `packaging/uebersetzer/katalog-erzeugen.py` aus `packaging/uebersetzer/vorarbeit/modelle.json` in `catalog/catalog.base.json` (nicht von Hand ändern; `--pruefen` vergleicht). Einzelheiten: [docs/uebersetzer.md](docs/uebersetzer.md).
- **Funkloch Sprache:** Je Plattform baut der Workflow `whisper-server` (whisper.cpp) und eSpeak NG aus gepinnten Quellen (`packaging/sprache/pins.sh`, Zwischenspeicher nur mit exaktem Schlüssel), holt die statischen sherpa-onnx-Bibliotheken (SHA-256 gepinnt) und baut das Programm ein zweites Mal mit Feature `tts` (eigener Zielordner; Windows `+crt-static`, macOS je Architektur, Mindest-macOS 11.0 bzw. 10.15). Abbruch, falls `sherpa-onnx-sys` selbst etwas lädt (`sherpa-onnx-prebuilt`) oder ein Programm an fremden Bibliotheken bzw. der VC++-Laufzeit hängt. Gepackt wird mit `packaging/sprache/make-sprache-module.sh` (`FUNKLOCH_SPRACHE_DIR/<plattform>/whisper|espeak`); danach prüft `packaging/sprache/modul-pruefen.py` das **ausgepackte Archiv** (starten, `/health`, `/api/faehigkeiten`, ein Satz mit der Stimme Kerstin vorlesen und mit dem Erkennungsmodell „klein“ wiedererkennen; macOS x86_64 unter Rosetta). Einmal je Release (Job `sprache-dateien`) entstehen zusätzliche Release-Dateien: `espeak-ng-<commit>.tar.gz` (Quelltext zum ausgelieferten eSpeak NG, GPL-3.0 – muss bei jeder Veröffentlichung dabei sein), `funkloch-sprache-LIZENZEN.txt`, `funkloch-sprache-LIZENZEN-onnxruntime-Drittteile.txt` und die umgewandelten Stimmen (`stimme-umwandeln.py`, je Stimme vier Dateien, zusammen ~590 MB; bytegleich zu SHA-256/Größe in `packaging/sprache/stimmen.json`, sonst Abbruch). Katalog: `packaging/sprache/katalog-erzeugen.py` schreibt die Erkennungsmodelle (absolute Adressen bei Hugging Face) und die Stimmen (nur Dateiname) in `catalog/catalog.base.json`; `funkloch-pack packs --base-url` setzt beim Release die Adresse des Releases vor die Stimmen. Einzelheiten: [docs/sprache.md](docs/sprache.md), Abschnitt „Einbindung“.
- Der Workflow baut alle Module der Liste (macOS universell, ad hoc signiert; Funkloch KI je Architektur) und packt sie mit `packaging/module/make-module.sh` (enthält `module.toml`, Programm, Lizenzen). Ein Modul ohne Pakettypen (Funkloch Freigabe) bekommt `accepts_packs = []`.
- **Freigabe im Heimnetz:** Gibt ein Modul in seinem `Cargo.toml` `[package.metadata.funkloch.freigabe]` (`pfad`, `name`, `schreibt`) an, schreibt `make-module.sh` daraus den Abschnitt `[freigabe]` in `module.toml` (Wiki: `wiki`, Karte: `karte`, Notizen: `notizen` mit `schreibt = true`); `needs_packs`/`data_dir` landen ebenso in `module.toml`, wenn sie vom Standard abweichen. Ohne diese Metadaten gibt es den Abschnitt nicht, das Modul wird dann nicht freigegeben. Format: [docs/freigabe.md](docs/freigabe.md).
- Jedes Archiv enthält `THIRD-PARTY-LICENSES.txt` mit den Lizenztexten der eingebauten Bibliotheken (erzeugt mit `cargo-about`, Einstellungen in `packaging/licenses/`). Beim Kartenmodul hängen Workflow und Testskript zusätzlich `crates/funkloch-karte/assets/THIRD-PARTY.txt` an (MapLibre, pmtiles.js, Noto Sans).
- Der Katalog entsteht in drei Schritten: `funkloch-pack launcher`, `funkloch-pack module` (je Modul der Liste einmal; prüft `module.toml` in jedem Archiv; trägt Version und `min_launcher` des jeweiligen Moduls aus dessen `Cargo.toml` ein, nicht die Release-Version) und `funkloch-pack packs --template catalog/catalog.base.json`.
- **Kartenpakete pflegen:** `.pmtiles`-Pakete (`"module": "funkloch-karte"`, `"license": "ODbL 1.0"`, Namensnennung „© OpenStreetMap-Mitwirkende“) gehören ebenfalls in `catalog/catalog.base.json`; Ausschnitte baut man mit `pmtiles extract` (siehe `docs/karte.md`). Ohne Einträge dort bleibt das Modul im Katalog, aber ohne Karten.
- **Inhaltspakete pflegen:** `catalog/catalog.base.json` enthält die Wikipedia-Pakete mit absoluter Adresse bei Kiwix, Größe und SHA-256 (Kiwix veröffentlicht neben jeder Datei eine `.sha256`). Kiwix löscht alte Monatsstände nach einiger Zeit – dann schlägt der Download fehl. Vor jedem Release prüfen und auf den neuesten Stand bringen (Dateiname, `version`, `size`, `sha256`); `cargo test` prüft die Datei gegen das Schema.

Einen Katalog von Hand erzeugen und signieren geht auch lokal mit `funkloch-pack launcher …` und `funkloch-pack sign …` (`--help` zeigt die Optionen; ohne `--key` liest `sign` den Schlüssel aus der Umgebungsvariable `FUNKLOCH_SIGNING_KEY`).

### Versionen

Jedes ausgelieferte Programm hat seine **eigene Version** in seinem `Cargo.toml`: `crates/funkloch-launcher`, `crates/funkloch-wiki`, `crates/funkloch-karte` (beide begannen bei 0.2.0) und `crates/funkloch-freigabe` (beginnt bei 0.1.0) und `crates/funkloch-notizen` (beginnt bei 0.1.0) und `crates/funkloch-ki` (beginnt bei 0.1.0); allgemein jedes Modul aus `packaging/module.list`. `funkloch-core` und `funkloch-pack` sind intern und nicht ausgeliefert (Version `0.0.0`, ohne Bedeutung); Edition, Lizenz und Repository kommen weiter aus `[workspace.package]`.

- **Launcher erhöhen:** `version` in `crates/funkloch-launcher/Cargo.toml`. Das ist zugleich der Release-Tag (`vX.Y.Z`). Ein Release entsteht nur so; auch ein reines Modul-Update braucht deshalb einen neuen Launcher-Stand.
- **Modul erhöhen:** `version` in `crates/<modul>/Cargo.toml` (z. B. `crates/funkloch-freigabe/Cargo.toml`). Jedes Release baut zwar alle Module neu, trägt aber deren eigene Version in den Katalog ein. Bleibt die Modulversion gleich, sieht ein Nutzer mit dem installierten Modul kein Update.
- **`min_launcher`:** Jedes Modul legt in `[package.metadata.funkloch] min_launcher = "0.2.0"` fest, welchen Launcher es mindestens braucht. Nur erhöhen, wenn das Modul wirklich etwas Neues vom Launcher verlangt (und nie über die aktuelle Launcher-Version, das prüft `packaging/modul-info.py`).
- **Die Regel (`scripts/versionen-pruefen.sh`, läuft in der CI und vor jedem Release):** Verglichen wird mit dem letzten Release-Tag (`v*`, der nicht auf dem aktuellen Stand liegt). Sind Dateien eines Moduls geändert (`crates/<modul>/`, `i18n/<modul>.*.ftl`), seine Version aber gleich geblieben, schlägt die Prüfung fehl und nennt die Version, die zu erhöhen ist. So gibt es nie zwei verschiedene Programme unter derselben Modulversion. Änderungen an `crates/funkloch-core` oder `design/theme.toml` stecken in jedem Programm, führen aber nur zu einer **Warnung**: Eine Pflicht würde bei fast jeder Änderung alle Module zum Erhöhen zwingen. Wirkt die Änderung auf ein Modul, erhöhst Du dessen Version trotzdem. Gibt es noch keinen früheren Tag oder hatte ein Crate dort noch keinen Stand, wird nichts verglichen. Mit `--release` (Release-Workflow) muss außerdem die Launcher-Version über der des vorigen Tags liegen.
- **Änderungsprotokoll:** Einträge in `CHANGELOG.md`, die nur ein Modul betreffen, beginnen mit dessen Namen und Version („Funkloch Wiki 0.2.1: …“), die Abschnittsüberschriften tragen die Launcher-Version.
- Die Release-Dateien kommen aus `packaging/modul-info.py` (nur Python 3 und `cargo`, kein `jq`): `packaging/modul-info.py --env` gibt alle Versionen und `min_launcher`-Werte aus.

### Katalog pflegen

`python3 scripts/katalog-pflegen.py --pruefen` meldet veraltete oder tote
Kiwix-Einträge (Exit 2 = neuere Stände, Exit 1 = Fehler oder toter Link);
`--schreiben` aktualisiert `catalog/catalog.base.json`. Der Workflow
`katalog-pflege.yml` macht das wöchentlich und öffnet einen Pull Request. Dafür
muss in den Repository-Einstellungen „Allow GitHub Actions to create and approve
pull requests“ eingeschaltet sein. Signiert wird erst beim Release.

### Release abnehmen

Nach dem Veröffentlichen prüft ein Abnahmetest das **echte** Release über den normalen Weg (Katalog laden, Signatur prüfen, Module und je ein kleines Paket installieren, starten, Probe, Freigabe davorschalten, beenden):

```sh
cargo run --release -p funkloch-core --example abnahme -- [--katalog <url>] [--daten <ordner>]
# oder mit anschließender Prüfung von Signatur, xattr und module.toml (macOS):
scripts/abnahme.sh
```

Es muss ein Release-Build sein (der Entwicklungsschlüssel ist dort nicht vertraut; der offizielle Katalog wird nur mit dem eingebauten Release-Schlüssel geprüft). Jeder Lauf nimmt einen frischen Datenordner, lädt rund 225 MB herunter (mit dem Übersetzer und seinem Grundpaket rund 50 MB mehr, mit Funkloch Sprache, Erkennungsmodell „klein“ und deutscher Stimme rund 145 MB mehr) und endet mit einer deutschen Zusammenfassung je Schritt; Exit-Code ≠ 0 bei Fehlern. Ergebnisse und bekannte Auffälligkeiten: [docs/abnahme.md](docs/abnahme.md). Nicht abgedeckt: Oberfläche des Launchers, Windows/Linux, zweites Gerät im Heimnetz.

## Lizenz

Der Code steht unter **MIT OR Apache-2.0**. Du kannst Dir eine der beiden Lizenzen aussuchen, siehe [LICENSE-MIT](LICENSE-MIT) und [LICENSE-APACHE](LICENSE-APACHE).

**Ausnahme: Funkloch Wiki steht unter der GPL** (GPL-3.0-or-later, siehe [LICENSE-GPL](LICENSE-GPL)). Für die Suche im ganzen Text liest es den Suchindex der Kiwix-Archive, und den kann nur die Bibliothek [Xapian](https://xapian.org) lesen, die unter der GPL steht. Ein Programm mit Xapian darf nur unter der GPL weitergegeben werden; weil darin auch Bibliotheken unter Apache-2.0 stecken, ist es Version 3. Der eigene Quellcode von Funkloch Wiki (`crates/funkloch-wiki`) steht zusätzlich unter MIT OR Apache-2.0 und lässt sich ohne Xapian weiterverwenden (`--no-default-features`); `crates/funkloch-xapian` (die Anbindung samt Xapian-Quellen) steht unter GPL-2.0-or-later. Der Launcher startet Funkloch Wiki als eigenes Programm und spricht nur über HTTP mit ihm; Launcher und alle anderen Module bleiben deshalb unter MIT OR Apache-2.0. Wo es den Quellcode zu einem Release gibt, steht in `QUELLCODE.txt` im Archiv von Funkloch Wiki. Einzelheiten: [docs/volltext.md](docs/volltext.md).

Die Texte des Notfall-Pakets in `inhalte/notfall/` stehen unter CC BY 4.0 (siehe [inhalte/notfall/LIZENZ.md](inhalte/notfall/LIZENZ.md)). Andere Inhalte, die über Funkloch geladen werden, haben eigene Lizenzen und sind nicht Teil dieses Repositories, zum Beispiel Wikipedia (CC BY-SA 4.0) und OpenStreetMap (ODbL). Einzelne Pakete (iFixit) dürfen nur nicht kommerziell genutzt und weitergegeben werden (CC BY-NC-SA). Die nötige Namensnennung zeigt Funkloch bei den jeweiligen Paketen an. Die Lizenztexte der Bibliotheken, die in den Programmen stecken, liegen jedem Download als `THIRD-PARTY-LICENSES.txt` bei.

## Danke

Funkloch ist inspiriert von [Project NOMAD](https://www.projectnomad.us). Es wurde jedoch kein Code von dort übernommen.
