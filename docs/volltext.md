# Volltextsuche in Funkloch Wiki – Machbarkeit, Bauweise, Lizenz

Stand: 2026-12-01 (Funkloch Wiki 0.3.0). Entscheidung des Inhabers vom
2026-12-01: Für die Volltextsuche darf GPL-Code verwendet werden; das
Wiki-Modul darf dadurch unter GPL stehen, Launcher, Kern und alle anderen
Module bleiben MIT OR Apache-2.0. Ergänzt `docs/zim.md` (eigener ZIM-Leser).

## 1. Befund: der Index in den Kiwix-Archiven

Kiwix-Archive (libzim) enthalten zwei Xapian-Datenbanken im Namensraum `X`:

| Eintrag | Inhalt |
|---|---|
| `X/fulltext/xapian` | Volltextindex (Titel + Artikeltext) – wird benutzt |
| `X/title/xapian` | Titelindex (Präfixsuche) – nicht benutzt, die Titelsuche bleibt die eigene |

Ältere Archive (vor Namensraum-Schema 6.1) hatten `Z/fulltextIndex/xapian`;
der Leser sucht beide. Beide Datenbanken liegen als **Glass-Datenbank in einer
einzigen Datei** in einem **unkomprimierten Cluster**. Xapian öffnet so eine
Datenbank über einen Dateideskriptor ab der aktuellen Dateiposition
(`Xapian::Database(int fd)`), genau so macht es libzim. Nichts wird umkopiert.

Geprüft per HTTP-Range an allen ZIM-Paketen aus `catalog/catalog.base.json`
(Werkzeug im Arbeitsordner, nicht im Repo):

| Paket | Volltextindex | Lage in der Datei | Größe |
|---|---|---|---|
| wikipedia_de_top_mini_2026-10 (136 MB) | ja, unkomprimiert | 94 MB | 25 MB |
| wikipedia_de_top_nopic_2026-10 (1,28 GB) | ja, unkomprimiert | 984 MB | 214 MB |
| wikipedia_de_all_nopic_2026-10 (18,6 GB) | ja, unkomprimiert | **14,0 GiB** | 3,0 GB |
| wikipedia_de_medicine_nopic_2026-10 | ja, unkomprimiert | 118 MB | 38 MB |
| wikivoyage_de_all_nopic_2026-10 | ja, unkomprimiert | 159 MB | 47 MB |
| wiktionary_de_all_nopic_2026-10a | ja, unkomprimiert | 1,06 GiB | 381 MB |
| wikibooks_de_all_nopic_2026-10 | ja, unkomprimiert | 2,54 GiB | 87 MB |

Alle Pakete haben einen Index. Bei „alle Artikel“ liegt er hinter 4 GiB –
64-Bit-Dateipositionen sind Pflicht (auch unter Windows, siehe unten).

Metadaten des Index (an `top_mini` und `top_nopic` ausgelesen):
`kind=fulltext`, `data=fullPath`, `language=deu`, `stopwords=` (leer),
`valuesmap=title:0;wordcount:1;geo.position:2`, keine Positionsdaten
(also keine Phrasensuche), keine Termlisten. Dokumentdaten = Pfad mit
Namensraum (`C/Photosynthese`), Wert 0 = Titel. Die Begriffe im Index sind
**klein, ohne Akzente und auf den Wortstamm gebracht** (`fotosynthes`,
`franzos`, `fuss`): libzim (`xapianWorker.cpp`) indexiert mit
`TermGenerator`, `FLAG_CJK_NGRAM`, `STEM_ALL`, Stemmer aus der Sprache
(ICU bildet `deu` auf `de` ab → Snowball „german“) und vorher
`removeAccents` = ICU „Lower; NFD; [:M:] remove; NFC“. Für die übrigen
Pakete ist die Sprache laut `M/Language` ebenfalls `deu`; ihr Index wurde
nicht einzeln ausgelesen (gleicher Ersteller mwoffliner/libzim).

Snippets stehen nicht im Index; libzim erzeugt sie zur Laufzeit aus dem
Artikeltext (`MSet::snippet`). Funkloch Wiki macht das selbst in Rust
(`src/snippet.rs`).

