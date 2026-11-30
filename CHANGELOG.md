# Änderungsprotokoll

Alle nennenswerten Änderungen an Funkloch stehen in dieser Datei.

Das Format folgt [Keep a Changelog](https://keepachangelog.com/de/1.1.0/),
die Versionsnummern folgen [Semantic Versioning](https://semver.org/lang/de/).

## [Unveröffentlicht]

### Hinzugefügt

- Katalog: neue Pakete „Medizin und Gesundheit“ (Wikipedia-Auswahl), „Reiseführer“
  (Wikivoyage), „Wörterbuch“ (Wiktionary) und „Lehrbücher und Anleitungen“
  (Wikibooks), alle deutsch und ohne Bilder.
- Pflegeskript `scripts/katalog-pflegen.py` und wöchentlicher Workflow
  `katalog-pflege.yml`, der neue Kiwix-Stände per Pull Request vorschlägt.
- Launcher, Katalog: **Suche** („Im Katalog suchen …“). Sie filtert beim Tippen
  nach Name, Beschreibung, Sprache, Lizenz und Kennung; Groß/Klein und Umlaute
  sind egal („koeln“ findet „Köln“), mehrere Wörter müssen alle vorkommen.
  Strg/Cmd+F springt ins Suchfeld, Esc leert es; dezent „3 von 12“.
- Launcher, Katalog und Bibliothek: Gliederung **nach Programm**. Unter jedem
  Programm klappen „Inhalte für …“ auf (Anzahl und Gesamtgröße schon in der
  Kopfzeile); Inhalte ohne Programm im Katalog stehen unter „Weitere Inhalte“.
  Fehlt das Programm noch, bietet der Katalog „Programm installieren“ an.
- Launcher: Katalog und Bibliothek als **kompakte Tabelle**: eine Zeile pro
  Eintrag mit Name, Version, Größe, Hauptaktion und „Info“. Beschreibung, Lizenz,
  Namensnennung, Herkunft, Speicherort und „Entfernen“ stehen im Detailbereich
  unter der Zeile. Nur sichtbare Zeilen werden gezeichnet (auch mit mehreren
  hundert Einträgen flüssig). Inhalte lassen sich nach Name oder Größe sortieren.
- Launcher: Bestätigung beim Installieren eines Inhalts zeigt Lizenz und
  Namensnennung.
- Entwicklung: `--debug-screenshot` kennt `--suche`, `--aufklappen`,
  `--zuklappen` und `--info <kennung>`.

### Geändert

- Funkloch Wiki: Die Vorschlagsliste unter dem Suchfeld schließt sich jetzt zuverlässig
  (Esc, Klick daneben, Absenden, Zurück) und scrollt ab etwa 8 Einträgen. Trefferliste
  und Archivliste sind kompakte Textzeilen statt Kästen.

## [0.2.0] – 2026-11-30

### Hinzugefügt

- Webseite: Anleitung „Erster Start“ (Warnungen von macOS und Windows umgehen),
  Download-Bereich.
- `scripts/statistik.sh` zeigt die Abrufzahlen der Release-Dateien bei GitHub
  (Funkloch selbst zählt und meldet weiterhin nichts).
- `scripts/karten-bauen.sh` schneidet Kartenpakete (PMTiles) für das kommende
  Kartenmodul zu.
- `scripts/test-release-mac.sh`: schneller Testbuild nur für macOS. Baut
  `Funkloch.app`, signiert lokal und lädt in das Vorab-Release „test“ hoch
  (Testkanal). Testbuilds heißen z. B. `0.1.1.3`.
- **Funkloch Wiki** (`funkloch-wiki`): liest ZIM-Archive (z. B. Wikipedia von
  Kiwix) und zeigt sie im Browser. Eigener ZIM-Leser in reinem Rust (zstd,
  xz, alte und neue Archive), Titelsuche (Groß/Klein und Umlaute egal),
  Zufallsartikel, Startseite mit Lizenz und Namensnennung jedes Archivs.
  Artikel erscheinen unter einer schmalen Kopfleiste; Skripte der Archive
  laufen nicht, und beim Lesen wird nichts aus dem Internet geladen. Läuft
  auch auf dem Handy-Bildschirm. Hell/dunkel wie das System.
- Launcher: **Starten** in der Bibliothek. Das Modul bekommt alle passenden
  Inhalte, die Seite öffnet sich im Browser; „Im Browser öffnen“ und
  „Beenden“, solange es läuft. Beim Schließen des Launchers werden gestartete
  Module beendet. Ohne Inhaltspaket gibt es einen Hinweis auf den Katalog.
- Launcher: „Ordner wählen …“ bei den Quellen öffnet das Auswahlfenster des
  Systems (Eingabe und Ziehen ins Fenster gehen weiterhin).
- Katalog: Pakete „Wikipedia Deutsch – Probe“, „… – Wichtigste Artikel (ohne
  Bilder)“ und „… – Alle Artikel (ohne Bilder)“, direkt von Kiwix
  (`catalog/catalog.base.json`).
- `funkloch-pack module` (Modul-Archive prüfen und in den Katalog eintragen)
  und `funkloch-pack packs` (Pakete aus einer Vorlage übernehmen).
- Modul-Schnittstelle: optionale Option `--base-path` für den Betrieb hinter
  einem Reverse-Proxy.
- Alle Downloads enthalten `THIRD-PARTY-LICENSES.txt` mit den Lizenztexten
  der eingebauten Bibliotheken.

### Geändert

- Die CI läuft nur noch für den Hauptzweig und Pull Requests, nicht mehr
  zusätzlich für jeden Tag.
- Der Release baut und veröffentlicht zusätzlich das Modul `funkloch-wiki`
  für alle Plattformen und trägt es samt Inhaltspaketen in den Katalog ein.
- macOS: Installierte Modul-Programme verlieren ein eventuelles
  Quarantäne-Attribut, damit sie starten.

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
