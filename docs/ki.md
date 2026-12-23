# Funkloch KI (`funkloch-ki`)

KI-Chat, der vollständig auf dem eigenen Rechner läuft. Ein kleines Rust-Programm
(ohne tokio) startet einen lokalen HTTP-Server mit eingebetteter Oberfläche und
reicht Fragen an `llama-server` aus llama.cpp weiter, der als Kindprozess nur auf
127.0.0.1 lauscht. Nichts verlässt den Rechner: keine Telemetrie, keine Cloud-API,
kein Nachladen aus dem Internet (`llama-server --offline`, strenge CSP).

Stand: 30.11.2026. Modulversion **0.1.0** (eigener Versionsstand, unabhängig von
Launcher und anderen Modulen; `[package.metadata.funkloch] min_launcher = "0.2.0"`
in `crates/funkloch-ki/Cargo.toml`). `/health` und `--version` melden diese
Version; für Testbuilds lässt sie sich beim Bauen über die Umgebungsvariable
`FUNKLOCH_KI_VERSION_OVERRIDE` ersetzen.

## Aufruf (Modul-Schnittstelle, FUNKLOCH.md §6)

```
funkloch-ki --bind 127.0.0.1 --port 0 --pack <datei-oder-ordner> … --lang de \
            [--base-path /ki] [--wiki-url http://127.0.0.1:<port>/] \
            [--server-url http://127.0.0.1:11434/v1] [--llama-server <pfad>]
```

- `--pack` mehrfach: `.gguf`-Datei oder Ordner (alle `.gguf` darin). Bild-Projektoren
  (`mmproj-*`), Vorhersageköpfe (`mtp-*`) und Teile 2…n geteilter Dateien
  (`-00002-of-00003.gguf`) werden übersprungen, kaputte Dateien mit Meldung auf stderr.
  Name, Lizenz und Maße kommen aus den GGUF-Metadaten (eigener kleiner Leser, `gguf.rs`).
- Auf stdout genau eine Zeile `{"event":"ready","url":"http://127.0.0.1:<port>/"}` –
  sofort, das Modell wird **erst bei Bedarf** geladen (beim ersten Tippen bzw. Senden),
  so bleibt die 20-s-Wartezeit des Launchers unproblematisch.
- `GET /health` → `{"status":"ok","version":"0.1.0"}`.
- Beenden: SIGTERM/SIGINT, Ende einer stdin-Pipe, Wegfall des Elternprozesses (Unix) –
  jeweils wird `llama-server` mitbeendet (siehe unten), dann Ende mit Code 0.
- Host-Prüfung wie bei der Karte (nur `localhost`/Loopback mit richtigem Port; bei
  `--bind 0.0.0.0` zusätzlich IP-Adressen), sonst 403.
- `--base-path`: wie Wiki/Karte – Seiten tragen `<base href>`, alle Adressen sind relativ,
  Adressen mit Präfix werden ebenfalls angenommen. Geprüft mit einem Test-Proxy.
  Die gestreamte Chat-Antwort kommt als `Transfer-Encoding: chunked` (geht nicht anders).
- `--server-url`: vorhandener OpenAI-kompatibler Server (Ollama, LM Studio, ein eigener
  llama-server). Nur `http://` zu `localhost` oder IP-Adressen aus Loopback/privaten
  Netzen (RFC 1918, Link-Local, IPv6 ULA) – keine Namen, keine Zugangsdaten in der URL,
  kein Proxy aus der Umgebung, keine Weiterleitungen. Die Modelle kommen dann von
  `GET …/models`; `--pack` wird ignoriert.
- `--wiki-url`: laufendes Funkloch Wiki zum Nachschlagen (gleiche Adressregeln).

HTTP-Schnittstelle der Oberfläche: `GET /api/status`, `POST /api/laden`
(`{"modell","trotzdem"}`), `POST /api/entladen`, `POST /api/chat` (NDJSON-Strom),
`POST /api/abbrechen`. Alle `POST` brauchen `Content-Type: application/json` und den
Kopf `X-Funkloch-KI: 1`; `Origin` und `Sec-Fetch-Site` müssen zur eigenen Herkunft
passen; hinter „Funkloch Freigabe“ gilt dafür auch deren `X-Forwarded-Host` (mit
`X-Forwarded-Proto`), aber nur wenn die KI nicht im Heimnetz lauscht (`--lan` aus).
Damit kann eine fremde Webseite im selben Browser keine Anfragen auslösen
(kein „einfacher“ CORS-Request möglich, Vorabprüfungen werden nie erlaubt).

## Technikentscheidung

