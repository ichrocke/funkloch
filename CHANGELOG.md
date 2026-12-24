# Änderungsprotokoll

Alle nennenswerten Änderungen an Funkloch stehen in dieser Datei.

Das Format folgt [Keep a Changelog](https://keepachangelog.com/de/1.1.0/),
die Versionsnummern folgen [Semantic Versioning](https://semver.org/lang/de/).

Jedes Programm hat seine eigene Version (Launcher, Funkloch Wiki, Funkloch
Karte). Die Abschnitte tragen die **Launcher-Version** (= Release-Tag). Einträge,
die nur ein Modul betreffen, beginnen mit dessen Namen und Version, z. B.
„Funkloch Wiki 0.2.1: …“; ohne Zusatz gilt ein Eintrag für den Launcher oder
das ganze Projekt.

## [Unveröffentlicht]

## [0.4.1] – 2026-12-24

- Funkloch KI 0.2.0: **Neue Sprachmodelle.** Klein, mittel und groß sind jetzt Gemma 4 von Google (E2B, E4B, 12B; Apache-2.0) statt Ministral 3. Im eigenen Vergleich mit 38 deutschen Fragen machten sie weniger gefährliche Fehler (Ministral 8B und 14B rieten bei Bewusstlosigkeit zur Rückenlage) und erfanden weniger; das mittlere ist zudem schneller und braucht weniger Arbeitsspeicher. Das kleine ist mit 3,3 GB größer als bisher (2,1 GB), das große mit 7,0 GB kleiner (8,2 GB). Der Launcher bietet den Wechsel als Update der Pakete an. Messwerte und Schwächen in `docs/ki.md`.
- Funkloch KI 0.2.0: **Schnellere Antworten in langen Unterhaltungen und mit Wikipedia.** Auszüge aus der Wikipedia stehen jetzt bei der Frage statt im Systemprompt, und ein zu langer Verlauf wird in großen Schritten gekürzt. llama-server muss dadurch nur das Neue rechnen (gemessen rund 125 statt 1 830 Token; bis zum ersten Wort 0,2–0,3 s statt 1,9 s mit dem mittleren Modell).
- Funkloch KI 0.2.0: llama.cpp v1.2.0 (b13368, vorher v1.1.0). Intel-Macs bekommen v1.1.1, weil llama.cpp dafür keine fertigen Dateien mehr liefert. Die Lizenzseite liest den Stand aus dem Paket.
- Funkloch KI 0.2.0: Die Schätzung des Arbeitsspeichers kennt das gleitende Fenster und gemeinsame Schichten von Gemma (5,8 statt 7,0 GB beim mittleren Modell); Modelle mit nichtssagendem Namen („Hf“) heißen nach ihrem Ausgangsmodell; Rechnungen kommen als einfacher Text statt als LaTeX; Allgemeinwissen beantwortet die KI direkter.
- Funkloch Karte 0.2.7: MapLibre GL JS 6.23.1 (vorher 6.19.0).
- Funkloch Sprache 0.1.1: sherpa-onnx 2.0.4 (vorher 2.0.3).
- Katalog: Wikipedia „Alle Artikel“ (ohne Bilder) vom Dezember 2026.
- Alle Rust-Abhängigkeiten auf aktuellem Stand (u. a. eframe 0.38, ureq 3.6, mdns-sd 0.23). Verschlüsselte Verbindungen benutzen weiter `ring`, damit der Bau ohne C-Werkzeuge (`aws-lc`) auskommt.
- Maintainer: `packaging/uebersetzer/bergamot-holen.sh` holt die Quellen unter Windows wieder ohne Zeilenende-Umwandlung (seit 91c0949 überschrieben, der Patch passte nicht mehr).
- Maintainer: `packaging/ki/llama-holen.sh` entpackt ZIP-Dateien ohne `unzip` mit `7z` (fehlt auf den Windows-Runnern von GitHub).
- Maintainer: GitHub-Aktionen auf aktuelle Hauptversionen (checkout v7, cache v6, upload-artifact v7, download-artifact v8, create-pull-request v8). `funkloch-pack` prüft im Test, dass Sprachmodelle auf eine feste Revision zeigen.
- Windows-Tests und Meldungen: Eben freigegebene Zufallsports als „hier lauscht niemand“ sind durch den festen Port 1 ersetzt (Launcher-Tests zu Katalog, Stick und Freigabe; Windows vergibt freigegebene Ports sofort neu, auch an Attrappen gleichzeitiger Tests). Die Attrappe des Suchsammlers liest die Anfrage ganz und schließt sauber (Windows bricht sonst die Verbindung ab). Der Suchsammler im Launcher meldet ein Zeitlimit beim Verbinden als „keine Verbindung“ statt „antwortet nicht rechtzeitig“ (Windows lässt Verbindungen zu geschlossenen Ports ins Zeitlimit laufen).
- Funkloch Sprache 0.1.1: Ein Zeitlimit beim Verbinden zu whisper-server gilt als „dort lauscht niemand“ (abgestürzt) statt „antwortet nicht“ (Windows).
- Funkloch Übersetzer 0.1.1: Zeitlimit beim Verbinden zu Funkloch Sprache gilt als „nicht erreichbar“ (Windows); Test mit festem Port; Holskript räumt nicht mehr im Hintergrund auf.
- Funkloch Freigabe 0.1.9: nur Test (fester Port für „Modul tot“); keine Verhaltensänderung.
- Maintainer: `scripts/windows-pruefen.sh` prüft lokal (Mac/Linux) Clippy und Bau gegen das Windows-Ziel; CI: `fail-fast: false` im Release-Bau, `workflow_dispatch` für `ci.yml`.

## [0.4.0] – 2026-12-02

- Webseite: auf den Stand von 0.4.0 gebracht (Übersetzer, Sprache, Suche, Aufräumen und Sichern, Lizenzen, Systemvoraussetzungen; neue Bildschirmfotos des Launchers, der Suche und des Übersetzers; kurzer Abschnitt in „Erster Start“).
- Funkloch Übersetzer 0.1.0 und Funkloch Sprache 0.1.0: **Diktieren und Vorlesen im Übersetzer** (Arbeitspaket 7 aus `docs/sprache.md`). Am Quellfeld „Diktieren“ (Mikrofon am Rechner, sonst Aufnahme-App/Datei mit Umwandlung im Browser; Sprache der Erkennung = Quellsprache; danach wird übersetzt), am Zielfeld „Vorlesen“ mit Stopp (ausgegraut mit Hinweis, wenn für die Zielsprache keine Stimme installiert ist; Türkisch/Chinesisch mit dem Grund aus Funkloch Sprache, Arabisch mit dem Beta-Hinweis) und ein Gesprächsmodus mit je einem großen Aufnahmeknopf pro Sprache (erkennen, übersetzen, vorlesen; die andere Seite tauscht die Sprachen). Der Übersetzer reicht dafür drei feste Anfragen Server zu Server über Loopback an Funkloch Sprache weiter (`GET /api/sprache/faehigkeiten`, `POST /api/sprache/tts`, `POST /api/sprache/stt` als NDJSON-Strom) – neue Option `--sprache-url` (nur Adressen auf diesem Rechner), Anfragen aus geprüften Feldern neu gebaut, Grenzen wie in Funkloch Sprache, höchstens 4 Weiterleitungen zugleich, nichts wird gespeichert, CSP mit `media-src blob:`. Ohne Funkloch Sprache sind die Knöpfe ausgegraut und ein Hinweis sagt, was zu tun ist (über die Freigabe: nur Programme, die am Rechner laufen). Die Ton-Bausteine der Oberfläche teilen sich beide Module über `crates/funkloch-core/web/ton.js` (`static/ton.js`). Versionen bleiben (nie veröffentlicht). Beschrieben in `docs/uebersetzer.md`, Abschnitt „Diktieren und Vorlesen“.
- Launcher: Eingebaute Helfer-Vorgabe Übersetzer → Funkloch Sprache (`--sprache-url`). Beim Start des Übersetzers startet der Launcher Funkloch Sprache ohne Browserfenster mit, wenn es installiert ist und Pakete hat, und den Übersetzer nach dessen Bereitmeldung; startet Sprache erst später, bietet die Bibliothek „Neu starten, um Funkloch Sprache zu nutzen“ an.
- Funkloch Sprache 0.1.0 **eingebunden** (setzt Launcher 0.4.0 voraus): steht in `packaging/module.list` (macOS je Architektur). Der Release-Workflow baut je Plattform `whisper-server` und eSpeak NG aus gepinnten Quellen und das Programm mit sherpa-onnx (Feature `tts`) und prüft jedes fertige Archiv ausgepackt mit einem vorgelesenen und wiedererkannten Satz (`packaging/sprache/modul-pruefen.py`). Einmal je Release kommen das Quellarchiv zu eSpeak NG (GPL-Quelltextangebot), die Lizenztexte und die Stimmen als Release-Dateien dazu. Katalog (`packaging/sprache/katalog-erzeugen.py`): Spracherkennung klein/mittel (empfohlen)/groß direkt von Hugging Face (feste Revision) und Stimmen für Deutsch (Kerstin), Englisch (LJ Speech), Französisch (Siwis), Spanisch (Sharvard, Sprecherin F), Italienisch (Paola), Polnisch (Gosia), Ukrainisch (Lada), Russisch (Denis) und Arabisch (ClArTTS, **Beta** mit Hinweis auf schwache Qualität); kein Türkisch und kein Chinesisch. Stimmen-Pakete tragen die Version ihrer Quelle (piper-voices-Revision), nicht die des Releases.
- Funkloch Sprache 0.1.0: Eine Stimme kann einen Qualitätshinweis tragen (`hinweis` in `stimme.json`); die Oberfläche zeigt ihn unter der Stimmenwahl, `/api/faehigkeiten` meldet ihn. `stimmen.json` kennt `sprecher_standard` (Mehrsprecher-Modelle) und hält SHA-256/Größe der erzeugten Dateien fest (`ausgabe`), `stimme-umwandeln.py` prüft sie.
- `funkloch-pack packs --base-url`: setzt eine Adresse vor relative Dateiadressen der Vorlage (Stimmen als Release-Dateien). Beide Katalogskripte (Übersetzer, Sprache) ersetzen ihren Block an seiner Stelle.
- Funkloch Übersetzer 0.1.0 **eingebunden**: steht in `packaging/module.list` (macOS je Architektur), der Release-Workflow baut je Plattform `bergamot-worker` aus gepinnten Quellen (Zwischenspeicher nur bei exakt gleichem Stand von Quell-Pins, Patches, Bauskript und Worker), übersetzt zur Probe einen deutschen Satz und bricht sonst mit klarer Meldung ab. Im Archiv: `THIRD-PARTY-LICENSES.txt` (Rust, Schriften, Verweis auf das Hilfsprogramm) und `bergamot/LIZENZEN.txt`. Zehn Sprachpakete im Katalog, mechanisch erzeugt von `packaging/uebersetzer/katalog-erzeugen.py` aus `vorarbeit/modelle.json`: Grundpaket „Deutsch ⇄ Englisch“ (48,4 MB) und Arabisch, Chinesisch (vereinfacht), Französisch, Italienisch, Polnisch, Russisch, Spanisch, Türkisch, Ukrainisch (je 28,7–83,7 MB, mit Deutsch über Englisch verbunden; bei Türkisch und Arabisch ein Hinweis auf schwächere Qualität); ein Test prüft jeden Eintrag gegen `modelle.json` und die Dateinamen gegen das Modul. Auf macOS vor 11 sagt das Modul beim Übersetzen klar, dass es macOS 11 braucht (statt „abgestürzt“).
- Release-Workflow: **Probelauf** ohne Veröffentlichung – jeder Lauf ohne Tag `v*` (Push auf den Zweig `release-probe` oder „Run workflow“) baut alles und erzeugt den Katalog, signiert aber nichts, benutzt das Signier-Secret nicht und legt kein Release an; Archive und unsignierter Katalog liegen als Artefakte am Lauf.
- Launcher: Symbol für Funkloch Übersetzer (der Pfadleser der Symbole kennt jetzt kubische Kurven); Bereitschafts-Check mit Punkt „Übersetzen“ unter „Zusätzlich“ (wie Brett und Vorsorge nur, wenn installiert oder im Katalog; ohne Sprachpaket ein Hinweis mit Knopf zum Katalog).
- Funkloch Freigabe 0.1.7: eigenes Symbol für den Übersetzer auf der Startseite.
- Launcher: Symbol für Funkloch Sprache (Mikrofon zwischen Schallwellen); Bereitschafts-Check mit Punkt „Vorlesen und Spracheingabe“ unter „Zusätzlich“ (wie der Übersetzer nur, wenn installiert oder im Katalog): in Ordnung mit mindestens einem Erkennungsmodell (`sprache-erkennung-…`) oder einer Stimme (`stimme-…`, dazu der Hinweis auf die fehlende Hälfte), sonst ein Hinweis mit Knopf zum Katalog („mittel“ empfohlen, Stimme für Deutsch).
- Funkloch Freigabe 0.1.8: eigenes Symbol für Sprache auf der Startseite.
- Launcher, Bibliothek: Programme ohne eigene Inhaltsart (`accepts_packs = []`), die im Katalog trotzdem Pakete haben (Übersetzer, Sprache), sagen nicht mehr „braucht keine Inhalte“, sondern „Für … ist noch kein Paket installiert. Im Katalog liegen N Pakete.“ mit Weg zum Katalog; „braucht keine Inhalte“ steht nur noch, wenn der Katalog keine Pakete für das Programm hat (Notizen, Brett …).
- Abnahme: installiert den Übersetzer samt Grundpaket, prüft `/api/sprachen` und eine echte Übersetzung de→en und `/uebersetzer/` über die Freigabe; ältere Kataloge ohne das Modul werden übersprungen.
- Abnahme: installiert Funkloch Sprache samt Erkennungsmodell „klein“ und Stimme Kerstin, prüft `/health`, `/api/faehigkeiten`, liest einen Satz vor (`/api/tts`) und erkennt ihn wieder (`/api/stt`), dazu `/sprache/` über die Freigabe und dass kein `whisper-server` übrig bleibt; Kataloge ohne das Modul werden übersprungen.
- Funkloch Übersetzer 0.1.0 (neu): übersetzt Texte offline auf diesem Rechner mit Bergamot und den Mozilla-Modellen (MPL-2.0). Das Modul betreibt `bergamot-worker` (aus `packaging/uebersetzer/`, liegt im Archiv unter `bergamot/`) als Kindprozess über stdin/stdout – gestartet beim ersten Übersetzen, Zeitlimit je Textstück, Neustart nach Absturz mit Fehlermeldung, Ende nach 10 Minuten ohne Arbeit; höchstens 2 Threads und 2 geladene Richtungen (gemessen ~100 MB je Richtung). Sprachpakete enthalten die unveränderten `.zst`-Dateien aus Mozillas Speicher (je Sprache beide Richtungen mit Englisch, Grundpaket „Deutsch ⇄ Englisch“); das Modul entpackt eine Richtung beim ersten Bedarf in `moduldaten/funkloch-uebersetzer/modelle` (reines Rust, Stempel mit Größe und Zeit der Quelle, atomar per Umbenennen, alte Richtungen werden aufgeräumt). Paare ohne direktes Modell gehen über Englisch, die Seite sagt dann „ungenauer“. Schnittstellen `GET /api/sprachen`, `POST /api/uebersetzen` (bis 5000 Zeichen, lange Texte in Stücken, abbrechbar über `POST /api/abbrechen`), `/health`; Schutz wie bei der KI (eigener Kopf `X-Funkloch-Uebersetzer`, JSON, Herkunft, hinter der Freigabe `X-Forwarded-Host`), höchstens 3 Aufträge zugleich, sonst 429. In der Freigabe mit `schreibt = false`: übersetzen geht am Handy auch ohne Zugangscode, gespeichert wird nichts. Oberfläche im Design „Topografie“ mit Sprachwahl nur aus vorhandenen Paaren, Tauschen, Kopieren, Zeichenzähler, `dir="auto"`, Hinweis auf maschinelle Übersetzung und eigener Seite ohne Sprachpaket. „Sprache erkennen“ fehlt bewusst (bräuchte ein eigenes Modell). Paketierskript `packaging/uebersetzer/make-uebersetzer-module.sh`; Paketformat, Einbindung und echter Durchgang in `docs/uebersetzer.md`, Abschnitt 6.
- Funkloch Sprache 0.1.0 (neu; eingebunden siehe oben): Spracheingabe und Vorlesen offline. Spracheingabe mit `whisper-server` (whisper.cpp, Archiv-Ordner `whisper/`) als Kindprozess auf Loopback: Start bei Bedarf, Modell nach Arbeitsspeicher gewählt (oder klein/mittel/groß; „groß“ nur am Rechner selbst), Neustart nach Absturz, Zeitlimit, Ende nach 5 Minuten Ruhe, endet auch bei hartem Abbruch des Moduls (Hüter wie bei der KI). Audio: WAV direkt, sonst MP3, M4A/AAC, FLAC, Ogg Vorbis über `symphonia` (MPL-2.0), umgerechnet auf 16 kHz mono; Opus/WebM nur über die Umwandlung im Browser; stille Aufnahmen werden nicht erkannt. `POST /api/stt` antwortet als NDJSON mit Lebenszeichen alle 5 s (Freigabe). Vorlesen mit sherpa-onnx (statisch, Feature `tts`) und umgewandelten Piper-Stimmen; die Lautschrift liefert eSpeak NG als **getrenntes Programm** (GPL-3.0-or-later, Ordner `espeak/`, Text über stdin, Zeitlimit) Teilsatz für Teilsatz, mit NFD und Doppellauten wie Piper 1.5. `POST /api/tts` liefert WAV (bis 5000 Zeichen, Tempo 0,5–2). Türkisch und Chinesisch werden nicht vorgelesen (begründet in der Oberfläche). `GET /api/faehigkeiten` sagt, was geht. Schutz wie beim Übersetzer (Kopf `X-Funkloch-Sprache`, Inhaltstyp, Herkunft, `X-Forwarded-Host`), je Art eine Aufgabe und zwei wartende (sonst 503), `schreibt = false` – nichts wird gespeichert. Oberfläche „Diktieren“ (Mikrofon am Rechner, sonst Aufnahme-App/Datei, Umwandlung im Browser) und „Vorlesen“ (stückweise, nahtlos) im Design „Topografie“. Ohne Feature `tts` (normaler Workspace-Bau) meldet das Modul „Vorlesen nicht enthalten“; die CI baut es zusätzlich mit sherpa-onnx (Job `sprache-tts`). Stimmen-Pakete und Umwandlung `packaging/sprache/stimme-umwandeln.py` (+ `stimmen.json`: Kerstin, LJ Speech), Paketierskript `packaging/sprache/make-sprache-module.sh`; Paketformate, Schnittstellen und echter Durchgang in `docs/sprache.md`, Abschnitt „Modul“.
- Funkloch Übersetzer 0.1.0 (neu, **noch nicht in Modulliste, Release und Katalog**): übersetzt Texte offline auf diesem Rechner mit Bergamot und den Mozilla-Modellen (MPL-2.0). Das Modul betreibt `bergamot-worker` (aus `packaging/uebersetzer/`, liegt im Archiv unter `bergamot/`) als Kindprozess über stdin/stdout – gestartet beim ersten Übersetzen, Zeitlimit je Textstück, Neustart nach Absturz mit Fehlermeldung, Ende nach 10 Minuten ohne Arbeit; höchstens 2 Threads und 2 geladene Richtungen (gemessen ~100 MB je Richtung). Sprachpakete enthalten die unveränderten `.zst`-Dateien aus Mozillas Speicher (je Sprache beide Richtungen mit Englisch, Grundpaket „Deutsch ⇄ Englisch“); das Modul entpackt eine Richtung beim ersten Bedarf in `moduldaten/funkloch-uebersetzer/modelle` (reines Rust, Stempel mit Größe und Zeit der Quelle, atomar per Umbenennen, alte Richtungen werden aufgeräumt). Paare ohne direktes Modell gehen über Englisch, die Seite sagt dann „ungenauer“. Schnittstellen `GET /api/sprachen`, `POST /api/uebersetzen` (bis 5000 Zeichen, lange Texte in Stücken, abbrechbar über `POST /api/abbrechen`), `/health`; Schutz wie bei der KI (eigener Kopf `X-Funkloch-Uebersetzer`, JSON, Herkunft, hinter der Freigabe `X-Forwarded-Host`), höchstens 3 Aufträge zugleich, sonst 429. In der Freigabe mit `schreibt = false`: übersetzen geht am Handy auch ohne Zugangscode, gespeichert wird nichts. Oberfläche im Design „Topografie“ mit Sprachwahl nur aus vorhandenen Paaren, Tauschen, Kopieren, Zeichenzähler, `dir="auto"`, Hinweis auf maschinelle Übersetzung und eigener Seite ohne Sprachpaket. „Sprache erkennen“ fehlt bewusst (bräuchte ein eigenes Modell). Paketierskript `packaging/uebersetzer/make-uebersetzer-module.sh`; Paketformat, Einbindung und echter Durchgang in `docs/uebersetzer.md`, Abschnitt 6.
- Katalog/Launcher: Ein Fragment `#datei=<name>` an der Adresse einer Datei legt ihren Namen auf der Platte fest (für Dateien aus fremden Speichern mit UUID-Namen, z. B. Mozillas Übersetzungsmodelle); das Fragment geht nicht an den Server, andere Fragmente ändern nichts. Ältere Launcher nehmen weiter den letzten Pfadteil. Beschrieben in FUNKLOCH.md §5.
- Launcher: Der Zwischenspeicher des Übersetzers (`moduldaten/funkloch-uebersetzer/modelle`, entpackte Sprachmodelle) bleibt aus Sicherungen draußen und erscheint im Aufräumen als Zwischenspeicher; der Begründungstext dort ist allgemeiner („Baut das Programm bei Bedarf selbst neu“).

- Suche über alles, Vorarbeit (Pakete 3 und 4 aus `docs/suche.md`): Die vorhandene `GET /api/search` von Wiki, Karte und Notizen folgt jetzt dem einheitlichen Antwortformat Version 1 – neu ist das optionale Feld `art` (Wiki `artikel`; Karte `ort`, `strasse`, `eigener-ort`; Notizen `notiz`), `/health` meldet `"suche": 1`, Titel sind auf 200 und Auszüge auf 300 Zeichen gekürzt, `q` auf 200 Zeichen. Bestehende Felder bleiben, die KI, die Freigabe und die Oberflächen arbeiten unverändert weiter.
- Funkloch Wiki 0.3.3, Funkloch Karte 0.2.5: Suchformat 1 (siehe oben).
- Funkloch Notizen 0.1.5: Suchformat 1; die öffentliche Suche begrenzt `limit` auf höchstens 50 (Standard 20, vorher bis 5000). Die Oberfläche filtert ihre Liste über die neue interne Route `/api/filter` (gleiche Antwort, bis 5000 Treffer) und merkt von der Grenze nichts.
- Modul-Manifest: neues optionales Feld `suche = true` in `module.toml` (Standard `false`, alte Manifeste bleiben gültig; Kern `funkloch_core::manifest`). Es stammt wie `data_dir` aus `[package.metadata.funkloch]` in `Cargo.toml` (`packaging/modul-info.py … felder`, `make-module.sh`). Gesetzt bei Wiki, Karte, Notizen.
- Funkloch Vorsorge 0.2.0: **Suche** `GET /api/search?q=…&limit=…` (Format Version 1 aus `docs/suche.md`: `title`, `snippet`, `url`, `art`; `/health` meldet `"suche": 1`). Durchsucht Checklisten (Titel und Punkte, `checkliste`), Vorräte (`vorrat`), Geräte des Energie-Rechners (`geraet`), die Funk-Seiten samt Stichwörtern der Frequenz- und Buchstabiertafeln (`funk`) und die Kulturen im Garten-Kalender (`garten`); umlauttolerant, alle Wörter müssen vorkommen. Nur GET, JSON, `limit` 1 bis 50. Auszüge beginnen am Zeilenanfang ohne „…“ (`funkloch-core::suche`).
- Funkloch Brett 0.2.0: **Suche** `GET /api/search?q=…&limit=…` (Format Version 1 aus `docs/suche.md`: `title`, `snippet`, `url`, `art`; `/health` meldet `"suche": 1`). Durchsucht Aushänge (Verfasser und Text, `art` `aushang`) und Dateinamen der Ablage (`art` `datei`), umlauttolerant, alle Wörter müssen vorkommen; zeigt nur, was die Seiten ohnehin jedem Leser zeigen. Nur GET, JSON, `limit` 1 bis 50. Gemeinsame Bausteine neu in `funkloch-core` (`suche`: Faltung, `Anfrage`, Auszug, Grenzen), Notizen bleibt vorerst bei der eigenen Fassung.
- Launcher: **Suche über alles** (Pakete 5 und 6 aus `docs/suche.md`). Oben im Hauptfenster steht auf jeder Seite ein Suchfeld „Alles durchsuchen …“ (Strg/Cmd+K). Es fragt die laufenden Programme mit `suche = true` (Notizen, Vorsorge, Brett, Karte, Wiki) parallel über `GET /api/search` und zeigt die Treffer nach Programm gruppiert, eigene Inhalte zuerst, je Programm 5 mit „Alle N anzeigen“; jeder Treffer mit Titel, Auszug und Art (Notiz, Checkliste, Ort …). Pfeiltasten wählen, Enter oder Klick öffnet den Treffer im Browser, Esc schließt. Gesucht wird 250 ms nach dem Tippen im Hintergrund; ältere Antworten werden verworfen. Nicht gestartete Programme stehen als „… ist nicht gestartet – starten und durchsuchen“ in der Liste (startet ohne Browserfenster und sucht dort); neue Einstellung „Für die Suche Programme im Hintergrund starten“ (Standard aus, auch in Sicherungen). Die Karte meldet während des Aufbaus „bereitet die Suche noch vor …“ und wird nach der Frist erneut gefragt; Programme, die nicht oder falsch antworten, bekommen eine Zeile „antwortet nicht“, die übrigen Treffer bleiben. Schutz: nur `127.0.0.1`/`[::1]`, 1 s Verbindung, 2,5 s je Programm, höchstens 256 KiB Antwort, keine Weiterleitungen, Treffer nur mit relativem Pfad (kein Schema, kein `//`, kein `\`, keine Steuerzeichen) auf denselben Rechner und Port, Texte als eine Zeile Klartext gekürzt. Kern `funkloch_core::sammler` (mit Beispiel `--example sammler`). Das Feld in der Bibliothek heißt jetzt „Programme und Pakete suchen …“. `docs/suche.md` beschreibt den Stand und die tatsächlichen Routen und `art`-Werte.
- Launcher: **Aufräumen** (Einstellungen → „Aufräumen“). Zeigt in Gruppen mit Größe, was im Datenordner gefahrlos weg kann: alte Versionen von Programmen und Inhalten (älter als die eingetragene), Reste in `downloads/` und Entpack-Ordner eines abgebrochenen Wiederherstellens (erst nach einem Tag ohne Änderung), den Zwischenspeicher der Karte und unbekannte Ordner in `modules/`/`packs/` (die letzten beiden standardmäßig nicht angehakt). Gruppen lassen sich aufklappen; „Aufräumen …“ fragt nach, löscht im Hintergrund und meldet, wie viel frei wurde und was nicht ging. Nie angefasst: aktive Versionen, laufende Programme samt ihrer Pakete, `moduldaten/`, `moduldaten-alt-*`, `sicherungen/` und alles außerhalb des Datenordners; Links werden nie verfolgt, und beim Ausführen wird nur gelöscht, was ein frisch berechneter Plan unverändert enthält. Ab 100 MB frei machbar weisen Bibliothek und Bereitschafts-Check darauf hin. Ein Update löscht die alte Version wie bisher selbst; eine Einstellung „alte Versionen behalten“ gibt es nicht. Neu `docs/aufraeumen.md`.

## [0.3.7] – 2026-12-02

- Launcher: **Eigene Daten sichern und wiederherstellen** (Einstellungen → „Eigene Daten“). „Eigene Daten sichern …“ schreibt alles unter `moduldaten/` (Notizen, Vorsorge, eigene Orte der Karte, Brett-Aushänge, künftig den selbst verschlüsselten Tresor) und die unkritischen Einstellungen in eine ZIP-Datei `funkloch-sicherung-JJJJ-MM-TT-HHMM.zip` an einen Ort der Wahl, beim Start vom Stick auch direkt auf den Stick. Die Datei ist **unverschlüsselt** (steht in der Oberfläche); der Zugangscode der Freigabe, Ordner- und Quellpfade, Programme, Inhalte und der Zwischenspeicher der Karte kommen nicht hinein. „Wiederherstellen …“ (Datei wählen oder ins Fenster ziehen) prüft das ganze Archiv (nur `moduldaten/<modul>/…`, kein `..`, keine absoluten Pfade, kein `:`, keine Links, höchstens 100 000 Einträge und 16 GiB, beim Entpacken nachgezählt), zeigt eine Zusammenfassung mit Rückfrage, legt den jetzigen Stand unter `sicherungen/vor-wiederherstellung-<zeit>.zip` ab (die letzten drei bleiben), entpackt neben `moduldaten/` und tauscht je Modul per Umbenennen; Module, die nicht in der Sicherung stehen, bleiben unberührt. Solange ein Programm mit eigenen Daten läuft, ist das Wiederherstellen gesperrt. Neu `docs/sicherung.md`; in `docs/stick.md` steht jetzt, dass der Stick eigene Daten nicht mitnimmt.

## [0.3.6] – 2026-12-02

- Vorsorge 0.1.1, Notizen 0.1.4, Freigabe 0.1.6, KI 0.1.6: Die Signalwache startet vor der Bereitmeldung. Vorher brach ein SIGTERM unmittelbar nach „ready“ das Programm hart ab, statt es sauber zu beenden (in der CI unter Linux als gelegentlich scheiternder Test aufgefallen). Ebenso in Karte 0.2.4 und Brett 0.1.1.
- Notfall-Paket `notfall-de` 2026-12b (Stand 02.12.2026): die neun neuen Seiten („Weitere Lagen“, „Draußen zurechtkommen“) sind veröffentlicht – Datei `notfall-de-2026-12b.zim` und Druck-PDF auf der Webseite, Katalogeintrag mit neuer Version, Größe und Prüfsumme. Die bisherige Datei `notfall-de-2026-12.zim` bleibt für ältere Kataloge liegen. Die Knoten-Seite bleibt als Entwurf gekennzeichnet (nicht praktisch nachgebunden).
- Funkloch Vorsorge 0.1.1 und Funkloch Notizen 0.1.4, fachliche Prüfung gegen BBK und Umweltbundesamt (Abruf 02.12.2026, eigene Formulierungen, Quellen in `docs/vorsorge.md` und auf den Seiten): 2 l Trinken/Kochen je Person und Tag und 10 Tage Vorrat sind belegt (BBK); Stromerzeuger nur im Freien und Abkochen (einmal sprudelnd, etwa 10 Minuten abkühlen) sind belegt (BBK, UBA). Der Hygiene-Wert (2 l), der Akku-Abschlag (20 %), die Zellspannung (3,7 V) und die 8 Wochen Vorwarnzeit haben keine amtliche Quelle und heißen jetzt „Annahme“ statt „Richtwert“. Vorlagen Notgepäck, Hausvorrat, Stromausfall und Dokumente an die BBK-Checklisten angepasst und ohne Entwurfsmarke mit Quellenzeile; „Auto“ bleibt Entwurf. Notizen-Vorlagen ergänzt (Notfallkontakte: 115, 116117, Anlaufstellen, Giftnotruf u. a.; Dokumente, Gesundheit, Kommunikationsplan); „Lagebuch“ ohne amtliche Entsprechung unverändert.
- Funkloch KI 0.1.6: Der Chat über „Funkloch Freigabe“ (am Handy) wurde mit 403 abgelehnt, weil die KI bei `POST` den `Origin` nur mit ihrem eigenen `Host` (127.0.0.1) verglich. Jetzt gilt auch der von der Freigabe gesetzte `X-Forwarded-Host` (mit `X-Forwarded-Proto`), aber nur ohne `--lan`; fremde Herkunft, fehlender `X-Funkloch-KI`-Kopf und der Nur-Lesen-Kopf der Freigabe greifen unverändert. Neuer Test in `crates/funkloch-ki/tests/modul.rs`.
- Funkloch Freigabe 0.1.6, Schutz vor Überlastung (Sicherheitsprüfung; behebt die bei 0.1.5 genannten offenen Punkte): Ein einzelnes Gerät im Heimnetz konnte die Freigabe auch ohne Zugangscode lahmlegen. Jetzt gilt: (1) **Zeitlimits je Phase**, als Leerlauf-Limits – Kopfzeilen 10 s, Körper 30 s ohne ein Byte, Schreiben zum Gerät 60 s ohne Abfluss, ungenutzte Verbindung 30 s; lange Downloads und gestreamte Antworten laufen weiter, solange Bytes fließen. (2) **Plätze je Gerät**: höchstens 64 Verbindungen und 32 gleichzeitige Anfragen je Quelladresse (insgesamt 512 und 256), darüber sofort 429 bzw. 503 mit `Retry-After`; der eigene Rechner ist ausgenommen und behält eine Reserve. (3) **Anfragekörper werden durchgereicht** statt ganz in den Speicher gelesen (höchstens 256 KiB je Anfrage statt 16 MiB); Uploads über die Freigabe gehen damit bis 256 MB (neu: `--max-anfrage-mb`), die Zugangsprüfung greift vor dem Lesen des Körpers, `Expect: 100-continue` wird erst danach bestätigt. (4) `X-Real-IP` und weitere Herkunftsangaben des Browsers erreichen die Module nicht mehr. (5) Mehrdeutig gerahmte Anfragen (`Content-Length` und `Transfer-Encoding` zugleich u. a.) werden abgelehnt. Dafür ersetzt ein kleiner eigener HTTP-Server (`src/http.rs`, nur `std`) in diesem Modul `tiny_http`, das weder Zeitlimits noch den Socket hergibt. Für normale Nutzung ändert sich: Verbindungen, über die 60 s nichts abfließt, werden getrennt (der Browser setzt Downloads mit Range fort). Was bleibt, steht in `docs/freigabe.md` („Schutz vor Überlastung“, „Grenzen“): vor allem, dass ein Gerät mit vielen Adressen die Gesamtgrenzen ausschöpfen kann.
- Notfall-Paket (Entwurf, **noch nicht veröffentlicht**): neun neue Seiten, eigene Texte, fachlich noch nicht geprüft und noch gegen keine Quelle abgeglichen. „Weitere Lagen“: Brand im Haus, Gefährliche Stoffe in der Luft, Radioaktive Stoffe (nur Grundverhalten; Jodtabletten nur nach Aufforderung der Behörden), Ansteckende Krankheiten und Krankheitswellen (ohne Medizin). „Draußen zurechtkommen“: Wasser unterwegs finden und sicher machen, Warm bleiben und Unterschlupf, Feuer im Freien sicher machen und löschen, Orientierung ohne GPS und Hilfe rufen, drei einfache Knoten (nur Text). In Übersicht, `paket.toml` und `quellen.md` eingetragen. Katalog (`notfall-de` 2026-12) und Webseite bleiben unverändert, bis die Seiten geprüft und freigegeben sind; was dann zu tun ist, steht in `docs/notfall.md` („Unveröffentlichte Erweiterung“).

## [0.3.5] – 2026-12-02


- Lizenzlisten der Modul-Archive einheitlich: Jedes Archiv nennt die eingebetteten Oberflächenschriften (Barlow, Barlow Condensed, JetBrains Mono; SIL OFL 1.1) mit Urhebern, Quelle und vollem Lizenztext in seiner `THIRD-PARTY-LICENSES.txt`. Bisher fehlten sie bei Wiki, Notizen, Freigabe und KI. Gemeinsame Anhangdatei `packaging/licenses/schriften-modul.txt` (Spalte 6 der Modulliste bei Freigabe, Notizen, KI; erzeugt von `packaging/licenses/schriften-modul.sh`); beim Wiki steht der Text hinten in `crates/funkloch-xapian/THIRD-PARTY.txt` (Wiki 0.3.2 ist schon angehoben). Keine Versionsänderung bei KI nötig: nichts im KI-Crate oder in `packaging/ki/` berührt.
- Launcher: Der Bereitschafts-Check kennt Funkloch Brett und Funkloch Vorsorge. In der Gruppe „Zusätzlich“ stehen sie nach den Notizen: installiert = in Ordnung mit einem Satz, wofür sie gut sind; nicht installiert = „zusätzlich“ mit Knopf zum Katalog – aber nur, wenn der geladene Katalog das Programm anbietet (sonst fehlt der Punkt ganz, auch ohne Katalog). Beim Brett steht zusätzlich, dass es für andere Geräte die Freigabe und einen Zugangscode braucht (kein Mangel). Die Gesamtaussage nennt „Vorräte und Checklisten führen“.
- Funkloch Brett 0.1.0 und Funkloch Vorsorge 0.1.0 eingebunden (noch nicht veröffentlicht, noch nicht im Katalog): beide stehen in `packaging/module.list` (Release-Workflow, Versionsprüfung und Katalogeinträge erfassen sie damit; Pfad `brett` bzw. `vorsorge`, beide schreibend), das Brett bekommt wie Vorsorge einen Lizenzanhang für die eingebetteten Schriften (`crates/funkloch-brett/assets/THIRD-PARTY.txt`). Der Launcher zeigt für beide ein eigenes Symbol (Tafel mit Pinnnadel, Vorratskiste), die Freigabe-Startseite ebenso (`dienst_symbol`; ohne Versionsänderung der Freigabe). Die Abnahme (`crates/funkloch-core/examples/abnahme.rs`) installiert, startet und prüft beide (Brett: Aushang anlegen und wiederfinden; Vorsorge: Checkliste aus Vorlage anlegen; Freigabe-Probe `/brett/`, `/vorsorge/`); fehlen sie im Katalog, werden die Schritte als „noch nicht im Katalog“ übersprungen. 

- Funkloch Brett 0.1.0 (noch nicht ausgeliefert), Sicherheitsprüfung: (1) Große Antworten (Dateien, lange Seiten) schickt je ein eigener Thread, höchstens 64 zugleich, darüber 503 – vorher hielten vier Verbindungen, die einen Download anfordern und nicht lesen, das ganze Brett an (auch am Rechner selbst; Lesezugriff über die Freigabe genügte). (2) Das Programm hebt seine Grenze für offene Dateien an (macOS: 256 → 2048) und beendet sich mit Meldung und Status 1, wenn der Server nichts mehr annimmt; vorher lief es nach rund 127 offenen Verbindungen weiter, ohne erreichbar zu sein. (3) Empfangene Dateien werden wie Browser-Downloads als „aus dem Netz“ markiert (macOS: Quarantäne-Kennung, Windows: `Zone.Identifier`), damit ein Doppelklick im Dateimanager Programme, Skripte und Verknüpfungen nicht still ausführt. (4) Ausgeliefert und entfernt wird nur unter genau dem Namen aus der Verzeichnisliste (keine andere Groß-/Kleinschreibung, unter Windows kein `C:name`, `name:strom`, Gerätename). (5) Dateinamen: unsichtbare Zeichen fallen weg, leer aussehende Buchstaben zählen als Leerraum (keine versteckte Endung), weitere Windows-Gerätenamen (`CONIN$`, `CONOUT$`, `COM¹` …) bekommen ein `_`. (6) Sicherheitsköpfe auch bei 413; „Abgelegt als …“ nur für vorhandene Dateien; ein Upload ohne Längenangabe liest nie mehr als Dateigrenze plus 64 KiB. Offene Grenzen stehen in `docs/brett.md`.
- Funkloch Freigabe 0.1.5: Das Programm hebt seine Grenze für offene Dateien an (macOS: 256 → 2048) und beendet sich mit Meldung und Status 1, wenn der Server nichts mehr annimmt. Vorher reichten rund 127 offene Verbindungen eines beliebigen Geräts im Netz (auch ohne Zugangscode), damit die Freigabe bis zum Neustart nichts mehr annahm, während das Programm weiterlief. Weiter offen (siehe `docs/freigabe.md`, „Grenzen“): kein Zeitlimit für stockende Empfänger, keine Grenze je Gerät, bis zu 16 MiB Arbeitsspeicher je weitergereichter Anfrage.
- Notfall-Paket (Entwurf, **noch nicht veröffentlicht**): neun neue Seiten, eigene Texte, fachlich noch nicht geprüft und noch gegen keine Quelle abgeglichen. „Weitere Lagen“: Brand im Haus, Gefährliche Stoffe in der Luft, Radioaktive Stoffe (nur Grundverhalten; Jodtabletten nur nach Aufforderung der Behörden), Ansteckende Krankheiten und Krankheitswellen (ohne Medizin). „Draußen zurechtkommen“: Wasser unterwegs finden und sicher machen, Warm bleiben und Unterschlupf, Feuer im Freien sicher machen und löschen, Orientierung ohne GPS und Hilfe rufen, drei einfache Knoten (nur Text). In Übersicht, `paket.toml` und `quellen.md` eingetragen. Katalog (`notfall-de` 2026-12) und Webseite bleiben unverändert, bis die Seiten geprüft und freigegeben sind; was dann zu tun ist, steht in `docs/notfall.md` („Unveröffentlichte Erweiterung“).
- Notfall-Paket (noch nicht veröffentlicht), Quellenabgleich der neun neuen Seiten (Abruf 02.12.2026, Quellen je Seite in `quellen.md`): Brand im Haus nach BBK und vfdb/DFV (verrauchtes Treppenhaus: Ritzen abdichten, Raum mit Fenster weit weg von der Wohnungstür); Gefahrstoffe nach BBK – „im Auto bist du mehr ausgesetzt“ ersetzt durch die BBK-Hinweise für Auto und Freien, obere Stockwerke bei Gasen; Strahlung nach BfS – Leitungswasser und Vorräte im Haus sind nutzbar (vorher fälschlich nur Packungen), Keller oder Innenraum, Kleidung draußen lassen, Kinder bleiben in Schule/Kita; Krankheitswellen nach infektionsschutz.de, RKI und gesund.bund.de; Wasser unterwegs nach CDC und Gesundheitsämtern; Wärme nach DAV und CDC (Auto: Motor nur zeitweise, Fenster einen Spalt); Feuer nach DFV/vfdb, Landeswaldgesetzen und BBK (Rettungspunkte); Orientierung nach DAV, DLRG und DLR (alpines Notsignal ergänzt). Knoten: Der Kreuzknoten ist nicht mehr als Verbindung zweier Schnüre beschrieben (davor warnen die Quellen), nur noch zum Zubinden; die Schrittfolgen sind nicht praktisch nachgebunden, die Seite bleibt deshalb ausdrücklich Entwurf. Unbelegtes gestrichen, u. a. Meerwasser/Urin, platzende Bachsteine, „eine Person pflegt“. Sirenensignale (Warnwege) und Abkochen (Wasser) gegen BBK bzw. zwei Gesundheitsämter nachgeprüft: kein Widerspruch, Seiten unverändert.
- USB-Stick: `UEBERSICHT.txt` nennt zu jedem Inhaltspaket Lizenz, Namensnennung und Herkunft aus dem Katalog (fehlende Angaben entfallen). `LIESMICH.txt` erklärt, dass Inhalte eigene Lizenzen haben und die Namensnennung mitgehen muss; ist ein Paket mit „nicht kommerziell“-Lizenz (Kürzel `NC`, z. B. CC BY-NC-SA) dabei, nennt sie es und bittet, den Stick nicht zu verkaufen. Im Stick-Dialog des Launchers erscheint dazu ein Hinweis (keine Sperre).
- Funkloch Wiki 0.3.2: Artikel behutsam an das Design „Topografie“ angeglichen – der Server hängt in Archivseiten ein eigenes kleines Stylesheet (`/_/artikel.css`) ein, das nur Seitengrund, Textfarbe, Linkfarbe (Blaugrün, besuchte Links violett abgesetzt) und Schriften setzt (Fließtext Barlow, Überschriften Barlow Condensed, Code JetBrains Mono). Bei Wikipedia & Co. gehen Infoboxen, Tabellen und Linien über deren Farbvariablen mit; Aufbau, Bilder und Tabellen bleiben, wie das Archiv sie liefert. Dunkel nur bei Archiven, die selbst ein dunkles Schema haben (Wikipedia, Notfall-Paket); andere bleiben hell. Die Content-Security-Policy der Archivinhalte bleibt unverändert, Skripte bleiben aus. Abschaltbar über „Original-Darstellung“ rechts in der Lizenzzeile (im Browser gemerkt, auch ohne Skript).
- Katalog: neues Paket „Reparaturanleitungen (iFixit)“ (`ifixit-de`, deutsche Ausgabe von Kiwix, Stand 2026-03, rund 3,3 GB, mit Bildern und Videos) in der Gruppe „Reparatur“. **Lizenz CC BY-NC-SA 3.0 – nur für nicht kommerzielle Nutzung und Weitergabe.** Das ist das erste Paket mit „nicht kommerziell“-Lizenz; Funkloch ist nicht kommerziell. Lizenz, Namensnennung (mit Link zu ifixit.com) und Herkunft zeigt der Launcher vor dem Installieren an. Der Katalogtest lässt diese Ausnahme ausdrücklich zu. Erscheint erst mit dem nächsten Katalog-Release.
- Funkloch Notizen 0.1.3: Vorlagen für neue Notizen (Notfallkontakte, Kommunikationsplan, Lagebuch, Gesundheit im Haushalt, Wichtige Dokumente) als Links auf „Neue Notiz“, auch ohne JavaScript; in der Bearbeiten-Ansicht neuer Knopf „Eintrag mit Zeitstempel anfügen“ (Ortszeit des Geräts, nur mit JavaScript); Druckansicht (Kopfleiste und Knöpfe ausgeblendet, schwarz auf weiß).
- Funkloch Karte 0.2.3: Grundlage für eine Hausnummernsuche – Dateiformat `FUNKLOCH-ADRESSEN-1` für ein eigenes Adresspaket je Gebiet aus OpenStreetMap (`addr:*`, ODbL), beschrieben in `docs/karte.md`. Die Suche ist noch nicht angebunden; an der Karte ändert sich für Nutzer nichts.
- Funkloch Karte 0.2.3: Grundlage für eine Hausnummernsuche – Dateiformat `FUNKLOCH-ADRESSEN-1` für ein eigenes Adresspaket je Gebiet aus OpenStreetMap (`addr:*`, ODbL), beschrieben in `docs/karte.md`; Schreiber und Leser (`src/adressen.rs`: Gruppen zu einem Straßennamen, Adressen einer Gruppe, Hausnummernsuche mit Rangfolge „12“ vor „12a“ vor Bereich „10-14“, sonst nächstliegende Nummer). Das Crate hat dafür einen Bibliotheksteil. Die Suche ist noch nicht an die Oberfläche angebunden; an der Karte ändert sich für Nutzer nichts.
- Funkloch Karte 0.2.3: Suche mit Hausnummer – „Detmolder Straße 12“, „Detmolder Str. 12, Bielefeld“, „Niederwall 23, 33602 Bielefeld“ springen direkt auf das Haus (Zoomstufe 17, höchstens zwei Stufen über dem Kartenpaket) und markieren es. Voraussetzung ist ein Adresspaket (`.adressen`), das das Modul jetzt als `--pack` annimmt (`accepts_packs = ["pmtiles", "adressen"]`, auch mehrere Gebiete; eine unbrauchbare Datei wird gemeldet und übersprungen). In der Trefferliste heißt es „Adresse in 33604 Bielefeld“; fehlt die Nummer in OpenStreetMap, zeigt die Liste die nächstliegende als „Nr. 12 nicht gefunden – nächste: 10“. Gleiche Straßennamen in verschiedenen Orten werden über die Lage getrennt. Ohne Adresspaket und bei Eingaben ohne Hausnummer bleibt die Suche wie bisher; neu ist nur, dass eine Straße mit Nummer, zu der es keine Adressen gibt, als Straße gefunden wird. `/api/orte` hat dafür die Trefferart `adresse`, die Lizenzseite nennt Gebiet und Datenstand der geladenen Adresspakete. Die Kartenpakete im Katalog enthalten noch keine Adresspakete. Siehe `docs/karte.md`, „Suche mit Hausnummer“.
- Funkloch Karte 0.2.3: Koordinaten – ein Tipp auf die Karte (oder der Fadenkreuz-Knopf für die Kartenmitte) zeigt den Punkt in Dezimalgrad, Grad-Minuten-Sekunden, UTM und MGRS/UTMREF (10 m oder 1 m), jeweils mit „Kopieren“. Koordinaten lassen sich auch ins Suchfeld eingeben („52,0215 8,5350“, „52°01'17.4"N 8°32'06"E“, „32U 468123 5763456“, „32UMC6812363456“) und springen dorthin. Gerechnet wird im Server nach den Krüger-Reihen (Karney 2011), geprüft gegen veröffentlichte Referenzwerte; Norwegen (32V) und Spitzbergen sind berücksichtigt, Polargebiete (UPS) nicht – dort erscheint ein Hinweis. Neue Schnittstelle `/api/koordinaten`, Trefferart `koordinate`. Siehe `docs/karte.md`, „Koordinaten“.
- Funkloch Karte 0.2.3: Messen – Werkzeug mit dem Lineal: Punkte antippen (oder per Tastatur „Kartenmitte als Punkt“), die Karte zeigt eine Linie, je Teilstrecke Entfernung und Richtung in Grad mit Himmelsrichtung („1,40 km · Richtung 47° (NO)“) und die Summe; „Rückgängig“ und „Fertig“. Entfernung als Luftlinie auf der Kugel (Haversine), Richtung rechtweisend; die Tafel weist darauf hin, dass ein Magnetkompass um die Missweisung abweicht. Gerechnet im Server (`/api/messen`), geprüft gegen die Beispiele aus dem Aviation Formulary (E. Williams) und der geodesy-Bibliothek (C. Veness).
- Funkloch Karte 0.2.3: Eigene Orte – Punkte mit Name und Notiz (Treffpunkt, Wasserstelle, Lager …) speichern, auf der Karte sehen, in der Suche finden, umbenennen und entfernen; Export und Import als GPX-Wegpunkte (Import höchstens 1 MB, eigener einfacher Leser, Dateien mit DOCTYPE/ENTITY werden abgelehnt). Gespeichert in `eigene-orte.geojson` im Datenordner (von Hand lesbar; eine kaputte Datei wird nie überschrieben). Schreiben nur mit Sitzungs-Token und passender Herkunft wie bei Funkloch Notizen. **Die Karte ist damit ein schreibendes Modul (`[freigabe] schreibt = true`):** Über das Heimnetz ohne Zugangscode sind eigene Orte nur lesbar, alles andere geht wie bisher.
- Funkloch Karte 0.2.3: Nützliche Punkte – schaltbare Ebene mit Legende für Trinkwasser, Krankenhaus/Klinik, Apotheke, Feuerwehr, Polizei und Unterstände aus den vorhandenen Kartendaten (OpenStreetMap, Schicht `pois`). Trinkwasser und Unterstände stehen nur in der höchsten Zoomstufe der Pakete und erscheinen erst nah herangezoomt; Unterstände umfassen auch Wartehäuschen. Sammelpunkte zeigt die Karte nicht – dafür gibt es die eigenen Orte.
- Funkloch Karte 0.2.3: Tafeln auf kleinen Bildschirmen – unter 700 px Breite sitzen „Punkt“, „Messen“, „Eigene Orte“ und die Legende als flaches Blatt über die ganze Breite am unteren Rand (über der Fußleiste, höchstens 40 % der Höhe, innen scrollbar); die Karte darüber bleibt frei. Jede Tafel lässt sich auf eine Kopfzeile einklappen (Messen: Gesamtstrecke, Punkt: die Koordinate, Legende: nur der Titel; `aria-expanded`, Knopf mindestens 44 px, lange Hinweise nur aufgeklappt); die Legende beginnt dort eingeklappt. Die Karte rechnet den freien Bereich ohne das Blatt (MapLibre-Padding): gesetzte oder gemessene Punkte und Sprünge der Suche liegen nicht darunter, das Fadenkreuz für „Kartenmitte als Punkt“ wandert in die Mitte des freien Bereichs. Auf breiten Bildschirmen bleiben die Tafeln links (schmaler als vorher), die Legende rechts unten lässt sich einklappen.
- Neues internes Werkzeug `tools/funkloch-adressen` (wird nicht ausgeliefert): baut aus einem OSM-Auszug (`.osm.pbf`) ein Adresspaket – Punkte und Gebäude, Straße aus `addr:street`, `addr:place` oder `associatedStreet`, Dubletten ausgedünnt, Bericht auf stderr, byte-gleiche Ausgabe bei gleicher Eingabe. Gemessen: Bremen 147 174 Adressen in 724 KB (0,4 s), Regierungsbezirk Detmold 583 747 Adressen in 3,1 MB (1,0 s). Neue Abhängigkeit nur dort: `osmpbf` (MIT OR Apache-2.0).
### Neu

- **Funkloch Tresor (in Arbeit, für Nutzer noch nicht benutzbar):** Entwurf eines
  verschlüsselten Dokumententresors (`docs/tresor.md`: Bedrohungsbild mit den Grenzen,
  Verfahren, Aufbau auf der Platte, Passwort, Ausschluss von der Freigabe, offene Fragen)
  und der Kern als Bibliothek mit Tests (`crates/funkloch-tresor`): Tresor anlegen,
  entsperren, Dokumente strömend hinzufügen und lesen, auflisten, umbenennen, entfernen,
  Passwort ändern, sperren, prüfen. **Kein Server, keine Oberfläche**, nicht im Katalog,
  nicht im Launcher. Alle Dateien haben das offene Format age und lassen sich auch ohne
  Funkloch entschlüsseln. Neue Abhängigkeiten nur dort: `age` 0.13, `hmac`, `zeroize`
  (alle MIT OR Apache-2.0; zusammen 75 neue Einträge in `Cargo.lock`).
- **Funkloch Vorsorge 0.1.0 (neues Modul, noch nicht im Katalog und nicht im Launcher
  eingebunden):** Checklisten mit mitgelieferten Vorlagen (Notgepäck, Hausvorrat für einige
  Tage, Auto, „Bevor der Strom ausfällt“, Dokumente griffbereit – alle als **Entwurf**
  gekennzeichnet, fachlich noch nicht geprüft). Aus Vorlagen oder leer eigene Listen anlegen,
  Punkte abhaken, ergänzen, entfernen, zurücksetzen, drucken. Jede Liste ist eine
  Markdown-Datei im Datenordner (`listen/<Name>.md`); von Hand geänderte Dateien bleiben
  erhalten, nicht lesbare werden nie überschrieben. Nur-Lesen-Modus für die Freigabe im
  Heimnetz. Entwurf und Datenablage: `docs/vorsorge.md`.
- **Funkloch Vorsorge: Vorräte.** Einträge mit Name, Menge und Einheit, Kategorie, Ort,
  „haltbar bis“ (Monat/Jahr) und Notiz in `vorrat.toml`. Sortierbar nach Haltbarkeit, Name,
  Kategorie oder Ort; Zustand je Eintrag als Zeichen und Text („abgelaufen“, „läuft bald ab“
  mit einstellbarer Vorwarnzeit, „haltbar“, „ohne Angabe“); Summen je Kategorie und Einheit;
  Druckansicht. Eine von Hand geänderte Datei, die sich nicht lesen lässt, wird mit Grund
  gemeldet und nie überschrieben.
- **Funkloch Vorsorge: Wasser- und Energie-Rechner.** Wasser: Personen × Tage × Liter je
  Person und Tag, getrennt Trinken/Kochen und Hygiene, mit Vergleich zum Vorrat der Kategorie
  „Wasser“. Energie: Geräteliste (Watt × Stunden je Tag, `energie.toml`), Akku/Powerbank
  (Wh oder mAh × Volt, mit Abschlag für Verluste) und Stromerzeuger (Tankinhalt ÷ Verbrauch).
  Jede Zahl steht mit ihrer Rechnung da („So wurde gerechnet“); Richtwerte sind als solche
  gekennzeichnet und einstellbar. Gerechnet wird im Rust-Code, das Skript tauscht nur das
  Ergebnis aus.
- **Funkloch Vorsorge: Bereich „Funk“ (Entwurf, fachlich noch nicht geprüft).** Fünfter
  Bereich in der Kopfleiste mit drei Teilen. *Buchstabieren:* internationales Alphabet (ICAO)
  und beide deutschen Tafeln – DIN 5009:2022 („Aachen, Berlin, Chemnitz …“) und die ältere
  postalische Tafel („Anton, Berta, Cäsar …“, Stand 1950) –, dazu ein Werkzeug „Text →
  buchstabiert“ (Umlaute, ß, Ziffern, Groß/Klein, mehrere Leerzeichen). *Morsezeichen:*
  Tabelle (Buchstaben, Ziffern, Satz- und Betriebszeichen nach ITU-R M.1677-1, Umlaute/ß/CH und
  SOS nach Wikipedia), Umsetzer Text ⇄ Morse und ein Trainer mit Ton (Web Audio) und
  Blinklicht, nur mit JavaScript. *Frequenzen und Regeln:* PMR446, CB-Funk, Freenet,
  LPD/SRD 433 MHz nach den Allgemeinzuteilungen der Bundesnetzagentur (Vfg. 91/2025, 21/2021,
  45/2025), Hinweise zu Amateurfunk und Radio; an jeder Tabelle stehen Quelle und Tag der
  Prüfung (01.12.2026). Alles ohne Speichern, daher auch im Nur-Lesen-Modus nutzbar; Tafeln
  und Morsetabelle sind auf je einer A4-Seite druckbar (der Druck des Moduls ist jetzt auf
  A4 eingestellt).
- **Funkloch Vorsorge: Bereich „Garten“ (Entwurf, fachlich noch nicht geprüft).** Sechster Bereich:
  Aussaat- und Erntekalender für 24 gängige Gemüse- und Kräuterarten (Bohnen, Erbsen, Möhren,
  Kartoffeln, Zwiebeln, Knoblauch, Salat, Spinat, Radieschen, Kohlrabi, Grünkohl, Brokkoli, Tomaten,
  Zucchini, Kürbis, Gurken, Rote Bete, Mangold, Lauch, Feldsalat, Pastinake, Petersilie, Schnittlauch).
  „Was steht diesen Monat an?“ (Monat wählbar) und Tabelle Monate × Kultur mit Zeichen und Legende,
  am schmalen Bildschirm als Liste, druckbar im Querformat. Zeiträume aus BZL/aid und der Bayerischen
  Gartenakademie (LWG), Quellen mit Abrufdatum in der Oberfläche; Daten in `daten/garten.toml` mit
  Test auf Vollständigkeit. Rein lesend, auch im Nur-Lesen-Modus nutzbar. Keine Anleitung zum
  Haltbarmachen. Beschreibung: `docs/vorsorge.md`.
- Funkloch Vorsorge, Feinschliff: Rückfrage „Wirklich entfernen?“ (ohne JavaScript) vor dem
  Entfernen eines Listenpunkts, dem Löschen eines Vorratseintrags und dem Entfernen eines
  Geräts; Einzahl und Mehrzahl in den Rechnungen („1 Tag“, „1 Stunde“, „1 Person“, „1,5 Tage“)
  über Fluent-Mehrzahlformen; nicht lesbare `vorrat.toml`/`energie.toml` zeigen einen deutschen
  Satz mit Hilfe, der technische Grund steht klein als „Technische Angabe“. Der Verweis
  „Notfall-Paket (Funkloch Wiki)“ bleibt bewusst Text.
- Funkloch Vorsorge: Crate im Workspace, Oberflächentexte in `i18n/vorsorge.de.ftl`,
  Lizenzhinweis der eingebetteten Schriften in `crates/funkloch-vorsorge/assets/THIRD-PARTY.txt`,
  Beschreibung in `docs/vorsorge.md`. Paketierung, Katalog, Launcher-Symbol und Freigabe-Symbol
  folgen in einem eigenen Schritt.

### Geändert

- Funkloch KI 0.1.5: Nur die mitgelieferte Lizenzliste des Archivs ist ergänzt (Schriften der
  Oberfläche unter der SIL OFL 1.1); das Programm verhält sich wie 0.1.4.

## [0.3.4] – 2026-12-01

Neues Aussehen „Topografie“ für den Launcher und alle Module: dunkles Petrol bzw. helles
Kartenpapier, Signalorange, eigene Schriften, Symbole je Modul, Seitenleiste im Launcher.
Dazu Aufräumarbeiten am USB-Stick und an liegen gebliebenen Downloads sowie ein behobener
Fehler in der Straßensuche der Karte.

- Neues Modul **Funkloch Brett** 0.1.0 (`funkloch-brett`, noch nicht im Katalog): schwarzes Brett und Dateiablage für das Heimnetz. Andere Geräte nutzen es über die Freigabe unter `/brett/`; mit Zugangscode können sie aushängen und Dateien ablegen, ohne Code nur lesen und herunterladen. Aushänge sind reiner Text (eine Datei je Aushang in `moduldaten/funkloch-brett/aushaenge/`), Dateien liegen unverändert in `ablage/` und werden nur zum Herunterladen ausgeliefert (nie im Browser geöffnet). Grenzen für Länge, Anzahl, Dateigröße und Ablage (per Argument änderbar), Aushänge nach 30 Tagen ausgeblendet, Entfernen nur direkt am Rechner. Hinweis in der Oberfläche, dass alle im Netz mitlesen können. Design „Topografie“ mit eingebetteten Schriften (SIL OFL 1.1). Siehe `docs/brett.md`.
- Funkloch KI 0.1.4: Design „Topografie“ – eingebettete Schriften Barlow, Barlow Condensed und JetBrains Mono (SIL OFL 1.1, offline ausgeliefert unter `static/schriften/`, Hinweis samt Lizenztexten auf der Lizenzseite, `font-src 'self'` in der Content-Security-Policy), dunklere Kopfleiste mit Sprechblasen-Symbol, Titel in Großbuchstaben, Antworten in Barlow mit Zeilenhöhe 1,6, Links in Blaugrün. Auf schmalen Bildschirmen steht die Beschriftung der Auswahlfelder (Antworten, Grafikkarte, Sprachmodell) jetzt über dem Feld statt zu fehlen.
- Funkloch Wiki 0.3.1: Design „Topografie“ – eingebettete Schriften Barlow, Barlow Condensed und JetBrains Mono (SIL OFL 1.1, offline ausgeliefert unter `/_/schriften/`, Hinweis auf der Lizenzseite), dunklere Kopfleiste mit Buchsymbol und Lupe im Suchfeld, Seitentitel in Großbuchstaben mit oranger Linie, Links in Blaugrün statt Orange.
- Funkloch Notizen 0.1.2: Design „Topografie“ – eingebettete Schriften Barlow, Barlow Condensed und JetBrains Mono (SIL OFL 1.1, offline ausgeliefert unter `/static/schriften/`, Lizenzhinweis mit Links in der Fußzeile, `font-src 'self'` in der CSP), dunklere Kopfleiste mit Notizsymbol und Lupe im Suchfeld, Seitentitel in Großbuchstaben mit oranger Linie, Links in Blaugrün statt Orange, Editor in JetBrains Mono.
- Funkloch Freigabe 0.1.4: Design „Topografie“ – eingebettete Schriften Barlow, Barlow Condensed und JetBrains Mono (SIL OFL 1.1, offline ausgeliefert unter `/_freigabe/schriften/`, wie das Stylesheet ohne Zugangscode, Lizenzhinweis auf der Startseite), Kopfleiste mit Funksymbol, Dienste als große Karten mit Modulsymbol, großes Code-Eingabefeld in JetBrains Mono, Links in Blaugrün.
- Katalog: acht neue Wiki-Pakete aus Kiwix (Prüfsumme und Größe aus den `.sha256`-Dateien und Content-Length): Wikipedia-Themenauswahlen Geschichte, Geografie, Mathematik, Physik und Chemie (je ohne Bilder, CC BY-SA 4.0; in „Alle Artikel“ enthalten), Klexikon (ohne Bilder, CC BY-SA 4.0), Wikisource und Wikiversity (je ohne Bilder). Sie erscheinen erst mit dem nächsten Katalog-Release.

### Hinzugefügt

- Launcher: neuer Bereich „Bereitschaft“ in der Seitenleiste (Haken im Schild). Er sagt
  auf einen Blick, ob man offline zurechtkäme – oben ein Satz („Du kannst offline
  nachschlagen und Karten ansehen. Es fehlt: das Notfall-Paket.“), darunter neun Punkte:
  Nachschlagen (größtes Wiki-Paket, nur Probe, Stand älter als 12 Monate), Karten (Gebiete,
  nur Weltübersicht/Probe), Notfall-Paket (ehrlich als Entwurf gekennzeichnet), KI mit
  Sprachmodell und Notizen (zusätzlich, kein Mangel), Weitergeben (Freigabe, Zugangscode),
  Speicher (unter 2 GB frei, angefangene Downloads), Aktualität (Katalog zuletzt geladen,
  Updates, Launcher) und „Ohne Internet startbar“ (Programmdatei und Paketdateien
  vorhanden; keine Prüfsummen). Zustand jeweils als Zeichen, Wort und Farbe, dazu ein Knopf
  zur passenden Stelle. Lädt nichts aus dem Netz und funktioniert ohne Katalog. Die Logik
  steckt als reine, getestete Funktion in `funkloch_core::bereitschaft`.
  Bildschirmfoto-Modus: `--ansicht bereit`.

### Behoben

- Angefangene Downloads (`dl-*.part`) blieben bisher für immer im Datenordner liegen. Der Launcher löscht sie beim Start jetzt 30 Tage nach der letzten Änderung (Zwischendateien zum Aufteilen für den Stick weiterhin nach 7 Tagen); die Einstellungen zeigen unter „Speicherort“ ihre Größe: „Angefangene Downloads: … – werden nach 30 Tagen ohne Fortsetzen gelöscht.“ Ist das Alter einer Datei nicht lesbar, bleibt sie liegen.
- Funkloch Wiki 0.3.1 (nur Test): Der Testproxy in `base_path.rs` schloss die Verbindung nach jeder Antwort, ohne `Connection: close` anzukündigen; der Testclient konnte sie wiederverwenden, was sporadisch „Peer disconnected“ auslöste.
- Funkloch Karte 0.2.2: Der Punkt einer Straße in der Straßensuche hing davon ab, in welcher Reihenfolge die Kacheln beim Aufbau des Index eintrafen (die Arbeiter-Threads liefern sie in wechselnder Folge); er konnte so am Rand statt in der Mitte der Straße landen, und ein Test dazu schlug gelegentlich fehl. Die Punkte aller Stücke werden jetzt gesammelt und erst am Ende gewählt, unabhängig von der Reihenfolge. Das Indexformat trägt die Kennung `FUNKLOCH-STRASSEN-2`, damit bestehende Zwischenspeicher einmal neu gebaut werden.

### Geändert

- Webmodule (Wiki 0.3.1, Karte 0.2.2, KI 0.1.4, Notizen 0.1.2, Freigabe 0.1.4): Hauptknöpfe,
  gewählte Vorschläge und die kurze Linie unter dem Seitentitel nutzen die neue Füllrolle
  (`--accent-fill`/`--on-accent-fill`): im hellen Schema leuchtend orange mit dunkler Schrift
  statt rostbraun mit weißer. Text, Symbole und Fokusrahmen bleiben in `--accent`. Karte und
  KI geben die Füllrolle auch beim erzwungenen Schema (`data-schema`) aus.
- Funkloch Karte 0.2.2: Trefferliste der Suche zeigt den Zusatz (Ortsteil/Ort) in einer
  zweiten, kleineren Zeile, die umbricht statt abzuschneiden; Zeilen mindestens 44 px hoch.
- Launcher: zweiter Durchgang Design „Topografie“. Die alten Maßstabsbalken unter den
  Überschriften sind weg; Abschnittstitel in Einstellungen, Quellen, Freigabe und beim Stick
  stehen in Festbreite und Großbuchstaben. Stick-Dialog: Zielordner in einer Fläche, Summe
  mit Platzbalken, FAT32-, Zwischendatei- und Restdatei-Hinweise als ruhige Hinweiskästen.
  Der Bildschirmfoto-Modus (`--debug-screenshot`) wartet, bis die Kataloge geladen sind.
- Launcher: dritter Durchgang Design „Topografie“. Schmale Fenster (640 px): der
  Programmkopf gibt dem Namen den Platz neben den Knöpfen und verzichtet unter 480 px
  Kartenbreite auf das Symbolkästchen; im Stick-Dialog bricht der Titel neben „Zurück zur
  Bibliothek“ um. Stick: Katalogzeile einzeilig (ganzer Text als Hinweis), Auswahlkästchen
  und Größe mittig auf der Namenszeile. Dialog- und Hinweisüberschriften (Bestätigungen,
  Update, Stick gefunden/fertig/abgebrochen/fehlgeschlagen) in Barlow Condensed.
- Theme: neue optionale Schlüssel `accent_fill` und `on_accent_fill` je Schema (Füllfarbe
  für Hauptknöpfe und Balken und der Text darauf; fehlen sie, gelten `accent`/`on_accent`).
  Beide Schemata: #FF8A3D mit Text #10262B. `accent` bleibt die Farbe für Text, Symbole und
  den aktiven Bereich (hell #A84300). `site/theme.css` hat dafür `--accent-fill` und
  `--on-accent-fill`; ein Test prüft den Kontrast (mindestens 4,5:1). Der Launcher nutzt die
  Füllrolle für Hauptknöpfe, Fortschritts- und Speicherbalken.
- USB-Stick: Die Zwischendatei, die zum Aufteilen großer Dateien (FAT32) auf der Festplatte
  liegt, heißt jetzt `downloads/stick-<sha>.part`. Sie bleibt nach einem Abbruch 7 Tage
  liegen (ein baldiger neuer Versuch lädt nicht neu) und wird danach beim Start gelöscht.
  Der Stick-Dialog zeigt nach dem Schreiben, wenn noch eine liegt, und wie groß sie ist.
- Installieren von einem Stick ohne Internet: Fehlt ein Teil einer aufgeteilten Datei (FAT32,
  `.000`, `.001`, …) oder liegt ein überzähliger Teil dort, nennt die Meldung jetzt den Teil
  und sagt, was zu tun ist („Schreib den Stick neu oder verbinde dich mit dem Internet“).
  `Error::NotOnStick` trägt dafür ein `problem` (`StickProblem`); neue Textschlüssel
  `error-not-on-stick-missing-part` und `error-not-on-stick-extra-part`.
- Funkloch Karte 0.2.2: Design „Topografie“ – eingebettete Schriften Barlow, Barlow Condensed und JetBrains Mono (SIL OFL 1.1, offline ausgeliefert unter `static/oberflaeche/`, Lizenztexte und Hinweis auf der Lizenzseite und in `THIRD-PARTY.txt`), dunklere Kopf- und Fußleiste mit Kartensymbol in Akzentfarbe, „FUNKLOCH KARTE“ in Großbuchstaben, Lupe im Suchfeld, Orts- und Straßentreffer, Hinweise, Maßstab und Koordinaten im neuen Stil (Werte in JetBrains Mono), Links in Blaugrün, Teilstriche entfernt; auf schmalen Bildschirmen bricht die Kopfleiste um. Das Kartenbild selbst ist unverändert.
- Lizenzliste des Launchers (`THIRD-PARTY-LICENSES.txt`) nennt jetzt die eingebetteten
  Schriften Barlow, Barlow Condensed und JetBrains Mono mit Urhebern, Quelle und vollem
  OFL-1.1-Text (`packaging/licenses/schriften-anhang.sh`, im Release-Job „Lizenzen“).
- Design „Topografie“ für Launcher und Module: `design/theme.toml` trägt die neuen Farben
  (dunkles Petrol bzw. helles Kartenpapier, Signalorange als Akzent; im hellen Schema ein
  dunkleres Orange, damit Text darauf lesbar bleibt), Rundung 4 px, Name „Topografie“. Die
  Programme behalten vorerst ihren alten Aufbau und bekommen nur die neuen Farben; der Umbau
  des Launchers läuft. Warnfarbe ist jetzt ein Rot, das sich vom Orange abhebt.
- Webseite im neuen Design „Topografie“: dunkles Petrol bzw. helles Kartenpapier,
  Höhenlinien im Kopfbereich, Signalorange als einzige Akzentfarbe, Überschriften in
  Barlow Condensed, Werte und Dateinamen in JetBrains Mono, ein Symbol je Modul. Die
  Startseite ist neu gegliedert (Module als Karten, Beispiel-Bibliothek mit echten
  Katalogpaketen, Ablauf in Schritten, Download-Kasten); alle Inhalte bleiben. Hell und
  dunkel folgen weiter der Systemeinstellung; die Unterseiten nutzen dasselbe CSS.
  Neues Favicon in den Farben des Designs.
- Die Webseite liefert ihre Schriften selbst aus (`site/schriften/`, WOFF2, nur
  lateinischer Zeichenvorrat, rund 150 KB), nichts kommt von fremden Servern.
  Barlow, Barlow Condensed und JetBrains Mono stehen unter der SIL OFL 1.1; die
  Lizenztexte liegen bei und sind im Abschnitt „Lizenzen“ verlinkt.
- Übergang: Die Farben der Webseite stehen vorerst in `site/style.css`, nicht in
  `design/theme.toml`. Launcher und Module behalten bis zu ihrem Umbau das Design
  „Kartenblatt“ (siehe README, „Design anpassen“).
- Launcher: neues Design „Topografie“ (in Arbeit). Eingebaute Schriften Barlow
  (Text), Barlow Condensed (Überschriften) und JetBrains Mono (Werte), alle unter
  der SIL Open Font License 1.1, unverändert aus den offiziellen Quellen
  (`crates/funkloch-launcher/assets/schriften/`, Herkunft und Prüfsummen in
  `QUELLEN.toml`, geprüft vom Test `schriften_pruefsummen`). Die Lizenztexte
  zeigt der Launcher unter „Einstellungen → Schriften“. Das Programm wird dadurch
  etwa 1,3 MB größer.
- Launcher: Seitenleiste links statt Reiterzeile oben – Logo, Bereiche mit
  Strich-Symbolen (Bibliothek, Katalog, USB-Stick, Quellen, Einstellungen), unten
  Verbindungszustand und Launcher-Version; bei schmalem Fenster nur Symbole mit
  Hinweis beim Darüberfahren. „USB-Stick“ öffnet dieselbe Ansicht wie „Auf USB-Stick
  weitergeben …“ in der Bibliothek. Dezente Höhenlinien oben rechts im Hauptbereich.
  Die Symbole sind SVG-Pfade, gezeichnet mit dem egui-Painter (keine neue
  Abhängigkeit). Farben für Seitenleiste, Akzent als Text und Höhenlinien werden aus
  `design/theme.toml` abgeleitet; die Datei selbst bleibt unverändert.
- Launcher: Bibliothek und Katalog nach der Vorlage „Topografie“: Seitenkopf in
  Großbuchstaben (Bibliothek mit Speicherbalken „Belegt/Noch frei“, Katalog mit
  Unterzeile), Abschnittstitel „PROGRAMME“ und „INHALTE“, Programmkopf als Zeilen-Karte
  mit Symbolkästchen, Suchfeld mit Lupe; Seitenkopf auch bei Quellen, USB-Stick und
  Einstellungen. Abläufe und Texte unverändert.

## [0.3.3] – 2026-12-01

Grafikkarte für die KI (Vulkan, auf echter Grafikkarte noch ungetestet), große Dateien auf
FAT32-Sticks in Teilen, Notizen ohne Zugangscode nur lesend freigegeben.

### Hinzugefügt

- Einstellung „Grafikkarte für die KI“ im Launcher (Windows und Linux): „Automatisch“
  (Standard) oder „Aus (nur Prozessor)“, gespeichert in `state.json` (`settings.gpu`; fehlt
  das Feld, gilt „Automatisch“). Sie fließt in die Wahl der Vulkan-Variante ein; die
  Umgebungsvariable `FUNKLOCH_GRAFIKKARTE` geht vor (dann ist die Einstellung ausgegraut). Bei
  „Aus“ startet der Launcher Funkloch KI mit `FUNKLOCH_GRAFIKKARTE=aus`, sie rechnet dann
  sofort nur auf dem Prozessor; eine geladene Vulkan-Variante bleibt bis zum nächsten Update
  liegen.
- Kern für große Dateien auf FAT32-Sticks (`funkloch_core::split`): Dateien in Teile
  `dateien/<sha256>.000`, `.001`, … zu je 4 GiB − 1 MiB aufteilen (gestreamt, erst nach
  geprüfter SHA-256 umbenannt) und wieder zusammensetzen (fehlende, zu kurze und
  überzählige Teile, Größe und SHA-256 werden geprüft); erkennen, ob eine Datei ganz oder
  in Teilen vorliegt, und ob ein Ziel aufteilen muss (nur bei erkanntem FAT). Lesen und
  Schreiben: siehe die nächsten Einträge. Format in `docs/stick.md`.
- Installieren von einem Stick, auf dem eine Datei in Teilen liegt (`dateien/<sha256>.000`,
  `.001`, …): Der Launcher setzt sie beim Installieren zusammen, mit derselben Größen- und
  SHA-256-Prüfung, demselben Fortschritt und Abbrechen wie beim Kopieren einer ganzen Datei.
  „Auf dem Stick“ gilt nur für einen vollständigen Satz Teile; eine ganze Datei daneben hat
  Vorrang. Fehlt ein Teil oder hat einer die falsche Größe, lädt der Launcher die Datei mit
  Internet aus dem Netz, ohne Internet nennt die Meldung den Teil.
- Kern: Stick schreiben in Teilen. Auf einem erkannten FAT32-Ziel schreibt `stick::write`
  Dateien über 4 GiB als `dateien/<sha256>.000`, `.001`, … – aus der installierten Kopie,
  aus einem anderen Stick (ganz oder selbst in Teilen, ohne Umweg über eine ganze Datei) oder
  aus dem Netz über eine Zwischendatei auf der Festplatte (`downloads/` im Datenverzeichnis,
  mit Fortsetzen; vorher Platzprüfung, sonst fehlt nur diese Datei mit der Meldung „nicht
  genug Platz auf diesem Rechner“). Ein vollständiger Satz Teile zählt als vorhanden und wird
  beim erneuten Schreiben über alle Teile gegen die SHA-256 geprüft. Wechselt ein Ziel
  zwischen ganz und Teilen (anderes Dateisystem), wird die jeweils andere Form nach
  erfolgreichem Schreiben gelöscht. `UEBERSICHT.txt` nennt die Teile, `LIESMICH.txt` die
  nötige Launcher-Version.
- Stick-Dialog: Inhalte über 4 GB sind auf FAT32-Sticks nicht mehr gesperrt. Sie sind
  auswählbar und tragen den Hinweis „über 4 GB – wird in Teilen gespeichert (FAT32)“; der
  Hinweis zum FAT32-Stick nennt die nötige Funkloch-Version (`PARTS_SINCE_LAUNCHER`). Kommen
  solche Dateien aus dem Internet, zeigt der Dialog vor dem Schreiben, wie viel Platz auf
  diesem Rechner vorübergehend frei sein muss (die größte Datei; es wird eine nach der
  anderen geladen), und warnt bei vermutlich zu wenig Platz, ohne zu sperren. Gesperrt bleibt
  nur, was auch in 1000 Teilen nicht passt. Damit sind große Dateien auf FAT32 durchgängig
  möglich (Schreiben, Lesen, Oberfläche). **Noch nicht** mit einem echten FAT32-Stick und echten
  Dateien über 4 GiB ausprobiert, nur in Tests mit kleinen Grenzen.
- Funkloch Freigabe 0.1.3: Schreibende Module (Notizen) werden ohne Zugangscode jetzt nur
  lesend freigegeben, statt gar nicht. Neue Option `--schreibend <pfad>`: Ohne Code lässt der
  Proxy für solche Dienste von anderen Geräten nur GET, HEAD und OPTIONS durch; alles andere
  beantwortet er mit 403 und einem deutschen Text („nur zum Ansehen freigegeben … Zugangscode
  setzen“). Vom eigenen Rechner (Loopback, ohne Weiterleitungskopf) bleibt alles erlaubt. Mit
  Zugangscode ändert sich nichts. Die Startseite der Freigabe vermerkt „nur ansehen“ am Eintrag.
  An das Modul geht bei solchen Anfragen der Kopf `X-Funkloch-Nur-Lesen: 1` (ein Wert vom
  Browser wird immer verworfen).
- Funkloch Notizen 0.1.1: wertet `X-Funkloch-Nur-Lesen` aus und blendet dann Neu, Bearbeiten,
  Umbenennen, Löschen und Papierkorb-Knöpfe aus (wie `--nur-lesen`, aber nur für diese Anfrage);
  schreibende Wege geben 403.
- Launcher: Mit einer Freigabe ab 0.1.3 gibt er Notizen auch ohne Zugangscode frei (nur
  lesend) und zeigt unter „Im Heimnetz freigeben“ den Hinweis, dass dafür ein Zugangscode in den
  Einstellungen nötig ist, um zu ändern. Mit älterer Freigabe bleibt Notizen ohne Code gesperrt.
- Funkloch KI 0.1.3: Vulkan-Pakete (Grafikkarte) als eigene Archive neben der CPU-Variante
  (`funkloch-ki-linux-x86_64-vulkan`, `-linux-aarch64-vulkan`, `-windows-x86_64-vulkan`),
  gepackt aus den offiziellen llama.cpp-Vulkan-Dateien (b12774, SHA-256 geprüft). Der
  Release-Ablauf baut sie in den Linux- und Windows-Jobs mit und trägt sie im Katalog unter
  `linux-x86_64-vulkan`, `linux-aarch64-vulkan` und `windows-x86_64-vulkan` ein (Module
  mit Vulkan-Variante: `MODUL_VULKAN` in `packaging/module/liste.sh`). Nicht auf echter
  Hardware getestet.
- CI: Job „KI Vulkan-Start“ holt die Vulkan-Pakete (Linux x86_64/aarch64, Windows x86_64)
  und führt den erweiterten Selbsttest von `packaging/ki/llama-holen.sh` aus
  (`llama-server --version` und `--list-devices` müssen sauber enden), unter Linux
  zusätzlich in einem Container ohne Vulkan-Loader. Geprüft wird nur „startet ohne Treiber“,
  nicht eine echte Grafikkarte oder das Tempo.
- Katalog: Module dürfen unter Linux und Windows zusätzlich eine Vulkan-Variante
  (Grafikkarte) anbieten, Kennungen `linux-x86_64-vulkan`, `linux-aarch64-vulkan`,
  `windows-x86_64-vulkan` (Schema angepasst). Der Launcher nimmt sie, wenn ein
  Vulkan-Loader vorhanden ist (nur Dateiprüfung, nichts wird geladen), sonst die normale
  Variante; eine installierte Vulkan-Variante bleibt beim Update erhalten. Abschalten
  oder erzwingen mit `FUNKLOCH_GRAFIKKARTE=aus|an`. Launcher bis 0.3.x übergehen die
  neuen Kennungen und nehmen weiter die normale Variante.
- `funkloch-pack module` erkennt Archive `<id>-<kennung>-vulkan.tar.gz|zip` und trägt sie
  unter `<kennung>-vulkan` ein; eine Vulkan-Variante ohne normale Variante derselben
  Plattform und zwei Archive für denselben Schlüssel (`.tar.gz` und `.zip`) sind Fehler.
  Bei „Katalog fehlerhaft“ nennt das Werkzeug jetzt auch den Grund.
- Funkloch KI 0.1.3: Einstellung „Grafikkarte: Automatisch / Aus (nur Prozessor)“ in der
  Kopfleiste (im Browser gemerkt, Standard „Automatisch“). „Aus“ startet llama-server mit
  `--device none`, auf allen Plattformen; `FUNKLOCH_GRAFIKKARTE=aus` erzwingt das auch hier.
  Scheitert im Modus „Automatisch“ Start oder Laden und liegt eine Grafik-Bibliothek von
  llama.cpp im Paket, wird einmal ohne Grafikkarte neu gestartet; klappt das, bleibt es für
  die Sitzung beim Prozessor, mit kurzem Hinweis. Kein Rückfall bei Fehlern ohne Bezug zur
  Grafikkarte (Programm, Bibliothek oder Modelldatei fehlt/unbekannt). Keine Anzeige, worauf
  gerechnet wird (llama-server meldet es nicht verlässlich). Nur mit dem Test-Doppelgänger
  geprüft, nicht mit Vulkan auf echter Hardware.

### Behoben

- Funkloch Freigabe 0.1.3: Außer der neuen Option „nur lesend“ (siehe „Hinzugefügt“) wurden nur
  Tests geändert. Der Testdienst schließt Verbindungen jetzt geordnet (der Test für Antworten
  ohne Länge schlug unter Windows fehl), und die Tests lesen die Version aus dem Paket statt aus
  einer festen Zahl.

## [0.3.2] – 2026-12-01

Erste Veröffentlichung dieses Standes; 0.3.1 wurde nie veröffentlicht (der Release-Lauf
scheiterte unter Windows am falschen Linker).

### Hinzugefügt

- Funkloch Wiki 0.3.0: Suche im ganzen Text. Das Wiki liest den Suchindex der
  Kiwix-Archive (Xapian): Treffer mit Textauszug und hervorgehobenen Suchwörtern, getrennt
  von „Artikel mit diesem Titel“, zum Blättern, mehrere Archive gemeinsam. Wortformen und
  Umlaute sind egal („Haus“ findet „Häuser“). Archive ohne Suchindex: Titelsuche wie bisher.
- Funkloch Wiki 0.3.0: Bei mehreren Archiven stehen Titel-Vorschläge abwechselnd je Archiv,
  kleine Archive (z. B. das Notfall-Paket) zuerst.
- Funkloch KI 0.1.2: „Mit Wikipedia nachschlagen“ nutzt auch die Volltextsuche des Wikis.

### Geändert

- Lizenz: Funkloch Wiki steht jetzt unter GPL-3.0-or-later (wegen Xapian). Im Archiv liegen
  LICENSE-GPL und QUELLCODE.txt mit einem schriftlichen Angebot für die Weitergabe auf
  Datenträgern. Launcher und alle anderen Module bleiben MIT OR Apache-2.0.
- Das Wiki-Modul wächst dadurch um rund 0,8 MB je System.

## [0.3.0] – 2026-12-01

### Hinzugefügt

- Katalog und Bibliothek zweispaltig: links die Programme, rechts nur das gewählte mit
  seinen Inhalten in Gruppen, die standardmäßig eingeklappt sind. Die Suche steht über
  beiden Spalten, zeigt Trefferzahlen je Programm und gilt jetzt auch in der Bibliothek.
- Der Launcher zeigt, wenn ein kleines Paket in einem großen enthalten ist („auch in …
  enthalten“, „Schon enthalten“, Tipp beim Installieren, Hinweis auf überflüssige Pakete).
- Katalogfelder `group`, `order`, `group_note` und `contains` (ältere Launcher ignorieren sie).
- Funkloch Freigabe 0.1.2: meldet sich im Heimnetz als `funkloch.local` an (mDNS),
  zusätzlich zur IP-Adresse; bei Namenskonflikt `funkloch-2.local` usw. Der Launcher zeigt
  den Namen als Hauptadresse, die IP-Adresse als Ausweichweg; der QR-Code enthält weiter
  die IP-Adresse.
- Notfall-Paket für Funkloch Wiki (Entwurf, fachlich noch nicht geprüft): Erste Hilfe,
  Vorsorge, Checklisten. Texte unter CC BY 4.0 in `inhalte/notfall/`, dazu ein Druck-PDF.
- `funkloch-pack zim` baut aus Markdown-Seiten ein ZIM-Archiv (reproduzierbar, Titelsuche,
  Weiterleitungen); `crates/funkloch-zim` ist der zugehörige ZIM-Schreiber.

- Funkloch Karte 0.2.1: Straßensuche im selben Suchfeld („Detmolder Str“, „hauptstr
  bielefeld“) aus den vorhandenen Kartenpaketen; Straßen stehen unter den Orten mit
  „Straße in …“, die Karte springt auf die ganze Straße. Das Straßenverzeichnis liegt
  kompakt im Datenordner (Deutschland 31 MB).

### Geändert

- Freigabe-Adresse und QR-Code stehen in der Bibliothek beim Programm „Freigabe“.
- Mehrere Quellen werden in der Anzeige zusammengeführt; die Herkunft steht im Info-Bereich.
- Der Sortierschalter im Katalog ist entfallen.

### Entfernt

- Testkanal (Vorab-Release „test“ und `scripts/test-release-mac.sh`): Alles läuft über die
  normalen Releases.

## [0.2.2] – 2026-12-01

### Hinzugefügt

- Katalog: drei Sprachmodelle für Funkloch KI – Ministral 3 klein (2,1 GB, ab 8 GB
  Arbeitsspeicher), mittel (5,2 GB, ab 16 GB) und groß (8,2 GB, ab 32 GB), Lizenz
  Apache-2.0. Damit ist die KI startbar.
- Abnahmetest `scripts/abnahme.sh`: installiert und startet alle Module aus dem
  veröffentlichten Katalog in einem frischen Datenverzeichnis und prüft sie
  (Protokoll in `docs/abnahme.md`).

### Geändert

- Bibliothek: Bei laufenden Programmen steht „Beenden“ jetzt direkt in der Zeile neben
  „Im Browser öffnen“ (auch während des Startens); danach zeigt die Zeile „Wird beendet …“.
- Meldungen: Statt hoher, gestapelter Kästen gibt es eine schmale Statuszeile.
  Erfolgsmeldungen verschwinden nach 5 Sekunden, Fehler bleiben (mehrere als „und N
  weitere“). Der Fortschritt belegt nur noch eine Zeile.

### Behoben

- Beenden während des Startens und Neustart unmittelbar nach dem Beenden verhalten sich
  zuverlässig.

## [0.2.1] – 2026-12-01

Erste Veröffentlichung dieses Standes; 0.2.0 wurde nie veröffentlicht (der
Release-Lauf scheiterte beim Packen des KI-Moduls für Windows).

### Behoben

- Funkloch KI 0.1.1: Paketierung für Windows (Cache-Pfad).

## [0.2.0] – 2026-12-01 (nicht veröffentlicht)

### Hinzugefügt

- Funkloch Karte: Ortssuche – Suchfeld „Ort suchen“ mit Vorschlägen (Stadt, Dorf,
  Stadtteil …), Sprung auf die Karte und kurze Markierung; vollständig offline aus den
  vorhandenen Kartenpaketen. Das Ortsverzeichnis wird zwischengespeichert.
- Auf USB-Stick weitergeben: In der Bibliothek schreibt „Auf USB-Stick weitergeben …“
  Funkloch für alle Systeme sowie ausgewählte Programme und Inhalte auf einen Stick.
  Andere installieren davon ohne Internet; geprüft wird wie immer (Signatur, SHA-256).
  Startet Funkloch vom Stick, schlägt es ihn als Quelle vor. `funkloch-pack stick`
  erzeugt denselben Ordner auf der Kommandozeile.
- Ein älterer Katalog (z. B. vom Stick) stuft installierte Programme nie zurück.
- Launcher: Die KI schlägt in Wikipedia nach, wenn das Wiki beim Start läuft; in der
  Bibliothek steht, ob die Kopplung besteht. Module können über `uses` in `module.toml`
  andere Module als Helfer nutzen.
- Launcher: Funkloch läuft pro Datenverzeichnis nur einmal („Funkloch läuft schon.“).
- Launcher: Warnt vor dem Installieren von Inhalten mit Dateien über 4 GB auf
  FAT32-Laufwerken und sperrt die Installation dort.
- Launcher: Der Zugangscode der Freigabe steht nicht mehr in der Befehlszeile.
- Funkloch Notizen 0.1.0 wird ausgeliefert: einfache Markdown-Notizen, lokal gespeichert,
  im Browser bedient. Startet ohne Inhaltspaket; die Daten liegen unter
  `moduldaten/funkloch-notizen`. Im Heimnetz nur mit Zugangscode freigebbar.
- Funkloch Freigabe 0.1.1: Speichern über die Freigabe funktioniert (Herkunftsangaben
  werden korrekt weitergereicht); der Zugangscode kann über eine Umgebungsvariable statt
  über die Befehlszeile kommen; vom eigenen Rechner ist kein Zugangscode nötig;
  abgelehnte Anfragen führen unter Windows nicht mehr zu Verbindungsabbrüchen.
- Launcher: Freigabe im Heimnetz – ist „Funkloch Freigabe“ installiert, macht „Im Heimnetz
  freigeben“ die laufenden Programme auf Handy und Tablet erreichbar. Die Adresse steht
  groß in der Bibliothek, mit „Adresse kopieren“ und QR-Code. Beim ersten Mal erklärt der
  Launcher, was das bedeutet. Startet oder endet ein Programm, aktualisiert sich die
  Freigabe von selbst.
- Launcher, Einstellungen: Abschnitt „Freigabe im Heimnetz“ mit Port (Standard 8080),
  optionalem Zugangscode und optionalem Ordner, der nur lesend angeboten wird. Programme,
  die Daten ändern, erscheinen nur mit Zugangscode.
- Modul-Schnittstelle: `module.toml` kennt `[freigabe]`, `needs_packs` und `data_dir`.
  Eigene Daten eines Moduls liegen unter `moduldaten/<id>` und bleiben beim Aktualisieren
  und Entfernen erhalten.
- Funkloch KI 0.1.0: Offline-KI-Chat als neues Modul in Release und Testkanal; das
  Programm `llama-server` aus llama.cpp liegt bei (noch kein Sprachmodell im Katalog).
- Funkloch Freigabe 0.1.0: neues Modul (Webserver fürs Heimnetz) – andere Geräte im
  selben WLAN greifen per Browser auf laufende Programme zu; optional ein Ordner
  nur zum Lesen und ein Zugangscode. Wird mit Release und Testkanal ausgeliefert.
- Funkloch Notizen 0.1.0: neues Modul für einfache Notizen als Markdown-Dateien
  (noch nicht im Katalog).
- Katalog: Kartenpakete für Funkloch Karte – Weltübersicht, Europa, DACH,
  Deutschland, alle 16 Bundesländer und eine Probe (Bielefeld).
- Zentrale Modulliste `packaging/module.list`; Module melden über `[freigabe]` in
  `module.toml`, dass sie im Heimnetz freigegeben werden können.
- `scripts/versionen-pruefen.sh` (auch in der CI und im Release-Workflow): schlägt
  fehl, wenn sich Dateien eines Moduls seit dem letzten Release-Tag geändert
  haben, seine Version aber gleich geblieben ist. Warnt bei Änderungen an
  `funkloch-core` und `design/theme.toml`.
- `packaging/modul-info.py` liest Programmversionen und `min_launcher` aus den
  `Cargo.toml` (für Release-Workflow und Testskript).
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

- Funkloch Wiki, Funkloch Karte: Feinschliff im Stil des Launchers – schlichtere
  Kopfleisten und Hinweise, kleinere Maßstabsbalken, zurückhaltende Bedienelemente
  auf der Karte, einzeilige Kopfleiste auf dem Handy, lesbare Lizenzzeile im Wiki.
- Funkloch Wiki: Mit `--base-path` funktionieren die eigenen Links auch beim
  direkten Aufruf ohne vorgeschaltete Freigabe.
- Launcher: Listen sind dichter (bis zu 40 % mehr Einträge pro Bildschirm), „Installieren“
  ist schlicht umrandet statt blau gefüllt, „Info“ und Statusanzeige sind ruhiger, Sätze
  stehen nicht mehr in Festbreitenschrift, der Scrollbalken überdeckt keine Schaltflächen
  mehr, der Fortschrittstext ist lesbar.
- **Eigene Versionen je Programm:** Launcher, Funkloch Wiki und Funkloch Karte
  tragen ihre Version jeweils in ihrem eigenen `Cargo.toml` (alle starten bei
  0.2.0). Der Tag `vX.Y.Z` bezeichnet die Launcher-Version. Jedes Modul trägt
  seine eigene Version und seinen eigenen `min_launcher` (`[package.metadata.funkloch]`)
  in den Katalog ein; ein unverändertes Modul wird nicht erneut als Update
  angeboten. Testbuilds hängen die laufende Nummer je Programm an dessen
  eigene Version an. `funkloch-core` und `funkloch-pack` sind intern (Version 0.0.0).
- Funkloch Wiki und Funkloch Karte melden bei `--version` und `/health` bei
  Testbuilds dieselbe Version wie im Katalog (`FUNKLOCH_WIKI_VERSION_OVERRIDE`,
  `FUNKLOCH_KARTE_VERSION_OVERRIDE`; die Karte ignoriert das nicht mehr).
- Funkloch Wiki: Die Vorschlagsliste unter dem Suchfeld schließt sich jetzt zuverlässig
  (Esc, Klick daneben, Absenden, Zurück) und scrollt ab etwa 8 Einträgen. Trefferliste
  und Archivliste sind kompakte Textzeilen statt Kästen.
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
