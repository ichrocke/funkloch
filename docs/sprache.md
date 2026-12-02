# Funkloch Sprache – Machbarkeit und Entwurf (Stand 2026-12-02)

Das Modul (Arbeitspakete 3–6) ist gebaut und **eingebunden**: Modulliste, Release-Workflow
und Katalog (ab dem nächsten Release) – siehe Abschnitte **„Modul“** und **„Einbindung“** am
Ende. Auch die Anbindung an den Übersetzer (Arbeitspaket 7) ist umgesetzt: „Diktieren“ und „Vorlesen“ im Übersetzer, siehe `docs/uebersetzer.md`, Abschnitt „Diktieren und Vorlesen“. Diese Seite hält fest, was geprüft wurde, was auf einem Mac
(Apple M3 Pro, 18 GB) tatsächlich lief, und wie das Modul „Funkloch Sprache“
(`funkloch-sprache`) gebaut werden sollte: **Spracheingabe** (Sprache → Text, STT) und
**Vorlesen** (Text → Sprache, TTS), offline, auch als Dienst für andere Module (zuerst den
Übersetzer, `docs/uebersetzer.md`). „Belegt“ heißt: selbst ausgeführt oder in der Quelle
nachgelesen; „nicht belegt“ ist markiert.

## Ergebnis in einem Absatz