## 2. Gewählter Weg: nur xapian-core, eigener ZIM-Leser bleibt

- **Kein libzim, kein ICU.** Nur xapian-core 1.4.32 (GPL-2.0-or-later). Das
  reicht: Öffnen per fd+Offset, Abfrage, Stemming (Snowball steckt in Xapian),
  BM25-Ranking, Dokumentdaten → ZIM-Eintrag über den eigenen Leser.
- **Akzente entfernen** wie libzim, aber mit `icu_normalizer`/`icu_properties`
  (reines Rust, ohnehin im Abhängigkeitsbaum über `url`).
- **Xapian 1.4, nicht 2.x**: Kiwix indexiert mit 1.4 (kiwix-build pinnt
  1.4.x); die Stemmer von 2.x (neueres Snowball) könnten andere Stämme bilden
  als im Index stehen. 2.1 liest die Indizes zwar auch (geprüft), aber
  gleiche Stemmer sind wichtiger.
- **Abfrage** (`crates/funkloch-xapian/src/glue.cc`): Eingabe in Rust klein
  und ohne Akzente, dann in C++ mit genau dem `TermGenerator` wie beim
  Indexieren zerlegen (gleiche Wortgrenzen, gleiche Stämme, Stoppwörter aus den
  Metadaten). Daraus eine `OP_AND`-Abfrage; ohne Treffer und mit mehreren
  Wörtern `OP_OR` („möglichst viele“, Hinweis in der Oberfläche). Kein
  `QueryParser` → Sonderzeichen sind nie Syntax. Ohne Treffer und mit „ae/oe/ue“
  in der Eingabe ein zweiter Versuch mit „a/o/u“. Zeitlimit
  `Enquire::set_time_limit` (0,8 s je Archiv).
- **Treffer → Eintrag**: Dokumentdaten `C/Pfad` → Namensraum und Pfad; ältere
  Indizes ohne Namensraum → Artikel-Namensraum. Weiterleitungen aufgelöst.
- **Fehler**: Jede C++-Ausnahme wird in `glue.cc` gefangen und als Text
  zurückgegeben. Archiv ohne Index, komprimierter, beschädigter oder
  abgeschnittener Index → Zustand `NoIndex`/`Broken`, Titelsuche wie bisher,
  Hinweis auf der Trefferseite und „Suchindex nicht lesbar“ auf der
  Startseite. Die Archivdatei wird für Xapian eigens geöffnet (Xapian setzt die
  Dateiposition); je Archiv ein Index hinter einem Mutex.

## 3. Bauen auf allen Plattformen

`crates/funkloch-xapian` (eigenes Crate, GPL-2.0-or-later) enthält die
unveränderten Quellen `vendor/xapian-core-1.4.32.tar.xz` (3,2 MB, SHA-256
`c4fd64e8…aece`, identisch mit Debians `orig`-Archiv) und baut sie in
`build.rs`:

| Ziel | Bauweise | C++-Laufzeit | Stand |
|---|---|---|---|
| macOS arm64 + x86_64 (universal) | `configure`/`make` von Xapian in `OUT_DIR`, Compiler und Flags vom `cc`-Crate (Architektur, `-mmacosx-version-min`), x86_64 als Cross-Build (`--host`) | libc++ dynamisch (Teil von macOS seit 10.7) | **lokal gebaut, getestet, gepackt, signiert**; Mindestversion 10.13 (x86_64) bzw. 11.0 (arm64) wie bisher; der Release-Workflow setzt `MACOSX_DEPLOYMENT_TARGET=10.13` für alle Programme |
| Linux x86_64 (ubuntu-22.04), aarch64 (ubuntu-24.04-arm) | wie macOS; ohne libuuid (`ac_cv_header_uuid_*=no` → `/proc`) | **libstdc++ statisch** (`libstdc++.a` des Systemcompilers), libgcc_s wie bisher über Rust | **nur vorbereitet** (CI); Release prüft, dass `funkloch-wiki` nicht an `libstdc++.so` hängt, und zeigt das höchste GLIBC-Symbol |
| Windows x86_64 MSVC | Xapian vorab mit **MSVC über `configure` in MSYS2** – der Weg, den Xapian in `INSTALL` („MSVC“) selbst dokumentiert – `packaging/xapian/windows-bauen.sh`, `-MT`; dann `FUNKLOCH_XAPIAN_DIR` | **statisch** (`-MT` bzw. `+crt-static`) – keine MSVCP140.dll/VCRUNTIME140.dll | **nur vorbereitet** (CI); Release prüft die DLL-Abhängigkeiten |

