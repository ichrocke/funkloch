# Funkloch

**Funkloch** ist eine Offline-Wissensstation: Du installierst einen kleinen Launcher und lädst darüber Programme (Module) und Inhalte (Pakete) wie Wikipedia oder Karten herunter. Danach funktioniert alles auch ohne Internet.

- kostenlos
- werbefrei
- ohne Account
- offline nutzbar, ohne Docker, ohne Telemetrie

Ein Projekt des [Chaosinstituts](https://chaosinstitut.de). Geplante Projektseite: https://funkloch.chaosinstitut.de

## Status

Frühe Entwicklung. Es gibt noch **keine fertigen Downloads**. Vieles hier beschreibt, was geplant ist, nicht was schon fertig ist.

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

## Hinweis zu macOS und Windows

Die Programme sind vorerst **nicht signiert**. Deshalb warnen macOS (Gatekeeper) und Windows (SmartScreen) beim ersten Start.

- macOS: Rechtsklick auf das Programm, "Öffnen" wählen und bestätigen (oder unter Systemeinstellungen > Datenschutz & Sicherheit "Trotzdem öffnen").
- Windows: Bei der SmartScreen-Meldung auf "Weitere Informationen" und dann "Trotzdem ausführen" klicken.

## Lizenz

Der Code steht unter **MIT OR Apache-2.0**. Du kannst Dir eine der beiden Lizenzen aussuchen, siehe [LICENSE-MIT](LICENSE-MIT) und [LICENSE-APACHE](LICENSE-APACHE).

Inhalte, die über Funkloch geladen werden, haben eigene Lizenzen und sind nicht Teil dieses Repositories, zum Beispiel Wikipedia (CC BY-SA 4.0) und OpenStreetMap (ODbL). Die nötige Namensnennung zeigt Funkloch bei den jeweiligen Paketen an.

## Danke

Funkloch ist inspiriert von [Project NOMAD](https://www.projectnomad.us). Es wurde jedoch kein Code von dort übernommen.
