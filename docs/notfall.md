# Notfall-Paket für Funkloch Wiki

Selbst geschriebene Kurzanleitungen (Erste Hilfe, Vorsorge und Lagen,
Checklisten) als ZIM-Archiv für Funkloch Wiki und als Druck-PDF.

**Status: Entwurf, fachlich noch nicht geprüft.** Das steht oben auf jeder
Seite (Hinweiskasten) und auf jeder gedruckten Seite (Kopfzeile). Der Kasten
kommt aus `hinweis` in `paket.toml` und wird vom Werkzeug eingesetzt – er kann
in einer einzelnen Seite nicht vergessen werden. Erst nach der fachlichen
Prüfung ändern.

## Dateien

| Pfad | Inhalt |
|---|---|
| `inhalte/notfall/*.md` | die Seiten (eine Datei je Thema), einzige Textquelle |
| `inhalte/notfall/paket.toml` | Metadaten, Reihenfolge, Titel für die Suche, Weiterleitungen |
| `inhalte/notfall/stil.css` | Stylesheet (Bildschirm hell/dunkel, Druck) |
| `inhalte/notfall/LIZENZ.md` | CC BY 4.0 und Namensnennung |
| `tools/funkloch-pack/src/inhaltspaket.rs` | `funkloch-pack zim` |
| `crates/funkloch-zim/` | ZIM-Schreiber (siehe `docs/zim.md`) |
| `scripts/notfall-bauen.sh` | baut ZIM und PDF nach `inhalte-ausgabe/` |

`inhalte-ausgabe/` ist Ausgabe und gehört nicht ins Repository (in
`.gitignore` eintragen).

## Bauen

```sh
sh scripts/notfall-bauen.sh          # ZIM + PDF
sh scripts/notfall-bauen.sh -n       # nur ZIM
```

Ergebnis: `inhalte-ausgabe/notfall-de-JJJJ-MM.zim` und `…pdf`
(`JJJJ-MM` aus `datum` in `paket.toml`). Das Skript baut das ZIM zweimal und
vergleicht die Bytes (gleiche Eingabe → gleiche Datei), und es gibt Größe und
SHA-256 im Katalogformat aus. Es lädt nichts hoch.

Direkt: `cargo run -p funkloch-pack -- zim --quelle inhalte/notfall --aus
inhalte-ausgabe/notfall-de-2026-12.zim [--druck datei.html]`.

## Neue Fassung

1. Texte ändern, in `paket.toml` `datum` setzen (das ist der Stand im
   Hinweiskasten, in `M/Date`, im Dateinamen und in der Katalogversion).
   Die Zeile „Stand: …“ am Ende jeder Markdown-Datei mit anpassen.
2. Neue Seite: Datei anlegen **und** in `paket.toml` eintragen – das Werkzeug
   bricht ab, wenn eine `.md`-Datei im Ordner fehlt oder zu viel ist.
3. `sh scripts/notfall-bauen.sh`, Datei hochladen, Katalogeintrag (Version,
   URL, SHA-256, Größe) anpassen.

## Regeln für die Texte

- Markdown wie in Funkloch Notizen (dieselbe Darstellung): Überschriften,
  Absätze, Listen (auch verschachtelt, Einrückung 3 Leerzeichen),
  `- [ ]` (wird zum druckbaren Kästchen), `**fett**`, `*kursiv*`.
- Erste Zeile `# Überschrift`. `## Sofort tun`, `## Nicht tun`, `## Erkennen`
  und `## Hintergrund` (auch mit Zusatz, z. B. „Sofort tun – Sturm“ oder als
  `###`) bekommen eine eigene Gestaltung: „Sofort tun“ grüner Rahmen mit ➜,
  „Nicht tun“ gestrichelter Rahmen mit ✕ vor jedem Punkt – auch ohne Farbe
  unterscheidbar.
- Links nur auf andere Seiten des Pakets: `[Text](datei.md)`. Links nach
  außen und auf unbekannte Seiten sind ein Fehler (im Wiki gilt eine strenge
  CSP, und das Paket soll ohne Netz vollständig sein). Rohes HTML wird als Text
  gezeigt.
- Was nach der letzten Trennlinie `---` steht (der Hinweis „ersetzt keinen
  Erste-Hilfe-Kurs …“), kommt in den Fuß der Seite.
- Keine Tabellen (kann die Darstellung nicht).

## Wie es im Wiki aussieht

- Archiv-Kennung `funkloch_de_notfall` (`M/Name`), Hauptseite `index`.
- Jede Seite: Hinweiskasten (Entwurf, kein Ersatz für Kurs/Arzt, 112, Stand),
  Link „← Übersicht“, Inhalt, Fuß mit Lizenz CC BY 4.0, „Funkloch /
  Chaosinstitut“ und Link zur Quellenseite.
- Das Stylesheet liegt als eigene Datei `_res_/notfall.css` im Archiv; das
  erlaubt die CSP des Wikis für Archivinhalte (`style-src 'self'
  'unsafe-inline'`, `script-src 'none'`). Kein JavaScript, keine Schriften
  oder Bilder von außen. Relative Links funktionieren im Rahmen und mit
  `--base-path`.
- Ab Funkloch Wiki 0.3.2 legt das Wiki ein eigenes Stylesheet darüber
  (Grund, Text, Links, Schriften im Design „Topografie“; siehe `docs/zim.md`).
  Weil die Seiten ein dunkles Schema anmelden
  (`<meta name="color-scheme" content="light dark">`),
  wird die Seite im dunklen Modus petrolfarben; die farbigen Kästen
  („Sofort tun“, „Nicht tun“, Entwurf) behalten ihre eigenen Farben.
