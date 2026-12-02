# Funkloch Übersetzer – Machbarkeit und Entwurf (Stand 2026-12-02)

Noch **kein Modul-Code**. Diese Seite hält fest, was geprüft wurde, was auf einem Mac
(Apple M3 Pro) tatsächlich lief, und wie das Modul „Funkloch Übersetzer“
(`funkloch-uebersetzer`) gebaut werden sollte. „Belegt“ heißt: selbst ausgeführt oder in der
Quelle nachgelesen (Fundstelle steht dabei); „nicht belegt“ ist ausdrücklich markiert.

## Ergebnis in einem Absatz

Empfohlen: **Bergamot (Marian) nativ aus `mozilla/translations/inference` selbst bauen**, als
kleines eigenes C++-Hilfsprogramm, das `funkloch-uebersetzer` (Rust) als **Kindprozess über
stdin/stdout** betreibt (kein Netz, nicht einmal Loopback). Modelle: die von Firefox
ausgelieferten Mozilla-Modelle (MPL-2.0), **ein Katalogpaket je Sprachpaar** (14–48 MB
gepackt). Es gibt **nur Paare mit Englisch**; alles andere geht über Englisch als
Zwischensprache (Bergamot kann das eingebaut: `pivot`). Auf dem Mac: Bau in 45 s,
Programm 7,2 MB, ~200 MB Arbeitsspeicher, rund **800–1000 Wörter/s auf einem Kern**.
WebAssembly im Browser ist der reizvolle **zweite Schritt** (Handy rechnet selbst), aber
nicht der erste.

## 1. Modelle

### Register

- **Was Firefox wirklich lädt:** Remote Settings, Sammlung `translations-models-v2`:
  `https://firefox.settings.services.mozilla.com/v1/buckets/main/collections/translations-models-v2/records`
  (Anhänge unter `https://firefox-settings-attachments.cdn.mozilla.net/<location>`, zstd-gepackt).
  Je Datei: `sourceLanguage`, `targetLanguage`, `fileType` (`model`, `lex`, `vocab` bzw.
  `srcvocab`/`trgvocab`), `version`, `architecture` (`tiny`, `base-memory`, `base`),
  `attachment.hash` (SHA-256 der .zst), `decompressedHash`/`decompressedSize`,
  `filter_expression` (z. B. nur Nightly, nur Android). Abruf am 2026-12-02: 404 Einträge.
  Die alte Sammlung `translations-models` (742 Einträge, Format v1) gibt es noch.