| Variante | Geschwindigkeit | Bauaufwand (4 Plattformen) | Größe | Lizenz | Wartung |
|---|---|---|---|---|---|
| (a) `llama-server` aus den offiziellen llama.cpp-Releases als Kindprozess | Metal auf Apple Silicon, CPU-Varianten mit Laufzeit-Auswahl (AVX2/AVX-512/…, ARM-Varianten) | keiner – fertige, signierte (macOS arm64 ad hoc) Dateien je Plattform | 13–20 MB je Modul-Archiv | MIT (+ MIT/BSD/gemeinfrei, Windows: LLVM-OpenMP Apache-2.0) | Version tauschen = Tag + 6 Prüfsummen ändern |
| (b) llama.cpp per Rust-Bindings einkompiliert | wie (a) | hoch: C++/CMake je Ziel, Metal-Shader, Windows-MSVC, Linux-ARM in CI; Bindings hinken llama.cpp hinterher | ähnlich | MIT | Bindings-Updates + eigene Build-Pflege |
| (c) reine Rust-Inferenz (candle, mistral.rs) | deutlich langsamer auf CPU, GGUF-Abdeckung neuer Modelle (Gemma 4, Ministral 3) lückenhaft | mittel | ähnlich | MIT/Apache | Modellunterstützung hängt am Projekt |
| (d) vorhandenes Ollama/LM Studio | wie deren Technik | keiner | 0 | – (Nutzer installiert selbst) | – |

**Entschieden: (a) als Standard, (d) als Option `--server-url`.** Die Erwartung des
Auftraggebers hat sich bestätigt: llama.cpp veröffentlicht inzwischen neben den
täglichen Builds stabile Versionen (derzeit v1.2.0 vom 16.12.2026 = Build **b13368**) mit
fertigen Dateien für alle Zielplattformen außer Intel-Macs (siehe unten). (b) würde nur die Prozessgrenze sparen,
kostet aber viel CI-Aufwand; (c) ist für Laien zu langsam; (d) setzt eine zusätzliche
Installation voraus und bleibt deshalb Option. Ein Absturz im Modell reißt bei (a)
außerdem nicht die Oberfläche mit (der Nutzer bekommt eine Meldung, das Modell wird
beim nächsten Senden neu geladen).

Vulkan (Grafikkarte) gibt es als **eigenes Zusatzpaket** neben der CPU-Variante
(`funkloch-ki-<plattform>-vulkan`, für Linux x86_64/aarch64 und Windows x86_64): Die
Dateien sind größer (Linux x86_64 31,6 MB statt 17,9 MB, Windows 33,1 MB statt 19,4 MB;
allein `libggml-vulkan.so` ist 44 MB entpackt), und sie brauchen einen Grafiktreiber mit
Vulkan. Das Paket enthält dieselben Dateien wie die CPU-Variante plus das Vulkan-Backend
(`libggml-vulkan.so` / `ggml-vulkan.dll`); der Vulkan-Loader (`libvulkan.so.1` /
`vulkan-1.dll`) wird nicht mitgeliefert, er kommt mit dem Treiber. Ohne passenden Treiber
rechnet auch diese Variante laut llama.cpp-Quelltext auf dem Prozessor (die CPU-Backends
liegen im Paket). **Nicht auf echter Hardware getestet:** weder der Start mit Treiber noch
der Rückfall ohne Treiber noch die Geschwindigkeit; auf integrierter Grafik bringt Vulkan
oft nichts. Die CPU-Variante bleibt die robuste Standardwahl.

### llama.cpp b13368 (v1.2.0) – gepinnte Dateien

Quelle: <https://github.com/ggml-org/llama.cpp/releases/tag/b13368> (= v1.2.0). SHA-256 von
GitHub veröffentlicht (Asset-„digest“) und beim Laden selbst nachgerechnet
(`packaging/ki/llama-holen.sh` bricht sonst ab).