- Lizenzzeile unter dem Artikel: kommt aus `M/License` und `M/Creator`
  („Quelle: Funkloch / Chaosinstitut · Lizenz: CC BY 4.0“).
- Titelsuche: Präfixsuche über die Titel aus `paket.toml` plus
  Weiterleitungen (z. B. „Herzdruckmassage“, „Reanimation“ → Wiederbelebung,
  „Blackout“ → Stromausfall, „Seitenlage“). Mit Wikipedia zusammen geladen
  sortiert das Wiki die Treffer beider Archive alphabetisch; die Vorschlagsliste
  (20 Einträge) zeigt bei kurzen Anfängen wie „Verbr“ dann zuerst
  Wikipedia-Titel, die Trefferliste nach Enter (50) enthält die Notfall-Seiten.
- Symbol (`M/Illustration_48x48@1`): aus `packaging/icon/funkloch-64.rgba`
  verkleinert, vom Werkzeug als PNG erzeugt.

## Druck-PDF

`--druck` schreibt alle Seiten in eine HTML-Datei; das Skript druckt sie mit
Chrome/Chromium headless (`--print-to-pdf --no-pdf-header-footer`):
Titelblatt mit Übersicht als Inhaltsverzeichnis (Seitenzahlen in einem
zweiten Durchgang über `pdftotext`, falls vorhanden), jede Seite beginnt auf
einem neuen Blatt („Teil i von n“), Kopfzeile mit dem Entwurfshinweis,
Fußzeile mit Stand, Lizenz und „Seite x von y“ (CSS-Seitenränder, Chrome ab
Version 131). Schwarz auf weiß, Schrittlisten werden nicht zerteilt, wenn sie
auf eine Seite passen. Das PDF ist nicht bytegleich reproduzierbar (Chrome
schreibt ein Erstellungsdatum hinein).

## Erweiterung vom Dezember 2026 (veröffentlicht als 2026-12b)

**Stand 02.12.2026:** Die Erweiterung ist veröffentlicht: `datum` = 2026-12-02, Datei `notfall-de-2026-12b.zim` (der Bau heißt `notfall-de-2026-12.zim` und wurde umbenannt, weil unter diesem Namen die erste Fassung für ältere Kataloge liegen bleibt), Katalogversion `2026-12b`. Bei der nächsten Fassung im selben Monat entsprechend `c` anhängen. Der folgende Text beschreibt den Weg dorthin.

Im Repository liegen neun neue Seiten, die **noch nicht veröffentlicht** sind:
„Weitere Lagen“ (`lage-brand-im-haus.md`, `lage-gefahrstoffe.md`,
`lage-strahlung.md`, `lage-krankheitswelle.md`) und „Draußen zurechtkommen“
(`draussen-wasser.md`, `draussen-waerme-unterschlupf.md`, `draussen-feuer.md`,
`draussen-orientierung.md`, `draussen-knoten.md`). Sie sind in `paket.toml`,
in der Übersicht und in `quellen.md` eingetragen. Am 02.12.2026 wurden ihre
Aussagen gegen amtliche und fachliche Quellen abgeglichen (BBK, BfS,
vfdb/DFV, infektionsschutz.de, RKI, CDC, DAV, Landeswaldgesetze u. a.);
Unbelegtes ist gestrichen oder entschärft, die Funde stehen je Seite in
`quellen.md`. Ausnahme „Drei einfache Knoten“: Die Schrittfolgen sind nur
gegen zwei Beschreibungen geprüft, nicht praktisch nachgebunden – die Seite
trägt dazu einen eigenen Satz im Fuß und bleibt Entwurf. Themen, die
es schon gab (Stromausfall, Hochwasser, Sturm, Hitze, Wärme ohne Heizung,
Warnwege), wurden nicht doppelt angelegt.

Katalog (`catalog/catalog.base.json`, Paket `notfall-de`, Version `2026-12`)
und die Dateien auf der Webseite sind **unverändert**: Dort liegt weiter die
Fassung ohne diese Seiten.

**Achtung Dateiname:** `datum` in `paket.toml` steht noch auf `2026-12-01`.
Ein Bau heißt deshalb genauso wie die veröffentlichte Datei
(`notfall-de-2026-12.zim`), hat aber anderen Inhalt. Diese lokale Datei
nicht hochladen.

Für eine Veröffentlichung nötig:

1. Fachliche Prüfung der neuen Seiten durch den Inhaber (Prüfliste aus dem
   Bericht zur Erweiterung). Der Abgleich gegen Quellen ist erledigt
   (`quellen.md`); offen ist noch, die Knoten einmal praktisch nach dem Text
   zu binden.
2. `datum` in `paket.toml` auf den neuen Stand setzen (neuer Monat → neue
   Version und neuer Dateiname) und die Zeile „Stand: …“ am Ende **jeder**
   Seite anpassen.
3. `sh scripts/notfall-bauen.sh` – ZIM und PDF entstehen in
   `inhalte-ausgabe/`; Ausgabe mit Größe und SHA-256 notieren.
4. ZIM (und PDF) nach `site/inhalte/` bzw. auf den Server hochladen.
5. Katalogeintrag `notfall-de` anpassen: `version`, `url`, `sha256`, `size`;
   die Beschreibung kann die neuen Themen nennen.
6. CHANGELOG-Eintrag von „unveröffentlicht“ auf veröffentlicht umstellen.