- **Trainings-Register:** `https://storage.googleapis.com/moz-fx-translations-data--303e-prod-translations-data/db/models.json`
  (UI: <https://mozilla.github.io/translations/model-registry/>), 118 Paare, mit
  `releaseStatus` (`Release`, `Release Desktop`, `Release Android`, `Nightly`, leer =
  nicht ausgeliefert) und Qualitätswerten (flores200: BLEU, chrF, COMET22, MetricX).
  Beispiel COMET22: de→en 0,881, en→de 0,867, en→fr 0,865.
- Die Stufen „prod/dev“ des alten Repos `mozilla/firefox-translations-models` (inzwischen
  archiviert) heißen jetzt **Release / Nightly** (`releaseStatus` bzw. ein
  `filter_expression` mit `env.channel == 'nightly'`, Versionen mit `a1`).
- **Lizenz (belegt):** `mozilla/translations`, README Zeile 5 (Commit `69c16b73`):
  „The model files are distributed under the MPL 2.0 license.“ Repo-Lizenz MPL-2.0;
  ebenso `mozilla/firefox-translations-models` (MPL-2.0, archiviert).

### Sprachen

**Keine direkten Paare ohne Englisch** – weder in v2 noch in v1 noch im Trainingsregister.
Deutsch: `de-en` und `en-de` (je `base-memory`, Version 3.0).

57 Sprachen in **beide** Richtungen (Release, Desktop), also untereinander und mit Deutsch
über Englisch erreichbar:
af, ar, az, be, bg, bn, bs, ca, cs, da, de, el, es, et, eu, fa, fi, fr, gl, gu, he, hi, hr,
hu, id, is, it, ja, ko, kn, lt, lv, ml, mr, ms, nb, nl, pl, pt, ro, ru, sk, sl, sq, sr, sv,
ta, te, th, tl, tr, ug, uk, ur, vi, zh-Hans, zh-Hant.
Nur Nightly und nur Richtung →en: `nn` (Nynorsk).

Größen je Paar (Datei-Summe Modell + Vokabular + Shortlist, gepackt/entpackt, MB):

| Architektur | Modell (int8) | Paar gepackt | Paar entpackt | Beispiele |
|---|---|---|---|---|
| `tiny` | 17,1 | 14–15 | 21–23 | da, el, sv, tr, hi, ro, … |
| `base-memory` | 31,6 | 23–26 | 35–38 | de, fr, es, it, nl, pl, uk-Hinrichtung, … |
| `base-memory` CJK (2 Vokabulare) | 43,8 | 35–36 | 49–55 | en→ja, en→zh, zh-Hant |
| `base` | 43–60 | 31–48 | 47–70 | ja→en, ko↔en, zh-Hans→en, en→ru (Desktop) |

Vokabular ~0,8 MB, Shortlist 2,6–5 MB. Alles zusammen (114 Paare, Desktop-Release):
**2,5 GB gepackt, 3,8 GB entpackt**. Deutsch beidseitig: 48 MB gepackt, 74 MB entpackt.
Liste mit Version/Architektur je Richtung: Werkzeug `analyse.py` im Prototyp-Ordner.

Qualität (eigene Stichprobe unten): de↔en gut; über Englisch verdoppeln sich Fehler
(Redewendungen gehen sicher verloren). `tiny` ist spürbar schwächer als `base-memory`
(nicht selbst gemessen, Mozilla-Kennzahlen im Register).

## 2. Engine-Wege

| Weg | Plattformen | Lizenz | Größe | Pflege | Urteil |
|---|---|---|---|---|---|
| (a) Bergamot nativ (`mozilla/translations/inference`) | alle vier, selbst bauen | MPL-2.0 (+ Marian MIT, ruy/intgemm/sentencepiece Apache/MIT) | 7,2 MB Programm | aktiv (letzter Commit 2026-11-19; Firefox nutzt es) | **empfohlen** |
| (b) translateLocally | Ubuntu x86_64 (.deb), macOS x86/arm (.dmg), Windows x86 – **kein Linux aarch64** | MIT | Qt-App (Qt 6, viele MB) | letzter Commit 2025-03-30 | nein: Qt, GUI-App, eigener Modellkatalog |
| (c) Marian direkt (`marian-decoder`) | wie (a), steckt dort als `marian-fork` drin | MIT | größer | Upstream `marian-nmt` ruhig (2025-07) | nein: (a) ist genau das plus Satztrennung, HTML, Pivot, Cache |
| (d) CTranslate2 + `ct2rs` | alle vier (Rust-Bindung baut C++ mit) | MIT | ? | sehr aktiv | **nicht für Mozilla-Modelle** (s. u.); nur mit OPUS-MT |
| (e) Bergamot als WASM im Browser | jeder Browser mit WASM-SIMD | MPL-2.0 | ~5 MB `.wasm` | aktiv (Firefox) | **später**, siehe unten |

Einzelheiten:

- **(a)** Bergamot ist aus `browsermt/bergamot-translator` (letzter Push 2024-05, faktisch
  eingefroren) nach `mozilla/translations/inference/` umgezogen, Marian liegt dort als
  `marian-fork/` (v1.9.56) im Baum. Es gibt ein CLI-Ziel `translator-cli`
  (`src/app/translator_cli.cpp`, 41 Zeilen: Text von stdin, Übersetzung nach stdout) –
  Vorlage für unser Hilfsprogramm. Rechenkerne: x86 **intgemm** (int8, AVX2/AVX512/SSSE3
  zur Laufzeit gewählt), ARM **ruy** (Google, Apache-2.0); Gleitkomma-GEMM: macOS
  **Accelerate**, Linux/Windows ARM ruy, x86 Linux/Windows **MKL oder OpenBLAS** nötig
  (`marian-fork/CMakeLists.txt` ab Zeile 630; MKL meiden, OpenBLAS ist BSD-3 – *nicht
  gebaut/geprüft*). Satztrennung `ssplit-cpp` braucht PCRE2 (macOS: System;
  sonst `-DSSPLIT_USE_INTERNAL_PCRE2=ON`). Mozilla baut nativ nur Linux x86 (Docker, gcc,
  `scripts/build.py`) – **macOS/Windows/ARM-nativ sind bei Mozilla ungetestet**; auf dem Mac
  brauchte es vier kleine Korrekturen (s. Abschnitt 3).
- **(d)** Der CTranslate2-Umwandler für Marian verlangt
  `transformer-decoder-autoreg == "self-attention"` (`python/ctranslate2/converters/marian.py`
  Zeile 47, Commit `88a1610c`). Die Mozilla-Schülermodelle haben einen **SSRU-RNN-Decoder**
  (`exported/metadata.json` von de-en: `"transformer-decoder-autoreg": "rnn"`,
  `"dec-cell": "ssru"`). Sie lassen sich also nicht umwandeln – auch nicht aus den
  öffentlich liegenden Gleitkomma-Dateien (`student-finetuned/final.model.npz.best-chrf.npz`,
  125 MB). CTranslate2 käme nur mit **OPUS-MT** (Helsinki-NLP, Apache-2.0, z. B.
  `opus-mt-de-fr`, 168 Modelle mit `de-` im Namen) in Frage: direkte de↔X-Paare, aber
  größer (~300 MB float, ~75 MB int8 – *Größen nicht gemessen*) und mit Python-Umwandlung
  beim Paketbau. Das wäre ein eigenes Projekt; nicht empfohlen.
- **(e)** Firefox lädt `bergamot-translator.wasm` v0.6.0 (4,96 MB, Remote-Settings-Sammlung
  `translations-wasm`, Quelle: Commit `1de4a085` in `mozilla/translations`). Belegt aus
  `inference/CMakeLists.txt`: gebaut mit `-msimd128` (**WASM-SIMD nötig**), ohne Threads
  (`USE_THREADS` aus bei WASM) → **kein SharedArrayBuffer, also keine COOP/COEP-Kopfzeilen
  nötig**; parallel arbeitet man mit mehreren Web Workern. Die int8-Matrixmultiplikation
  holt Firefox aus einem eingebauten Modul („mozIntGemm“); in anderen Browsern läuft der
  eingebettete WASM-Ersatz (`_int8…Fallback`) – **Geschwindigkeit dort nicht gemessen**.
  npm `@browsermt/bergamot-translator` ist veraltet (0.4.9 vom Oktober 2022, MPL-2.0,
  5,3 MB) und passt nicht zu den v3-Modellen → selbst bauen (`scripts/build-wasm.py`,
  emsdk 3.1.8). Nicht gebaut, weil emsdk fertige Compiler-Binärdateien lädt (Auftrag:
  keine fremden Binärdateien ausführen). Reiz: Über die Freigabe würde das Handy selbst
  rechnen und der Rechner bliebe frei; Risiko: Modell (25–48 MB je Paar) muss aufs Handy,
  Speicher dort, Safari-Eigenheiten.

## 3. Beweis auf dem Mac (Apple M3 Pro, 12 Kerne, macOS 27.2, Apple clang 21)

Quellen (nur offizielle Repos, Commit-Hashes):

- `mozilla/translations` `69c16b73f5e907466799d79e14b8df2241479c41` (2026-11-19), Ordner `inference/`
- Submodule: `ssplit-cpp` `a311f986`, `sentencepiece` (browsermt) `ae41b774`,
  `intgemm` `f7401513`, `ruy` `2d950b3b` (darin `cpuinfo` `5916273f`), `simd_utils` `d0793d86`

Bau (`cmake … -DCMAKE_BUILD_TYPE=Release -DCOMPILE_CUDA=off -DUSE_FBGEMM=off
-DCMAKE_POLICY_VERSION_MINIMUM=3.5`, Ziel `translator-cli`) brauchte vier Korrekturen:

1. CMake 4: `-DCMAKE_POLICY_VERSION_MINIMUM=3.5` (cpuinfo/clog verlangen CMake < 3.5).
2. clang 21: `sentencepiece/src/trainer_interface.cc` Z. 211 `constexpr` → `const`
   (Enum-Wert −1 außerhalb des Bereichs; in neueren sentencepiece-Ständen so behoben).
3. zlib-Kopie in Marian: `zutil.h` definiert unter macOS `fdopen` weg → `!defined(__APPLE__)`;
   Marian setzt `-Werror` → mit clang 21 `-Wno-error` angehängt (Warnung `-Wvla-cxx-extension`).
4. ARM: `simd_utils.h` fehlt `#include <fenv.h>`; und die Bergamot-Quellen bekommen die
   ARM-Definitionen von Marian nicht (`add_compile_definitions` gilt nur im Unterordner) →
   `-DARM -DFMA -DSSE -flax-vector-conversions` in `CMAKE_CXX_FLAGS`.

Für die CI gehören diese als Patch-Datei ins Repo (oder besser als Beitrag zu Mozilla).

Modelle: Remote Settings v2, Version 3.0, über das offizielle CDN; SHA-256 der .zst gegen
`attachment.hash` und der entpackten Datei gegen `decompressedHash` geprüft (alle stimmten):

| Datei | SHA-256 (entpackt) |
|---|---|
| model.deen.intgemm.alphas.bin | `3e6f7c2c2425d10824797270b382bee718ff34af2cab9308841c82ca46dc6f20` |
| lex.50.50.deen.s2t.bin | `113b98460468360cca68c042e1cddf49c4e1931cbb975ed04349c9a3bd607010` |
| vocab.deen.spm (= vocab.ende.spm) | `69f730becafa48e3bb2c244eab66456877c08959a02f2bd5519b5a3088b62f9c` |
| model.ende.intgemm.alphas.bin | `8df29d9494d19f47fd5d97c6a73474c6f657e9f81c1a607c431d02befdf3810f` |
| lex.50.50.ende.s2t.bin | `7ed39f1cffbd68a27ddf05bbfe068de2060f1d7e69f1a20e27ae923551dd7393` |
| model.enfr.intgemm.alphas.bin | `6322e296d4fecfe395a8d5723da4ec37ecbe6d7613bb1dfcf4b28e2a47498b68` |
| lex.50.50.enfr.s2t.bin | `2585ed98d3af0bc949865aedeb390493d591f56870814376e73e4144c41ed059` |
| vocab.enfr.spm | `783abf3abe075afdf8d85d233994bef2c3a064e935ab1bed946820aff6ac002a` |

Konfiguration wie Firefox (`wasm/tests/engine/translations-engine.worker.mjs`):
`beam-size 1, normalize 1.0, word-penalty 0, max-length-break 128, mini-batch-words 1024,
workspace 128, max-length-factor 2.0, skip-cost, gemm-precision int8shiftAlphaAll,
alignment soft`, Shortlist `[lex…bin, false]`.

### Messwerte

- Bauzeit (sauber, `make -j12`, nur `translator-cli`): **45 s** Wanduhr, 6 min CPU;
  Bauordner 112 MB.
- Programm: 9,6 MB, gestrippt **7,2 MB** (gzip 2,9 MB); dynamisch nur Systembibliotheken
  (Accelerate, libiconv, libpcre2-8, libc++, libSystem).
- Speicher (max. RSS) de→en: **~200 MB** (Laden + kurzer Satz), 210 MB beim Absatz;
  mit 4 Threads bei langem Text bis 570 MB (je Thread `workspace` 128 MB – kleiner stellbar).
- Geschwindigkeit, Absatz mit 145 Wörtern, Zeit inkl. Programmstart und Modell laden:
  0,27–0,28 s (Start+Laden allein: 0,10 s) → **~800 Wörter/s** auf 1 Thread.
  1450 Wörter: 1,58 s mit 1 Thread (**~980 W/s**), 0,76 s mit 4 Threads (**~2200 W/s**),
  0,71 s mit 8. en→de gleich schnell (0,27 s für den Absatz).

### Proben (wörtlich, ohne Nacharbeit)

1. de→en, kurz: „Der Zug fällt heute wegen des Sturms aus.“
   → „The train is dropping out today because of the storm.“
2. de→en, Zahlen/Liste: „Für drei Tage braucht jede Person mindestens 6 Liter Wasser. Packen
   Sie außerdem ein: 1. eine Taschenlampe mit 4 Batterien, 2. ein Kurbelradio, 3. Medikamente
   für 7 Tage und 4. Bargeld (etwa 200 Euro).“
   → „For three days, each person needs at least 6 liters of water. Also pack: 1. a flashlight
   with 4 batteries, 2. a crank radio, 3. Medications for 7 days and 4. Cash (about 200 euros).“
3. de→en, Umlaute: „Die Bürgermeisterin öffnete die Turnhalle; über 150 Menschen schliefen dort
   auf Feldbetten, und Helfer verteilten heißen Tee und Brötchen.“
   → „The mayor opened the gym; over 150 people slept there on field beds, and helpers handed
   out hot tea and rolls.“
4. de→en, Redewendungen: „Als der Strom ausfiel, verstand ich nur Bahnhof – aber mein Nachbar
   meinte, das sei alles halb so wild.“
   → „When the power went out, I only understood the station – but my neighbor said that was
   all half as wild.“
5. en→de: „Keep calm: the water supply will be restored by Monday at 8 a.m., but please boil
   tap water for at least one minute before drinking it.“
   → „Bleiben Sie ruhig: Die Wasserversorgung wird bis Montag um 8 Uhr wiederhergestellt, aber
   bitte kochen Sie das Leitungswasser mindestens eine Minute lang, bevor Sie es trinken.“
6. de→fr über en (Probe 2): → „Pendant trois jours, chaque personne a besoin d’au moins 6 litres
   d’eau. Également pack: 1. une lampe de poche avec 4 piles, 2. un radio à manivelle,
   3. Médicaments pendant 7 jours et 4. Cash (environ 200 euros).“
   Probe 4 über en: → „Quand le courant s’est élevoi, je n’ai compris que la station – mais mon
   voisin a dit que c’était tout à fait à moitié sauvage.“

Eindruck: Sachtexte (Anleitungen, Zahlen, Listen) gut und sinnerhaltend, Zahlen bleiben
erhalten; Großschreibung nach Aufzählungsnummern kippt; Redewendungen werden wörtlich
übersetzt; über Englisch kommen Fehler dazu („s’est élevoi“, „Also pack“ → „Également pack“).
Für den Zweck (Aushänge, Nachrichten, Anleitungen in fremder Sprache verstehen) brauchbar,
mit deutlichem Hinweis „Maschinenübersetzung“.

## 4. Entwurf „Funkloch Übersetzer“

### Aufbau

```
Browser ──HTTP──▶ funkloch-uebersetzer (Rust, 127.0.0.1)
                      │  stdin/stdout, eine JSON-Zeile je Anfrage und Antwort
                      ▼
                  bergamot-worker (C++, packaging/uebersetzer/worker, auf Basis translator_cli.cpp)
```

- **Kindprozess statt Einbinden.** Gründe: Marian bricht bei Fehlern standardmäßig mit
  `std::abort()` ab (`ABORT`-Makro, `common/logging.cpp`; auf Exceptions umschaltbar, aber
  nicht überall sauber) und würde sonst den HTTP-Server mitreißen; Speicher wird beim Entladen sicher frei;
  der C++-Bau bleibt getrennt vom Cargo-Bau (wie `llama-server` bei der KI);
  kein Port, keine Netzschnittstelle – nur Pipes. Einbinden (wie `funkloch-xapian`)
  wäre möglich, spart einen Prozess, kostet aber Absturzfestigkeit.
- **Worker-Schnittstelle (ursprünglicher Vorschlag; umgesetzt ist die einfachere Form in Abschnitt 5 – Modelle werden bei Bedarf selbst geladen, kein `op`):** Start `bergamot-worker --threads N`; Nachrichten
  `{"op":"laden","id":"de-en","dateien":{…}}`, `{"op":"uebersetzen","von":"de","nach":"fr",
  "text":"…","html":false}` → `{"ok":true,"text":"…"}`; Pivot im Worker über
  `AsyncService::pivot(m1, m2, …)` (einmal Satztrennung, Ausrichtung bleibt). Modelle bleiben
  geladen (je ~35 MB + Arbeitsbereich), entladen nach Leerlauf/bei Speicherdruck.
  Endet stdin, endet der Worker (Muster wie die Module selbst).
- **Rust-Teil:** übliche Modul-Schnittstelle (`--bind/--port/--pack/--lang/--base-path`,
  `ready`-Zeile sofort, Modelle erst bei Bedarf laden), Host-Prüfung, `POST /api/uebersetzen`
  mit `Content-Type: application/json` + Kopf `X-Funkloch-Uebersetzer: 1`, Origin-Prüfung
  wie bei der KI; `GET /api/sprachen` aus den installierten Paketen (mit „über Englisch“).
- **Oberfläche:** wie die Seite „Übersetzen“ im KI-Modul: zwei Felder, Sprachwahl links/rechts
  mit Tauschknopf, „Sprache erkennen“ zunächst weglassen (Firefox nutzt fastText, eigenes
  Modell, 0,9 MB WASM – später), Hinweis „Maschinenübersetzung, über Englisch“ wenn
  gepivotet, Kopieren-Knopf, Zeichenzähler mit Grenze. Später optional: ganze Wiki-Seite
  übersetzen (Bergamot kann HTML-Eingabe, `ResponseOptions.HTML`).

### Pakete im Katalog

- Neuer Pakettyp `bergamot` in `packaging/module.list`; **ein Paket je Richtung**
  (z. B. `uebersetzer-de-en`, `uebersetzer-en-fr`), Inhalt: `model.*.bin`, `lex.*.bin`,
  `vocab*.spm` (entpackt, so wie aus dem Register), dazu `metadata.json` (Mozilla) und
  `LICENSE` (MPL-2.0 mit Herkunftsangabe). Größe 21–70 MB entpackt.
- Der Katalog-Text bündelt sinnvoll: „Deutsch ⇄ Englisch“ ist Pflicht für alles
  (2 Pakete, 74 MB); jede weitere Sprache = 2 Pakete (≈ 45–75 MB). Bündel-Pakete
  („Europa“) nur, wenn der Launcher Abhängigkeiten nicht abbilden kann.
- Paketbau-Skript holt per SHA-256-gepinnter Liste aus Remote Settings (wie `llama-holen.sh`),
  prüft `attachment.hash` und `decompressedHash`. Aktualisieren = neue Liste.

### Freigabe

- Übersetzen ändert **keine Daten** → `schreibt = false`. Es ist aber `POST` und kostet
  Rechenzeit: Lastgrenzen im Modul selbst – Text je Anfrage höchstens ~5000 Zeichen,
  höchstens 1–2 gleichzeitige Übersetzungen (Warteschlange, sonst 429), Threads
  standardmäßig `min(4, Kerne/2)`. Ohne Zugangscode über das Heimnetz erlaubt? Vorschlag:
  ja (lesend im Sinn der Freigabe), weil nichts gespeichert wird; die Freigabe reicht
  `POST` für `schreibt = false` durch (prüfen!).

### Bau in der CI (je Plattform)

Umgesetzt in Arbeitspaket 1/2, aktueller Stand siehe **Abschnitt 5 „Bau“** (dort auch
die endgültige BLAS-Entscheidung: kein OpenBLAS, auf x86 Linux/Windows ruy-SGEMM). Die
Tabelle hier ist der Planungsstand vor dem Bau:

| Plattform | Rechenkerne | BLAS (Plan) | Stand vor Arbeitspaket 1 |
|---|---|---|---|
| macOS aarch64 | ruy | Accelerate | gebaut und geprüft |
| macOS x86_64 | intgemm | Accelerate | auf dem Mac quer gebaut (41 s, 7,9 MB gestrippt), unter Rosetta geprüft |
| Linux x86_64 | intgemm | OpenBLAS statisch (BSD-3) | nicht gebaut |
| Linux aarch64 | ruy | ruy-SGEMM | nicht gebaut (Runner `ubuntu-24.04-arm`) |
| Windows x86_64 | intgemm | OpenBLAS (MSVC-Bau ungetestet) | nicht gebaut, größtes Risiko |

macOS x86_64 wurde mit `-DCMAKE_OSX_ARCHITECTURES=x86_64 -DCMAKE_SYSTEM_PROCESSOR=x86_64
-DBUILD_ARCH=x86-64-v2` (ohne die ARM-Schalter aus Korrektur 4) gebaut und lief unter Rosetta
(intgemm-Pfad): gleiche Übersetzung der Probe 1; der Absatz weicht in einzelnen Wörtern ab
(„dig away slowly“ statt „slowly dig“ – int8-Rechnung von intgemm und ruy ist nicht bitgleich).
Zeit unter Rosetta (1,2 s) sagt nichts über echte Intel-Macs. Damit ist auch ein
Universal-Archiv per `lipo` aus zwei Bauten möglich (das C++-Programm ist klein).
Welche `BUILD_ARCH` für alte Intel-Macs/PCs (SSE4.1/SSSE3) nötig ist: nicht geprüft.
`MACOSX_DEPLOYMENT_TARGET` 10.13 vs. C++17 von Bergamot: nicht geprüft.

### Lizenzanhänge

Erledigt: `packaging/uebersetzer/LIZENZEN.txt` (erzeugt von `lizenzen-sammeln.sh` aus dem
geholten Quellbaum; nur was laut `compile_commands.json` wirklich gelinkt wird; kein GPL, kein
OpenBLAS). Planungsstand vorher:
MPL-2.0 (Bergamot, Modelle – Quelltext-Ort nennen, eigene Patches offenlegen), MIT
(Marian, intgemm, yaml-cpp, CLI11), Apache-2.0 (ruy, cpuinfo-BSD, sentencepiece), BSD
(PCRE2 bei interner Kopie, OpenBLAS), zlib (zlib-Kopie), Abseil-Teile in sentencepiece
(Apache-2.0). Genau zusammenstellen aus den gebauten Zielen (Arbeitspaket 2). Kein GPL.

### Offene Risiken

- Native Bauten außerhalb Linux-x86 testet Mozilla nicht; Patches können bei jedem
  Update brechen. Windows/MSVC und x86-BLAS sind unbelegt.
- Pivot verdoppelt Fehler und Zeit; Redewendungen gehen verloren.
- Speicher: 2 geladene Modelle (Pivot) + Threads ≈ 300–600 MB.
- Mozilla kann Format/Register ändern (v1 → v2 ist schon passiert); wir pinnen Hashes.
- WASM-Weg ohne Firefox-Beschleunigung: Geschwindigkeit unbekannt.

### Arbeitspakete

1. **CI-Bau Bergamot** (erledigt, Abschnitt 5) (`packaging/uebersetzer/bergamot-bauen.sh` + Patches, alle vier
   Plattformen in einem Test-Workflow, Ergebnis: Programm + Größe je Plattform).
2. **Worker-Programm** (erledigt, Abschnitt 5) `bergamot-worker` (C++, aus `translator_cli.cpp`): JSON über
   stdin/stdout, laden/entladen/übersetzen/pivot, Tests mit de-en-Modell.
3. **Modell-Pakete**: Holskript mit gepinnter Liste (SHA-256), Paketformat, Lizenzdatei,
   Katalogeinträge für de-en, en-de, und 4–6 häufige Sprachen (en, fr, es, it, pl, uk, ar, tr).
4. **Rust-Modul `funkloch-uebersetzer`**: Modul-Schnittstelle, Kindprozess-Verwaltung
   (wie KI), API, Lastgrenzen, Tests mit Attrappen-Worker.
5. **Oberfläche** (an die KI-Seite „Übersetzen“ angelehnt), i18n, Freigabe-Eintrag.
6. **Einbindung**: `module.list`, `release.yml`, Lizenzanhänge, Doku, Abnahme.
   Später: WASM-Variante für die Freigabe prüfen (emsdk aus Quellen oder bewusst akzeptiert).

## 5. Bau (Arbeitspakete 1 und 2, Stand 2026-12-02)

Alles liegt in `packaging/uebersetzer/`; das Modul selbst (Rust) gibt es noch nicht.

| Datei | Zweck |
|---|---|
| `bergamot-holen.sh <ordner>` | holt `mozilla/translations` `69c16b73` (nur `inference/`) und genau die nötigen Untermodule (ssplit-cpp, sentencepiece, intgemm, ruy + cpuinfo, simd_utils) per `git fetch --depth 1` am festen Commit, prüft jeden Commit-Hash, kopiert den Baum **ohne `.git`**, legt PCRE2 10.39 (Quell-Tarball, SHA-256 gepinnt) dazu und wendet die Patches an. Stempeldatei: läuft nur neu, wenn sich Skript oder Patches ändern. |
| `patches/01…07-*.patch` | sieben kleine Korrekturen, Begründung jeweils oben in der Datei (s. u.) |
| `bergamot-bauen.sh <plattform> <ausgabe> [arbeitsordner]` | ruft `bergamot-holen.sh`, hängt das Ziel `bergamot-worker` an `src/app/CMakeLists.txt` an, konfiguriert und baut nur dieses Ziel, strippt. Arbeitsordner Vorgabe `target/uebersetzer/` |
| `worker/bergamot_worker.cpp` | das Hilfsprogramm (MPL-2.0, ~600 Zeilen inkl. kleinem JSON-Leser) |
| `worker-pruefen.py <programm> <modelle>` | Selbsttest (CI und lokal) |
| `modelle-liste.txt`, `modelle-holen.sh <ordner> <paar>…` | gepinnte Modell-Liste (Ort im Mozilla-CDN, SHA-256 der `.zst` und der entpackten Datei; derzeit de-en, en-de, en-fr, fr-en, Version 3.0) und Holskript (curl + zstd, prüft beide Hashes) |
| `lizenzen-sammeln.sh <quelle> <datei>` → `LIZENZEN.txt` | Übersicht und Volltexte aller eingebundenen Teile |
| `.github/workflows/uebersetzer-bau.yml` | Probebau, nur Zweig `uebersetzer-bau` und von Hand |

Lokal (macOS):

```
packaging/uebersetzer/bergamot-bauen.sh macos-arm64  target/uebersetzer/aus-arm64
packaging/uebersetzer/bergamot-bauen.sh macos-x86_64 target/uebersetzer/aus-x86_64
lipo -create -output bergamot-worker target/uebersetzer/aus-{arm64,x86_64}/bergamot-worker
packaging/uebersetzer/modelle-holen.sh target/uebersetzer/modelle de-en en-de en-fr
python3 -I packaging/uebersetzer/worker-pruefen.py target/uebersetzer/aus-arm64/bergamot-worker target/uebersetzer/modelle
```

Windows: in der Git-Bash mit aktiver MSVC-Umgebung (`vcvars64` bzw. `ilammy/msvc-dev-cmd`),
`bergamot-bauen.sh windows-x86_64 <ausgabe>` (Generator Ninja, `cl`).

### Patches

1. `01-marian-clang-kein-werror` – `-Wno-error` im clang-Zweig von Marian (neue Warnungen
   in Apple clang 21; Liste steht hinter `-Werror`).
2. `02-sentencepiece-constexpr` – `constexpr` → `const` (clang ≥ 16, Enum-Wert −1).
3. `03-zlib-fdopen-macos` – `fdopen` nicht wegdefinieren unter macOS.
4. `04-simd-utils-fenv` – fehlendes `#include <fenv.h>` (ARM). Datei hat CRLF; Patches
   deshalb `-text` in `.gitattributes`, angewendet mit `patch --binary`.
5. `05-ssplit-pcre2-weitergeben` – das PCRE2-ExternalProject von ssplit bekommt Compiler,
   `CMAKE_OSX_ARCHITECTURES`/Mindest-macOS, `CMAKE_POLICY_VERSION_MINIMUM=3.5`; unter MSVC
   Bibliotheksname `pcre2-8-static.lib`, statische Laufzeit, gleicher Generator, `PCRE2_STATIC`.
6. `06-marian-revision-ohne-git` – Marian liest für `git_revision.h` `.git/logs/HEAD`; der
   Baum hat absichtlich kein `.git` (sonst holt CMake per `git submodule update --recursive`
   alle Untermodule nach). Revision = gepinnter Commit.
7. `07-marian-msvc-kein-wx` – Marian baut unter MSVC mit `/WX`; MSVC 14.52 (VS 18) warnt in
   Marian/ruy (C4068 `#pragma GCC`, C4244) → nur noch `/W4`, keine Fehler.

Ohne Patch, über Schalter im Bauskript: `-DCMAKE_POLICY_VERSION_MINIMUM=3.5` (CMake 4),
`-DGIT_SUBMODULE=OFF`, `-DSSPLIT_USE_INTERNAL_PCRE2=ON` (keine System-PCRE2, auch nicht unter
macOS), ARM-Definitionen `-DARM -DFMA -DSSE -flax-vector-conversions` für die Bergamot-Quellen
(Korrektur 4 aus Abschnitt 3), `-DUSE_MKL=OFF -DUSE_FBGEMM=OFF`, `BUILD_ARCH` fest statt
`native` (x86: `x86-64-v2` → `-msse4.1`, intgemm wählt AVX2/AVX-512 zur Laufzeit; ARM:
`armv8-a`), Linux `-static-libstdc++ -static-libgcc`, Windows `/MT`.

### BLAS-Entscheidung

**Kein MKL, kein OpenBLAS.** Marian braucht neben der int8-Multiplikation (intgemm auf x86,
ruy auf ARM) eine Gleitkomma-SGEMM. Der Marian-Fork hat dafür schon den Schalter
`USE_RUY_SGEMM` (`tensors/cpu/prod_blas.h`, `GemmRuy`), gedacht für ARM, aber ruy hat auch
x86-Kerne (AVX/AVX2/AVX-512, sonst Standard-C++). Auf x86 Linux und Windows wird deshalb mit
`-DUSE_RUY=ON -DUSE_RUY_SGEMM=ON` gebaut – ohne Patch, ruy (Apache-2.0) ist ohnehin im Baum.
Lokal geprüft als macOS-x86_64-Bau mit `UEBERSETZER_SGEMM=ruy` unter Rosetta: alle Prüfungen
bestanden, gleiche Übersetzungen. macOS nimmt weiter Accelerate (System). Damit entfällt ein
eigener OpenBLAS-Bau (Fortran/MSVC-Risiko, +Bauzeit) vollständig.

### Ergebnis je Plattform (CI-Lauf auf GitHub, gestrippte Programme)

| Plattform | Runner | Rechenkerne + SGEMM | Größe | Abhängigkeiten | Bauzeit | Selbsttest |
|---|---|---|---|---|---|---|
| Linux x86_64 | ubuntu-22.04, gcc 11.4 | intgemm + ruy | 12,2 MB | libc, libm (glibc ≥ 2.34) | ~4,5 min | bestanden |
| Linux aarch64 | ubuntu-24.04-arm, gcc 13.3 | ruy + ruy | 11,2 MB | libc, libm (glibc ≥ 2.38) | ~5,5 min | bestanden |
| macOS arm64 | macos-latest, Apple clang 21 | ruy + Accelerate | 8,0 MB | Accelerate, libc++, libiconv, libSystem | zusammen ~9 min | bestanden |
| macOS x86_64 | (quer auf arm64) | intgemm + Accelerate | 8,8 MB | wie arm64 | | unter Rosetta: Satz übersetzt |
| macOS universal | `lipo` | | 16,9 MB | | | |
| Windows x86_64 | windows-latest, MSVC 14.52 (VS 18), Ninja | intgemm + ruy | 10,9 MB | nur System-DLLs: KERNEL32, SHLWAPI, SHELL32, dbghelp (CRT statisch) | ~5,5 min | bestanden |

Windows brauchte nach den ersten Läufen vier Korrekturen: Patch 04 binär anwenden, Patch 07
(`/WX`), im Worker kein `using namespace marian::bergamot` (MSVC: „Logger“ mehrdeutig) und
kein `check-bytearray` (s. u.). Danach Bau und Selbsttest grün.

Selbsttest-Ausgabe (auf allen Plattformen wörtlich gleich):
`{"id":1,"text":"The train is dropping out today because of the storm."}`.
Die glibc-Untergrenze von Linux aarch64 (2.38) kommt vom Runner `ubuntu-24.04-arm`, wie beim
übrigen Funkloch-Bau; Mindest-macOS ist **11.0** (die libc++ der aktuellen SDKs lehnt
Älteres ab) – der Launcher selbst läuft ab 10.13, der Übersetzer also nicht auf
Intel-Macs mit 10.13–10.15.

### Schnittstelle `bergamot-worker`

```
bergamot-worker --modelle <ordner> [--threads N] [--max-zeichen N] [--max-modelle N]
bergamot-worker --version
```

- `--threads` (1–64, Vorgabe 1): Rechenthreads von Bergamot; je Thread wird ein Modell-Replikat
  mit `workspace 128` MB angelegt.
- `--max-zeichen` (Vorgabe 5000): Grenze je Text in Unicode-Zeichen; Zeilen über
  `12 × Grenze + 4096` Bytes werden ungelesen verworfen („Anfrage zu lang“).
- `--max-modelle` (Vorgabe 4): so viele Sprachrichtungen bleiben geladen (zuletzt benutzte
  zuerst behalten); ein Pivot braucht zwei.
- stdin: je Zeile ein JSON-Objekt `{"id":…,"von":"de","nach":"en","text":"…","html":false}`
  (UTF-8; `id` Zahl, Text oder null; `html` optional). Leerzeilen werden ohne Antwort
  übergangen.
- stdout: je Anfrage genau eine Zeile `{"id":…,"text":"…"}` oder `{"id":…,"fehler":"…"}`
  (Reihenfolge wie die Anfragen, eine nach der anderen). Bei unlesbarem JSON ist `id` null.
- `von == nach` oder Text nur aus Leerraum: Text unverändert zurück, ohne Modell.
- Ende: EOF auf stdin → Rückgabewert 0. Fehlender Modellordner/Argumentfehler → 2.
- Kein Netz: nur Modelldateien, stdin/stdout/stderr. Marian schreibt Fehlermeldungen
  (mit Aufrufstapel) nach stderr.
- Bei `html:true` wird nur die HTML-Struktur bewahrt, nichts bereinigt (`<script>` bleibt
  stehen) – die Oberfläche muss das Ergebnis wie fremden Text behandeln.

**Modell-Layout:** `<modelle>/<von>-<nach>/` mit genau einer `model.*.bin`, einer `lex.*.bin`
und entweder einer `vocab.*.spm` oder `srcvocab.*.spm` + `trgvocab.*.spm` (CJK) – also die
Dateinamen aus dem Mozilla-Register unverändert, z. B. `de-en/model.deen.intgemm.alphas.bin`,
`de-en/lex.50.50.deen.s2t.bin`, `de-en/vocab.deen.spm`. Sprachcodes: Buchstaben und `-`
(2–12 Zeichen, z. B. `zh-Hans`), keine Pfadzeichen. Gibt es `<von>-<nach>` nicht und ist
keine Seite Englisch, wird über `<von>-en` + `en-<nach>` gepivotet (`AsyncService::pivot`,
eine Satztrennung, HTML bleibt erhalten). Konfiguration wie Firefox (Abschnitt 3). **Nicht**
`check-bytearray`: die Shortlist-Prüfsumme in Marian beruht auf `std::hash`, das unter MSVC
anders rechnet – unter Windows meldete jede (heile) Shortlist „checksum check failed“.

**Fehlerbehandlung (was abgefangen ist):** Marian ruft bei Fehlern `ABORT` → standardmäßig
`std::abort()`. Der Worker schaltet `marian::setThrowExceptionOnAbort(true)` ein; damit werden
Fehler **im Hauptthread** zu Ausnahmen und zu Fehlerzeilen. Im Hauptthread passieren: JSON-,
Feld-, Sprachcode-, Längen- und UTF-8-Prüfung (eigener Code), Suche der Modelldateien
(fehlend/mehrdeutig), Einlesen aller Dateien, **Prüfung der Modelldatei**
(`validateBinaryModel`, im Worker zusätzlich aufgerufen – abgeschnittene Datei → „Modelldatei
unvollständig oder kaputt“), Shortlist-Kopf und -Größe (Marian prüft immer), Laden des
SentencePiece-Vokabulars, HTML-Zerlegung (z. B. „Encountered unexpected closing tag“) und
Satztrennung. Alles lokal geprüft (abgeschnittenes Modell, abgeschnittene Shortlist, kaputtes
Vokabular, fehlende Dateien, kaputtes HTML) – der Worker antwortet mit Fehlerzeile und
übersetzt danach normal weiter.
**Nicht abfangbar:** was in den Rechenthreads von Bergamot passiert – Aufbau des
Rechengraphen beim ersten Übersetzen mit einem Modell, das die Größenprüfung besteht, aber
inhaltlich nicht passt; Speichermangel; Fehler beim Zurücksetzen der HTML-Tags im Rückruf.
Dort beendet sich das Programm (Ausnahme im Thread → `std::terminate`). Der Rust-Teil muss
das Ende des Kindprozesses erkennen, die offene Anfrage mit Fehler beantworten und den Worker
neu starten. Modelle aus dem Katalog sind per SHA-256 geprüft, der Fall ist also selten.

### Selbsttest (`worker-pruefen.py`)

Prüft mit de-en: Übersetzung (Wort „storm“), `id` als Text/Zahl, fehlendes Modell, ungültiges
JSON, Leerzeile, leerer Text, zu langer Text (3600 > 2000 Zeichen), langer Text knapp unter der
Grenze (~1900 Zeichen, 25 Sätze vollständig), ungültiger Sprachcode, HTML, Emoji/Umlaute,
ungültiges UTF-8, letzte Zeile ohne Zeilenende, leere Eingabe (sofort EOF), fehlender
Modellordner. Mit en-de/en-fr/fr-en zusätzlich en→de, de→fr und fr→de über Englisch mit
`--max-modelle 2` (Verdrängen und Neuladen). Lokal auf dem Mac (arm64, x86_64 unter Rosetta,
x86_64 mit ruy-SGEMM) alles bestanden; Beispiele: de→fr „Pendant trois jours, chaque personne
a besoin d’au moins 6 litres d’eau.“, fr→de „Hallo, wo ist die Station?“.

### Ungeprüft / offen

- Echte Intel-Macs und alte x86-CPUs ohne SSE4.1 (Bau setzt `-msse4.1`); Laufzeit auf
  echten x86-Rechnern (nur Rosetta und CI-Runner).
- Windows on ARM, Linux mit älterer glibc als 2.34 (x86_64) bzw. 2.38 (aarch64).
- Speicherbedarf und Geschwindigkeit unter Linux/Windows (nur Kurztest in der CI).
- Die CI testet nur de-en; Pivot ist nur lokal geprüft.
- „Project version“ von Bergamot zeigt beim Bau den Funkloch-Commit (CMake liest das
  umgebende Git-Repo) – nur eine Anzeige, ohne Wirkung auf das Programm.

## Prototyp-Dateien (nicht im Repository)

`/private/tmp/claude-501/-Users-marc-webprojects-funkloch/7a77303c-dddd-431a-9459-fa02aa5b3424/scratchpad/uebersetzer/`:
`src/translations` (Quellen mit den Mac-Korrekturen), `build-zeit/src/app/translator-cli`,
`translator-cli` (gestrippt), `modelle/<paar>/config.yml`, `proben/`, `reg/` (Register-Abzüge
vom 2026-12-02, `paare-release.txt`), `werkzeug/` (`modelle-holen.py`, `analyse.py`, `messen.sh`).