zlib kommt auf allen Plattformen statisch aus `libz-sys` (Feature `static`).
Unter Windows wird nur für `configure` zusätzlich zlib 1.3.1 (gepinnte
Prüfsumme) gebaut. Kiwix selbst baut Xapian unter Windows mit Meson
(openzim/xapian-meson); das wäre der Ausweichweg, falls `configure` mit MSVC in
der CI scheitert.

**Sicherung gegen stilles Weglassen** („Abbruchkriterium“): Lässt sich Xapian
nicht bauen, baut `funkloch-xapian` ohne Xapian (`cfg(funkloch_xapian_fehlt)`);
Funkloch Wiki läuft dann mit Titelsuche, die Lizenzseite sagt
„ohne Xapian, MIT OR Apache-2.0“. In CI und Release ist
`FUNKLOCH_XAPIAN_PFLICHT=1` gesetzt – dort ist das ein Buildfehler mit
verständlicher Meldung. Volltext ist damit eine Fähigkeit je Plattform; im
Release fehlt sie nie heimlich. `cargo build -p funkloch-wiki
--no-default-features` baut ganz ohne Xapian und ohne GPL-Anteil.

Weitere Bedingungen: Windows braucht `RUSTFLAGS="-C target-feature=+crt-static"`
(sonst bricht `build.rs` mit Erklärung ab; im Release nur für das Wiki, eigener
Zielordner). Bauzeit lokal (M-Serie, 12 Kerne): Xapian `configure` + `make`
ca. 25 s je Architektur, danach zwischengespeichert in `OUT_DIR`.

**Größe** (macOS, release, gestrippt):

| | vorher (0.2.0) | jetzt (0.3.0) |
|---|---|---|
| arm64 | 0,97 MB | 1,76 MB |
| x86_64 | 1,01 MB | 1,84 MB |
| universal | ca. 2,0 MB | 3,62 MB |
| Modularchiv macOS (tar.gz) | – | 1,72 MB |

## 4. Messwerte (macOS, M-Serie, Dateien im Dateicache)

`cargo run --release -p funkloch-wiki --example volltextprobe -- <zim> <suchen…>`

| | top_mini (136 MB, 50.002 Dok.) | top_nopic (1,28 GB, 91.037 Dok.) |
|---|---|---|
| Index öffnen | 0,9 ms | 0,7–0,9 ms |
| erste Abfrage | 0,7–3,8 ms | 1,2–5,1 ms |
| wiederholte Abfrage | 0,06–0,4 ms | 0,1–0,9 ms |
| 20 Auszüge erzeugen | 10–72 ms | 80–115 ms |
| Speicher (max. RSS, Prozess) | 66 MB | 66 MB |

Der Speicher ist fast ganz der vorhandene Cluster-Zwischenspeicher des
ZIM-Lesers (≤ 64 MB); Xapian selbst braucht wenige MB. Kalte Daten (erster
Zugriff nach dem Einschalten, langsamer Stick) wurden nicht gemessen; dort
kosten vor allem die Auszüge (Artikel entpacken). Begrenzungen: Auszüge nur bis
1,5 s je Anfrage (danach Treffer ohne Auszug), höchstens 384 KB HTML und
60.000 Zeichen Text je Artikel, Blättern bis Seite 25.

Ranking: BM25 wie bei Kiwix. „Hauptstadt von Frankreich“ bringt zuerst kurze
Artikel französischer Regionalhauptstädte, nicht „Paris“ (der lange Artikel
wiegt weniger). Titel-Treffer stehen deshalb getrennt darüber.

## 5. Schnittstellen und Oberfläche

