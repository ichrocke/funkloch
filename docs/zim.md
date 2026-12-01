# ZIM-Leser für Funkloch Wiki – Entscheidung

Stand: 2026-11-30 (Meilenstein M2)

## Anforderungen

Aktuelle Kiwix-Archive (Header v6.x, zstd-Cluster, „extended“ Cluster mit
64-Bit-Offsets, neue Namensräume `C/M/W/X`), ältere Archive (v5, xz/LZMA,
Namensräume `A/I/M/-`), Weiterleitungen, Hauptseite, MIME-Typen, Titelsuche.
Dateien mit vielen Gigabyte: nie ganz laden, positionsbasiert lesen, auch unter
Windows. Kaputte Dateien: Fehler statt Absturz. Alle fünf Zielplattformen,
einfache Cross-Builds, keine rechtlichen Probleme.

## Optionen

| Option | Ergebnis |
|---|---|
| FFI zu **libzim** (+ Xapian) | GPL (libzim GPL-2.0+, Xapian GPL-2.0+). Dazu C++-Build mit ICU, zstd, xz, Xapian für alle Plattformen: großer Build-Aufwand, mehrere MB zusätzlich. **Nicht verwendet.** Für die Volltextsuche nur Xapian (seit 0.3.0, `docs/volltext.md`). |
| `zim-rs`, `zim-sys`, `libzim-rs`, `zimfile`, `zimfile-xapian`, `zim-mcp` | alle GPL. Nicht verwendet. |
| `zim` 0.5 (MIT/Apache) | hängt an C-Bibliotheken (`xz2`, `zstd-sys`), braucht `memmap`, zieht `clap`/`rayon`/`indicatif` mit, keine Titelsuche. Nicht verwendet. |
| **Eigener Leser** im Crate | Format offen dokumentiert (openZIM-Spezifikation), Lesen ist überschaubar. **Gewählt.** |

## Umsetzung

`crates/funkloch-wiki/src/zim/` – rund 1.500 Zeilen Rust (mit Tests), nur zwei kleine
Abhängigkeiten in reinem Rust:

- `ruzstd` (MIT) für zstd, `lzma-rs` (MIT) für xz/LZMA2; zlib über das schon
  vorhandene `flate2`. bzip2 (nur sehr alte Archive) → Meldung „Dieses Archiv
  ist zu alt“.
- Lesen nur per Position (`read_at`/`seek_read`), kein mmap. Unkomprimierte
  Blobs (Bilder, Medien) werden direkt aus der Datei gestreamt, auch für
  HTTP-Range. Entpackte Cluster in einem Zwischenspeicher mit Obergrenze
  (64 MB, 24 Cluster); ein Cluster darf höchstens 128 MB groß werden.
- Jede Position und Länge aus der Datei wird vor Gebrauch geprüft.
- Titelsuche: binäre Suche im nach Titel sortierten Index – bevorzugt
  `X/listing/titleOrdered/v1` (nur Artikel; aktuelle Kiwix-Dateien haben
  **keinen** Titelindex im Header mehr), sonst der Index aus dem Header.
  Der Index ist nach Bytes sortiert; Groß-/Kleinschreibung wird toleriert,
  indem einige Schreibweisen gesucht werden (wie eingegeben, erster Buchstabe
  groß, alles klein, jedes Wort groß, alles groß).

## Darstellung der Artikel und Sicherheit

Artikel erscheinen in einem Rahmen (`iframe` mit `sandbox` ohne
`allow-scripts`) unter `/inhalt/<archiv>/<pfad>`. Alles aus dem Archiv bekommt
diese Content-Security-Policy (`CSP_CONTENT` in `server.rs`):

```
default-src 'none'; img-src 'self' data:; media-src 'self';
style-src 'self' 'unsafe-inline'; font-src 'self' data:; script-src 'none';
connect-src 'none'; frame-src 'self'; form-action 'none'; base-uri 'self';
frame-ancestors 'self'
```

**Angleichung an das Design (seit Funkloch Wiki 0.3.2):** In HTML-Seiten aus
dem Archiv hängt der Server vor `</head>` (ohne `</head>` vor `<body`, sonst am
Ende) genau ein Element ein:
`<link rel="stylesheet" href="<base-path>/_/artikel.css" data-funkloch="angleichung">`.
Das Stylesheet (`assets/artikel.css`, Farben aus `design/theme.toml`) setzt nur
Seitengrund, Textfarbe, Linkfarbe und Schriftfamilie (Barlow, Überschriften
Barlow Condensed, Code JetBrains Mono); bei Wikimedia-Archiven zusätzlich deren
Codex-Farbvariablen, damit Infoboxen, Tabellen und Linien mitgehen. Keine
Layout-Eigenschaften (ein Test prüft das). Dunkel nur, wenn das Archiv selbst
ein dunkles Schema hat (Wikimedia: Klasse `skin-theme-clientpref-os`, sonst
`<meta name="color-scheme" content="… dark">`) – Archive ohne dunkles Schema
färben Kästen oft fest hell und bleiben deshalb hell.

Die CSP musste dafür **nicht** geändert werden: Stylesheet und Schriften kommen
vom eigenen Server (`style-src 'self'`, `font-src 'self'`), Skripte bleiben aus.
Weitere Inhalte schreibt der Server nicht in Archivseiten. Größere Seiten als
32 MB werden unverändert ausgeliefert. Jede Fassung hat ihr eigenes ETag.

