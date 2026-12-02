# Funkloch Notizen (`funkloch-notizen`)

Einfache Notizen, lokal gespeichert, im Browser bedient. Ein Programm (Rust, ohne
tokio, `tiny_http`), das einen kleinen HTTP-Server auf 127.0.0.1 startet. Nichts
wird aus dem Internet geladen; die Content-Security-Policy verbietet es zusätzlich.
Eigene Version: `0.1.0` (unabhängig von der Workspace-Version), `min_launcher = "0.2.0"`
in `[package.metadata.funkloch]` der `Cargo.toml`.

## Aufbau

| Datei | Aufgabe |
|---|---|
| `src/main.rs` | Ablauf: Argumente → Datenordner → Server → `ready`-Zeile → warten → beenden |
| `src/args.rs` | Befehlszeile |
| `src/speicher.rs` | Ablage: Dateinamen, atomares Schreiben, Fassungen/Konflikte, Papierkorb |
| `src/markdown.rs` | eigene, kleine und sichere Markdown-Darstellung |
| `src/suche.rs` | Suche über Titel und Inhalt (umlauttolerant) |
| `src/server.rs` | Routen, Host-/Origin-/Token-Prüfung, CSP, `tiny_http`-Anbindung |
| `src/seiten.rs` | HTML der Seiten (ohne Inline-CSS/-Skript) |
| `src/vorlagen.rs`, `vorlagen/*.md` | eingebettete Vorlagen für neue Notizen (Titel/Beschreibung in der `.ftl`) |
| `src/texte.rs` | Texte aus `i18n/notizen.de.ftl` (eingebettet) |
| `src/wache.rs` | Beenden über stdin-Ende, SIGTERM/Strg+C, Elternprozess (wie Karte) |
| `web/notizen.css`, `web/notizen.js` | Oberfläche; nur CSS-Variablen aus `design/theme.toml` |
| `module.toml` | Vorlage der Modulbeschreibung (wird in den Tests geprüft) |

Ohne JavaScript geht alles Wesentliche (Liste, Suche per Formular, Lesen, Anlegen,
Bearbeiten, Umbenennen, Löschen, Papierkorb). Das Skript ergänzt nur: sofortiges
Filtern beim Tippen, automatisches Zwischenspeichern (1,5 s nach der letzten Eingabe,
Anzeige „Gespeichert/Nicht gespeichert“), Warnung beim Verlassen mit ungespeicherten
Änderungen, Strg/Cmd+S, Zeiten in Ortszeit und in der Bearbeiten-Ansicht den Knopf
„Eintrag mit Zeitstempel anfügen“ (hängt eine Zeile `2026-12-01 22:45` mit Ortszeit des
Geräts an den Text; ohne Skript gibt es den Knopf nicht).

## Vorlagen

Auf „Neue Notiz“ stehen oben fünf Vorlagen als Links (`/neu?vorlage=<kennung>`, ohne
Skript nutzbar): `notfallkontakte`, `kommunikationsplan`, `lagebuch`, `gesundheit`,
`dokumente`. Eine Vorlage füllt nur Titel und Text des Formulars vor; gespeichert ist
es danach eine gewöhnliche Notiz (Dateinamen-Regeln und Nummerierung bei gleichem Titel
wie sonst). Das Lagebuch schlägt den Titel „Lagebuch JJJJ-MM-TT“ vor (Datum in UTC).
Unbekannte Kennung: leeres Formular. Im Nur-Lesen-Modus ist die Seite gesperrt. Die
Vorlagen sind nur Felder zum Selbstausfüllen: keine Rufnummern außer 112 und 110, keine
medizinischen Hinweise (Tests prüfen das). Neue Vorlage: Datei in `vorlagen/`, Eintrag in
`src/vorlagen.rs`, zwei Texte in `i18n/notizen.de.ftl`.

Druck: `@media print` blendet Kopfleiste, Knöpfe und Fuß aus und druckt schwarz auf weiß.

## Aufruf

```
funkloch-notizen --bind 127.0.0.1 --port 0 --lang de [--daten <ordner>] [--base-path /notizen] [--nur-lesen]
```

