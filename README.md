# Funkloch

**Funkloch** ist eine Offline-Wissensstation: Du installierst einen kleinen Launcher und lädst darüber Programme (Module) und Inhalte (Pakete) wie Wikipedia oder Karten herunter. Danach funktioniert alles auch ohne Internet.

- kostenlos
- werbefrei
- ohne Account
- offline nutzbar, ohne Docker, ohne Telemetrie

Ein Projekt des [Chaosinstituts](https://chaosinstitut.de). Geplante Projektseite: https://funkloch.chaosinstitut.de

## Status

Frühe Entwicklung. Der Launcher lässt sich installieren und aktualisiert sich selbst. Die Module **Funkloch Wiki** und **Funkloch Karte** sind da.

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

Hinweis für USB-Sticks: Große Pakete (über 4 GB, z. B. „Alle Artikel“) passen nicht auf Sticks mit dem Dateisystem FAT32.

Unter Linux öffnet „Ordner wählen …“ (bei den Quellen) das Auswahlfenster über das XDG-Desktop-Portal (bei GNOME und KDE vorhanden) oder `zenity`. Fehlt beides, gibst Du den Pfad einfach ein.

## Geplante Module

| Teil | Name | Programm |
|---|---|---|
| Launcher | Funkloch | `funkloch` |
| Wikipedia/ZIM-Leser | Funkloch Wiki | `funkloch-wiki` |
| Kartenviewer | Funkloch Karte | `funkloch-karte` |
| später: KI-Chat | Funkloch KI | `funkloch-ki` |
| später: Notizen | Funkloch Notizen | `funkloch-notizen` |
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

1. **Version erhöhen** in `Cargo.toml` (`[workspace.package] version`, z. B. `0.2.0`), `cargo build` laufen lassen (aktualisiert `Cargo.lock`) und in `CHANGELOG.md` den Abschnitt „[Unveröffentlicht]“ in „[0.2.0] – Datum“ umbenennen. Committen und pushen.
2. **Tag setzen und pushen:** `git tag v0.2.0 && git push origin v0.2.0` – der Tag muss genau `v` + Version sein, sonst bricht der Workflow ab.
3. **Workflow abwarten:** Er baut für Linux (x86_64, aarch64), macOS (universell, als `Funkloch.app`) und Windows, erzeugt `catalog.json` mit Größen und SHA-256, signiert ihn mit dem Secret `FUNKLOCH_SIGNING_KEY`, prüft die Signatur gegen den im Launcher eingebauten Release-Schlüssel und legt das GitHub-Release an.

Voraussetzung: Das Repository-Secret `FUNKLOCH_SIGNING_KEY` enthält den geheimen Release-Schlüssel (`funkloch-ed25519-secret:…`), passend zum öffentlichen Schlüssel in `crates/funkloch-core/src/trusted_keys.rs`. Der geheime Schlüssel gehört nie ins Repository.

Die Dateinamen sind fest (ohne Version), damit Links wie `https://github.com/ichrocke/funkloch/releases/latest/download/funkloch-windows-x86_64.zip` immer auf die neueste Version zeigen: `funkloch-linux-x86_64.tar.gz`, `funkloch-linux-aarch64.tar.gz`, `funkloch-macos-universal.zip`, `funkloch-windows-x86_64.zip`, die Module `funkloch-wiki-<plattform>.tar.gz` und `funkloch-karte-<plattform>.tar.gz` (Windows `.zip`), dazu `catalog.json`, `catalog.json.sig` und `SHA256SUMS`.

Was sich mit dem Wiki-Modul am Release geändert hat:

- Der Workflow baut auch `funkloch-wiki` und `funkloch-karte` (macOS universell, ad hoc signiert) und packt es mit `packaging/module/make-module.sh` (enthält `module.toml`, Programm, Lizenzen).
- Jedes Archiv enthält `THIRD-PARTY-LICENSES.txt` mit den Lizenztexten der eingebauten Bibliotheken (erzeugt mit `cargo-about`, Einstellungen in `packaging/licenses/`). Beim Kartenmodul hängen Workflow und Testskript zusätzlich `crates/funkloch-karte/assets/THIRD-PARTY.txt` an (MapLibre, pmtiles.js, Noto Sans).
- Der Katalog entsteht in drei Schritten: `funkloch-pack launcher`, `funkloch-pack module` (je Modul einmal, `funkloch-wiki` und `funkloch-karte`; prüft `module.toml` in jedem Archiv; `min_launcher` = diese Version, weil ältere Launcher Module nicht starten können) und `funkloch-pack packs --template catalog/catalog.base.json`.
- **Kartenpakete pflegen:** `.pmtiles`-Pakete (`"module": "funkloch-karte"`, `"license": "ODbL 1.0"`, Namensnennung „© OpenStreetMap-Mitwirkende“) gehören ebenfalls in `catalog/catalog.base.json`; Ausschnitte baut man mit `pmtiles extract` (siehe `docs/karte.md`). Ohne Einträge dort bleibt das Modul im Katalog, aber ohne Karten.
- **Inhaltspakete pflegen:** `catalog/catalog.base.json` enthält die Wikipedia-Pakete mit absoluter Adresse bei Kiwix, Größe und SHA-256 (Kiwix veröffentlicht neben jeder Datei eine `.sha256`). Kiwix löscht alte Monatsstände nach einiger Zeit – dann schlägt der Download fehl. Vor jedem Release prüfen und auf den neuesten Stand bringen (Dateiname, `version`, `size`, `sha256`); `cargo test` prüft die Datei gegen das Schema.

Einen Katalog von Hand erzeugen und signieren geht auch lokal mit `funkloch-pack launcher …` und `funkloch-pack sign …` (`--help` zeigt die Optionen; ohne `--key` liest `sign` den Schlüssel aus der Umgebungsvariable `FUNKLOCH_SIGNING_KEY`).

### Katalog pflegen

`python3 scripts/katalog-pflegen.py --pruefen` meldet veraltete oder tote
Kiwix-Einträge (Exit 2 = neuere Stände, Exit 1 = Fehler oder toter Link);
`--schreiben` aktualisiert `catalog/catalog.base.json`. Der Workflow
`katalog-pflege.yml` macht das wöchentlich und öffnet einen Pull Request. Dafür
muss in den Repository-Einstellungen „Allow GitHub Actions to create and approve
pull requests“ eingeschaltet sein. Signiert wird erst beim Release.

### Schneller Testbuild (nur macOS)

Ein echtes Release braucht wegen der Warteschlange bei GitHub oft eine
Viertelstunde. Zum Ausprobieren geht es schneller:

```sh
scripts/test-release-mac.sh
```

Das baut `Funkloch.app` und die Module Funkloch Wiki und Funkloch Karte, übernimmt die Pakete aus
`catalog/catalog.base.json`, signiert mit dem lokalen Schlüssel
(`~/.config/funkloch-release/release-secret.key`) und lädt in das Vorab-Release
`test` hoch. Voraussetzung: `cargo install cargo-about --locked --features cli`. Damit ein installierter Launcher diese Builds anbietet, trägst Du
unter „Quellen“ einmal diese Adresse ein:

`https://github.com/ichrocke/funkloch/releases/download/test/catalog.json`

Windows und Linux bekommen Testbuilds nicht. Zum Ausprobieren danach im
Launcher (Testversion) unter „Katalog“ Funkloch Wiki, Funkloch Karte und „Wikipedia Deutsch –
Probe“ installieren und in der Bibliothek starten.

## Lizenz

Der Code steht unter **MIT OR Apache-2.0**. Du kannst Dir eine der beiden Lizenzen aussuchen, siehe [LICENSE-MIT](LICENSE-MIT) und [LICENSE-APACHE](LICENSE-APACHE).

Inhalte, die über Funkloch geladen werden, haben eigene Lizenzen und sind nicht Teil dieses Repositories, zum Beispiel Wikipedia (CC BY-SA 4.0) und OpenStreetMap (ODbL). Die nötige Namensnennung zeigt Funkloch bei den jeweiligen Paketen an. Die Lizenztexte der Bibliotheken, die in den Programmen stecken, liegen jedem Download als `THIRD-PARTY-LICENSES.txt` bei.

## Danke

Funkloch ist inspiriert von [Project NOMAD](https://www.projectnomad.us). Es wurde jedoch kein Code von dort übernommen.