Empfohlen: **zwei Engines, ein Modul.** STT mit **whisper.cpp** (MIT, Modelle MIT) als
Kindprozess `whisper-server`; TTS mit **sherpa-onnx** (Apache-2.0) als Bibliothek im
Rust-Programm, Stimmen aus **Piper** (`rhasspy/piper-voices`, aktuelle Fassungen mit sauberer
Lizenzkette). sherpa-onnx enthält **seit 2.0.0 kein eSpeak NG mehr** (Quelltext und
Changelog, #4055); die Piper-Stimmen brauchen aber für fast alle Sprachen IPA-Phoneme aus
eSpeak NG. Deshalb kommt **eSpeak NG (GPL-3.0-or-later) als getrenntes Programm** mit, das
nur über Kommandozeile/Pipe Text in Phoneme verwandelt – ausgeliefert, klar benannt, mit
Quelltext, wie die GPL-Teile beim Wiki. Chinesisch (Pinyin-Lexikon) und Ukrainisch
(`ukrainian_tts`, Zeichen statt Phoneme) gehen ohne eSpeak. Auf dem Mac: STT „small“ 89 s
echte Lesung in 5,7 s (nur CPU), TTS ~30× schneller als Echtzeit; der Rundlauf
TTS → STT erkennt Deutsch/Englisch/Chinesisch fast fehlerfrei, Arabisch schlecht (ohne
Vokalzeichen). **Türkisch: keine Stimme mit sauberer Lizenzkette gefunden.**

## 1. Engine-Entscheidung

| | (a) sherpa-onnx für STT und TTS | (b) whisper.cpp + Piper (piper1-gpl) | (c) whisper.cpp + sherpa-onnx nur TTS |
|---|---|---|---|
| Lizenz Programm | Apache-2.0 (+ onnxruntime MIT, Kaldi-Teile Apache, kissfft BSD, openfst Apache, utf8proc MIT) | Piper 1.x: **GPL-3.0** (OHF-Voice/piper1-gpl), bindet eSpeak NG als Bibliothek | wie (a) + whisper.cpp MIT |
| eSpeak NG | nicht enthalten (seit 2.0.0), für Piper-Stimmen extern nötig | gelinkt → ganzes TTS-Programm GPL | extern, getrennter Prozess |
| STT-Modelle | Whisper als ONNX: base 197 MiB, small 609 MiB (Archive, fp32+int8) | ggml q5: base 57 MiB, small 181 MiB, turbo 547 MiB | wie (b) |
| Fertige Programme | Releases v2.0.3 für alle vier Plattformen (auch statische Bibliotheken, 21–41 MB) | whisper.cpp: Build-Releases `bNNNN` für Linux x64/arm64 und Windows, **nicht macOS**; Piper: Python-Paket, kein schlankes C-Programm mehr | wie (a)/(b) |
| Quellbau (gemessen) | 230 s, lädt dabei vorgebautes onnxruntime (csukuangfj/onnxruntime-libs v1.28.2, statisch, 75 MB) | whisper.cpp 31 s | beides |
| Pflege | sehr aktiv (Release 22.11.2026) | whisper.cpp aktiv (v1.9.6, 23.11.2026); rhasspy/piper archiviert | aktiv |

**Entschieden (Vorschlag): (c).** whisper.cpp ist für STT klar besser lieferbar: quantisierte
Modelle in einem Drittel der Größe, Metal auf dem Mac, Build in 30 s, `whisper-server` als
Kindprozess passt zum KI-Muster (`llama-server`). Für TTS ist sherpa-onnx der einzige Weg,
Piper-Stimmen **ohne GPL im eigenen Programm** zu betreiben: Es nimmt fertige Phoneme
(`GenerationConfig.phoneme_codepoints`) und hat einen Rust-Crate (`sherpa-onnx-sys`, statisch,
Bibliotheken wahlweise selbst gebaut über `SHERPA_ONNX_LIB_DIR`). (b) würde das
TTS-Programm GPL machen und bringt nichts, was (c) nicht kann.

### Die eSpeak/GPL-Frage – klare Antwort

- **sherpa-onnx 2.0.3 linkt kein eSpeak NG.** Belegt: kein `espeak-ng.cmake`/`piper-phonemize.cmake`
  mehr in `cmake/`, `--vits-data-dir` ist „Deprecated. Ignored since v2.0.0: espeak-ng is no
  longer used“ (`offline-tts-vits-model-config.cc`), Changelog 2.0.0 „Remove espeak-ng and
  piper-phonemize from sherpa-onnx (#4055)“. Das gebaute Programm ist damit Apache-2.0.
- **Aber:** Ohne Phonemisierer spricht eine Piper-Stimme nur, wenn ein Lexikon mitkommt. Von
  sherpa-onnx gibt es Lexika nur für `en-us` (6,0 MiB) und Chinesisch (g2pW-Lexikon). Für
  de, fr, es, it, pl, ru, ar, tr braucht man eSpeak NG.
- **Die fertigen Stimmen-Archive von sherpa-onnx** (`vits-piper-*.tar.bz2`) enthalten weiterhin
  einen Ordner `espeak-ng-data` (18 MB, GPL-3.0+ Daten), den 2.x gar nicht mehr liest, und
  meist **alte Fassungen** der Stimmen (siehe 3.). Nicht unverändert weitergeben.
- **Lösung:** eSpeak NG als eigenes Programm (`espeak-ng -q --ipa -v <sprache>`), aufgerufen
  wie ein Werkzeug, Austausch nur über Text (Kommandozeile/Pipe). Das ist nach üblicher Lesart
  der GPL („aggregate“, getrennte Programme) **keine** Ableitung von `funkloch-sprache`; unser
  Programm bleibt MIT/Apache-verträglich. Pflichten: GPL-Text beilegen, Quelltext der
  ausgelieferten eSpeak-Version anbieten (Quellarchiv als Release-Datei), im Modul und in
  `/lizenzen` klar sagen: „Die Aussprache-Hilfe eSpeak NG steht unter der GPL-3.0“.
  Gebaut: eSpeak NG 1.53.0 aus Quellen (ohne mbrola/sonic/pcaudio/speechplayer), Programm
  0,5 MB, Daten 30 MB (alle Sprachen; `ru_dict` allein 8,7 MB – auf die Zielsprachen kürzbar).
- **Ohne eSpeak** ginge nur: MMS-TTS von Meta (Zeichen-Eingabe, aber **CC BY-NC 4.0**, ~107 MB
  je Sprache, Qualität nicht geprüft), Kokoro (kein Deutsch), Matcha (nur en/zh). Selbst mit
  eSpeak erzeugte Lexika wären Ableitungen der GPL-Wörterbücher – nicht empfohlen.

## 2. STT-Beweis (whisper.cpp)

Gebaut aus Quellen: `ggml-org/whisper.cpp` @ `19788774` (1.12.2026), CMake Release, statisch,
`whisper-cli` 8,6 MB (Metal + Accelerate). Modelle von `huggingface.co/ggerganov/whisper.cpp`:

| Modell | Größe | SHA-256 |
|---|---|---|
| `ggml-base-q5_1.bin` | 57 MiB | `422f1ae4…a8898` |
| `ggml-small-q5_1.bin` | 181 MiB | `ae85e4a9…411bb` |
| `ggml-large-v3-turbo-q5_0.bin` | 547 MiB | `39422170…ffa7e2` |

Zeiten = Gesamtlaufzeit von `whisper-cli` **inklusive Modell laden**, 4 Threads, `-ng` (nur
CPU), sofern nicht „Metal“. RTF = Rechenzeit / Audiodauer.

**Synthetisch** (`say`, Anna/Samantha/Milena/Lesya, 16 kHz, 3–6 s – optimistische Probe):

| Aufnahme | base: Fehler | small: Fehler |
|---|---|---|
| de1 „Der Wasserspeicher im Keller reicht für etwa drei Tage, wenn wir sparsam damit umgehen.“ | 0 | 0 |
| de2 „Bitte bringen Sie am Donnerstag um halb neun die Taschenlampe und zwei Decken zum Gemeindehaus.“ | 0 | 0 |
| de3 „Die Notrufnummer ist eins eins zwei, die Polizei erreichen Sie unter eins eins null.“ | 1 („1/1/2 … 1/0“: 110 falsch) | 0 („112 … 110“, nur Ziffern) |
| en1 „The power has been out since Tuesday evening, so we are cooking on the camping stove.“ | 0 | 0 |
| en2 „Please meet at the old fire station at seven thirty …“ | 0 (Ziffern „7.30“, „neighbors“) | 0 (ebenso) |
| en3 „Boil the tap water for at least one minute before you drink it.“ | 0 | 0 |
| ru1 (Milena) „… не будет электричества … зарядите телефоны заранее.“ | 3 („электричество“, „телефон из ранее“) | 3 („… телефон из-за ранее“) |
| uk1 (Lesya) „Питну воду … з восьмої до дванадцятої години.“ | 1 („Питно“, Zahlen als Ziffern) | 1 („Тепитно“) |

Fehler = echte Wortfehler nach Abzug reiner Schreibweisen (Ziffern statt Zahlwörter, US/UK).
Kurze Clips: base 1,0–1,8 s (RSS ~282 MiB), small 1,1–3,5 s (RSS ~563 MiB) – die Ladezeit
überwiegt. Metal: de1 base 0,36 s, small 0,58 s. Spracherkennung `-l auto` (uk1) richtig,
kostet ~0,5–1 s mehr.

**Echt:** LibriVox, „Sammlung deutscher Gedichte 018“, Nr. 04 Heine „Die schlesischen Weber“
(`deutschegedichte018_04_schlesischeweber_fm_64kb.mp3`, 700 KB, 89,4 s, **gemeinfrei**,
Public Domain Mark 1.0, archive.org). Bewertet nur das Gedicht (142 Wörter, Ansage/Abspann
abgezogen), Groß/Klein und Satzzeichen ignoriert:

| Modell | Wortfehler | WER | Zeit CPU (RTF) | 1 Thread | Metal | RSS |
|---|---|---|---|---|---|---|
| base-q5_1 | 39 | 27,5 % | 2,2 s (0,025) | – | 1,2 s | 485 MiB |
| small-q5_1 | 20 | 14,1 % | 5,7 s (0,063) | 16,4 s (0,18) | 2,3 s | 815 MiB |
| large-v3-turbo-q5_0 | 12 | 8,5 % | 11,6 s (0,13) | – | 3,6 s | 1275 MiB |

Typische Fehler: base „Nibribox“, „fletzchen Ezenet“, „Wir wirben“, eine ganze Zeile fehlt;
small „erschesen“, „Nogedeien“, „Wo Fäulnis und Moder den“ fehlt; turbo lässt Ansage und
Abspann und eine Zeile weg (bekannte Whisper-Eigenart: Auslassen bei Wiederholungen).
Gedichte in altertümlicher Sprache sind schwerer als Alltagsdiktat. Zeiten auf einem alten
x86-Laptop: **nicht gemessen**, grob 5–10× langsamer zu erwarten.

## 3. TTS-Beweis (sherpa-onnx + Piper-Stimmen)

Gebaut aus Quellen: `k2-fsa/sherpa-onnx` v2.0.3 @ `9be575fe`, statisch, ohne Python/Portaudio/
Websocket. Kleines C-Testprogramm (`tts-phon`, 36 MB inkl. onnxruntime) über die C-API:
Phoneme rein, WAV raus. Phonemisierung: eSpeak NG 1.53.0 als eigener Prozess, je Teilsatz
aufgerufen, Satzzeichen als Token behalten, NFD wie Piper.

**Wichtig – Piper 1.5:** Die aktuellen Stimmen in `rhasspy/piper-voices` (Thorsten, ClArTTS,
Chaowen …) sind neu trainiert („Requires Piper 1.5“) und fassen Doppellaute zu einem Token
zusammen (`vowel_clusters`: aɪ, aʊ, eɪ, oʊ, ɔɪ). sherpa-onnx kann Mehrzeichen-Token im
Phonem-Pfad nicht. **Gelöst** durch eigene Umwandlung: `tokens.txt` bildet jeden Cluster auf
einen Codepunkt im privaten Bereich (U+E000…) ab, der Phonemisierer ersetzt „aɪ“ entsprechend;
dazu die ONNX-Metadaten wie `scripts/piper/add_meta_data.py`. Die Phonemlisten der neuen
Modelle (z. B. „ɜ“ für -er, „ɔø“ für eu) passen zu eSpeak NG 1.53.

Gemessen (1 Satz / 1 Absatz, Laden 0,33–0,47 s, RSS 210–290 MiB, Stimme 60 MiB fp32):

| Stimme | Text | Audio | Rechenzeit (RTF) | Rundlauf (STT small) |
|---|---|---|---|---|
| de_DE thorsten medium | Satz | 2,3 s | 0,07 s (0,03) | fehlerfrei |
| | Absatz (43 W.) | 12,7 s | 0,35 s (0,03) | 5 Fehler: „Gemeinde aus“, „Wammentee“ (warmen Tee), „bingen“ |
| en_US ljspeech medium | Satz | 2,3 s | 0,06 s (0,03) | 1: „POW“ statt „power“ |
| | Absatz (48 W.) | 14,0 s | 0,37 s (0,03) | 6 (davon 1 „neighbors“): „POW“, „heart tea“, „in the“ statt „and a“, „old“ |
| ar_JO clartts medium | Satz | 2,8 s | 0,07 s (0,03) | 1 Fehler |
| | Absatz (37 W.) | 14,2 s | 0,37 s (0,03) | **22 Fehler (WER 60 %)** |
| zh_CN chaowen medium (Lexikon, ohne eSpeak) | Satz | 2,5 s | 0,08 s (0,03) | fehlerfrei |
| | Absatz (59 Zeichen) | 13,5 s | 0,39 s (0,03) | 8 Zeichen (CER 14 %): „9“ statt 九, 新/心, „附带Bever“ statt 自带杯子 |
| tr_TR fahrettin medium int8 (nur Versuch, s. u.) | 2 Sätze | 6,9 s | 0,71 s (0,10) | 1: „gün“ statt „dün“ |

**Der Klang ist ungehört** – geprüft ist nur die Verständlichkeit für die Spracherkennung.
Arabisch: eSpeak NG spricht unvokalisierten Text schlecht aus; die Stimme ist auf klassisches
Vorlesen mit Kasusendungen trainiert. Mit Vokalzeichen (Taschkil) wurde der Testsatz richtig
erkannt. Für Arabisch aus dem Übersetzer ist das ein echtes Qualitätsrisiko. int8-Stimmen
(18 MB statt 60 MB) waren hier **langsamer** (RTF 0,10 statt 0,03), Qualität nicht verglichen.

### Lizenzkette der Stimmen (MODEL_CARD in `rhasspy/piper-voices`, Abruf 2026-12-02)

| Stimme | Datensatz | Ausgangsmodell | Ergebnis |
|---|---|---|---|
| de_DE thorsten medium | Thorsten-Voice, CC0 | rdh (nl_BE, CC0, von Grund auf) | **frei (CC0)** ✔ |
| en_US ljspeech medium | LJ Speech, gemeinfrei | von Grund auf | **frei** ✔ |
| en_GB cori medium | Hi-Fi TTS (NVIDIA), CC BY 4.0 | hifi_tts_92 (dieselben Aufnahmen) | CC BY – Nennung |
| fr_FR siwis medium | SIWIS, CC BY 4.0 | hifi_tts_92 (CC BY 4.0) | CC BY – Nennung |
| es_ES davefx medium | CC0 | rdh (CC0) | frei ✔ |
| it_IT paola medium | CC0 | hifi_tts_92 (CC BY 4.0) | CC BY – Nennung |
| pl_PL darkman medium | CC0 | rdh (CC0) | frei ✔ |
| ru_RU denis medium | CC0 | rdh (CC0) | frei ✔ |
| uk_UA ukrainian_tts medium | CC0, 3 Sprecher | von Grund auf, **Zeichen statt Phoneme** | frei ✔, ohne eSpeak |
| ar_JO clartts medium | ClArTTS, CC BY 4.0 | rdh (CC0) | CC BY – Nennung |
| zh_CN chaowen medium | CC0 | hifi_tts_92 (CC BY 4.0); Pinyin per g2pW | CC BY – Nennung; Lexikon s. u. |
| en_US lessac, en_US amy u. a. | Lessac: individuelle Forschungslizenz (Blizzard 2013) / Mycroft „siehe URL“ | – | **nicht verwenden** |

Achtung: Die **sherpa-onnx-Archive** derselben Stimmen sind teils alte Fassungen mit anderer
Kette – `vits-piper-de_DE-thorsten-medium` und `fr_FR-siwis-medium` (Dez. 2025): „Finetuned
from U.S. English lessac voice“; `zh_CN-chaowen-medium` (Apr. 2026): von „Xiao Ya“
(BZNSYP/Data Baker, nur nichtkommerziell). Deshalb **Stimmen aus `rhasspy/piper-voices`
nehmen** (MD5 gegen `voices.json` geprüft) und selbst umwandeln. Für Chinesisch wurde das
Pinyin-Lexikon (`lexicon.txt`, 68 012 Einträge, + `number/date/phone.fst`) aus dem
sherpa-Archiv benutzt; das Token-Verzeichnis ist mit dem neuen Modell identisch (geprüft).
Herkunft/Lizenz dieses Lexikons: **nicht belegt** (vermutlich aus g2pW/pypinyin erzeugt) – vor
Auslieferung klären.

### Türkisch

- `rhasspy/piper-voices`: nur `tr_TR-dfki-medium` – Datensatz CC BY-NC-SA 4.0 **und** Lessac-Basis.
- `tr_TR-fahrettin`/`fettah` (nur bei sherpa-onnx und Dritten): Datensatz CC0 (NabuCasa
  voice-datasets), aber „Finetuned from U.S. English lessac voice“ → Lessac-Forschungslizenz in
  der Kette. Technisch läuft fahrettin (Rundlauf 1 Fehler).
- `dcx514ai/piper_tts_turkish_high` (Hugging Face, „MIT“) / `…_xlow` („CC BY 4.0“): Sprecher
  „Cem“, **Datensatz nicht genannt** → Herkunft ungeklärt. `99eren99/piper-turkish-tts`: ohne
  Lizenzangabe.
- `facebook/mms-tts-tur`: **CC BY-NC 4.0**, Zeichen-Eingabe (kein eSpeak); nach Projektregel
  (NC ok) zulässig, aber nicht in sherpa-Archiven, Umwandlung braucht PyTorch – **nicht
  getestet**, Qualität unbekannt.
- Empfehlung: Türkisch-Vorlesen vorerst **weglassen** und offen kennzeichnen; falls gewünscht,
  MMS-TTS tur als eigens benanntes NC-Paket nach Test. Spracheingabe Türkisch geht (Whisper).

## 4. Audio vom Handy

- `getUserMedia`/`MediaRecorder` gibt es nur im sicheren Kontext: am Rechner selbst
  (`http://127.0.0.1`) ja, über die Freigabe (`http://funkloch.local`) nein.
  → Handy: `<input type="file" accept="audio/*" capture>` (öffnet die Aufnahme-App), Upload.
- **Im Browser umwandeln (empfohlen):** `AudioContext`, `OfflineAudioContext` und
  `decodeAudioData` sind **nicht** `[SecureContext]` (belegt in der WebIDL der Web-Audio-
  Spezifikation, w3c/webref `webaudio.idl`; nur `audioWorklet`, `AudioWorkletNode`,
  `setSinkId` sind es). Ablauf: Datei → `decodeAudioData` (der Browser kann das Format seiner
  eigenen Aufnahme: iOS m4a/AAC, Android webm/ogg-Opus) → `OfflineAudioContext(1, n, 16000)`
  zum Heruntertakten → Mono-16-bit-WAV in JS → `POST /api/stt`. Datei wird dabei ~3× kleiner
  als 44,1-kHz-PCM, aber größer als AAC/Opus (16 kHz × 2 Byte = 1,9 MB/min).
- **Serverseitig nur als Rückfall:** `symphonia` 0.6.1 (MPL-2.0, reines Rust): WAV, MP3, FLAC,
  Vorbis, AAC in MP4/M4A (`isomp4`+`aac`), MKV/WebM-Container – **aber kein Opus**. Opus
  bräuchte `symphonia-adapter-libopus` (libopus, BSD-3, C) oder junge reine Rust-Decoder
  (`symphonia-opus` 0.1.3, `opus-decoder` 0.1.1). Heruntertakten: `rubato` (MIT). Kein ffmpeg.
  Vorschlag: Server nimmt WAV (16 kHz) und optional M4A/MP3 über symphonia an; Opus nur
  über den Browser-Weg.
- **Nicht geprüft:** echte Handys (iOS Safari, Android Chrome) mit `decodeAudioData`.

## 5. Entwurf des Moduls `funkloch-sprache`

```
Browser / anderes Modul ──HTTP──▶ funkloch-sprache (Rust, MIT)
                                    ├─ TTS: sherpa-onnx (statisch gelinkt, Apache-2.0)
                                    │     └─ espeak-ng (Kindprozess je Aufruf, GPL-3.0+, nur Text→IPA)
                                    └─ STT: whisper-server (Kindprozess, 127.0.0.1, MIT)
```

- **Modul-Schnittstelle** wie KI/Übersetzer: `--bind/--port/--pack/--lang/--base-path`,
  `ready`-Zeile sofort, Modelle erst bei Bedarf laden (STT nach 5 min Leerlauf entladen),
  Host-/Origin-Prüfung, alle `POST` mit Kopf `X-Funkloch-Sprache: 1`.
- **`POST /api/stt`** – Körper `audio/wav` (16 kHz mono; optional `audio/mp4`, `audio/mpeg`),
  `?sprache=de|en|…|auto&modell=klein|mittel|gross`. Antwort **NDJSON** wie bei der KI:
  sofort `{"status":"laeuft"}`, dann `{"text":"…","sprache":"de","dauer_s":…}`. Grund: die
  Freigabe bricht ab, wenn der Antwortkopf 30 s ausbleibt (`docs/freigabe.md`), lange
  Aufnahmen auf schwachen Rechnern dauern länger.
- **`POST /api/tts`** – JSON `{"text","sprache","stimme"?,"tempo"?}` → `audio/wav`
  (22,05 kHz, 16 bit). Lange Texte satzweise erzeugen; später optional gestreamt.
- **`GET /api/faehigkeiten`** – installierte STT-Modelle, Stimmen je Sprache (mit Lizenz-
  hinweis), ob eSpeak vorhanden ist. Andere Module fragen das ab, bevor sie Knöpfe zeigen.
- **Andere Module finden den Dienst** wie die KI das Wiki: Der Launcher startet erst
  `funkloch-sprache`, dann z. B. den Übersetzer mit `--sprache-url http://127.0.0.1:<port>/`
  (gleiche Adressregeln wie `--wiki-url`). Aufrufe gehen **Server zu Server** über Loopback:
  Der Übersetzer bietet selbst `POST /api/vorlesen` an und reicht weiter. So braucht der
  Browser keinen Zugriff über Ursprünge hinweg, und es klappt hinter der Freigabe unverändert
  (Handy → Freigabe → Übersetzer → Sprache). Keine Launcher-Vermittlung zur Laufzeit nötig.
- **Freigabe/Heimnetz:** Das Modul speichert nichts (`schreibt = false`), POST geht also auch
  ohne Zugangscode durch – deshalb Schutz im Modul: **eine** STT- und eine TTS-Aufgabe
  gleichzeitig, Warteschlange 2, sonst 503 „beschäftigt“ mit `Retry-After`; Upload höchstens
  20 MB bzw. 10 min Audio (413); Text höchstens 5000 Zeichen; Modell „groß“ nur vom eigenen
  Rechner wählbar. Mikrofon-Knopf nur, wenn `window.isSecureContext`, sonst Aufnahme-Upload.
- **Eigene Oberfläche** (klein): „Diktieren“ (Aufnehmen/Datei wählen → Text, Sprache wählbar
  oder erkennen, Knöpfe Kopieren / als Notiz speichern über `--notizen-url`, später) und
  „Vorlesen“ (Textfeld, Sprache/Stimme, Abspielen, WAV speichern). Hinweis „Maschinelle
  Erkennung – prüfen“.
- **Kindprozesse:** `whisper-server --host 127.0.0.1 --port <frei> -m <modell>` (ein Modell je
  Prozess, Wechsel = Neustart), beendet mit dem Modul wie `llama-server`. eSpeak:
  `espeak-ng -q --ipa -v <sprache> --path <daten>` je Teilsatz (gemessen ~50 ms je Absatz inkl.
  Start) – kein Dauerprozess nötig.

### Katalogpakete

| Paket | Inhalt | Größe |
|---|---|---|
| `sprache-erkennung-klein` | whisper base q5_1 | 57 MiB – schnell, für echte Sprache schwach (WER 28 %) |
| `sprache-erkennung-mittel` (Standard) | whisper small q5_1 | 181 MiB – WER 14 %, ~0,8 GB RAM |
| `sprache-erkennung-gross` | whisper large-v3-turbo q5_0 | 547 MiB – WER 8,5 %, ~1,3 GB RAM |
| Stimmen (ursprünglicher Vorschlag; **umgesetzt** ist die Auswahl im Abschnitt „Einbindung“) | umgewandelte Piper-Stimme | je ~60 MiB (medium fp32) |

Stimmen: unser Paketierskript lädt `rhasspy/piper-voices` mit fester Revision, prüft
MD5/SHA-256, wandelt um (Metadaten, Cluster-Tokens) und veröffentlicht die Ergebnisse als
eigene Release-Dateien mit SHA-256 (CC0/CC BY erlauben das, Nennung in `attribution`).
eSpeak NG gehört ins **Modul-Archiv** (Ordner `espeak/`: Programm, gekürzte Daten,
`COPYING`, Quellverweis), nicht in die Stimmen-Pakete.

### Lizenzanhänge

`THIRD-PARTY-LICENSES` des Moduls: whisper.cpp/ggml (MIT), sherpa-onnx (Apache-2.0),
onnxruntime (MIT) und deren Drittteile (Kaldi-Bausteine/openfst/sentencepiece Apache-2.0,
kissfft BSD-3, hclust BSD-2, nlohmann/json MIT, utf8proc MIT, Eigen MPL-2.0/Apache), symphonia
(MPL-2.0), eSpeak NG **GPL-3.0-or-later** (gesonderter Abschnitt + Quellarchiv). Je Stimme
die MODEL_CARD und die Nennung (Hi-Fi TTS/NVIDIA + Cori Samuel, SIWIS, ClArTTS …).
Whisper-Modelle: MIT (OpenAI).

### Bau in der CI

- **whisper.cpp:** aus Quellen per CMake, gepinnter Tag (Linux x86_64/aarch64, Windows MSVC,
  macOS universal = zwei Bauten + `lipo`, Metal-Shader eingebettet). Alternative für Linux/
  Windows: Build-Releases `bNNNN` mit festgeschriebenen SHA-256 (für macOS gibt es nur ein
  xcframework).
- **sherpa-onnx:** entweder die offiziellen `*-static-lib.tar.bz2` v2.0.3 (21–41 MB, SHA-256
  festschreiben) über `SHERPA_ONNX_LIB_DIR`, oder Quellbau (230 s; lädt aber selbst ein
  vorgebautes onnxruntime – ein echter onnxruntime-Quellbau ist unverhältnismäßig).
  Windows: MD-Variante passend zur Rust-Laufzeit.
- **eSpeak NG:** aus Quellen per CMake (gepinnter Tag), Daten werden beim Bau erzeugt.
- Selbsttest im Paketierskript: `whisper-server --help`, ein Satz TTS (Deutsch) → WAV > 0.

Umgesetzt in Arbeitspaket 1, siehe Abschnitt **„Bau“** unten.

## 6. Risiken

- Arabisch-TTS ohne Vokalzeichen schlecht; Türkisch-TTS ohne saubere Stimme.
- Piper-1.5-Stimmen und sherpa-onnx: eigene Cluster-Umwandlung ist ein Eigenbau; ändert
  Piper das Format wieder, muss das Skript nach. Phonemisierung mit dem eSpeak-Programm statt
  piper1-gpl-Bibliothek kann leicht abweichen (Satzzeichen, Zahlen) – Rundlauf war gut.
- GPL-Pflichten für eSpeak (Quelltext bereitstellen) dürfen nicht vergessen werden.
- Leistung auf schwachen x86-Rechnern und echte Handy-Aufnahmen (Lärm, Dialekt) nicht gemessen;
  Whisper erfindet bei Stille gelegentlich Text (VAD/Stille-Erkennung einplanen).
- Speicher: STT mittel ~0,8 GB + KI gleichzeitig auf 8-GB-Rechnern knapp.

## 7. Arbeitspakete

1. **Bau-Skripte** `packaging/sprache/`: whisper.cpp, sherpa-onnx-Bibliotheken, eSpeak NG je
   Plattform mit Pins/SHA-256 und Selbsttest; Lizenzdatei zusammenstellen.
2. **Stimmen-Paketierung:** Umwandlungsskript (Metadaten, Cluster-Tokens), Lizenzkette je
   Stimme prüfen, zh-Lexikon-Herkunft klären, Release-Dateien + Katalogeinträge.
3. **Rust-Grundgerüst** `funkloch-sprache`: Modul-Schnittstelle, Paket-Erkennung,
   `GET /api/faehigkeiten`, Host/Origin/Kopf-Prüfung, Grenzen.
4. **TTS im Modul:** sherpa-onnx-Crate, eSpeak-Aufruf + Phonem-Nachbau (Teilsätze, NFD,
   Cluster), `POST /api/tts`, Tests mit Rundlauf.
5. **STT im Modul:** whisper-server als Kindprozess (Start/Ende/Absturz), `POST /api/stt` als
   NDJSON, WAV-Prüfung, symphonia-Rückfall.
6. **Oberfläche:** Diktieren (Mikrofon nur sicherer Kontext, sonst Datei + Browser-Umwandlung)
   und Vorlesen; Handytest über die Freigabe. *(3–6 umgesetzt bis auf den Handytest, siehe
   „Modul“.)*
7. **Anbindung:** Launcher reicht `--sprache-url` weiter; Übersetzer „Vorlesen“/„Diktieren“.
   *(Umgesetzt, siehe „Anbindung an den Übersetzer“ unten.)*

## Bau (Arbeitspaket 1)

Skripte in `packaging/sprache/`, CI in `.github/workflows/sprache-bau.yml` (läuft nur auf
dem Zweig `sprache-bau` und per `workflow_dispatch`; `ci.yml`/`release.yml` unverändert).
Alle Pins stehen in `pins.sh`.

| Teil | Quelle (fest) | Bauweise | Ergebnis |
|---|---|---|---|
| `whisper-server` | whisper.cpp `v1.9.6` = `96ec4d98…` (git, Commit geprüft) | CMake aus Quellen, `GGML_NATIVE=OFF`, ohne OpenMP/curl/ffmpeg/SDL | Linux/Windows: Programm + `libwhisper`/`libggml*` + CPU-Varianten (`GGML_BACKEND_DL` + `GGML_CPU_ALL_VARIANTS`, ggml wählt zur Laufzeit), RPATH `$ORIGIN`; Windows CRT statisch (`/MT`). macOS: ein statisches Programm, arm64 mit Metal (eingebettet) + Accelerate, x86_64 ohne Metal mit AVX2/FMA/F16C; `lipo` → universal |
| eSpeak NG | `espeak-ng/espeak-ng` master `ee9fa7cc…` (Version 1.53.0; letzter Tag 1.52.0 ist von 2024) | CMake ohne mbrola/sonic/pcaudio/speechPlayer/async, statisch gegen libespeak-ng | `espeak/`: `espeak-ng[.exe]`, `espeak-ng-data/` nur mit `de en fr es it pl ru ar uk tr cmn`, `COPYING`, `QUELLE.txt` (URL, Commit, Optionen, Hinweis auf Quellarchiv). Daten sind auf allen Plattformen bytegleich (SHA-256 in der CI ausgegeben, verglichen); macOS x86_64 baut nur das Programm |
| sherpa-onnx | offizielle `sherpa-onnx-v2.0.3-<plattform>-static-lib.tar.bz2` (Windows: `win-x64-static-MT-Release-lib`), SHA-256 in `pins.sh` | nur holen + prüfen (`sherpa-holen.sh`) | `lib/` zum statischen Linken über `SHERPA_ONNX_LIB_DIR` |

**Wie der Crate `sherpa-onnx-sys` 2.0.3 baut** (build.rs gelesen): ohne Umgebungsvariable
lädt er per `ureq` genau diese Archive von `github.com/k2-fsa/sherpa-onnx/releases/download/
v2.0.3/` – **ohne Prüfsumme** – und entpackt sie in `target/sherpa-onnx-prebuilt/`. Mit
`SHERPA_ONNX_LIB_DIR=<ordner>` lädt er nichts und linkt statisch
`sherpa-onnx-c-api, sherpa-onnx-core, kaldi-*, sherpa-onnx-fst*, kissfft-float, onnxruntime,
ssentencepiece_core, utf8proc` (+ `stdc++`/`c++`). Deshalb: Archiv selbst holen (SHA-256
gepinnt), `SHERPA_ONNX_LIB_DIR` setzen, `cargo build --locked` (Crate-Prüfsumme
`10f04396…` steht in `Cargo.lock` und wird gegen `pins.sh` geprüft); die CI bricht ab, falls
doch ein `sherpa-onnx-prebuilt`-Ordner entsteht. ONNX Runtime 1.28.2 steckt als
`libonnxruntime.a` in diesen Archiven (gebaut von csukuangfj/onnxruntime-libs, nicht von
Microsoft); ein eigener onnxruntime-Bau ist nicht vorgesehen. **Windows:** die Bibliotheken
sind mit `/MT` gebaut, das Modul braucht `RUSTFLAGS="-C target-feature=+crt-static"` (wie
`funkloch-wiki` unter Windows).

**Patches** (`patches/`, nur whisper.cpp): `01` schaltet im `whisper-server` den Endpunkt
`/load` ab (Modellpfad käme vom Aufrufer, eine unbrauchbare Datei beendet den Server) und
`--convert` (ruft ffmpeg über `system()`); `02` baut die armv9.2-/SME-Varianten nur, wenn der
Compiler sie kennt (GCC 11 auf Ubuntu 22.04 nicht). Netzfunktionen: whisper.cpp hat
`WHISPER_CURL` (aus, Standard aus); der Server lädt sonst nichts aus dem Netz.

**Selbsttest** (`selbsttest.sh`, je Plattform in der CI, macOS zusätzlich x86_64 unter Rosetta):
eSpeak gibt für „Guten Morgen“ `ɡˈuːtən mˈɔɾɡən` aus und liest UTF-8 über stdin
(„Schöne Grüße“); `whisper-server` startet auf 127.0.0.1 mit `ggml-tiny-q5_1.bin` (SHA-256
gepinnt) und erkennt `testdaten/probe-de.wav` (3,1 s, selbst erzeugt mit der CC0-Stimme
Thorsten, `testdaten/HERKUNFT.txt`); `/load` antwortet nicht mit 200; ein Rust-Testprogramm
(`selbsttest/`, eigener Workspace, **nicht** im Funkloch-Workspace) linkt sherpa-onnx statisch
und spricht mit der Piper-Stimme Thorsten (rhasspy/piper-voices, Revision gepinnt,
Minimal-Umwandlung `selbsttest/stimme.py` ohne `onnx`-Paket) aus eSpeak-Phonemen einen Satz;
die WAV wird wieder an `whisper-server` geschickt (Rundlauf).

**Lizenzen:** `lizenzen-sammeln.sh` erzeugt `LIZENZEN.txt` (im Repository als Stand, die CI
vergleicht) aus den Quellarchiven genau der Versionen, die sherpa-onnx 2.0.3 benutzt
(SHA-256 gepinnt): whisper.cpp/ggml, llamafile-sgemm, cpp-httplib, nlohmann/json, miniaudio,
stb_vorbis (alle MIT bzw. gemeinfrei/MIT-0) für `whisper-server`; sherpa-onnx, kaldi-native-
fbank, kaldi-native-io, kaldi-decoder, kaldi-hmm-gmm, kaldifst, OpenFst, simple-sentencepiece
(Apache-2.0), kissfft (BSD-3-Clause), utf8proc (MIT/Unicode), hclust-cpp (BSD-2-Clause),
nlohmann/json (MIT), Eigen (MPL-2.0, nur Header), ONNX Runtime (MIT) für das Modul. Dazu
`LIZENZEN-onnxruntime-Drittteile.txt` (ThirdPartyNotices aus dem PyPI-Paket onnxruntime
1.28.0, SHA-256 gepinnt – das Microsoft-Repository war beim Bau nicht erreichbar, 404).
**eSpeak NG ist getrennt ausgewiesen** (GPL-3.0-or-later, `espeak/COPYING`, `QUELLE.txt`);
`espeak-quellarchiv.sh` erzeugt `espeak-ng-<commit>.tar.gz` aus dem gepinnten Commit (gehört
als Datei zu jeder Veröffentlichung mit dem Sprach-Modul). Beides lädt die CI (Linux x86_64)
als Artefakt `sprache-lizenzen-und-espeak-quelle` hoch.

**Ergebnisse** (CI-Lauf, Größen ausgepackt):

Grün auf allen vier Plattformen in Lauf #5 (`sprache-bau`, 2026-12-02). Größen: `du` des
Ordners (Blockgröße je System verschieden); Testprogramm = Rust-Programm mit statisch
gelinktem sherpa-onnx + onnxruntime, also ungefähr der Anteil, den `funkloch-sprache` dadurch
wächst.

| Plattform | `whisper/` | `espeak/` (davon Daten) | Testprogramm | Abhängigkeiten |
|---|---|---|---|---|
| Linux x86_64 (Ubuntu 22.04) | 18,5 MiB (Server 1,0 MB + Bibl. + 14 CPU-Varianten) | 13,8 MiB (13,3) | 30 MB | glibc ≥ 2.34, libstdc++ (GLIBCXX 3.4.30) |
| Linux aarch64 (Ubuntu 22.04) | 7,1 MiB (6 CPU-Varianten bis armv8.6) | 13,8 MiB (13,3) | 27 MB | wie oben |
| macOS universal | 10,9 MiB (ein Programm: arm64 8,1 MB, x86_64 3,3 MB) | 14,1 MiB (13,1) | 39 MB (universal) | nur Systemframeworks; min. macOS 11.0 (arm64) / 10.15 (x86_64) |
| Windows x86_64 (MSVC) | 14,1 MiB (exe 1,1 MB + 10 CPU-Varianten) | 13,2 MiB (12,5) | 19 MB | nur Windows-Systembibliotheken, keine VC++-Laufzeit |

Selbsttest-Ausgabe (gleich auf allen Plattformen, macOS auch x86_64 unter Rosetta):
eSpeak `ɡˈuːtən mˈɔɾɡən`, `ʃˈøːnə ɡɾˈyːsə`; Spracheingabe (tiny) „Guten Morgen, der
Wasserspeicher in Keller reicht für Deitage.“; Vorlesen 45 Phoneme → 2,2–2,3 s Audio in
0,14–0,35 s, Rundlauf „Guten Morgen, das Wasser in Keller ist sauber.“ ggml wählte zur
Laufzeit `haswell` (Linux x86_64), `cascadelake` (Windows), `armv8.6_2` (Linux aarch64),
Metal (macOS arm64). Die eSpeak-Daten sind auf allen Plattformen bytegleich.

Offen/Risiken des Baus: Linux braucht glibc 2.34+ (Ubuntu 22.04, Debian 12; ältere Systeme
nicht); Intel-Macs ohne AVX2 (vor 2013) werden von `whisper-server` nicht unterstützt;
ONNX Runtime kommt als fremdgebaute Binärdatei (csukuangfj) – gepinnt, aber nicht
nachgebaut; Quelltextangebot für eSpeak muss bei jeder Veröffentlichung mitlaufen
(Quellarchiv in die Release-Dateien, Arbeitspaket Veröffentlichung).

## Modul (Arbeitspakete 3–6, Stand 2026-12-02)

`crates/funkloch-sprache` (Kürzel `sprache`, Version 0.1.0, MIT OR Apache-2.0), Texte in
`i18n/sprache.de.ftl`, Paketierskript `packaging/sprache/make-sprache-module.sh`. Noch
eingebunden in `packaging/module.list`, `release.yml` und den Katalog (Abschnitt „Einbindung“).

```
Browser ──HTTP──▶ funkloch-sprache (127.0.0.1, Freigabe-Pfad /sprache, schreibt = false)
                    ├─ POST /api/tts: Sätze → espeak/espeak-ng (je Teilsatz, stdin, 10 s) → IPA
                    │                 → NFD, Doppellaute → sherpa-onnx (statisch, Feature tts) → WAV
                    └─ POST /api/stt: Audio → (WAV | symphonia) → 16 kHz mono WAV
                                      → whisper/whisper-server (Kindprozess, 127.0.0.1:<frei>) → NDJSON
```

### Paketformate

Kein eigener Pakettyp: `accepts_packs = []`, der Launcher gibt jede Datei aller Pakete mit
`"module": "funkloch-sprache"` als `--pack` (wie beim Übersetzer). Das Modul erkennt die
Dateien am Namen; alles andere erscheint auf der Seite und in `/api/faehigkeiten` unter
„unbrauchbar“ mit Grund. Es gibt **keinen Zwischenspeicher** (die Dateien werden direkt aus
dem Paketordner gelesen), daher `data_dir = false` und kein Eintrag in `sicherung::AUSGELASSEN`.

**Erkennungsmodell** – die unveränderte ggml-Datei aus `huggingface.co/ggerganov/whisper.cpp`,
Revision `5359861c739e955e79d9a303bcbc70fb988958b1`. Der Name auf der Platte ist der letzte
Pfadteil der Adresse (ein `#datei=` ist nicht nötig). Erkennung: `ggml-<modell>.bin`, Stufe aus
dem ersten Namensteil (`tiny`/`base` = klein, `small` = mittel, `medium`/`large` = groß), `.en`
= nur Englisch; die Datei muss mit `lmgg` beginnen. Katalogeinträge (mechanisch):

| `id` | `name` (de) | `files[].url` | `sha256` | `size` |
|---|---|---|---|---|
| `sprache-erkennung-klein` | Spracherkennung klein | `https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base-q5_1.bin` | `422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898` | 59707625 |
| `sprache-erkennung-mittel` (Standard) | Spracherkennung mittel | `…/ggml-small-q5_1.bin` | `ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb` | 190085487 |
| `sprache-erkennung-gross` | Spracherkennung groß | `…/ggml-large-v3-turbo-q5_0.bin` | `394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2` | 574041195 |

Gemeinsam: `module` `funkloch-sprache`, `version` = erste 7 Zeichen der Revision (`5359861`),
`license` `MIT`, `source` `OpenAI Whisper, umgewandelt von whisper.cpp (huggingface.co/ggerganov/whisper.cpp)`,
`attribution` `Whisper: OpenAI (MIT)`, `group` `{"de": "Spracherkennung"}`, `order` mittel 0,
klein 10, groß 20. SHA-256 und Größe stehen bei Hugging Face in den Köpfen
`X-Linked-ETag`/`X-Linked-Size` der `resolve`-Adresse (LFS); für base/small an den Dateien
nachgerechnet.

**Stimme** – vier Dateien mit gemeinsamem Stamm = Piper-Name (`de_DE-kerstin-medium`), erzeugt
von `packaging/sprache/stimme-umwandeln.py` aus `rhasspy/piper-voices` (Revision und SHA-256 der
drei Eingaben in `packaging/sprache/stimmen.json`; das Skript prüft sie, nutzt nur die
Python-Standardbibliothek und erzeugt bytegleiche Ausgaben):

| Datei | Inhalt |
|---|---|
| `<stamm>.onnx` | Piper-Modell; Feld 14 (`metadata_props`) ersetzt durch `model_type=vits`, `comment=piper`, `language`, `voice` (eSpeak-Stimme), `version=1`, `has_espeak`, `has_g2pw=0`, `n_speakers`, `sample_rate` – in dieser Reihenfolge angehängt, der Rest bytegleich |
| `<stamm>.tokens.txt` | `<symbol> <id>` je Zeile aus `phoneme_id_map` (erste ID, ohne `\n`); Symbole aus mehreren Zeichen (Piper-1.5-Doppellaute `aɪ aʊ eɪ oʊ ɔɪ`) als Codepunkt ab U+E000 |
| `<stamm>.stimme.json` | Beschreibung, Format 1 (unten) |
| `<stamm>.MODEL_CARD.txt` | MODEL_CARD aus piper-voices, unverändert (auf der Lizenzseite gezeigt) |

`stimme.json` (Schlüssel sortiert): `format` (1), `stimme` (= Stamm), `sprache`
(Funkloch-Code wie beim Übersetzer, `de` … `zh-Hans`), `name` (Anzeigename), `phoneme`
(`espeak` oder `zeichen`), `espeak_stimme` (`-v` für eSpeak, nur `a–z 0–9 -`), `abtastrate`,
`sprecher`, `sprecher_standard`, `cluster` (`{"aɪ": "U+E000", …}`), `inferenz`
(`noise_scale`, `length_scale`, `noise_w`), `lizenz` (SPDX), `nennung` (Pflichttext),
`quelle` (`url`, `revision`, `sha256` der Eingaben, `piper_version`). Das Modul prüft streng
(unbekanntes `format` → „Funkloch Sprache aktualisieren“). Sprache, Anzeigename und Nennung
kommen aus der Beschreibung, nicht aus dem Dateinamen. Neue Stimme = Eintrag in
`stimmen.json` (`stimme`, `pfad`, `sprache`, `name`, `lizenz`, `nennung`, `sha256`), dann das
Skript (`--holen` lädt fehlende Eingaben); Pinyin-Stimmen (zh) lehnt es ab.

Ergebnis für die eingetragenen Stimmen (im Arbeitsordner erzeugt, nicht im Repository):

| Datei | Größe | SHA-256 |
|---|---|---|
| `de_DE-kerstin-medium.onnx` | 63222140 | `34060a4f68ef20b92dfc824746f31cae839b52fe1432039414e287147dcfe8cf` |
| `de_DE-kerstin-medium.tokens.txt` | 1008 | `d9cda511aa50e7bdfb83258ff24c58df701ca1ad339db1e1ab0e614d52e26fec` |
| `de_DE-kerstin-medium.stimme.json` | 1239 | `bd40ab0d972ec0f9d670ad4647ec2c30bd0129b4940c3d3a4c215f952747c4fb` |
| `de_DE-kerstin-medium.MODEL_CARD.txt` | 388 | `839e83403012b52b1507510f28da2e782654b25d618aa99cabae5ae1a5e1a3b3` |
| `en_US-ljspeech-medium.onnx` | 63531536 | `99f945d13fe503a68674380998b3ae6079bf47cee0c1336db3603e012acc01c6` |

Katalogeintrag einer Stimme: `id` `stimme-<sprache>-<name>` (`stimme-de-kerstin`), `name`
`{"de": "Stimme Deutsch (Kerstin)"}`, `version` = erste 7 Zeichen der piper-voices-Revision
(`670c4b3`), `language` = `sprache`, `license` = `lizenz`, `attribution` = `nennung`,
`source` `rhasspy/piper-voices, für Funkloch umgewandelt (packaging/sprache/stimme-umwandeln.py)`,
`group` `{"de": "Stimmen zum Vorlesen"}`, `files` = die vier Dateien in obiger Reihenfolge als
eigene Release-Dateien (Namen schon eindeutig, kein `#datei=` nötig) mit SHA-256 und Größe.
Türkisch: keine Stimme; Chinesisch: nicht umgesetzt (Begründung im Abschnitt „Einbindung“).
Umgesetzt wurde `version` = `670c4b3` (bei geänderter Umwandlung `-u<n>`), Adressen relativ,
siehe „Einbindung“.

### Bau ohne sherpa-onnx und mit

- **Normaler Workspace-Bau** (`cargo build/test/clippy --workspace`, CI-Job `check`): ohne
  Feature `tts`. `sherpa-onnx-sys` ist eine *optionale* Abhängigkeit – sie steht in
  `Cargo.lock` (Prüfsumme `10f04396…` wie in `pins.sh`), wird aber weder gebaut noch lädt sie
  etwas. Das Modul läuft vollständig, nur `POST /api/tts` antwortet 501 „nicht eingebaut“,
  `/api/faehigkeiten` meldet `vorlesen.eingebaut = false`.
- **Mit Vorlesen:** `packaging/sprache/sherpa-holen.sh <plattform> <ordner>` (SHA-256 gepinnt),
  dann `SHERPA_ONNX_LIB_DIR=<ordner>/lib cargo build -p funkloch-sprache --features tts
  --release --locked`. Ohne die Variable bricht `build.rs` dieses Crates mit Anleitung ab
  (sonst lüde `sherpa-onnx-sys` ungeprüft von GitHub). **Windows:** zusätzlich
  `RUSTFLAGS="-C target-feature=+crt-static"` (Bibliotheken mit `/MT`) und in Git-Bash
  `CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER=<pfad>/link.exe`. `.cargo/config` kennt keine
  Einstellungen je Paket; das gehört deshalb in den Workflow-Schritt für dieses Programm.
- **CI:** neuer Job `sprache-tts` in `ci.yml` (Linux x86_64, macOS arm64, Windows): sherpa-onnx
  holen (Cache auf `pins.sh`), `clippy` und `test -p funkloch-sprache --features tts --locked`,
  Abbruch, falls ein `sherpa-onnx-prebuilt`-Ordner entsteht.
- Größe (macOS arm64, Release mit sherpa-onnx): Programm 19,7 MB; Archiv
  `funkloch-sprache-macos-aarch64.tar.gz` 17 MB, ausgepackt 40 MB (mit whisper-server und eSpeak).

### Schnittstellen

Befehlszeile wie die anderen Module: `--bind --port --pack … --lang --base-path --daten`
(angenommen, nicht benutzt), dazu `--whisper <pfad>`, `--espeak <pfad>` (Standard
`whisper/whisper-server`, `espeak/espeak-ng` neben dem Programm, eSpeak-Daten in
`espeak/espeak-ng-data`), `--threads` (Standard halbe Kernzahl, 1–4), `--zeitlimit` (je
Erkennung, Standard 600 s), `--leerlauf` (Standard 300 s). Signalwache vor der `ready`-Zeile;
Ende bei SIGTERM, geschlossenem stdin oder verschwundenem Elternprozess.

- `GET /health` – Version, Zahl der Modelle/Stimmen, `whisper.laeuft/starts/pid`, geladene Stimme.
- `GET /api/faehigkeiten` – `spracheingabe` (`bereit`, `programm`, `modelle[]` mit `stufe`,
  `mb`, `passt`, `erlaubt`; `standard`, `sprachen[]`, `max_mb` 20, `max_sekunden` 600,
  `formate`), `vorlesen` (`eingebaut`, `espeak`, `sprachen[]` mit `status`
  `bereit|fehlt|nicht-verfuegbar`, `grund`, `stimmen[]` samt `lizenz`/`nennung`; `max_zeichen`
  5000, `tempo` [0,5, 2]), `fern`, `unbrauchbar[]`. Andere Module fragen das vor Knöpfen ab.
- `POST /api/tts` – JSON `{"text", "sprache", "stimme"?, "tempo"?}` → `audio/wav` (16 Bit mono,
  Abtastrate der Stimme), Köpfe `X-Funkloch-Saetze`, `-Dauer-Ms`, `-Rechenzeit-Ms`,
  `-Gesamt-Ms`, `-Stimme`. Fehler als JSON `{"fehler","schluessel","detail"}`: 400, 409 (keine
  Stimme, `sp-tr-keine-stimme`, `sp-zh-noch-nicht`), 413 (> 5000 Zeichen), 422 (nichts
  Lesbares), 500 (eSpeak fehlt/Fehler), 501 (ohne `tts`), 503 mit `Retry-After: 3`, 504
  (eSpeak-Zeitlimit). Die Oberfläche schickt Stücke von ≤ 400 Zeichen (ganze Sätze) und spielt
  sie nacheinander; so bleibt jede Antwort weit unter den 30 s der Freigabe.
- `POST /api/stt?sprache=<code>|auto&modell=klein|mittel|gross|auto` – Körper = Audio
  (`Content-Type` `audio/*`, `video/*` oder `application/octet-stream`), höchstens 20 MB und
  10 Minuten. Vorabfehler als JSON (400, 403 `fehler-gross-nur-hier`, 409 kein Modell, 413,
  500 whisper-server fehlt, 503). Sonst sofort 200 `application/x-ndjson`:
  `{"art":"status","status":"umwandeln|wartet|erkennt"}` (bei jedem Wechsel und alle 5 s als
  Lebenszeichen), zuletzt `{"art":"ergebnis","text","sprache","sekunden","ms","modell","stille"}`
  oder `{"art":"fehler","schluessel","text","detail"}`.
- Schutz: Host-Prüfung, eigener Kopf `X-Funkloch-Sprache: 1`, Inhaltstyp, `Origin` gegen
  `Host` bzw. `X-Forwarded-Host` (nur solange das Modul auf Loopback lauscht),
  `Sec-Fetch-Site`; CSP wie beim Übersetzer plus `media-src blob:` (Wiedergabe). „Fern“ =
  Anfrage mit `X-Forwarded-Host` oder von außerhalb des Rechners: dort ist „groß“ gesperrt und
  wird automatisch nie gewählt. Je Art ein Auftrag in Arbeit, zwei wartend.
- **Nichts gespeichert:** Audio und Text nur im Speicher; eSpeak bekommt den Text über stdin,
  whisper-server die WAV über Loopback und liest sie im Speicher (`--convert` ist
  abgeschaltet, nur dann schriebe er eine temporäre Datei). Ein Test prüft, dass `TMPDIR` und
  der Datenordner leer bleiben.

### Kindprozesse

- **whisper-server:** gestartet bei der ersten Erkennung (`--host 127.0.0.1 --port <frei> -m
  <modell> -t <threads> -nt`), bereit bei `GET /health` = 200 (höchstens 180 s). Anderes Modell
  = Neustart. Absturz (Verbindung bricht ab) → `fehler-absturz` mit letzter Fehlerzeile, die
  nächste Anfrage startet neu; Hänger → nach `--zeitlimit` beendet, `fehler-zeitlimit`;
  Ladefehler → `fehler-laden`. Nach `--leerlauf` ohne Arbeit beendet. Unter Unix sitzt ein
  Hüter dazwischen (dasselbe Programm mit `--hueter`, aus Funkloch KI), gestartet aus einem
  dauerhaft laufenden Thread (wegen `PR_SET_PDEATHSIG` unter Linux); endet das Modul – auch mit
  `kill -9` –, endet whisper-server mit (getestet). Windows: Job-Objekt. Der Server hat keinen
  API-Schlüssel (whisper.cpp kennt keinen): andere Programme auf demselben Rechner könnten ihn
  auf seinem zufälligen Port erreichen; `/load` ist abgeschaltet.
- Modellwahl „automatisch“: das größte Modell, dessen geschätzter Bedarf (Dateigröße × 1,3 +
  450 MiB) höchstens die Hälfte des Arbeitsspeichers ist und – wo ermittelbar – frei ist; sonst
  das kleinste.
- **eSpeak NG:** je Teilsatz ein Aufruf `espeak-ng --path=<espeak> -q --ipa -b 1 -v <stimme>`,
  Text über stdin, Ausgabe höchstens 64 KiB, Zeitlimit 10 s (dann `kill`), kein Dauerprozess.
  Sprachwechsel-Marken `(en)` werden entfernt.
- **sherpa-onnx:** eine Stimme geladen (beim ersten Vorlesen, ~0,3 s), nach dem Leerlauf entladen.

### Audioformate

| Format | Weg | Stand |
|---|---|---|
| WAV PCM 8/16/24/32 Bit, Float 32, Extensible, beliebige Rate/Kanäle | eigener Leser | getestet |
| M4A/AAC (iOS-Aufnahme) | Browser, sonst symphonia (`isomp4`+`aac`) | Server-Weg mit `afconvert`-Datei getestet |
| MP3, FLAC, Ogg Vorbis | Browser, sonst symphonia | eingebaut, nicht mit echten Dateien geprüft |
| WebM/Ogg **Opus** (Android, Chrome-Aufnahme) | **nur** Browser (`decodeAudioData`) | Server meldet `fehler-audio-opus`; `symphonia-opus` (0.1, eine Person) bewusst nicht |
| Umrechnung | Mittel der Kanäle, gefensterter Sinc (Hann) auf 16 kHz | Test: 12-kHz-Anteil verschwindet, 1 kHz bleibt |

Stille (Effektivwert < 0,002) geht nicht an Whisper (`"stille": true`), weil Whisper dann gern
Text erfindet.

### Oberfläche

Zwei Bereiche nebeneinander (schmal untereinander), Design „Topografie“. **Diktieren:**
Sprache (Standard Deutsch, oder „Automatisch erkennen“), Erkennung (automatisch oder Stufe;
„groß“ fern gesperrt). Mit `isSecureContext` und `MediaRecorder` Knopf „Aufnehmen“ (Uhr, Ende
nach 10 min), sonst Hinweis und `<input type=file accept="audio/*" capture>` „Aufnehmen oder
Datei wählen“. Jede Aufnahme/Datei: `decodeAudioData` → `OfflineAudioContext(1, n, 16000)` →
WAV in JS → Upload; scheitert das, geht die Datei unverändert an den Server. Text erscheint
(angehängt, bearbeitbar), „Kopieren“ (Zwischenablage, sonst `execCommand`). **Vorlesen:**
Textfeld mit Zähler, Sprache/Stimme nur aus vorhandenen Stimmen, Tempo 0,5–2, Vorlesen/Stopp
(stückweise, das nächste Stück wird schon geholt), Nennung der Stimme, Hinweise zu fehlenden
und nicht verfügbaren Sprachen. Ohne Modell bzw. Stimme erklärt die Seite, was im Katalog zu
laden ist.

### Echter Durchgang (Mac, M3 Pro, Release-Bau mit sherpa-onnx, whisper-server mit Metal)

Text: „Seit heute Morgen ist der Strom im ganzen Viertel ausgefallen. Bitte bringen Sie
Taschenlampen, warme Decken und Trinkwasser zum Gemeindehaus. Dort gibt es ab zwölf Uhr warmen
Tee und Suppe. Wer Hilfe braucht, meldet sich bei der Feuerwehr unter der Nummer eins eins zwei.“

- Vorlesen (Kerstin): 4 Sätze → 14,5 s Audio; erster Aufruf 0,79 s gesamt (Stimme laden
  0,32 s), danach 0,43 s (Rechnen 0,39 s, eSpeak ~50 ms). Modul-RSS 9 MB ohne, ~300 MB mit
  geladener Stimme. Die Ausgabe schwankt von Lauf zu Lauf leicht (Rauschanteil der Stimme).
- Rundlauf WAV → Spracheingabe „mittel“: 0,6–0,75 s (Kaltstart des whisper-server mit Laden
  1,3–4,7 s; whisper-server RSS ~400 MB): „Seit heute Morgen ist der Strom im ganzen Viertel
  ausgefallen. Bitte beingen Sie Taschenlampen, warme Decken und die Inquersation Gemeinde aus.
  Dort gibt es ab 12 Uhr warmen Tier und Suppe. Wer Hilfe braucht, meldet sich bei der
  Feuerwehr unter der Nummer 112.“ (anderer Lauf: „… und den Quasser zum Gemeinde aus … warmen
  Tee …“). „klein“: 0,62 s, mehr Fehler („Nummer 1 und 1, 2“).
- Dieselbe Aufnahme als M4A (AAC, 61 KB, `afconvert`, vom Server mit symphonia dekodiert):
  0,81 s, „… Bitte beinzen Sie … und die Inquersation Gemeinde aus … warmen Tee und Suppe. Wer
  hilft, beaucht, …“.
- Im echten Chrome (127.0.0.1): Datei → `decodeAudioData` → 16-kHz-WAV → Upload → Text kam
  wörtlich („Guten Morgen. Das Wasser im Keller ist sauber.“); Vorlesen spielte zweiteilig ab
  (CSP `media-src blob:` genügt). Ohne Klick der Nutzerin blockiert der Browser die
  Wiedergabe (Meldung „konnte den Ton nicht abspielen“).
- Fehlerbild wie in der Machbarkeit: „Trinkwasser“, „Gemeindehaus“, „bringen“ spricht die
  Stimme undeutlich; Zahlen kommen als Ziffern.

### Einbindung (Stand 2026-12-02)

**Modulliste:** `funkloch-sprache|sprache|Funkloch Sprache|Spracheingabe und Vorlesen, offline auf diesem Rechner.|-|packaging/licenses/schriften-modul.txt|packaging/sprache/make-sprache-module.sh|je-architektur`,
`min_launcher = "0.4.0"` (Symbol, Bereitschafts-Punkt und Paketanzeige der Bibliothek; die
Paketübergabe allein ginge früher). Archiv: Programm, `module.toml`, `LICENSE-*`,
`THIRD-PARTY-LICENSES.txt` (Rust + Schriften), `LIZENZEN.txt`, `LIZENZEN-onnxruntime-Drittteile.txt`
(jetzt Pflicht, `FUNKLOCH_SPRACHE_LIZENZEN`), `whisper/`, `espeak/` (mit `COPYING` und `QUELLE.txt`
getrennt ausgewiesen).

**Release-Workflow** (`.github/workflows/release.yml`):

- Job `sprache-dateien` (einmal, Ubuntu 22.04): `quellen-holen.sh`, `lizenzen-sammeln.sh` (mit
  `LIZENZEN.txt` im Repository verglichen), `espeak-quellarchiv.sh`, alle Stimmen mit
  `stimme-umwandeln.py --holen` (Eingaben im Zwischenspeicher, SHA-256 immer geprüft). Release-Dateien:
  `espeak-ng-<commit>.tar.gz`, `funkloch-sprache-LIZENZEN.txt`,
  `funkloch-sprache-LIZENZEN-onnxruntime-Drittteile.txt`, 36 Stimmen-Dateien (582 865 561 Byte).
  Für die Bau-Jobs: Stimme Kerstin und die Drittteile (Artefakt `sprache-bau`).
- Je Plattform im Job `build`: `whisper-bauen.sh` und `espeak-bauen.sh` (macOS je Architektur,
  eSpeak-Daten für x86_64 aus dem arm64-Bau), `sherpa-holen.sh`, dann
  `cargo build -p funkloch-sprache --features tts --locked` mit `CARGO_TARGET_DIR=target/sprache-tts`
  (Windows `RUSTFLAGS=+crt-static` und MSVC-Linker nur für diesen Bau, macOS `MACOSX_DEPLOYMENT_TARGET`
  11.0/10.15); das Programm ersetzt das aus dem normalen Bau. Abbruch bei `sherpa-onnx-prebuilt`,
  bei Bibliotheken außerhalb des Systems (macOS) bzw. VC++-Laufzeit (Windows); Linux meldet
  GLIBC/GLIBCXX. Zwischenspeicher nur mit exaktem Schlüssel.
- Nach dem Packen: **Prüfung des ausgepackten Archivs** mit `packaging/sprache/modul-pruefen.py`
  (Start wie der Launcher, `/health`, `/api/faehigkeiten` ohne unbrauchbare Dateien, Satz „Guten
  Morgen. Das Wasser im Keller ist sauber.“ mit Kerstin vorlesen, mit `ggml-base-q5_1` wiedererkennen,
  „morgen“ und „wasser“ müssen vorkommen); macOS x86_64 unter Rosetta.
- Katalog: `packaging/sprache/release-dateien.py --pruefen dist` (jede Stimmen-Datei liegt vor und
  passt zu SHA-256/Größe der Vorlage), dann `funkloch-pack packs --base-url
  https://github.com/<repo>/releases/download/<tag>/` – genau wie die Modul-Archive. Im Probelauf
  steht dort der Platzhalter-Tag `probelauf`.

**Stimmen-Adressen und -Versionen.** In `catalog/catalog.base.json` steht je Stimmen-Datei nur der
Dateiname (relativ). SHA-256 und Größe stehen fest im Repository (`stimmen.json`, `ausgabe`), weil
die Umwandlung bytegleich ist (zweimal erzeugt und verglichen; der Workflow bricht bei Abweichung
ab). `version` = erste 7 Zeichen der piper-voices-Revision (`670c4b3`), bei geänderter Umwandlung
`670c4b3-u<n>` (`umwandlung` in `stimmen.json` anheben) – der Launcher lädt eine Stimme also nur
neu, wenn sich Quelle oder Umwandlung ändern. **Nachteil:** Jedes Release lädt die ~583 MB Stimmen
erneut hoch, und die Adressen wechseln mit dem Tag (ältere Kataloge zeigen auf die Dateien ihres
eigenen Releases, die bestehen bleiben). **Bessere Alternative (nicht umgesetzt):** ein eigenes,
selten erneuertes Release `stimmen-<datum>` mit festen Adressen, erzeugt von einem Workflow
`stimmen.yml` per `workflow_dispatch` (Umwandlung + Upload); die Vorlage trüge dann absolute
Adressen, `release.yml` müsste die Stimmen nicht mehr anfassen. Nachteil dort: ein zweites Release
in der Liste, das nicht „latest“ werden darf (`--latest=false`), und ein manueller Schritt bei neuen
Stimmen.

**Katalog** (`packaging/sprache/katalog-erzeugen.py`, Quellen `erkennung.json` und `stimmen.json`;
`--pruefen` vergleicht, Test `pakete::tests::katalog_passt_zu_listen_und_modul` im Modul und
`base_template_is_valid` in `funkloch-core`): `sprache-erkennung-mittel` (empfohlen, `order` 0,
190 MB, ~0,8 GB RAM), `-klein` (59,7 MB, ~0,5 GB), `-gross` (574 MB, ~1,3 GB, nur am Rechner selbst),
Gruppe „Spracherkennung“; neun Stimmen in der Gruppe „Stimmen zum Vorlesen“ (Deutsch zuerst).

**Stimmen** (alle `rhasspy/piper-voices` @ `670c4b3`, medium, 22,05 kHz; Eingaben gegen den
Vorschlag `vorarbeit/stimmen-vorschlag.json` und die Hugging-Face-Köpfe geprüft: LFS-SHA-256 der
`.onnx`, Git-Blob-SHA-1 von `.onnx.json` und `MODEL_CARD`). Rundlauf = vorgelesen vom Modul,
erkannt mit „mittel“ (Satz „Bitte bringen Sie warme Decken und Trinkwasser zum Gemeindehaus.“ bzw.
Übersetzung), Wortfehler grob (Groß/Klein und Satzzeichen ignoriert):

| Sprache | Stimme | Paket | Lizenz | Rundlauf | Hinweis |
|---|---|---|---|---|---|
| de | `de_DE-kerstin-medium` | 63,2 MB | MIT AND CC-BY-4.0 | 6/9 („be ihnen“, „in Quaster“, „Gemeinde aus“); „Guten Morgen. Das Wasser im Keller ist sauber.“ fehlerfrei (auch „klein“) | |
| en | `en_US-ljspeech-medium` | 63,5 MB | MIT | 0/11 | |
| fr | `fr_FR-siwis-medium` | 63,2 MB | MIT AND CC-BY-4.0 | 1/13 | |
| es | `es_ES-sharvard-medium` | 76,8 MB | MIT AND CC-BY-3.0 AND CC-BY-4.0 | 0/10 | Sprecherin 1 („F“): F0 210 Hz, Sprecher 0 zum Vergleich 126 Hz |
| it | `it_IT-paola-medium` | 63,2 MB | MIT AND CC-BY-4.0 | 1/10 | |
| pl | `pl_PL-gosia-medium` | 63,2 MB | MIT AND CC-BY-4.0 | 4/10 (Endungen) | |
| uk | `uk_UA-lada-medium` | 63,2 MB | MIT AND Apache-2.0 AND CC-BY-4.0 | 4/11 („тепліков дритапитну“) | **arbeitet mit eSpeak (`uk`), nicht mit Zeichen** |
| ru | `ru_RU-denis-medium` | 63,2 MB | MIT | 6/10 (ё/е, Endungen, „пить его в“) | |
| ar | `ar_JO-clartts-medium` | 63,2 MB | MIT AND CC-BY-4.0 | 4/10 | **Beta**: Hinweis in Katalog und Oberfläche |

Hörproben (WAV, nicht im Repository): `…/scratchpad/hoerproben/modul/<sprache>.wav`. Der Klang ist
weiterhin ungehört. Der Weg `phoneme = zeichen` bleibt ungeprüft: Keine der gewählten Stimmen
nutzt ihn (auch `lada` hat `phoneme_type` eSpeak).

**Chinesisch: nicht umgesetzt.** Der saubere Weg (eigenes Lexikon nur aus pypinyin, MIT) bräuchte
im Modul einen zweiten Eingabeweg (Text + Lexikon über das Frontend von sherpa-onnx statt
Phonem-Codepunkten, Token als Klartext statt Codepunkten), in der Umwandlung eine gepinnte
Fremdbibliothek (pypinyin; bisher nur Standardbibliothek, bytegleiche Ausgabe) und für Zahlen
eine eigene Umsetzung, weil die Regeldateien (`number.fst` usw.) unklarer Herkunft ausscheiden;
der Rundlauf war zudem mäßig (CER 12–19 %). Das ist kein überschaubarer Aufwand in diesem
Arbeitspaket. Türkisch: weiterhin keine Stimme.

**Probelauf** (Zweig `release-probe`, Lauf #18, 2026-12-02; davor #16: Stimme abgeschnitten
geladen → Laden mit Längenprüfung und Wiederholung, #17: Windows-`\r` in der erwarteten
Prüfsumme): alle vier Plattformen bauen alle Module, Katalog-Schritt grün. macOS musste einmal
neu angestoßen werden (GitHub hatte keinen Runner frei, nicht unser Fehler). Dauer: `sprache-dateien`
1 min, Linux x86_64 5 min, Linux aarch64 6 min, Windows 23 min, macOS 16 min, Katalog 1 min.
Prüfung der ausgepackten Archive mit Kerstin und „klein“: Linux x86_64, Windows, macOS arm64 und
macOS x86_64 (Rosetta) wörtlich „Guten Morgen. Das Wasser im Keller ist sauber.“, Linux aarch64
„tut morgen, das Wasser im Keller ist sauber.“ GLIBC: Linux x86_64 2.34 (GLIBCXX 3.4.30), Linux
aarch64 (Ubuntu 24.04 wie alle Release-Bauten dort) whisper-server 2.38/GLIBCXX 3.4.32,
Programm 2.39. macOS minos 11.0 (arm64) / 10.15 (x86_64), nur Systembibliotheken. Archiv
macOS arm64 17,1 MB (ausgepackt 41 MB). Release-Dateien von Sprache zusätzlich zu den Archiven:
603 MB (Stimmen 582,9 MB, eSpeak-Quellarchiv 20,3 MB, Lizenzen 0,4 MB).

Ungeprüft: echte Windows-/Linux-Rechner außerhalb der CI, echtes Mikrofon, Handys über die
Freigabe, schwache x86-Rechner.

## Anbindung an den Übersetzer (Arbeitspaket 7, umgesetzt)

Ausführlich in `docs/uebersetzer.md`, Abschnitt „Diktieren und Vorlesen“. Kurz:

- Wie im Entwurf oben: **Server zu Server.** Der Übersetzer bekommt vom Launcher
  `--sprache-url <ready-Adresse>` (eingebaute Helfer-Vorgabe wie KI → Wiki) und bietet
  `GET /api/sprache/faehigkeiten`, `POST /api/sprache/tts`, `POST /api/sprache/stt` als schmale
  Weiterleitung an `/api/faehigkeiten`, `/api/tts`, `/api/stt` (Kopf `X-Funkloch-Sprache: 1`,
  NDJSON Zeile für Zeile, gleiche Grenzen; über die Freigabe setzt er `X-Forwarded-Host`, damit
  „groß“ hier gesperrt bleibt). Funkloch Sprache selbst ist dafür unverändert.
- Der Launcher **startet Funkloch Sprache mit**, wenn man den Übersetzer startet und Sprache
  installiert ist und Pakete hat (ohne Browserfenster, erst Sprache, dann der Übersetzer).
  Startet es später, bietet die Bibliothek „Neu starten, um Funkloch Sprache zu nutzen“ an.
- Die Ton-Bausteine der Oberfläche (Aufnahme, Umwandlung in 16-kHz-WAV, NDJSON, Sätze,
  Vorleser) stehen jetzt in `crates/funkloch-core/web/ton.js`; diese Oberfläche und der
  Übersetzer liefern sie als `static/ton.js` aus.

## Versuchsdateien

Nicht im Repository, nur im Arbeitsordner der Sitzung (`…/scratchpad/sprache/`): Quellen,
Bauten, Modelle, Testaudio, Ergebnisse (`results/`), Skripte (`scripts/`: `stt.sh`, `wer.py`,
`tts-phon.c`, `umwandeln.py`, `phonem.py`, `tts.sh`).
