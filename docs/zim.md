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