**Intel-Macs** bleiben auf b12977 (v1.1.1 vom 04.12.2026): llama.cpp liefert seit dem
11.12.2026 keine fertige Datei mehr für macOS x86_64 (ggml-org/llama.cpp#34402). Für neuere
Stände müsste Funkloch dort selbst bauen oder die Plattform aufgeben.

| Plattform | Release-Datei | Größe | SHA-256 | Modul-Archiv (gemessen) |
|---|---|---|---|---|
| macos-aarch64 | `llama-b13368-bin-macos-arm64.tar.gz` | 17,6 MB | `615d6109…8b066c` | 14,1 MB |
| macos-x86_64 | `llama-b12977-bin-macos-x64.tar.gz` | 12,8 MB | `3c8fd1a9…ce83a0f` | 13,1 MB |
| linux-x86_64 | `llama-b13368-bin-ubuntu-x64.tar.gz` | 24,5 MB | `20bc773e…7358ba83` | 19,8 MB |
| linux-aarch64 | `llama-b13368-bin-ubuntu-arm64.tar.gz` | 19,9 MB | `d8d87879…51494580` | 15,5 MB |
| windows-x86_64 | `llama-b13368-bin-win-cpu-x64.zip` | 27,4 MB | `6ddc1b22…cddc103f` | 21,2 MB |
| (windows-aarch64) | `llama-b13368-bin-win-cpu-arm64.zip` | 15,3 MB | `657c7577…286c7598` | nicht gebaut |
| linux-x86_64-vulkan | `llama-b13368-bin-ubuntu-vulkan-x64.tar.gz` | 29,0 MB | `cf380817…94ebddd5` | 24,3 MB |
| linux-aarch64-vulkan | `llama-b13368-bin-ubuntu-vulkan-arm64.tar.gz` | 24,4 MB | `fc115b19…0c4f31be` | 20,0 MB |
| windows-x86_64-vulkan | `llama-b13368-bin-win-vulkan-x64.zip` | 30,7 MB | `77549767…1e125a07` | 23,6 MB |

Vollständige Prüfsummen stehen in `packaging/ki/llama-holen.sh`. Die Archivgrößen
enthalten `funkloch-ki` (Release, macOS arm64: 1,8 MB), Lizenzen und `llama/`;
für die fremden Plattformen wurde beim Messen das macOS-Programm als Platzhalter
eingesetzt (±1 MB).

Mitgenommen wird nur, was `llama-server` braucht (aus den Archiven, unverändert,
Links aufgelöst – der Launcher erlaubt keine Links in Archiven):

- macOS: `llama-server`, `libllama-server-impl.dylib`, `lib{llama-common,mtmd,llama,ggml,ggml-base,ggml-cpu,ggml-blas,ggml-metal,ggml-rpc}.1.dylib`
  (rpath `@loader_path`). arm64 ist ad hoc signiert (Signatur bleibt gültig, wird geprüft),
  x86_64 unsigniert (Intel-Macs verlangen keine Signatur).
- Linux: `llama-server`, `libllama-server-impl.so`, `lib{llama-common,mtmd,llama,ggml,ggml-base}.so.1`,
  alle `libggml-cpu-*.so` (ggml wählt zur Laufzeit; rpath `$ORIGIN`). Vom System nötig:
  glibc ≥ 2.34 und libstdc++ (GLIBCXX 3.4.30) auf x86_64, also etwa Ubuntu 22.04/Debian 12;
  auf aarch64 glibc ≥ 2.38 (Ubuntu 24.04/Debian 13); außerdem `libgomp1` und OpenSSL 3
  (`libssl3`). Fehlen sie, zeigt die Oberfläche einen verständlichen Hinweis.
- Windows: `llama-server.exe`, `llama-server-impl.dll`, `llama-common.dll`, `mtmd.dll`,
  `llama.dll`, `ggml.dll`, `ggml-base.dll`, alle `ggml-cpu*.dll`, `libomp.dll`.
  Die DLLs brauchen die **Microsoft Visual C++ Redistributable** (MSVCP140/VCRUNTIME140,
  nicht im Archiv). Fehlt sie, endet llama-server mit `0xC0000135`; die Oberfläche sagt
  dann, was zu installieren ist (siehe „Entscheidungen“).
- Lizenztexte: `llama/LIZENZEN.txt` (llama.cpp/ggml MIT, cpp-httplib MIT, nlohmann/json MIT,
  xxHash BSD-2-Clause, Wuffs MIT (Intel-Mac noch stb_image), subprocess.h Unlicense,
  sha1/sha256/miniaudio gemeinfrei; Vulkan-Pakete zusätzlich Shaderc;
  unter Windows zusätzlich der LLVM-OpenMP-Text aus dem Release). Wird unter `/lizenzen`
  angezeigt. Kein GPL-Code im Paket; `libgomp` (GCC, GPL mit Runtime-Ausnahme) wird unter
  Linux nur dynamisch vom System benutzt, nicht mitgeliefert.

Aufruf von llama-server: `--host 127.0.0.1 --port <frei> --ctx-size 8192 --parallel 1
--no-webui --offline --no-slots --cache-ram 0`, Schlüssel über `LLAMA_API_KEY`
(zufällig je Start, nicht in der Prozessliste). GPU-Schichten und Threads bleiben auf
`auto` (Metal auf Apple Silicon automatisch, `--fit on` passt an den Speicher an).
`--cache-ram 0` verhindert den bis zu 8 GiB großen Prompt-Zwischenspeicher.

## Grafikkarte (ab 0.1.3)

Einstellung **„Grafikkarte: Automatisch / Aus (nur Prozessor)“** in der Kopfleiste, wie
„Antworten“ im Browser gemerkt (`localStorage`, Schlüssel `funkloch-ki-grafikkarte`) und
bei jedem `POST /api/laden` mitgeschickt (`"grafikkarte": "auto" | "aus"`, fehlt der Wert:
`auto`). Nicht sichtbar bei `--server-url` (dort entscheidet der fremde Server).
Umstellen bei geladenem Modell startet llama-server mit der neuen Einstellung neu.

- **Automatisch** (Standard): keine zusätzliche Option, llama.cpp entscheidet selbst
  (`-ngl auto`, `--fit on` sind Standard; Metal unter macOS, Vulkan in der Vulkan-Variante).
- **Aus**: `--device none` („none = don't offload“ laut `llama-server --help` von b12774).
  Auf allen Plattformen, auch macOS. Von Hand geprüft (macOS arm64, b12774, Ministral 3 8B):
  lädt und antwortet, `--list-devices` zeigt sonst `MTL0`; nur langsamer, keine weitere
  Nebenwirkung gefunden.
- **Launcher-Einstellung „Grafikkarte für die KI: Aus (nur Prozessor)“** (Windows/Linux,
  `settings.gpu` in `state.json`): Der Launcher startet funkloch-ki dann mit
  `FUNKLOCH_GRAFIKKARTE=aus` (siehe unten), die Auswahl im Modul ist gesperrt. Gilt ab dem
  nächsten Start der KI. Die schon geladene Vulkan-Variante bleibt bis zum nächsten Update
  des Moduls liegen (kein erzwungenes Neuladen); dann wird die normale Variante geladen.
- **`FUNKLOCH_GRAFIKKARTE=aus`** (dieselbe Variable und derselbe Parser wie beim Launcher,
  `funkloch_core::platform::GpuChoice`) schlägt die Einstellung: immer `--device none`,
  die Auswahl ist dann gesperrt. `an` erzwingt nichts zusätzlich (wie „Automatisch“).
- **Rückfall:** Scheitert im Modus „Automatisch“ der Start (Prozess endet vor dem
  Bereitwerden, auch Absturz) oder dauert das Laden länger als 300 s, startet funkloch-ki
  **einmal** neu mit `--device none`. Klappt das, bleibt es für die laufende Sitzung beim
  Prozessor, und unter der Kopfleiste steht ein Hinweis („Die Grafikkarte ließ sich nicht
  benutzen … stell oben „Grafikkarte“ auf „Aus““). Scheitert auch der zweite Versuch, kommt
  die übliche Fehlermeldung (des zweiten Versuchs); beim nächsten Laden wird wieder erst
  die Grafikkarte versucht – höchstens zwei Starts je Ladeauftrag, keine Schleife.
- **Abwägung, damit andere Fehler nicht verzögert werden:** Einen Rückfall gibt es nur,
  wenn neben `llama-server` eine Grafik-Bibliothek liegt (`*ggml-vulkan*`, `*ggml-metal*`,
  CUDA/HIP/SYCL) – die normale CPU-Variante unter Windows/Linux startet also nie doppelt.
  Kein Rückfall, wenn sicher nichts mit der Grafikkarte zu tun hat: Programm fehlt,
  VC++-Laufzeit bzw. Linux-Bibliothek fehlt, Modelldatei fehlt („failed to open GGUF
  file“) oder ist unbekannt („unknown model architecture“; geprüft wird die ganze
  stderr-Ausgabe, nicht nur die letzte Zeile, weil llama-server mit „exiting due to model
  loading error“ endet). Speicherfehler bekommen den zweiten Versuch (kann Grafikspeicher
  sein); bei echtem RAM-Mangel kostet das einen weiteren, meist schnell scheiternden Start.
  Ein belegter Port ist kein Thema: jeder Start sucht einen neuen freien Port. Teuerster
  Fall: Zeitüberschreitung, dann bis zu zweimal 300 s.
- **Keine Anzeige, worauf gerechnet wird:** llama-server nennt das Gerät weder in
  `/props` noch in der normalen Startausgabe (geprüft mit b12774, mit und ohne `--device none`:
  identische Felder, nur `build_info`, Modell usw.). Dafür müsste man ausführliche
  Log-Zeilen auswerten, die sich je Version ändern – deshalb keine Anzeige, nur der
  Rückfall-Hinweis (dort ist sicher: Prozessor).
- **Nicht auf echter Hardware getestet:** Es gibt kein Testgerät mit Windows/Linux und
  Grafikkarte. Geprüft nur mit dem Test-Doppelgänger (Modi `grafikfehler`, `immerfehler`)
  und `--device none` von Hand unter macOS.

## Kindprozess endet immer mit

- **Unix:** Zwischen `funkloch-ki` und `llama-server` sitzt ein Hüter
  (`funkloch-ki --hueter …`, gleiches Programm). Seine stdin ist eine Pipe, deren
  Schreibende nur `funkloch-ki` hält. Endet `funkloch-ki` auf **beliebige** Weise
  (auch `kill -9`, Absturz, `panic = "abort"`), schließt das Betriebssystem die Pipe;
  der Hüter schickt SIGTERM an die Prozessgruppe von llama-server, nach 1,5 s SIGKILL.
  macOS hat kein `PR_SET_PDEATHSIG`, die Pipe funktioniert überall. Linux zusätzlich:
  `PR_SET_PDEATHSIG` (Hüter SIGTERM, llama-server SIGKILL; gestartet aus einem dauerhaft
  laufenden Thread, weil das Signal am startenden Thread hängt).
  Restlücke: Wird unter macOS gezielt nur der Hüter mit `kill -9` beendet, bliebe
  llama-server übrig (nicht durch Absturz von funkloch-ki erreichbar).
- **Windows:** Job-Objekt mit `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`; das Handle hält nur
  `funkloch-ki`, beim Prozessende schließt Windows es und beendet llama-server. Ohne
  Konsolenfenster (`CREATE_NO_WINDOW`). Nur per `cargo clippy --target x86_64-pc-windows-msvc`
  in einem Hilfs-Crate geprüft, nicht auf Windows ausgeführt.
- Getestet (automatisch, mit Test-Doppelgänger): SIGTERM, stdin-Ende, SIGKILL von
  funkloch-ki (auch mit einem Kind, das SIGTERM ignoriert), Modellwechsel und Entladen.
  Von Hand mit echtem llama-server: `kill -9` auf funkloch-ki und stdin-Ende → `pgrep`
  findet danach keinen llama-server.

## Arbeitsspeicher

Vor dem Laden: Bedarf ≈ Dateigröße + Kontextspeicher (aus den GGUF-Maßen, 8192 Token, f16)
+ 400 MB. Mehr als 80 % des gesamten Speichers → „reicht nicht“, mehr als gerade frei
(Linux `MemAvailable`, Windows `ullAvailPhys`; unter macOS nicht aussagekräftig) → „knapp“.
In beiden Fällen fragt die Oberfläche („Nicht laden“ / „Trotzdem laden“). Zum Ausprobieren:
`FUNKLOCH_KI_RAM_MB=4000` bzw. `FUNKLOCH_KI_RAM_FREI_MB=…`.

Gemma merkt sich in den meisten Schichten nur ein gleitendes Fenster, und bei E2B/E4B teilen
sich die letzten Schichten den Speicher früherer. Die Schätzung liest beides aus der
GGUF-Datei (ab 0.2.0; vorher 7,0 statt 5,8 GB für E4B). Geschätzt / gemessen (RSS von
llama-server): klein 3,8 / 3,4 GB, mittel 5,8 / 5,0 GB, groß 9,0 / 7–8,2 GB.

## Sprachmodelle

Alle drei sind **Gemma 4** aus den offiziellen Repositorys von Google auf Hugging Face, Lizenz
**Apache-2.0** (<https://www.apache.org/licenses/LICENSE-2.0>, ohne eigene Nutzungsbedingungen):
Nutzung, Weitergabe und Verlinkung ohne Einschränkung; verlangt nur, bei Weitergabe Lizenz und
Hinweise beizulegen (wir verlinken nur; die GGUF-Datei nennt `general.license = apache-2.0`).
funkloch-ki nutzt 8192 Token Kontext. Die Chat-Vorlage ist in der Datei. Quantisierung **Q4_0
QAT**: Google hat die Modelle für diese Genauigkeit nachtrainiert. Revision fest gepinnt
(`resolve/<commit>/…`).

| Stufe | Datei | Größe | SHA-256 | RAM |
|---|---|---|---|---|
| klein | [gemma-4-E2B_q4_0-it.gguf](https://huggingface.co/google/gemma-4-E2B-it-qat-q4_0-gguf/resolve/675cff42a74c774d6cb76f76d8eacb49b48c9b93/gemma-4-E2B_q4_0-it.gguf) | 3 349 516 256 B | `fa401b55b07ee70a54c6dae3903c783a6e65064312529ea57175cb5f8dec6634` | ab 8 GB |
| mittel | [gemma-4-E4B_q4_0-it.gguf](https://huggingface.co/google/gemma-4-E4B-it-qat-q4_0-gguf/resolve/4b4a2c1d584be7264f87aac328a1bc739ce81b6c/gemma-4-E4B_q4_0-it.gguf) | 5 154 941 280 B | `676c35070db6dbe52f93e9c864ee0fba4eddea94b9c875d9cb10daff453fbaee` | ab 16 GB |
| groß | [gemma-4-12b-it-qat-q4_0.gguf](https://huggingface.co/google/gemma-4-12B-it-qat-q4_0-gguf/resolve/29d097773436b69ff9feafd636ab4cf873786537/gemma-4-12b-it-qat-q4_0.gguf) | 6 975 879 296 B | `93567e57a8fe10b23569b9d9ec38cd005deedf71e29477c421a4b83f418a538b` | ab 24 GB |

Mittel und groß sind größer als 4 GiB: passen nicht auf USB-Sticks mit FAT32.

**Ausprobiert** am 23.12.2026 (MacBook M3 Pro, 18 GB, Metal, llama.cpp b13368). Frageliste 1:
22 deutsche Fragen (Fakten, Rechnen, Texte, erfundenes Buch, Notfall) mit dem Systemprompt bis
0.1.6. Frageliste 2: 16 andere Fragen, erst nach der Vorauswahl geschrieben, mit dem neuen
Systemprompt. Ausgewertet mit Suchmustern, auffällige Antworten nachgelesen; je Frage ein Lauf.
Das ist ein kleiner Test: Ein bis zwei Punkte Unterschied sagen nichts.

| Modell | Datei | RAM (RSS) | Antwort | Liste 1 | Liste 2 |
|---|---|---|---|---|---|
| **Gemma 4 E2B** QAT Q4_0 (klein) | 3,3 GB | 3,4 GB | ≈ 67 Token/s | 20/22 | 14/16 |
| **Gemma 4 E4B** QAT Q4_0 (mittel) | 5,2 GB | 5,0 GB | ≈ 38 Token/s | 22/22 | 15/16 |
| **Gemma 4 12B** QAT Q4_0 (groß) | 7,0 GB | 6–8 GB | ≈ 18 Token/s | 21/22 | 16/16 |
| Ministral 3 3B Q4_K_M (bisher klein) | 2,1 GB | 3,0 GB | ≈ 50 Token/s | 19/22 | 13/16 |
| Ministral 3 8B Q4_K_M (bisher mittel) | 5,2 GB | 6,0 GB | ≈ 23 Token/s | 20/22 | 15/16 |
| Ministral 3 14B Q4_K_M (bisher groß) | 8,2 GB | 6,5 GB¹ | ≈ 16 Token/s | 20/22 | – |
| Qwen3.5 4B Q4_K_M | 2,7 GB | – | ≈ 40 Token/s | 19/22 | – |
| Qwen3.5 9B Q4_K_M | 5,7 GB | 4,5 GB¹ | ≈ 24 Token/s | 20/22 | – |

¹ Kleiner als die Datei: macOS hatte Teile ausgelagert, der wahre Bedarf ist höher.

**Warum der Wechsel von Ministral 3 zu Gemma 4:** Ausschlaggebend waren weniger die Punkte als
die Art der Fehler. Ministral 8B und 14B rieten bei „bewusstlos, atmet normal“ zur Rückenlage,
Ministral 14B und Qwen3.5 4B erfanden den Inhalt eines Buches, das es nicht gibt, und Ministral
3B beschrieb eine falsche Wiederbelebung („5 Mal hart auf die Brust klopfen“). Gemma nannte
ab E4B die stabile Seitenlage und gab beim erfundenen Buch zu, es nicht zu kennen. E4B ist
außerdem schneller als Ministral 8B und braucht weniger Speicher.

**Schwächen, die bleiben:** E2B ist in Notfällen vorsichtig, aber oberflächlich: bei
Bewusstlosigkeit und Atemstillstand nur „112 rufen“, ohne Seitenlage oder Herzdruckmassage; auf
die Frage nach trübem Bachwasser verweigerte es die Auskunft. Alle Gemma-Größen sagen manchmal
„das weiß ich nicht“, wo sie es wissen müssten (Einwohnerzahlen). Als Ratgeber in Notfällen taugt
keines der Modelle – deshalb der dauerhafte Hinweis. Der Download des kleinen Modells ist
1,2 GB größer als bisher. Die besseren Ergebnisse sind nicht auf langsamen Rechnern geprüft.

Gemma 4 denkt standardmäßig erst nach (verbraucht Token, ohne dass es sichtbar ist);
funkloch-ki schaltet das über `chat_template_kwargs.enable_thinking=false` ab
(`--reasoning-budget 0` funktionierte nicht sauber: der Gedankengang landete in der Antwort).
Googles Dateien heißen innen nur „Hf“; funkloch-ki zeigt dann den Namen des Ausgangsmodells.

Nicht gewählt: Llama (eigene Lizenz mit Auflagen), Qwen (siehe oben; Qwen4 35B ist mit 33 GB zu
groß), IBM Granite 4.2 (Apache-2.0, aber Deutsch schwächer
eingeschätzt; nicht getestet), Teuken (neuere Version nur nicht kommerziell).

## Oberfläche

Eingebettet (`web/`, ≈ 30 KB, kein Fremdcode), Texte aus `i18n/ki.de.ftl`, Farben nur
über `var(--…)` aus `design/theme.toml` (`funkloch_core::theme::css`), hell/dunkel über
`prefers-color-scheme` (Debug-Builds: `?schema=hell|dunkel`). Linksbündig, feine Linien,
eine Akzentfarbe, Festbreitenschrift nur für Modellname, Ladezeit und Code. Beiträge sind
Absätze mit Beschriftung „Du“/„Funkloch KI“ und Linie dazwischen, keine Sprechblasen.

- Modellauswahl nur bei mehreren Modellen; „Antworten: Knapp / Normal / Freier formuliert“
  (max. 400/1200/1200 Token, Temperatur 0,3/0,4/0,9).
- Dauerhafter Hinweis unter der Kopfleiste; Fußzeile: Unterhaltung wird nicht gespeichert.
- Senden/Abbrechen, Enter sendet, „Neue Unterhaltung“, „Kopieren“ je Antwort,
  „Unterhaltung speichern“ als Textdatei (inkl. Modell, Hinweis, Quellen).
- Ladezustand mit Sekunden; RAM-Warnung vor dem Laden; Fehler laienverständlich mit
  aufklappbaren Einzelheiten.
- Modelltext wird **nie** als HTML eingesetzt: eigene kleine Formatierung (Absätze,
  Listen, Code-Blöcke, `code`, **fett**, *kursiv*, Überschriften als fette Zeile,
  Tabellen als Festbreitentext) ausschließlich mit `createElement`/`textContent`.
  Ein Test verbietet `innerHTML` & Co. in `app.js`; im Browser geprüft, dass
  `<script>`/`<b>` aus einer Antwort als Text erscheinen.
- Lange Unterhaltungen: Der Anfang wird weggelassen, wenn er nicht mehr in den Kontext
  passt (Hinweis in der Antwort), und zwar in Schritten von einem Drittel. Würde bei jeder
  Frage ein Stück wegfallen, müsste llama-server jedes Mal alles neu rechnen. Gemessen mit
  langem Verlauf und Wikipedia-Auszug: rund 125 statt 1 830 Token neu zu rechnen, bis zum ersten
  Wort bei Gemma E4B 0,2–0,3 s statt 1,9 s.

Systemprompt: `crates/funkloch-ki/systemprompt.de.txt` (sachlich, Sprache der Frage,
Unsicherheit zugeben, kein Internet, bei Gesundheit/Recht/Notfall vorsichtig, 112).

## Mit Wikipedia nachschlagen (umgesetzt)

Mit `--wiki-url` erscheint ein Häkchen „Mit Wikipedia nachschlagen“. Aus der Frage werden
Suchbegriffe gewonnen (Namen aus mehreren großgeschriebenen Wörtern zuerst, dann lange
Wörter ohne Füllwörter, höchstens 4 Suchen). `GET <wiki>/api/search?q=…` liefert Titel
(und ab Funkloch Wiki 0.3.0 auch Volltext-Treffer); zuerst übernommen werden Artikel mit
genau diesem Titel (höchstens 3). Sind es weniger, sucht funkloch-ki (ab 0.1.2) einmal mit
bis zu 6 Wörtern der Frage im ganzen Text und nimmt höchstens 2 weitere Treffer dazu –
keine Titel, die nur mit einem Suchbegriff anfangen. Von den Artikeln holt funkloch-ki
`/inhalt/…` (statt `/lesen/…`), nimmt die ersten `<p>`-Absätze (max. 1500 Zeichen, ohne
Fußnoten; bei Volltext-Treffern steht die Fundstelle aus dem Wiki, max. 400 Zeichen,
davor) und stellt sie in der letzten Nachricht vor die Frage (bis 0.1.6 im Systemprompt; so
bleibt der Anfang gleich, und llama-server rechnet nur das Neue). Unter der Antwort stehen
die Artikel als Links ins Wiki. Wiki nicht erreichbar → Antwort ohne Nachschlagen mit
Hinweis. Geprüft mit `wikipedia_de_top_mini_2026-10.zim` und Ministral 3B.

Grenzen: Ohne Volltextindex im Archiv (oder mit einem Wiki vor 0.3.0) gibt es nur die
Titelsuche; Fragen ohne klaren Begriff („Was tun bei Sonnenbrand?“) finden dann oft nichts. Hinter einem Freigabe-Proxy zeigen
die Quellen-Links auf `127.0.0.1:<wiki-port>`; das Freigabe-Modul müsste dann seine eigene
Wiki-Adresse übergeben.

**Für den Launcher:** Ist `funkloch-wiki` gestartet (oder startbar), `funkloch-ki` mit
`--wiki-url <ready-URL des Wiki>` starten (Reihenfolge: erst Wiki, dann KI). Ohne
laufendes Wiki die Option weglassen.

## Tests

- `cargo test -p funkloch-ki`: 33 Einheitentests (GGUF-Leser, SSE-Parser, Verlauf kürzen,
  Chunked-Ausgabe, RAM-Stufen, Adressprüfung, Wikipedia-Begriffe/Auszüge mit Schein-Wiki …)
  und 21 Ende-zu-Ende-Tests mit `examples/attrappe.rs`, einem Test-Doppelgänger für
  llama-server (`/health` mit 503 beim Laden, `/v1/models`, `/v1/chat/completions` als
  SSE; Modi `startfehler`, `absturz`, `haengt`, `stur`, `grafikfehler`, `immerfehler`;
  schreibt den Wert von `--device` ins Protokoll): ready-Zeile, /health, Host-Prüfung,
  CSP, POST-Schutz, base-path über Test-Proxy, Streaming (erstes Stück lange vor dem Ende),
  Abbrechen (Knopf und geschlossene Verbindung, Doppelgänger meldet Abbruch), Parallelzugriff,
  RAM-Warnung, Startfehler und fehlendes Programm, Absturz mitten in der Antwort,
  Kindprozess endet bei SIGTERM/stdin-Ende/SIGKILL, Modellwechsel, `--server-url`,
  Grafikkarte (Argumente bei Automatisch/Aus, Rückfall genau einmal und für die Sitzung,
  kein Rückfall bei Modellfehler oder ohne Grafik-Bibliothek, `FUNKLOCH_GRAFIKKARTE`).
  Die Zeitüberschreitung (300 s) ist nicht automatisch getestet.
  Die Beispiele baut `cargo test` mit; bei `--test modul` allein vorher
  `cargo build -p funkloch-ki --example attrappe`.

## Einbindung (erledigt, Stand 30.11.2026)

Das Modul steht in `packaging/module.list` (Spalte 7: eigenes Paketierskript
`packaging/ki/make-ki-module.sh`, Spalte 8: `je-architektur`). Release-Workflow
(`.github/workflows/release.yml`) baut und packt
es über `modul_packen` aus `packaging/module/liste.sh`; Version und `min_launcher`
kommen wie bei den anderen Modulen aus `crates/funkloch-ki/Cargo.toml`.

- **macOS je Architektur:** Der Launcher sucht auf macOS erst `macos-<eigene Architektur>`,
  dann `macos-universal` (`platform_candidates` in `crates/funkloch-core/src/platform.rs`),
  `funkloch-pack module` erkennt beide Namen. Deshalb gibt es `funkloch-ki-macos-aarch64.tar.gz`
  (≈ 13,6 MB) und `funkloch-ki-macos-x86_64.tar.gz` (≈ 13,2 MB) statt eines universellen
  Archivs (das wäre ≈ 26 MB, weil llama.cpp keine universellen Dateien liefert und `lipo`
  die Ad-hoc-Signaturen ungültig machte).
- **Download der llama.cpp-Dateien** beim Packen (`llama-holen.sh`, SHA-256-Prüfung, Cache
  `FUNKLOCH_LLAMA_CACHE`); im Workflow mit `actions/cache` (Schlüssel = Tag + Inhalt von
  `llama-holen.sh` + Plattform).
- **Vulkan-Varianten:** Die Linux-Jobs und der Windows-Job packen nach den normalen Archiven
  zusätzlich `funkloch-ki-<plattform>-vulkan` (gleiches Programm, `llama/` aus den
  Vulkan-Dateien; `MODUL_VULKAN` in `packaging/module/liste.sh`). `funkloch-pack module`
  trägt sie unter `<plattform>-vulkan` ein und bricht ab, wenn die normale Variante derselben
  Plattform fehlt. Lokal nachgespielt (alle Archive, Katalog, Prüfsummenliste); gemessene
  Größen: Linux x86_64 31,6 MB, Linux aarch64 24,9 MB, Windows 33,4 MB.
- **Lizenzen:** `THIRD-PARTY-LICENSES.txt` (cargo-about) plus `llama/LIZENZEN.txt`.
- **Prüfung ohne Upload** (macOS arm64): Archiv entpackt, alle Programme und Bibliotheken
  `codesign --verify --strict` gültig, `--port 0` ohne Modell: ready-Zeile und `/health`;
  mit dem 3B-Modell geladen, nach SIGTERM kein `llama-server` mehr in `pgrep`.
- **Katalog:** Nur `ki-modell-klein` steht in `catalog/catalog.base.json` (zum Testen).
  Mittel und groß siehe unten, der Inhaber entscheidet über die Auswahl. Die Pack-Dateiendung
  `.gguf` passt zu `accepts_packs = ["gguf"]`; Hugging Face leitet auf `us.aws.cdn.hf.co`
  weiter (https, `Range` wird bedient: 206).

## Noch zu tun (außerhalb dieses Moduls)

**deny.toml**: keine Änderung nötig (`cargo deny check`: advisories/bans/licenses/sources ok).
Neu im Lockfile ist nur `funkloch-ki`; `libc` stand schon drin und ist jetzt zusätzlich
Workspace-Abhängigkeit.

**Launcher**: Modul wie die Karte starten (stdin als Pipe offen halten), bei laufendem
Wiki `--wiki-url` mitgeben (siehe oben). Beim Beenden genügt das Schließen der Pipe;
funkloch-ki braucht bis zu ≈ 2,5 s, um llama-server zu beenden – innerhalb der 3 s
Gnadenfrist. Pakete mit `"module": "funkloch-ki"` und Dateien `*.gguf` werden über
`accepts_packs = ["gguf"]` als `--pack` übergeben.

**Katalog** (`catalog/catalog.base.json`, Einträge in `packs`): `ki-modell-klein`,
`ki-modell-mittel` und `ki-modell-gross`. Die Version ist Jahr und Monat des Modells (`2605`,
`2606`); sie ist größer als die der früheren Ministral-Pakete (`2512`), deshalb bietet der
Launcher den Wechsel als Update an (neuer Download von 3,3 bis 7,0 GB).

**Katalogschema:** sinnvoll wäre ein optionales Feld bei Paketen, z. B.
`"min_ram": 8000000000` (Byte, empfohlener Arbeitsspeicher). Der Launcher könnte es neben
der Größe anzeigen und vor dem Download warnen, wenn der Rechner weniger hat. Bis dahin
steht es im Beschreibungstext; funkloch-ki warnt zusätzlich vor dem Laden.

## Offen / nicht geprüft

- Nicht auf echten Geräten ausgeführt: Windows (Job-Objekt, VC++-Laufzeit, Konsolenfenster),
  Linux x86_64/aarch64 (Bibliotheken, `PR_SET_PDEATHSIG`), Intel-Mac. Windows- und
  Linux-Code nur per `cargo clippy --target …` in einem Hilfs-Crate geprüft.
- Die drei Modelle sind nur auf einem Mac (M3 Pro) gemessen, nicht unter Windows oder Linux.
- CUDA nicht ausgeliefert. Vulkan: Die CI (Job „KI Vulkan-Start“ in `.github/workflows/ci.yml`,
  Selbsttest in `packaging/ki/llama-holen.sh`) startet `llama-server --version` und
  `--list-devices` aus den Vulkan-Paketen (Linux x86_64/aarch64, Windows x86_64) auf Runnern
  ohne Grafikkarte, unter Linux zusätzlich in einem schlanken Container ohne Vulkan-Loader;
  ob ein Gerät gelistet wird, wird nicht geprüft. Weiterhin **nicht** geprüft: eine echte
  Grafikkarte mit Treiber, Tempo, und der Rückfall auf den Prozessor nach einem
  Fehler beim Laden (nur mit dem Test-Doppelgänger). Nur CPU gemessen auf demselben Mac (`-ngl 0`, 6 Threads):
  3B-Modell 32 Token/s Antwort, 138 Token/s Prompt. Ein älterer oder sparsamer
  x86-Laptop dürfte deutlich langsamer sein (nicht gemessen); die erste Antwort mit
  Systemprompt braucht dort spürbar länger.
- Safari/Firefox und echte Handys nicht geprüft (nur Handybreite in Headless-Chrome).
- Weitere Sprachen der Oberfläche; Volltextsuche für das Nachschlagen.