- `--port 0` = freier Port. Genau **eine** Zeile auf stdout:
  `{"event":"ready","url":"http://127.0.0.1:<port>/"}`; alles andere geht nach stderr.
- `GET /health` → `{"status":"ok","version":"0.1.0"}`.
- `GET /api/search?q=…[&limit=…]` → `[{"title","snippet","url","art":"notiz"}]` (Suchformat 1,
  `docs/suche.md`; `limit` 1 bis 50, Standard 20; `/health` meldet `"suche": 1`). Die eigene
  Oberfläche filtert die Liste über die interne Route `GET /api/filter` (gleiche Antwort,
  `limit` bis 5000), damit die öffentliche Grenze sie nicht beschneidet.
- `--pack` wird (auch mehrfach) angenommen und ignoriert.
- `--bind` erlaubt nur Loopback (127.0.0.1, ::1). Fürs Heimnetz ist das Freigabe-Modul da.
- `--daten`: Ordner der Notizen. Der Launcher übergibt
  `<datenverzeichnis>/moduldaten/funkloch-notizen` (`data_dir = true` in `module.toml`).
  Ohne `--daten` nimmt das Modul **denselben Ort** im Funkloch-Datenverzeichnis
  (über `funkloch_core::paths::resolve_data_dir`, also auch `FUNKLOCH_DATA_DIR`).
  Der Ordner und `papierkorb/` darin werden bei Bedarf angelegt.
  **Einmalige Übernahme:** Frühere Fassungen nutzten ohne `--daten` den Ordner
  `<datenverzeichnis>/notizen`. Existiert der (echter Ordner, kein Symlink) und ist der
  neue Ordner nicht vorhanden oder leer (höchstens ein leerer `papierkorb/`), wird der alte
  einmal umbenannt (`src/standard.rs`). Enthält der neue Ordner schon Daten, bleibt der alte
  unberührt (Hinweis auf stderr); es wird nie kopiert, zusammengeführt oder überschrieben.
- Beenden wie bei der Karte: stdin-Pipe schließen, SIGTERM/SIGINT (Windows: Strg+C),
  Elternprozess weg (Unix). Vor dem Ende wartet das Modul, bis ein laufendes Speichern
  fertig ist (gemeinsame Sperre), dann Code 0.

## Dateiformat

Jede Notiz ist eine Datei `<Titel>.md` (UTF-8, Zeilenende `\n`) direkt im Datenordner:

```
# Einkauf: Wochenende

- [ ] Brot
- [x] Milch
```

- Erste Zeile `# Titel`, eine Leerzeile, dann der Text. Dateien ohne diese Zeile (z. B. im
  Editor angelegt) bekommen den Dateinamen als Titel und bleiben ohne Überschrift, solange
  der Titel nicht geändert wird.
- Dateiname aus dem Titel: `/ \ : |` → `-`, `* ? " < >`, Steuer- und unsichtbare
  Richtungszeichen fallen weg, Leerraum wird zusammengefasst, Punkte/Leerzeichen am
  Anfang und Ende fallen weg (keine versteckten Dateien, Windows-tauglich), höchstens
  60 Zeichen bzw. 160 Byte, reservierte Windows-Namen (`CON`, `NUL`, `COM1` …) bekommen
  ein `_`, leer → `Notiz`. Doppelte Namen: `Name (2).md`, `Name (3).md` … (auch bei
  Dateisystemen ohne Groß-/Kleinunterscheidung; ein Umbenennen nur der Schreibweise geht).
- Gelöschte Notizen liegen in `papierkorb/` (gleiches Format, ggf. mit Nummer).
- Andere Dateien, Unterordner, versteckte Dateien und Verknüpfungen (Symlinks) werden
  nicht angezeigt und nie gelesen. Eine Kennung ist immer genau ein Dateiname
  (`<name>.md`, ohne `/ \ :`), Pfadausbruch ist damit ausgeschlossen.
- Schreiben: Temp-Datei `.~notiz-<pid>-<n>.tmp` im selben Ordner, schreibend geöffnet,
  `sync_all`, dann Umbenennen (danach Ordner-`fsync` unter Unix). Reste eines Absturzes
  werden beim Start entfernt. Umbenennen wird unter Windows bei „Zugriff verweigert“
  (Virenscanner, Editor) kurz wiederholt.
