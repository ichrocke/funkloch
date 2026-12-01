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

Oben gibt es ein Suchfeld: Es findet Artikel, deren Titel mit dem Eingegebenen beginnt (Groß- und Kleinschreibung egal). Eine Suche im ganzen Text gibt es noch nicht. Die Wikipedia-Inhalte stehen unter CC BY-SA 4.0 (Wikipedia-Autorinnen und -Autoren); der Hinweis steht unter jedem Artikel. Funkloch Wiki lädt beim Lesen nichts aus dem Internet.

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
| KI-Chat (Testkanal, noch nicht im Release) | Funkloch KI | `funkloch-ki` |
| Notizen | Funkloch Notizen | `funkloch-notizen` |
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
(WCAG AA, 4,5:1) und `site/theme.css` zur Datei passt. Bilder der Oberfläche ohne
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

Voraussetzung: Das Repository-Secret `FUNKLOCH_SIGNING_KEY` enthält den geheimen Release-Schlüssel (`funkloch-ed25519-secret:…`), passend zum öffentlichen Schlüssel in `crates/funkloch-core/src/trusted_keys.rs`. Der geheime Schlüssel gehört nie ins Repository.

Die Dateinamen sind fest (ohne Version), damit Links wie `https://github.com/ichrocke/funkloch/releases/latest/download/funkloch-windows-x86_64.zip` immer auf die neueste Version zeigen: `funkloch-linux-x86_64.tar.gz`, `funkloch-linux-aarch64.tar.gz`, `funkloch-macos-universal.zip`, `funkloch-windows-x86_64.zip`, die Module `funkloch-wiki-<plattform>.tar.gz`, `funkloch-karte-<plattform>.tar.gz` und `funkloch-freigabe-<plattform>.tar.gz` und `funkloch-ki-<plattform>.tar.gz` (Windows `.zip`; bei der KI unter macOS `macos-aarch64` und `macos-x86_64` statt `macos-universal`), dazu `catalog.json`, `catalog.json.sig` und `SHA256SUMS`.

Module im Release:

- **Zentrale Modulliste `packaging/module.list`:** eine Zeile je Modul (Crate, Kürzel, Anzeigename, Katalogbeschreibung, Pakettypen, zusätzliche Lizenzdatei, eigenes Paketierskript, macOS-Art). Release-Workflow, `scripts/test-release-mac.sh`, `scripts/versionen-pruefen.sh` und `packaging/modul-info.py` lesen sie; im Workflow steckt keine Modulliste mehr. **Ein neues Modul hinzufügen:** Crate anlegen (eigene `version`, `[package.metadata.funkloch] min_launcher`, ggf. `needs_packs = false` (startet ohne Inhaltspaket), `data_dir = true` (Launcher übergibt `--daten <datenverzeichnis>/moduldaten/<id>`) und `[package.metadata.funkloch.freigabe]`) und eine Zeile in `packaging/module.list` ergänzen, mehr nicht. Bringt das Modul mehr mit als sein Programm (Beispiel Funkloch KI: `llama-server` samt Bibliotheken), trägt Spalte 7 sein eigenes Paketierskript ein (Aufruf `<skript> <version> <plattform> <programm> <lizenzen.txt> <zielordner>`, Beispiel `packaging/ki/make-ki-module.sh`), und Spalte 8 `je-architektur` bewirkt, dass macOS zwei Archive (`macos-aarch64`, `macos-x86_64`) statt eines universellen bekommt. `modul_packen` und `modul_dateien` in `packaging/module/liste.sh` kapseln beides für Workflow und Testskript.
- **Funkloch KI:** `packaging/ki/make-ki-module.sh` packt `funkloch-ki` zusammen mit `llama/` (`llama-server`, Bibliotheken, `LIZENZEN.txt`, `VERSION.txt`). Die Dateien lädt `packaging/ki/llama-holen.sh` beim Packen von GitHub (gepinnter llama.cpp-Tag, SHA-256 je Plattform im Skript, Abbruch bei Abweichung; nichts davon liegt im Repository, der Workflow cached sie je Plattform und Tag). Ein neuer llama.cpp-Stand = Tag und Prüfsummen in `llama-holen.sh` ändern, `crates/funkloch-ki/Cargo.toml` erhöhen. Archive: `funkloch-ki-linux-x86_64.tar.gz`, `…-linux-aarch64.tar.gz`, `…-macos-aarch64.tar.gz`, `…-macos-x86_64.tar.gz`, `…-windows-x86_64.zip`. Die Lizenztexte von llama.cpp und seinen Bibliotheken stehen in `llama/LIZENZEN.txt`, die der Rust-Bibliotheken in `THIRD-PARTY-LICENSES.txt`. Sprachmodelle sind Pakete (`"module": "funkloch-ki"`, Endung `.gguf`) in `catalog/catalog.base.json`; Auswahl und fertige Einträge: [docs/ki.md](docs/ki.md).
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

