# Funkloch Sprache – Machbarkeit und Entwurf (Stand 2026-12-02)

Noch **kein Modul-Code**. Diese Seite hält fest, was geprüft wurde, was auf einem Mac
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
| `stimme-de-thorsten`, `stimme-en-ljspeech`, `stimme-fr-siwis`, `stimme-es-davefx`, `stimme-it-paola`, `stimme-pl-darkman`, `stimme-ru-denis`, `stimme-uk-ukrainian-tts`, `stimme-ar-clartts`, `stimme-zh-chaowen` | umgewandelte Piper-Stimme (`model.onnx`, `tokens.txt`, `cluster.json`, MODEL_CARD; zh + Lexikon/FST) | je ~60 MiB (medium fp32), zh ~63 MiB |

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
   und Vorlesen; Handytest über die Freigabe.
7. **Anbindung:** Launcher reicht `--sprache-url` weiter; Übersetzer „Vorlesen“/„Diktieren“.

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

## Versuchsdateien

Nicht im Repository, nur im Arbeitsordner der Sitzung (`…/scratchpad/sprache/`): Quellen,
Bauten, Modelle, Testaudio, Ergebnisse (`results/`), Skripte (`scripts/`: `stt.sh`, `wer.py`,
`tts-phon.c`, `umwandeln.py`, `phonem.py`, `tts.sh`).
