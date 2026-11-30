# Änderungsprotokoll

Alle nennenswerten Änderungen an Funkloch stehen in dieser Datei.

Das Format folgt [Keep a Changelog](https://keepachangelog.com/de/1.1.0/),
die Versionsnummern folgen [Semantic Versioning](https://semver.org/lang/de/).

## [Unveröffentlicht]

### Hinzugefügt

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