- Konflikte: Jede Fassung hat eine Kennung (SHA-256 des Dateiinhalts, gekürzt). Das
  Formular schickt sie mit; passt sie nicht mehr (anderer Tab, Editor), wird **nicht**
  gespeichert. Die Seite zeigt die eigene Fassung weiter an und bietet „als neue Notiz
  sichern“ oder bewusstes „Trotzdem speichern“. Änderungen von außen erscheinen beim
  nächsten Laden. Größte Notiz: 2 MB. Dateien, die kein UTF-8 sind, sind nur lesbar.

## Sicherheit

- `Host` nur `127.0.0.1`/`localhost`/`[::1]` (und andere Loopback-IPs) mit eigenem Port → sonst 403 (DNS-Rebinding).
- Schriften (Barlow, Barlow Condensed, JetBrains Mono, SIL OFL 1.1) liegen in `assets/schriften/`, sind eingebettet und kommen von `/static/schriften/`; Lizenzhinweis in der Fußzeile.
- CSP: `default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self';
  img-src 'self'; connect-src 'self'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'`,
  dazu `nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: same-origin`
  (nicht `no-referrer`: dann senden Browser bei Formularen `Origin: null`).
  HTML-Seiten und Notizen mit `Cache-Control: no-store`.
- Schreiben nur per `POST` mit `application/x-www-form-urlencoded`, und nur wenn
  1. `Origin` zu `Host` oder zu `X-Forwarded-Host` passt (ohne `Origin`: `Sec-Fetch-Site`
     muss fehlen oder `same-origin` sein) **und**
  2. das Sitzungs-Token (zufällig je Programmstart, steht in jedem Formular) stimmt.
  Fremde Seiten können das Token nicht lesen. Kommt eine Anfrage von der eigenen Seite mit
  altem Token (Modul inzwischen neu gestartet), wird nichts gespeichert, aber der Text mit
  frischem Token wieder angezeigt (kein Datenverlust).
- Markdown: eigene Umsetzung, **jeder** Text wird maskiert; Links werden nur zu Links,
  wenn sie auf eine andere Notiz zeigen (`[Text](Andere Notiz.md)`), sonst bleibt die
  Adresse als Text stehen. Bilder werden zu ihrem Beschreibungstext.

## `--base-path` und Freigabe im Heimnetz

Wie Wiki und Karte: Der Proxy entfernt das Präfix und setzt `Host: 127.0.0.1:<port>`;
alle erzeugten Adressen, Formulare und Weiterleitungen (`Location`) beginnen mit dem
Präfix (auch mit Präfix aufgerufene Adressen werden verstanden). `ready`-Zeile und
`/health` bleiben gleich. Hinter einem Präfix wird der Ordnerpfad (enthält den
Benutzernamen) nicht angezeigt. **Für das Freigabe-Modul:** Es setzt `X-Forwarded-Host`
(ursprünglicher `Host` samt Port, wie im Browser) und `X-Forwarded-Proto` und reicht
`Origin` unverändert weiter (ab `funkloch-freigabe` 0.1.1; eingehende `X-Forwarded-*`
verwirft es). Notizen vergleichen `Origin` mit `Host` oder `X-Forwarded-Host` (Schema
`http` oder `https`, `X-Forwarded-Proto` wird nicht gebraucht). Das ist vertretbar, weil
das Modul nur auf Loopback lauscht: Wer `X-Forwarded-Host` setzen kann, ist lokal oder
der Proxy; ein Browser kann den Kopf bei fremden Seiten nicht setzen, und ohne passendes
`Origin` und das Sitzungs-Token (steht nur in den Seiten) wird nichts gespeichert.
Getestet über einen Test-Proxy (`tests/modul.rs`) und mit dem echten Freigabe-Modul.

Notizen sind das erste Modul mit Schreibzugriff. Wer die Seite im Heimnetz erreicht,
bekommt das Token mit der Seite und kann damit alles ändern und löschen.