Es muss ein Release-Build sein (der Entwicklungsschlüssel ist dort nicht vertraut; der offizielle Katalog wird nur mit dem eingebauten Release-Schlüssel geprüft). Jeder Lauf nimmt einen frischen Datenordner, lädt rund 225 MB herunter und endet mit einer deutschen Zusammenfassung je Schritt; Exit-Code ≠ 0 bei Fehlern. Ergebnisse und bekannte Auffälligkeiten: [docs/abnahme.md](docs/abnahme.md). Nicht abgedeckt: Oberfläche des Launchers, Windows/Linux, zweites Gerät im Heimnetz.

### Schneller Testbuild (nur macOS)

Ein echtes Release braucht wegen der Warteschlange bei GitHub oft eine
Viertelstunde. Zum Ausprobieren geht es schneller:

```sh
scripts/test-release-mac.sh
```

Das baut `Funkloch.app` und alle Module der Liste (Funkloch Wiki, Karte, Freigabe, KI), jedes mit seiner eigenen Version plus laufender Nummer (z. B. Launcher 0.2.0.3, Wiki 0.2.1.1; die Nummer zählt je Programm und Basisversion getrennt, ein Testbuild ist neuer als die Basisversion und älter als die nächste echte). Die Testversion gelangt über `FUNKLOCH_VERSION_OVERRIDE` (Launcher), `FUNKLOCH_<KÜRZEL>_VERSION_OVERRIDE` (z. B. `FUNKLOCH_WIKI_…`, `FUNKLOCH_KARTE_…`, `FUNKLOCH_FREIGABE_…`, `FUNKLOCH_KI_…`) in die Programme; `--version` und `/health` melden dieselbe Version wie der Katalog. Das Skript übernimmt die Pakete aus
`catalog/catalog.base.json`, signiert mit dem lokalen Schlüssel
(`~/.config/funkloch-release/release-secret.key`) und lädt in das Vorab-Release
`test` hoch. Voraussetzung: `cargo install cargo-about --locked --features cli`. Damit ein installierter Launcher diese Builds anbietet, trägst Du
unter „Quellen“ einmal diese Adresse ein:

`https://github.com/ichrocke/funkloch/releases/download/test/catalog.json`

Windows und Linux bekommen Testbuilds nicht. Zum Ausprobieren danach im
Launcher (Testversion) unter „Katalog“ Funkloch Wiki, Funkloch Karte, Funkloch Freigabe, Funkloch KI (lädt `llama-server` mit, rund 13 MB) und „Wikipedia Deutsch –
Probe“ bzw. das KI-Sprachmodell (2,1 GB) installieren und in der Bibliothek starten.

## Lizenz

Der Code steht unter **MIT OR Apache-2.0**. Du kannst Dir eine der beiden Lizenzen aussuchen, siehe [LICENSE-MIT](LICENSE-MIT) und [LICENSE-APACHE](LICENSE-APACHE).

**Ausnahme: Funkloch Wiki steht unter der GPL** (GPL-3.0-or-later, siehe [LICENSE-GPL](LICENSE-GPL)). Für die Suche im ganzen Text liest es den Suchindex der Kiwix-Archive, und den kann nur die Bibliothek [Xapian](https://xapian.org) lesen, die unter der GPL steht. Ein Programm mit Xapian darf nur unter der GPL weitergegeben werden; weil darin auch Bibliotheken unter Apache-2.0 stecken, ist es Version 3. Der eigene Quellcode von Funkloch Wiki (`crates/funkloch-wiki`) steht zusätzlich unter MIT OR Apache-2.0 und lässt sich ohne Xapian weiterverwenden (`--no-default-features`); `crates/funkloch-xapian` (die Anbindung samt Xapian-Quellen) steht unter GPL-2.0-or-later. Der Launcher startet Funkloch Wiki als eigenes Programm und spricht nur über HTTP mit ihm; Launcher und alle anderen Module bleiben deshalb unter MIT OR Apache-2.0. Wo es den Quellcode zu einem Release gibt, steht in `QUELLCODE.txt` im Archiv von Funkloch Wiki. Einzelheiten: [docs/volltext.md](docs/volltext.md).

Inhalte, die über Funkloch geladen werden, haben eigene Lizenzen und sind nicht Teil dieses Repositories, zum Beispiel Wikipedia (CC BY-SA 4.0) und OpenStreetMap (ODbL). Die nötige Namensnennung zeigt Funkloch bei den jeweiligen Paketen an. Die Lizenztexte der Bibliotheken, die in den Programmen stecken, liegen jedem Download als `THIRD-PARTY-LICENSES.txt` bei.

## Danke

Funkloch ist inspiriert von [Project NOMAD](https://www.projectnomad.us). Es wurde jedoch kein Code von dort übernommen.