**Abschalten:** Link „Original-Darstellung“ rechts in der Lizenzzeile unter dem
Artikel. Er führt über `/_/darstellung?original=1&zurueck=…`, setzt das Cookie
`funkloch_wiki_original=1` (Pfad = `--base-path`, ein Jahr, `SameSite=Strict`,
`HttpOnly`) und kehrt zum Artikel zurück; „Funkloch-Darstellung“ löscht es
wieder. `zurueck` muss mit `<base-path>/lesen/` beginnen, sonst geht es zur
Startseite (keine offene Weiterleitung). Funktioniert auch ohne Skript.

## Nicht enthalten

- ~~Volltextsuche~~ – seit Funkloch Wiki 0.3.0 vorhanden: Xapian liest den
  Index direkt in der ZIM-Datei, der ZIM-Leser hier bleibt (kein libzim).
  Siehe `docs/volltext.md` (dadurch steht das Programm unter GPL-3.0-or-later).
- Prüfung der MD5-Prüfsumme der ganzen Datei (bei vielen GB zu teuer; der
  Launcher prüft beim Herunterladen schon SHA-256).
- Geteilte Archive (`.zimaa`, `.zimab`, …).

## Prüfung

- Automatisch (`cargo test`): zur Testlaufzeit erzeugte Mini-Archive in allen
  Varianten (alt/neu, unkomprimiert/zstd/xz, normal/extended, Titelindex v1
  und Header), Weiterleitungen, Suche mit Umlauten und Groß/Klein, verkürzte
  und veränderte Dateien (keine Panik). Deckt nur das eigene Schreibformat ab.
- Von Hand: `wikipedia_de_top_mini_2026-10.zim` (alle 206.662 Einträge gelesen)
  und die Dateien der openZIM-Testsammlung
  (github.com/openzim/zim-testing-suite, u. a. ein v5-Archiv mit xz-Clustern
  und 23 absichtlich beschädigte Dateien je Variante). Werkzeug:
  `cargo run --release -p funkloch-wiki --example zimprobe -- <datei.zim> [suche] [pfad]`.

## ZIM schreiben (`crates/funkloch-zim`)

Für eigene Inhaltspakete (zuerst das Notfall-Paket, siehe `docs/notfall.md`)
gibt es einen kleinen ZIM-**Schreiber** als eigenes Bibliotheks-Crate
`crates/funkloch-zim` (rund 800 Zeilen mit Tests, nur `ruzstd` als Abhängigkeit).
Er wird von `funkloch-pack zim` benutzt und **nicht ausgeliefert**; das Modul
Funkloch Wiki hängt nicht davon ab (sein Programm bleibt unverändert).

Warum ein eigenes Crate statt der Testhilfe `crates/funkloch-wiki/tests/common/`?
Die Testhilfe erzeugt absichtlich auch alte und ungewöhnliche Varianten (v5,
xz, 64-Bit-Cluster, ohne Titelindex), um den Leser zu prüfen; sie bleibt dafür
bestehen. Der Schreiber schreibt nur das aktuelle Format, dafür vollständig:

- Header v6.1, Namensräume `C` (Inhalte), `M` (Metadaten, `M/Counter` wird
  ergänzt), `W/mainPage`, `X/listing/titleOrdered/v0` (alle Einträge; darauf
  zeigt wie bei libzim auch der Titelzeiger im Header) und `…/v1` (Artikel und
  ihre Weiterleitungen – darin sucht Funkloch Wiki)
- Text in zstd-Clustern (höchstens 1 MiB je Cluster), Bilder und Indizes
  unkomprimiert
- MD5-Prüfsumme am Dateiende (eigene MD5-Umsetzung nach RFC 1321 mit den
  Testvektoren – MD5 dient hier nur gegen Übertragungsfehler; die Echtheit
  sichert SHA-256 im signierten Katalog)
- reproduzierbar: feste Reihenfolge, UUID aus dem Inhalt, keine Uhrzeit
- prüft Doppelte, Weiterleitungen ins Leere oder auf Weiterleitungen, Hauptseite

Nicht enthalten: Volltextindex (Xapian), alte Namensräume, Archive größer als
der Arbeitsspeicher.

Prüfung: `cargo test -p funkloch-zim` schreibt Archive und liest sie mit dem
Leser von Funkloch Wiki (Inhalte, Weiterleitungen, Metadaten, Titelsuche, MD5).
Gegenprobe mit der Referenzimplementierung (Dezember 2026): `zimcheck` gibt es
nicht über Homebrew; stattdessen wurde gegen **libzim 9.8.2** (`brew install
libzim`, nur als Prüfwerkzeug, nichts davon eingebunden) ein kleines
C++-Programm gebaut, das `Archive::check()` (MD5) und alle
`checkIntegrity`-Prüfungen (Prüfsumme, Verzeichniszeiger und -reihenfolge,
Titelindex, Cluster-Zeiger und -Offsets, MIME-Typen) aufruft, alle Einträge
liest und `SuggestionSearcher` befragt: alles in Ordnung. Die
Inhaltsprüfungen von `zimcheck` (Links, Metadaten-Regeln) deckt der Test
`tools/funkloch-pack/tests/notfall.rs` für das Notfall-Paket selbst ab.