**Stand:** `[freigabe]` steht mit `schreibt = true` in `module.toml`. Der Launcher gibt
solche Module nur frei, wenn ein Zugangscode gesetzt ist; sie sind dann **schreibbar**
(Anlegen, Ändern, Umbenennen, Löschen, Papierkorb). Das Freigabe-Modul prüft den Code
(Sitzungscookie, `HttpOnly`, `SameSite=Strict`), bevor eine Anfrage das Modul erreicht.
Ende-zu-Ende geprüft (echte Programme, Freigabe mit Code und `--base-path /notizen`):
Anmelden, Notiz anlegen, Notiz ändern über die Freigabe-Adresse klappen; ein fremder
`Origin` wird mit 403 abgelehnt. Ohne Code gibt der Launcher Notizen (mit Freigabe ab 0.1.3) nur lesend frei: Die Freigabe lässt
für andere Geräte nur GET/HEAD/OPTIONS durch und setzt `X-Funkloch-Nur-Lesen: 1`; Notizen ab 0.1.1
blendet dann die Bearbeiten-Knöpfe aus und antwortet auf schreibende Wege mit 403. Mit älterer
Freigabe bleibt Notizen ohne Code gesperrt.

`--nur-lesen` bleibt für eine spätere Variante „nur lesend freigeben“ (der Launcher
startet dafür derzeit keine zweite Instanz): sperrt alle schreibenden Wege serverseitig
(POST und die Formularseiten → 403) und blendet „Neue Notiz“, Bearbeiten, Umbenennen,
Löschen, Zurückholen und Leeren aus. Der Papierkorb bleibt als Schutz vor Versehen.

## Was Launcher, Release und Katalog brauchen

**module.toml** (so erzeugt `packaging/module/make-module.sh` sie aus den Crate-Metadaten
`[package.metadata.funkloch]` in `Cargo.toml`: `needs_packs`, `data_dir`, `suche` und
`[package.metadata.funkloch.freigabe]`; Standardwerte werden weggelassen; die Vorlage
`crates/funkloch-notizen/module.toml` wird in `tests/modul.rs` dagegen geprüft):

```toml
id = "funkloch-notizen"
version = "0.1.0"
executable = "funkloch-notizen"
accepts_packs = []
needs_packs = false
data_dir = true
suche = true

[freigabe]
pfad = "notizen"
name = "Funkloch Notizen"
schreibt = true
```

**Release:** Das Modul steht in `packaging/module.list` (ohne Pakettyp, macOS
universell). Release-Workflow, Testkanal und Versionsprüfung nehmen es damit mit; Archive
`funkloch-notizen-<plattform>.tar.gz` (macOS `-macos-universal`, Windows `.zip`) mit
`module.toml`, Programm, Lizenzen. Version und `min_launcher` kommen aus der Crate.
`funkloch-pack module` nimmt das Archiv an (leere `accepts_packs`).
Lizenzbericht: keine neuen Abhängigkeiten außer denen, die der Workspace schon hat.

**Launcher** (umgesetzt im Launcher/Kern, nicht in diesem Modul): `needs_packs = false`
erlaubt „Starten“ ohne Paket; bei `data_dir = true` hängt der Launcher
`--daten <datenverzeichnis>/moduldaten/funkloch-notizen` an. Der Ordner gehört zu den
Nutzerdaten und liegt bewusst nicht unter `modules/`: Deinstallieren und Aktualisieren
des Moduls lassen ihn stehen.

## Offene Punkte

- Windows: `cfg(windows)`-Code (stdin-Pipe-Erkennung über `GetFileType`) und das
  Verhalten von `rename` beim Ersetzen (Datei im Editor geöffnet) sind auf dem Mac nicht
  übersetzt bzw. geprüft; Linux ebenso nur über die CI.
- Ohne JavaScript erscheinen Zeiten in UTC (mit Hinweis „UTC“); mit Skript in Ortszeit.
- Kästchen `- [ ]` sind in der Ansicht nur Anzeige, Abhaken geht im Textfeld.
- Suche liest bei jeder Anfrage alle Dateien (für hunderte Notizen schnell genug; für
  sehr viele ggf. Zwischenspeicher nach Änderungszeit).
- Keine Englisch-Texte (`notizen.en.ftl`) bisher.
- Launcher: `--daten`/`needs_packs` und Freigabe von Modulen mit `schreibt = true` hängen
  vom Launcher-Stand ab (siehe oben).
