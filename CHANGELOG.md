# Änderungsprotokoll

Alle nennenswerten Änderungen an Funkloch stehen in dieser Datei.

Das Format folgt [Keep a Changelog](https://keepachangelog.com/de/1.1.0/),
die Versionsnummern folgen [Semantic Versioning](https://semver.org/lang/de/).

## [Unveröffentlicht]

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
