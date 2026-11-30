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
| `src/texte.rs` | Texte aus `i18n/notizen.de.ftl` (eingebettet) |
| `src/wache.rs` | Beenden über stdin-Ende, SIGTERM/Strg+C, Elternprozess (wie Karte) |
| `web/notizen.css`, `web/notizen.js` | Oberfläche; nur CSS-Variablen aus `design/theme.toml` |
| `module.toml` | Vorlage der Modulbeschreibung (wird in den Tests geprüft) |

Ohne JavaScript geht alles Wesentliche (Liste, Suche per Formular, Lesen, Anlegen,
Bearbeiten, Umbenennen, Löschen, Papierkorb). Das Skript ergänzt nur: sofortiges
Filtern beim Tippen, automatisches Zwischenspeichern (1,5 s nach der letzten Eingabe,
Anzeige „Gespeichert/Nicht gespeichert“), Warnung beim Verlassen mit ungespeicherten
Änderungen, Strg/Cmd+S, Zeiten in Ortszeit.

## Aufruf

```
funkloch-notizen --bind 127.0.0.1 --port 0 --lang de [--daten <ordner>] [--base-path /notizen] [--nur-lesen]
```

- `--port 0` = freier Port. Genau **eine** Zeile auf stdout:
  `{"event":"ready","url":"http://127.0.0.1:<port>/"}`; alles andere geht nach stderr.
- `GET /health` → `{"status":"ok","version":"0.1.0"}`.
- `GET /api/search?q=…[&limit=…]` → `[{"title","snippet","url"}]` (für die spätere übergreifende Suche).
- `--pack` wird (auch mehrfach) angenommen und ignoriert.
- `--bind` erlaubt nur Loopback (127.0.0.1, ::1). Fürs Heimnetz ist das Freigabe-Modul da.
- `--daten`: Ordner der Notizen. Standard: `<Funkloch-Datenverzeichnis>/notizen`
  (über `funkloch_core::paths::resolve_data_dir`, also auch `FUNKLOCH_DATA_DIR`).
  Der Ordner und `papierkorb/` darin werden bei Bedarf angelegt.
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
- CSP: `default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self';
  connect-src 'self'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'`,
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
Benutzernamen) nicht angezeigt. **Für das Freigabe-Modul:** Es muss `X-Forwarded-Host`
(eigene Adresse, wie im Browser) setzen und `Origin` unverändert weiterreichen, sonst
schlägt jedes Speichern mit 403 fehl. Getestet über einen Test-Proxy (`tests/modul.rs`).

Notizen sind das erste Modul mit Schreibzugriff. Wer die Seite im Heimnetz erreicht,
bekommt das Token mit der Seite und kann damit alles ändern und löschen. Empfehlung:

1. **Standard: nur lesend freigeben.** Das Freigabe-Modul startet eine zweite Instanz mit
   `--nur-lesen` (oder startet das Modul für die Freigabe nur so). `--nur-lesen` sperrt
   alle schreibenden Wege serverseitig (POST und die Formularseiten → 403) und blendet
   „Neue Notiz“, Bearbeiten, Umbenennen, Löschen, Zurückholen und Leeren aus.
2. Schreiben im Heimnetz nur nach ausdrücklicher Zustimmung im Launcher **und** mit
   Zugangscode, den das Freigabe-Modul prüft (Sitzungscookie, `HttpOnly`,
   `SameSite=Strict`), am besten nur für eine begrenzte Zeit.
3. Der Papierkorb bleibt als Schutz vor Versehen; „Papierkorb leeren“ ist im Heimnetz
   besser ganz gesperrt (zweite Instanz mit `--nur-lesen` erfüllt das).

## Was Launcher, Release und Katalog brauchen

**module.toml** (so erzeugt `packaging/module/make-module.sh` sie, wenn man keinen
Dateityp angibt):

```toml
id = "funkloch-notizen"
version = "0.1.0"
executable = "funkloch-notizen"
accepts_packs = []
```

**Release:** Archive `funkloch-notizen-<plattform>.tar.gz` (Windows `.zip`) wie bei Wiki
und Karte, z. B.
`packaging/module/make-module.sh funkloch-notizen 0.1.0 linux-x86_64 target/release/funkloch-notizen <third-party> dist`
(ohne Dateityp-Argument). Achtung: `release.yml` setzt heute für alle Module die
Workspace-Version `$VERSION` ein; für dieses Modul muss die Version aus der Crate kommen
(`cargo metadata` bzw. `crates/funkloch-notizen/Cargo.toml`), ebenso `--min-launcher` aus
`[package.metadata.funkloch]`. Katalogeintrag mit `funkloch-pack module --id
funkloch-notizen --version 0.1.0 --name "Funkloch Notizen" --description "Einfache
Notizen, lokal gespeichert, im Browser bedient." --min-launcher 0.2.0 …`.
Lizenzbericht: keine neuen Abhängigkeiten außer denen, die der Workspace schon hat.

**Launcher – Modul ohne Pakete starten:** Heute geht das nicht. `launch::pack_files`
nimmt bei leerem `accepts_packs` alle Pakete, die im Katalog dem Modul zugeordnet sind;
für Notizen gibt es keine, also ist `has_packs` falsch, die Zeile zeigt „Braucht Inhalte“
und „Starten“ ist gesperrt (`crates/funkloch-launcher/src/app.rs`, `library_module_row`).
Nötig ist eine Kennzeichnung „braucht keine Pakete“, z. B. ein neues Feld in
`module.toml` (`needs_packs = false`, Standard `true`; `ModuleManifest` und
`InstalledModule` übernehmen es), und der Launcher erlaubt dann den Start ohne Pakete.
Ältere Launcher ignorieren das unbekannte Feld (kein `deny_unknown_fields`); deshalb
`min_launcher` auf die Launcher-Version setzen, die das Feld kennt.

**Launcher – Datenordner übergeben:** Der Launcher kennt das tatsächlich benutzte
Datenverzeichnis (auch ein per `--data-dir` gewähltes); das Modul nur
`FUNKLOCH_DATA_DIR` bzw. den Standard. Deshalb soll der Launcher beim Start
`--daten <datenverzeichnis>/notizen` anhängen (analog `LaunchPlan::with_base_path`,
z. B. `with_arg("--daten", data.root().join("notizen"))`). Der Ordner gehört zu den
Nutzerdaten: Beim Deinstallieren oder Aktualisieren des Moduls darf er nicht gelöscht
werden (er liegt bewusst nicht unter `modules/`).

## Offene Punkte

- Windows: `cfg(windows)`-Code (stdin-Pipe-Erkennung über `GetFileType`) und das
  Verhalten von `rename` beim Ersetzen (Datei im Editor geöffnet) sind auf dem Mac nicht
  übersetzt bzw. geprüft; Linux ebenso nur über die CI.
- Ohne JavaScript erscheinen Zeiten in UTC (mit Hinweis „UTC“); mit Skript in Ortszeit.
- Kästchen `- [ ]` sind in der Ansicht nur Anzeige, Abhaken geht im Textfeld.
- Suche liest bei jeder Anfrage alle Dateien (für hunderte Notizen schnell genug; für
  sehr viele ggf. Zwischenspeicher nach Änderungszeit).
- Keine Englisch-Texte (`notizen.en.ftl`) bisher.
- Launcher: Start ohne Pakete und `--daten` (siehe oben), Freigabe-Modul: `X-Forwarded-Host`.