- `/suche?q=` – „Artikel mit diesem Titel“ (bis 8, Link „Alle Titel …“ →
  `nur=titel`), darunter „Im Text gefunden“ mit Auszug, Herkunft bei mehreren
  Archiven (gleiche Titel werden mit dem Dateinamen unterschieden),
  `seite=` blättert. Titel-Treffer mehrerer Archive: erst genau passende, dann
  **abwechselnd je Archiv, kleine Archive zuerst** – sonst gingen z. B. die
  38 Seiten des Notfall-Pakets zwischen Wikipedia-Titeln unter („Verbr“,
  „Strom“, „Herz“: Notfall-Seiten unter den ersten Vorschlägen; geprüft mit
  `notfall-de-2026-12.zim` neben `wikipedia_de_top_nopic`). Genauer Titel → wie bisher direkt zum Artikel (mit
  `liste=1` nicht). Ohne JavaScript nutzbar.
- `/api/search?q=&limit=` – `[{"title","snippet","url","art"}]` (Suchformat 1,
  `docs/suche.md`; `art` ist immer `artikel`, `/health` meldet `"suche": 1`): genau passende
  Titel, dann Titel aus Archiven **ohne** Suchindex (z. B. Notfall-Paket, eigener
  ZIM-Schreiber), dann Volltext (Snippet = Klartext-Auszug), dann übrige Titel,
  ohne Doppelte. `nur=titel` = nur Titel (Vorschläge beim Tippen, `wiki.js`).
  Funkloch KI (ab 0.1.2) nimmt zuerst Artikel mit genau passendem Titel und
  ergänzt mit einer Volltextsuche aus den Wörtern der Frage (höchstens 2 Artikel,
  Fundstelle ≤ 400 Zeichen vor dem Auszug, Auszug insgesamt ≤ 1500 Zeichen;
  siehe docs/ki.md).
- `/lizenz` – Lizenz und Quellcode, `/_/LICENSE-GPL.txt` – GPL-Text.

## 6. Lizenz

**Ausgeliefertes Programm `funkloch-wiki`: GPL-3.0-or-later.** Begründung:

1. Xapian ist GPL-2.0-or-later und wird statisch eingebunden → das Programm
   ist ein abgeleitetes Werk und muss als Ganzes unter einer GPL-Version
   weitergegeben werden, die Xapian erlaubt (2 oder später).
2. Im Programm stecken Rust-Bibliotheken, die **nur** unter Apache-2.0 stehen:
   `ring` (Apache-2.0 AND ISC, über funkloch-core → ureq → rustls), laut
   `cargo about`. Apache-2.0 ist mit GPLv2 unvereinbar, mit GPLv3 vereinbar.
3. Also GPLv3; „or later“, weil Xapian es zulässt und alle übrigen Teile
   (MIT, BSD, ISC, Zlib, Unicode, MPL-2.0, CDLA-Permissive) damit vereinbar sind.

Umsetzung: `license = "GPL-3.0-or-later"` in `crates/funkloch-wiki/Cargo.toml`,
`GPL-2.0-or-later` in `crates/funkloch-xapian`. Der **eigene Quellcode** des
Wiki-Crates steht zusätzlich unter MIT OR Apache-2.0 (Hinweis im Crate und im
README) und lässt sich ohne Xapian weiterverwenden. `deny.toml` und
`packaging/licenses/about.toml` erlauben GPL **nur** für diese zwei Crates.

Im Modularchiv (`funkloch-wiki-<plattform>.tar.gz/.zip`):
`module.toml`, `funkloch-wiki`, `LICENSE-MIT`, `LICENSE-APACHE`,
`LICENSE-GPL` (GPLv3, unverändert von gnu.org), `QUELLCODE.txt`,
`THIRD-PARTY-LICENSES.txt` (cargo-about inkl. GPL-2.0-Text für Xapian, dazu
`crates/funkloch-xapian/THIRD-PARTY.txt`: Xapian-Urheber, Snowball BSD-3,
MIT-Teile von Xapian, Boost-Datei, Unicode-Daten, zlib).

