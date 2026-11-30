# Änderungsprotokoll

Alle nennenswerten Änderungen an Funkloch stehen in dieser Datei.

Das Format folgt [Keep a Changelog](https://keepachangelog.com/de/1.1.0/),
die Versionsnummern folgen [Semantic Versioning](https://semver.org/lang/de/).

## [Unveröffentlicht]

### Hinzugefügt

- `scripts/test-release-mac.sh`: schneller Testbuild nur für macOS. Baut
  `Funkloch.app`, signiert lokal und lädt in das Vorab-Release „test“ hoch
  (Testkanal). Testbuilds heißen z. B. `0.1.1.3`.

### Geändert

- Die CI läuft nur noch für den Hauptzweig und Pull Requests, nicht mehr
  zusätzlich für jeden Tag.

## [0.1.1] – 2026-11-30

### Hinzugefügt

- Launcher im Design „Kartenblatt“ (wie die Webseite): helle und dunkle Oberfläche,
  Teilstriche am Fensterrand, Maßstabsbalken als Trenner, Akzentfarbe nur für
  Hauptaktion, aktiven Reiter und Links.
- Einstellung „Aussehen“: wie das System, hell oder dunkel (wird in `state.json` gespeichert).
- `funkloch-pack theme-css <theme.toml>` erzeugt `site/theme.css` aus `design/theme.toml`;
  ein Test prüft, dass beide übereinstimmen, und rechnet den Kontrast (WCAG AA) nach.
- App-Symbol für macOS, Windows und Linux (Fenster-Symbol, Symbol und Versionsinfo der Windows-.exe).
- Nur für Entwicklung: Cargo-Feature `screenshot` mit `--debug-screenshot <datei.png>`
  zum Rendern der Oberfläche in eine PNG-Datei.

### Geändert

- Alle Farben, Rundungen, Abstände und Schriftgrößen des Launchers kommen aus
  `design/theme.toml`; das Design lässt sich durch Tausch dieser einen Datei ändern.
- Listeneinträge sind Zeilen mit feinem Rahmen statt Schatten; Online-/Offline-Status
  und Update-Hinweis sind deutlicher; Leerzustände sind kürzer formuliert.

### Behoben

- Windows: Die Selbstaktualisierung scheiterte in 0.1.0 immer mit „Zugriff
  verweigert“, weil die neue Programmdatei nur lesend geöffnet wurde. Wer 0.1.0
  unter Windows installiert hat, muss diese Version einmal von Hand laden.

## [0.1.0] – 2026-11-30

### Hinzugefügt

- Gemeinsames Design „Kartenblatt“ für Webseite und (ab der nächsten Version) Launcher. Farben,
  Schriftgrößen und Formen stehen nur in `design/theme.toml`; die Webseite nutzt
  daraus `site/theme.css`. Heller und dunkler Modus.
- Projektgerüst: Cargo-Workspace mit `funkloch-core`, `funkloch-launcher`,
  `funkloch-wiki`, `funkloch-karte` und dem Werkzeug `funkloch-pack`.
- Katalogformat mit JSON-Schema, Ed25519-Signatur und SHA-256-Prüfung.
- Installation von Modulen und Paketen aus einem lokalen Ordner (z. B. USB-Stick).
- Launcher-Oberfläche mit Bibliothek, Katalog und Quellen; Texte aus Sprachdatei (Deutsch).
  Vor dem Installieren zeigt er Größe und freien Speicherplatz, Lizenz und
  Namensnennung stehen bei jedem Paket.
- Automatische Prüfungen (Format, Clippy, Tests) für Linux, macOS und Windows
  sowie eine Lizenzprüfung der Abhängigkeiten.
- Projektseite unter <https://funkloch.chaosinstitut.de> mit Impressum und
  Datenschutzerklärung (Quelltext im Ordner `site/`).
- README, Lizenzen (MIT oder Apache-2.0).
- Selbstaktualisierung des Launchers über GitHub Releases: Funkloch schaut beim
  Start im Hintergrund nach einer neuen Version (abschaltbar) oder auf Knopfdruck
  („Nach Updates suchen“). Mit einem Klick auf „Jetzt aktualisieren“ lädt es die
  neue Version, prüft Signatur und SHA-256, tauscht sich aus und startet neu.
  Schlägt etwas fehl, bleibt die alte Version unverändert. Nie ein Downgrade.
- Kataloge aus dem Internet (nur HTTPS) mit Signaturprüfung; eingebaute
  offizielle Quelle (GitHub Releases), in „Quellen“ sichtbar und abschaltbar.
  Eigene Katalog-Adressen lassen sich hinzufügen.
- Downloads aus dem Internet für Programme und Inhalte: gestreamt, mit SHA-256-
  und Größenprüfung, Fortsetzen nach Abbruch (HTTP-Range), Zeitlimits und
  Weiterleitungen.
- Die Anzeige „Online/Offline“ zeigt jetzt das Ergebnis des letzten Abrufs.
- Neue Ansicht „Einstellungen“ (Updates, Speicherort).
- Optionales Feld `launcher` im Katalogformat (ältere Kataloge bleiben gültig).
- `funkloch-pack launcher` erzeugt aus fertigen Launcher-Archiven einen Katalog;
  `funkloch-pack sign` liest den Schlüssel auf Wunsch aus `FUNKLOCH_SIGNING_KEY`.
- Release-Workflow: fertige Downloads für Windows, macOS (`Funkloch.app`,
  universell) und Linux (x86_64, aarch64) mit festen Dateinamen, signiertem
  Katalog und `SHA256SUMS`.
- `funkloch --version`; unter Windows erscheinen Startfehler als Meldungsfenster.

### Geändert

- Der Entwicklungsschlüssel gilt nur noch in Debug-Builds; Release-Builds
  vertrauen ausschließlich dem Release-Schlüssel.