**Quellcode (GPLv3 §6):** Bei Download über GitHub-Releases genügt §6(d):
Zugang zum vollständigen Quellcode „am selben Ort“ ohne Mehrkosten, mit klarem
Hinweis neben dem Programm. Das leisten das öffentliche Repository mit dem
Release-Tag (GitHub bietet die Quellarchive des Tags auf derselben
Release-Seite an) und `QUELLCODE.txt` im Archiv (Repository, Commit, Tag,
Archivadresse). Für die Weitergabe auf Datenträgern enthält dieselbe Datei
zusätzlich ein schriftliches Angebot (§6(b)) – siehe „USB-Stick“. Die Xapian-Quellen
liegen unverändert im Repository; die Rust-Bibliotheken sind über `Cargo.lock`
(Version + Prüfsumme) auf crates.io festgelegt. Wer ganz sicher gehen will,
hängt zusätzlich ein `cargo vendor`-Quellarchiv an das Release.

**Abgrenzung:** Der Launcher startet Funkloch Wiki als eigenständiges Programm
und spricht nur über HTTP und Befehlszeile mit ihm (FUNKLOCH.md §6); Funkloch
KI und Funkloch Freigabe sprechen ebenfalls nur HTTP. Das ist nach üblicher
Lesart der GPL („mere aggregation“, getrennte Programme, die über Pipes,
Sockets und Befehlszeilen kommunizieren – GPL-FAQ) keine Verbindung zu einem
gemeinsamen Werk; Launcher, Kern und die anderen Module bleiben unter
MIT OR Apache-2.0. Kein anderes Crate darf `funkloch-wiki` oder
`funkloch-xapian` als Bibliothek einbinden: `deny.toml` verbietet
`funkloch-xapian` außer unter `funkloch-wiki` (`[bans] deny … wrappers`);
dass niemand `funkloch-wiki` selbst einbindet, prüft cargo-deny nicht – bei
neuen Abhängigkeiten darauf achten. Keine Rechtsberatung.

**USB-Stick (Entscheidung):** Der Launcher schreibt die Modularchive
unverändert (per SHA-256 geprüft) auf den Stick (`crates/funkloch-core/src/stick.rs`);
alles, was im Archiv liegt, ist also auch auf dem Stick. Ein Stick ist eine
Weitergabe auf einem Datenträger, für die §6(d) (Download-Server) allein nicht
reicht. Gewählt ist die einfachste saubere Variante, die nur das Modularchiv
betrifft: `QUELLCODE.txt` enthält ein **schriftliches Angebot nach §6(b)(2)** –
mindestens drei Jahre ab Ausgabedatum (und solange das Programm angeboten wird)
erhält jede Person, die das Programm besitzt, den vollständigen Quellcode des
genannten Commits kostenlos zum Herunterladen. Damit gilt:
- Wir (Release über GitHub): §6(d) und zusätzlich §6(b).
- Wer das Archiv gelegentlich und nicht gewerblich weitergibt (der übliche Fall:
  Stick für Nachbarn, Verein), gibt das Angebot automatisch mit und erfüllt
  §6(c).
- Wer gewerblich weitergibt (z. B. Sticks verkauft), muss selbst §6(a) oder (b)
  erfüllen (Quellcode beilegen oder eigenes Angebot) – so steht es auch in
  `QUELLCODE.txt`.

Den ganzen Quellcode ins Modularchiv zu legen (§6(a)) wäre die Alternative,
aber dazu gehörten neben den Xapian-Quellen (3,2 MB) auch alle Rust-Bibliotheken
(`cargo vendor`, mehrere hundert MB für den Workspace) – für jeden Download, auch
ohne Stick. Der Launcher muss nichts tun. Pflicht für uns: Repository und Tags
mindestens drei Jahre nach dem letzten Release mit Xapian öffentlich lassen
(keine Tags löschen, Repository nicht privat schalten). Keine Rechtsberatung.

## 7. Versionen

`crates/funkloch-xapian` geht ins Programm Funkloch Wiki ein. Damit eine
Änderung dort nicht ohne neue Wiki-Version ausgeliefert wird, steht in
`crates/funkloch-wiki/Cargo.toml` unter `[package.metadata.funkloch]`
`weitere_ordner = ["crates/funkloch-xapian"]`; `scripts/versionen-pruefen.sh`
zählt diese Ordner (über `packaging/modul-info.py <crate> weitere_ordner`) zum
Modul, wie schon den Ordner eines eigenen Paketierskripts.
