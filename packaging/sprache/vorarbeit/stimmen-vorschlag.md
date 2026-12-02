# Stimmen für Funkloch Sprache – Vorschlag (Stand 2026-12-02)

Piper-Stimmen: `rhasspy/piper-voices` @ `670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05` (Stand 2026-12-01T21:48:39Z), Lizenzketten aus den MODEL_CARDs dieser Revision und aus `OHF-Voice/piper1-gpl` @ `2799048c` (`docs/COMMERCIAL_USE.md`, `VOICES.md`), abgerufen 2026-12-02. Alle Dateien gegen die MD5 aus `voices.json` geprüft; SHA-256 siehe JSON.
**Der Klang wurde nicht gehört.** Geprüft: Rundlauf (whisper small), Pegel, Grundfrequenz. Geschlecht meist aus F0 geschätzt.

Ampel: SAUBER = CC0/gemeinfrei/CC BY/CC BY-SA/Apache im ganzen Weg; HEIKEL = nicht auf der Projektliste oder Herkunft ungeklärt. Hörproben: `…/scratchpad/hoerproben/<sprache>/`.

## Übersicht

| Sprache | Empfehlung (sauber) | Geschlecht | Absatz-Fehler | Systemstimme | Alternativen |
|---|---|---|---|---|---|
| Englisch | en_US-ljspeech-medium – LJSpeech | weiblich (laut Karte) | 0/46 | 0/46 | Kathleen, Cori (britisch), Kristin, Alba (schottisch), Supertonic 3 (heikel) |
| Französisch | fr_FR-siwis-medium – Siwis | weiblich (geschätzt, F0 ca. 200–220 Hz) | 0/52 | 1/52 | UPMC Jessica, MLS Sprecherin 62 (Index; Kennung 7679), MLS Sprecherin 22 (Index; Kennung 1649), Supertonic 3 (heikel) |
| Spanisch | es_ES-sharvard-medium – Sharvard (Sprecherin „F“) | weiblich (Sprecher-ID 1 = „F“ laut Karte) | 1/45 | 2/45 | DaveFX (männlich), Supertonic 3 (heikel) |
| Italienisch | it_IT-paola-medium – Paola | weiblich (geschätzt, F0 ca. 200 Hz) | 12/46 | 3/46 | Serena (synthetisch) (heikel), Supertonic 3 (heikel) |
| Polnisch | pl_PL-gosia-medium – Gosia | weiblich (geschätzt, F0 ca. 205 Hz; Name) | 6/39 | 4/39 | Darkman (männlich), Supertonic 3 (heikel) |
| Ukrainisch | uk_UA-lada-medium – Lada | weiblich (geschätzt, F0 ca. 300 Hz, sehr hoch) | 6/38 | 4/38 | ukrainian_tts Tetiana, ukrainian_tts Lada, Supertonic 3 (heikel) |
| Russisch | ru_RU-denis-medium – Denis (männlich) | männlich (nach Name; F0 ca. 150 Hz) | 6/37 | 0/37 | Dmitri (männlich), Supertonic 3 (heikel) |
| Arabisch | ar_JO-clartts-medium – ClArTTS (männlich) | männlich (laut Karte; klassisches Hörbuch) | 19/37 | 4/37 | Supertonic 3 (heikel) |
| Chinesisch | zh_CN-chaowen-medium – Chaowen (eigenes Lexikon aus pypinyin) | weiblich (wie oben) | 8/64 | 1/64 Zeichen | Chaowen (Lexikon der sherpa-Archive), Kokoro-zh (heikel) |
| Türkisch | **keine saubere Stimme** | – | – | 2/37 | Supertonic 3 (heikel) |

Absatz-Fehler = falsche/fehlende Wörter (Chinesisch: Zeichen) von ~40 Wörtern, Systemstimme = dieselbe Messung mit einer macOS-Stimme (Rauschen der Erkennung).

## Englisch

Alle fünf Piper-Stimmen sind in der Erkennung fehlerfrei; ljspeech hat die einfachste Kette (gemeinfrei). Eine britische Variante (cori/alba) gibt es als Alternative. Gehört wurde nichts – die Wahl nach Ohr.

eSpeak-Stimme/Sprachcode: `en-us`

| Nr. | Stimme | Sprecher-ID | Geschlecht | Ampel | Satz / Absatz falsch | F0 | Lizenzkette | Nennung |
|---|---|---|---|---|---|---|---|---|
| 01 | **★** en_US-ljspeech-medium – LJSpeech | 0 | weiblich (laut Karte) | SAUBER | 0/7 / 0/46 | 184 Hz | Datensatz LJ Speech (LibriVox, gemeinfrei), von Grund auf trainiert (Bryce Beattie): ganze Kette gemeinfrei | Stimme „LJSpeech“ (Piper): Datensatz LJ Speech von Keith Ito, gemeinfrei; trainiert von Bryce Beattie |
| 02 | en_US-kathleen-medium – Kathleen | 0 | weiblich (geschätzt, F0 ca. 160–175 Hz; Name) | SAUBER (CC BY, Nennung) | 0/7 / 0/46 | 159 Hz | Datensatz CC0 (OHF-Voice/voice-datasets); Ausgangsmodell hifi_tts_92 (Hi-Fi TTS, CC BY 4.0, Cori Samuel/LibriVox) | Stimme „Kathleen“ (Piper), CC0; Ausgangsmodell: Hi-Fi TTS (NVIDIA, CC BY 4.0, openslr.org/109), Stimme Cori Samuel |
| 03 | en_GB-cori-medium – Cori (britisch) | 0 | weiblich (Cori Samuel, laut Karte) | SAUBER (CC BY, Nennung) | 0/7 / 0/46 | 214 Hz | Hi-Fi TTS (NVIDIA) Leserin 92 = LibriVox-Aufnahmen, CC BY 4.0; Ausgangsmodell hifi_tts_92 (dieselben Aufnahmen) | Stimme „Cori“ (Piper): Hi-Fi Multi-Speaker English TTS Dataset (NVIDIA, CC BY 4.0, openslr.org/109), Sprecherin Cori Samuel (LibriVox) |
| 04 | en_US-kristin-medium – Kristin | 0 | weiblich (laut Karte) | SAUBER | 0/7 / 0/46 | 152 Hz | LibriVox-Aufnahmen (gemeinfrei), von Grund auf trainiert (Bryce Beattie): ganze Kette gemeinfrei | Stimme „Kristin“ (Piper): LibriVox-Aufnahmen (gemeinfrei), trainiert von Bryce Beattie |
| 05 | en_GB-alba-medium – Alba (schottisch) | 0 | weiblich (geschätzt, F0 ca. 200 Hz) | SAUBER (CC BY, Nennung) | 0/7 / 0/46 | 200 Hz | Datensatz Alba (Univ. Edinburgh DataShare 10283/3270, CC BY 4.0); Ausgangsmodell hifi_tts_92 (CC BY 4.0) | Stimme „Alba“ (Piper): CSTR/Univ. Edinburgh, CC BY 4.0; Ausgangsmodell Hi-Fi TTS (NVIDIA, CC BY 4.0) |
| 06 | Supertonic 3 – Supertonic F1 | 0 | weiblich (Stimmen F1–F5, Grundfrequenz 180–230 Hz) | HEIKEL (OpenRAIL-M, nicht auf der Projektliste) | 0/7 / 0/46 | 189 Hz | Supertonic 3 (Supertone Inc.), Modell unter BigScience OpenRAIL-M: kommerzielle Nutzung erlaubt, aber Nutzungsbeschränkungen (Anhang A, u. a. kein medizinischer Rat, Kennzeichnungspflicht maschineller Inhalte) müssen vertraglich an alle Nutzer weitergegeben werden; Quellcode MIT; Trainingsdaten nicht offengelegt | Sprachsynthese: Supertonic 3 von Supertone Inc. (OpenRAIL-M, Nutzungsbeschränkungen siehe Lizenz) |
| 07 | Supertonic 3 – Supertonic F2 | 1 | weiblich (Stimmen F1–F5, Grundfrequenz 180–230 Hz) | HEIKEL (OpenRAIL-M, nicht auf der Projektliste) | 0/7 / 0/46 | 203 Hz | Supertonic 3 (Supertone Inc.), Modell unter BigScience OpenRAIL-M: kommerzielle Nutzung erlaubt, aber Nutzungsbeschränkungen (Anhang A, u. a. kein medizinischer Rat, Kennzeichnungspflicht maschineller Inhalte) müssen vertraglich an alle Nutzer weitergegeben werden; Quellcode MIT; Trainingsdaten nicht offengelegt | Sprachsynthese: Supertonic 3 von Supertone Inc. (OpenRAIL-M, Nutzungsbeschränkungen siehe Lizenz) |

Quellen (Revision `670c4b32`) und SHA-256 der Originaldateien:

- `en_US-ljspeech-medium`: https://huggingface.co/rhasspy/piper-voices/resolve/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/en/en_US/ljspeech/medium/en_US-ljspeech-medium.onnx – 63531379 Byte, SHA-256 `6f52a751e2349abe7a76735eb09dc1875298c77ea2342ffd2fef79ff81b87f22`; Konfiguration SHA-256 `141d612cc0a95ed7efc1ca936b845c2364967f2e9217c5dbfcf69fc4d6c65860`; MODEL_CARD: https://huggingface.co/rhasspy/piper-voices/blob/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/en/en_US/ljspeech/medium/MODEL_CARD
- `en_US-kathleen-medium`: https://huggingface.co/rhasspy/piper-voices/resolve/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/en/en_US/kathleen/medium/en_US-kathleen-medium.onnx – 63221984 Byte, SHA-256 `173115e17ff8efb7aa895a4957fb0bccf7c6d9048d82f8c5821902a68f959cc3`; Konfiguration SHA-256 `9cb87b28715abfe6d73a70df52283fe29849950ecce74d2c36556db91d93c124`; MODEL_CARD: https://huggingface.co/rhasspy/piper-voices/blob/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/en/en_US/kathleen/medium/MODEL_CARD
- `en_GB-cori-medium`: https://huggingface.co/rhasspy/piper-voices/resolve/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/en/en_GB/cori/medium/en_GB-cori-medium.onnx – 63221984 Byte, SHA-256 `2e0a55e140de672aa19b182602b407607bd2e6c35fc6020c0b1516053c02e995`; Konfiguration SHA-256 `7204f5ead17759278419129290e51ebb414f09f7ac6cd0e567532592956bbbac`; MODEL_CARD: https://huggingface.co/rhasspy/piper-voices/blob/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/en/en_GB/cori/medium/MODEL_CARD
- `en_US-kristin-medium`: https://huggingface.co/rhasspy/piper-voices/resolve/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/en/en_US/kristin/medium/en_US-kristin-medium.onnx – 63531379 Byte, SHA-256 `5849957f929cbf720c258f8458692d6103fff2f0e3d3b19c8259474bb06a18d4`; Konfiguration SHA-256 `5681426d4aead22195de70531eeeeddb46493cfaffc5764b2ea3db73428b651c`; MODEL_CARD: https://huggingface.co/rhasspy/piper-voices/blob/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/en/en_US/kristin/medium/MODEL_CARD
- `en_GB-alba-medium`: https://huggingface.co/rhasspy/piper-voices/resolve/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/en/en_GB/alba/medium/en_GB-alba-medium.onnx – 63221984 Byte, SHA-256 `1f9da809b6da1ef4190bb5dd6cce4f4af803274539e9cf9e0693085150bac3d7`; Konfiguration SHA-256 `ed4b1f015a8aae5eb26d4bdeed7b712c660f5698a0dd954aa6df9c8be60b900b`; MODEL_CARD: https://huggingface.co/rhasspy/piper-voices/blob/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/en/en_GB/alba/medium/MODEL_CARD

## Französisch

siwis ist die beste saubere weibliche Stimme. upmc-jessica hat CC BY-SA. MLS-Sprecherinnen sind nur aus der Grundfrequenz als weiblich geschätzt und lesen kurze Sätze schlecht (Absatz geht).

eSpeak-Stimme/Sprachcode: `fr`

| Nr. | Stimme | Sprecher-ID | Geschlecht | Ampel | Satz / Absatz falsch | F0 | Lizenzkette | Nennung |
|---|---|---|---|---|---|---|---|---|
| 01 | **★** fr_FR-siwis-medium – Siwis | 0 | weiblich (geschätzt, F0 ca. 200–220 Hz) | SAUBER (CC BY, Nennung) | 0/8 / 0/52 | 202 Hz | Datensatz SIWIS (Univ. Edinburgh DataShare 10283/2353, CC BY 4.0); Ausgangsmodell hifi_tts_92 (CC BY 4.0). Achtung: ältere Fassung in sherpa-Archiven stammt von Lessac – nicht verwenden | Stimme „Siwis“ (Piper): SIWIS French Speech Synthesis Database, Univ. Edinburgh, CC BY 4.0; Ausgangsmodell Hi-Fi TTS (NVIDIA, CC BY 4.0) |
| 02 | fr_FR-upmc-medium – UPMC Jessica | 0 | weiblich (Sprecherin Jessica, laut Karte/Datensatz) | SAUBER (CC BY-SA: Namensnennung + Weitergabe unter gleichen Bedingungen) | 0/8 / 5/52 | 225 Hz | Datensätze UPMC Jessica/Pierre (CC BY-SA 4.0); Ausgangsmodell hifi_tts_92 (CC BY 4.0) | Stimme „UPMC Jessica“ (Piper): UPMC/marytts upmc-jessica-data, CC BY-SA 4.0; Ausgangsmodell Hi-Fi TTS (NVIDIA, CC BY 4.0) |
| 03 | fr_FR-mls-medium – MLS Sprecherin 62 (Index; Kennung 7679) | 62 | weiblich (nur aus F0 ca. 220 Hz geschlossen) | SAUBER (CC BY, Nennung) – kurze Sätze schlecht | 8/8 / 2/52 | 223 Hz | Multilingual LibriSpeech (OpenSLR 94, CC BY 4.0), von Grund auf trainiert, 125 Sprecher | Stimme „MLS Französisch“ (Piper): Multilingual LibriSpeech (OpenSLR 94, CC BY 4.0) |
| 04 | fr_FR-mls-medium – MLS Sprecherin 22 (Index; Kennung 1649) | 22 | weiblich (nur aus F0 ca. 225 Hz geschlossen) | SAUBER (CC BY, Nennung) – kurze Sätze schlecht | 7/8 / 7/52 | 225 Hz | wie oben (MLS, CC BY 4.0) | Stimme „MLS Französisch“ (Piper): Multilingual LibriSpeech (OpenSLR 94, CC BY 4.0) |
| 05 | Supertonic 3 – Supertonic F1 | 0 | weiblich (Stimmen F1–F5, Grundfrequenz 180–230 Hz) | HEIKEL (OpenRAIL-M, nicht auf der Projektliste) | 0/8 / 3/52 | 189 Hz | Supertonic 3 (Supertone Inc.), Modell unter BigScience OpenRAIL-M: kommerzielle Nutzung erlaubt, aber Nutzungsbeschränkungen (Anhang A, u. a. kein medizinischer Rat, Kennzeichnungspflicht maschineller Inhalte) müssen vertraglich an alle Nutzer weitergegeben werden; Quellcode MIT; Trainingsdaten nicht offengelegt | Sprachsynthese: Supertonic 3 von Supertone Inc. (OpenRAIL-M, Nutzungsbeschränkungen siehe Lizenz) |
| 06 | Supertonic 3 – Supertonic F2 | 1 | weiblich (Stimmen F1–F5, Grundfrequenz 180–230 Hz) | HEIKEL (OpenRAIL-M, nicht auf der Projektliste) | 0/8 / 1/52 | 212 Hz | Supertonic 3 (Supertone Inc.), Modell unter BigScience OpenRAIL-M: kommerzielle Nutzung erlaubt, aber Nutzungsbeschränkungen (Anhang A, u. a. kein medizinischer Rat, Kennzeichnungspflicht maschineller Inhalte) müssen vertraglich an alle Nutzer weitergegeben werden; Quellcode MIT; Trainingsdaten nicht offengelegt | Sprachsynthese: Supertonic 3 von Supertone Inc. (OpenRAIL-M, Nutzungsbeschränkungen siehe Lizenz) |

Quellen (Revision `670c4b32`) und SHA-256 der Originaldateien:

- `fr_FR-siwis-medium`: https://huggingface.co/rhasspy/piper-voices/resolve/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/fr/fr_FR/siwis/medium/fr_FR-siwis-medium.onnx – 63221984 Byte, SHA-256 `b1d946fd68d0347155fa59bce0a018924abbef3c1561181db45ca463d83963ef`; Konfiguration SHA-256 `3b3efdbcdcae930c40d8255527170ec5c87bf05e510b67f53d75fd028df40f43`; MODEL_CARD: https://huggingface.co/rhasspy/piper-voices/blob/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/fr/fr_FR/siwis/medium/MODEL_CARD
- `fr_FR-upmc-medium`: https://huggingface.co/rhasspy/piper-voices/resolve/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/fr/fr_FR/upmc/medium/fr_FR-upmc-medium.onnx – 76753841 Byte, SHA-256 `5fb1f33170653efe62f5d209d7c89743c5402e24e6010cb0b66cd39ec836e315`; Konfiguration SHA-256 `ee6df9a4ee72b042c0f8dc666bf3045c8a0c126c71b7bc5e45d2c61bcbdf8954`; MODEL_CARD: https://huggingface.co/rhasspy/piper-voices/blob/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/fr/fr_FR/upmc/medium/MODEL_CARD
- `fr_FR-mls-medium`: https://huggingface.co/rhasspy/piper-voices/resolve/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/fr/fr_FR/mls/medium/fr_FR-mls-medium.onnx – 76733750 Byte, SHA-256 `0ed223f78466917f2bae05ee90096ce69ab1fdeb251f55590d0e7422d234e162`; Konfiguration SHA-256 `252b0b0a6e4cc4949e23eccb956f9c779986c32f934f2f7e2191e5fdc2edca61`; MODEL_CARD: https://huggingface.co/rhasspy/piper-voices/blob/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/fr/fr_FR/mls/medium/MODEL_CARD

## Spanisch

Nur eine weibliche saubere Stimme (Sharvard, Sprecher-ID 1, nur 0,94 h Trainingsdaten); davefx ist männlich (CC0). Piper kennt kein weiteres lizenzsauberes weibliches es_ES.

eSpeak-Stimme/Sprachcode: `es`

| Nr. | Stimme | Sprecher-ID | Geschlecht | Ampel | Satz / Absatz falsch | F0 | Lizenzkette | Nennung |
|---|---|---|---|---|---|---|---|---|
| 01 | **★** es_ES-sharvard-medium – Sharvard (Sprecherin „F“) | 1 | weiblich (Sprecher-ID 1 = „F“ laut Karte) | SAUBER (CC BY, Nennung) | 0/8 / 1/45 | 204 Hz | Datensatz Sharvard (Univ. Edinburgh DataShare 10283/574, CC BY 3.0; nur 0,94 h für beide Sprecher); Ausgangsmodell hifi_tts_92 (CC BY 4.0) | Stimme „Sharvard“ (Piper): Spanish Harvard sentences, Univ. Edinburgh, CC BY 3.0; Ausgangsmodell Hi-Fi TTS (NVIDIA, CC BY 4.0) |
| 02 | es_ES-davefx-medium – DaveFX (männlich) | 0 | männlich (geschätzt, F0 ca. 130 Hz) | SAUBER | 0/8 / 2/45 | 126 Hz | Datensatz CC0 (OHF-Voice/voice-datasets), Ausgangsmodell rdh (CC0): ganze Kette CC0 | Stimme „DaveFX“ (Piper), CC0 |
| 03 | Supertonic 3 – Supertonic F1 | 0 | weiblich (Stimmen F1–F5, Grundfrequenz 180–230 Hz) | HEIKEL (OpenRAIL-M, nicht auf der Projektliste) | 0/8 / 1/45 | 193 Hz | Supertonic 3 (Supertone Inc.), Modell unter BigScience OpenRAIL-M: kommerzielle Nutzung erlaubt, aber Nutzungsbeschränkungen (Anhang A, u. a. kein medizinischer Rat, Kennzeichnungspflicht maschineller Inhalte) müssen vertraglich an alle Nutzer weitergegeben werden; Quellcode MIT; Trainingsdaten nicht offengelegt | Sprachsynthese: Supertonic 3 von Supertone Inc. (OpenRAIL-M, Nutzungsbeschränkungen siehe Lizenz) |
| 04 | Supertonic 3 – Supertonic F2 | 1 | weiblich (Stimmen F1–F5, Grundfrequenz 180–230 Hz) | HEIKEL (OpenRAIL-M, nicht auf der Projektliste) | 0/8 / 1/45 | 210 Hz | Supertonic 3 (Supertone Inc.), Modell unter BigScience OpenRAIL-M: kommerzielle Nutzung erlaubt, aber Nutzungsbeschränkungen (Anhang A, u. a. kein medizinischer Rat, Kennzeichnungspflicht maschineller Inhalte) müssen vertraglich an alle Nutzer weitergegeben werden; Quellcode MIT; Trainingsdaten nicht offengelegt | Sprachsynthese: Supertonic 3 von Supertone Inc. (OpenRAIL-M, Nutzungsbeschränkungen siehe Lizenz) |

Quellen (Revision `670c4b32`) und SHA-256 der Originaldateien:

- `es_ES-sharvard-medium`: https://huggingface.co/rhasspy/piper-voices/resolve/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/es/es_ES/sharvard/medium/es_ES-sharvard-medium.onnx – 76753841 Byte, SHA-256 `234dc4cf0fdb53ccb76b9b2c4d7ef1330364762674c1b78c1b62d8608c528a54`; Konfiguration SHA-256 `c3d92a576c2fb5ac5120c9feeb6dd09e6577a564e20c75b91981ee1ceb441a90`; MODEL_CARD: https://huggingface.co/rhasspy/piper-voices/blob/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/es/es_ES/sharvard/medium/MODEL_CARD
- `es_ES-davefx-medium`: https://huggingface.co/rhasspy/piper-voices/resolve/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/es/es_ES/davefx/medium/es_ES-davefx-medium.onnx – 63221984 Byte, SHA-256 `d2c9224e122321aac3c33343957fff4d0f465226cb74c66b0f520ca3f8c0dd07`; Konfiguration SHA-256 `7d82d069eccca0f87963bd23c33166fe1ef6d24a6b231543931bfe692397f256`; MODEL_CARD: https://huggingface.co/rhasspy/piper-voices/blob/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/es/es_ES/davefx/medium/MODEL_CARD

## Italienisch

paola (CC0/CC BY) ist sauber, aber im Rundlauf deutlich schwächer (12/46 Wörter); serena erkennt sich besser (4/46), ist aber mit einer geklonten Referenzstimme unbekannter Herkunft erzeugt – heikel. Alle Piper-Alternativen mit Lessac-Basis (riccardo x_low o. Ä.) entfallen.

eSpeak-Stimme/Sprachcode: `it`

| Nr. | Stimme | Sprecher-ID | Geschlecht | Ampel | Satz / Absatz falsch | F0 | Lizenzkette | Nennung |
|---|---|---|---|---|---|---|---|---|
| 01 | **★** it_IT-paola-medium – Paola | 0 | weiblich (geschätzt, F0 ca. 200 Hz) | SAUBER (CC BY, Nennung) – Rundlauf schwach | 3/7 / 12/46 | 195 Hz | Datensatz CC0 (OHF-Voice/voice-datasets); Ausgangsmodell hifi_tts_92 (CC BY 4.0) | Stimme „Paola“ (Piper), CC0; Ausgangsmodell Hi-Fi TTS (NVIDIA, CC BY 4.0) |
| 02 | it_IT-serena-medium – Serena (synthetisch) | 0 | weiblich (Name; synthetische Stimme) | HEIKEL (Herkunft der Referenzstimme nicht belegt; von Piper trotzdem als kommerziell nutzbar gelistet) | 2/7 / 4/46 | 206 Hz | Trainingsdaten sind synthetisch (committa/serena-synthetic-it-27h, CC BY 4.0), erzeugt mit Qwen3-TTS (Apache-2.0) per Stimmklon aus einer „festen Referenzstimme“ unbekannter Herkunft; Sätze aus Tatoeba (CC BY 2.0 FR) und KI-Texten; von Grund auf trainiert | Stimme „Serena“ (Piper): Datensatz committa/serena-synthetic-it-27h (CC BY 4.0), Sätze aus Tatoeba (CC BY 2.0 FR) |
| 03 | Supertonic 3 – Supertonic F1 | 0 | weiblich (Stimmen F1–F5, Grundfrequenz 180–230 Hz) | HEIKEL (OpenRAIL-M, nicht auf der Projektliste) | 1/7 / 3/46 | 184 Hz | Supertonic 3 (Supertone Inc.), Modell unter BigScience OpenRAIL-M: kommerzielle Nutzung erlaubt, aber Nutzungsbeschränkungen (Anhang A, u. a. kein medizinischer Rat, Kennzeichnungspflicht maschineller Inhalte) müssen vertraglich an alle Nutzer weitergegeben werden; Quellcode MIT; Trainingsdaten nicht offengelegt | Sprachsynthese: Supertonic 3 von Supertone Inc. (OpenRAIL-M, Nutzungsbeschränkungen siehe Lizenz) |
| 04 | Supertonic 3 – Supertonic F2 | 1 | weiblich (Stimmen F1–F5, Grundfrequenz 180–230 Hz) | HEIKEL (OpenRAIL-M, nicht auf der Projektliste) | 1/7 / 0/46 | 192 Hz | Supertonic 3 (Supertone Inc.), Modell unter BigScience OpenRAIL-M: kommerzielle Nutzung erlaubt, aber Nutzungsbeschränkungen (Anhang A, u. a. kein medizinischer Rat, Kennzeichnungspflicht maschineller Inhalte) müssen vertraglich an alle Nutzer weitergegeben werden; Quellcode MIT; Trainingsdaten nicht offengelegt | Sprachsynthese: Supertonic 3 von Supertone Inc. (OpenRAIL-M, Nutzungsbeschränkungen siehe Lizenz) |

Quellen (Revision `670c4b32`) und SHA-256 der Originaldateien:

- `it_IT-paola-medium`: https://huggingface.co/rhasspy/piper-voices/resolve/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/it/it_IT/paola/medium/it_IT-paola-medium.onnx – 63221984 Byte, SHA-256 `f9b8658aa8c01f8280aa88488f6e7643a639b6225a81514c40440a01f6364a20`; Konfiguration SHA-256 `10e46e8534dd2d4051f1534ba6542f189f854454acea44a6d45ff464a83260fa`; MODEL_CARD: https://huggingface.co/rhasspy/piper-voices/blob/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/it/it_IT/paola/medium/MODEL_CARD
- `it_IT-serena-medium`: https://huggingface.co/rhasspy/piper-voices/resolve/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/it/it_IT/serena/medium/it_IT-serena-medium.onnx – 63516051 Byte, SHA-256 `fe4e26b2c1236e2a44d2e295cad564d94a0d8b0a9fca1ccdfd70dd4af3116eb5`; Konfiguration SHA-256 `14cb4995874138b2792ae07753b5540942124761af9ae6609f9b520f28837881`; MODEL_CARD: https://huggingface.co/rhasspy/piper-voices/blob/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/it/it_IT/serena/medium/MODEL_CARD

## Polnisch

gosia weiblich, CC0 + CC BY. darkman ist männlich (CC0). mc_speech (Lessac-Basis) und bass-high (ohne Karte) nicht verwendet.

eSpeak-Stimme/Sprachcode: `pl`

| Nr. | Stimme | Sprecher-ID | Geschlecht | Ampel | Satz / Absatz falsch | F0 | Lizenzkette | Nennung |
|---|---|---|---|---|---|---|---|---|
| 01 | **★** pl_PL-gosia-medium – Gosia | 0 | weiblich (geschätzt, F0 ca. 205 Hz; Name) | SAUBER (CC BY, Nennung) | 0/6 / 6/39 | 208 Hz | Datensatz CC0 (OHF-Voice/voice-datasets); Ausgangsmodell hifi_tts_92 (CC BY 4.0) | Stimme „Gosia“ (Piper), CC0; Ausgangsmodell Hi-Fi TTS (NVIDIA, CC BY 4.0) |
| 02 | pl_PL-darkman-medium – Darkman (männlich) | 0 | männlich (geschätzt, F0 ca. 120–130 Hz) | SAUBER | 1/6 / 6/39 | 117 Hz | Datensatz CC0, Ausgangsmodell rdh (CC0): ganze Kette CC0 | Stimme „Darkman“ (Piper), CC0 |
| 03 | Supertonic 3 – Supertonic F1 | 0 | weiblich (Stimmen F1–F5, Grundfrequenz 180–230 Hz) | HEIKEL (OpenRAIL-M, nicht auf der Projektliste) | 0/6 / 2/39 | 193 Hz | Supertonic 3 (Supertone Inc.), Modell unter BigScience OpenRAIL-M: kommerzielle Nutzung erlaubt, aber Nutzungsbeschränkungen (Anhang A, u. a. kein medizinischer Rat, Kennzeichnungspflicht maschineller Inhalte) müssen vertraglich an alle Nutzer weitergegeben werden; Quellcode MIT; Trainingsdaten nicht offengelegt | Sprachsynthese: Supertonic 3 von Supertone Inc. (OpenRAIL-M, Nutzungsbeschränkungen siehe Lizenz) |
| 04 | Supertonic 3 – Supertonic F2 | 1 | weiblich (Stimmen F1–F5, Grundfrequenz 180–230 Hz) | HEIKEL (OpenRAIL-M, nicht auf der Projektliste) | 0/6 / 6/39 | 208 Hz | Supertonic 3 (Supertone Inc.), Modell unter BigScience OpenRAIL-M: kommerzielle Nutzung erlaubt, aber Nutzungsbeschränkungen (Anhang A, u. a. kein medizinischer Rat, Kennzeichnungspflicht maschineller Inhalte) müssen vertraglich an alle Nutzer weitergegeben werden; Quellcode MIT; Trainingsdaten nicht offengelegt | Sprachsynthese: Supertonic 3 von Supertone Inc. (OpenRAIL-M, Nutzungsbeschränkungen siehe Lizenz) |

Quellen (Revision `670c4b32`) und SHA-256 der Originaldateien:

- `pl_PL-gosia-medium`: https://huggingface.co/rhasspy/piper-voices/resolve/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/pl/pl_PL/gosia/medium/pl_PL-gosia-medium.onnx – 63221984 Byte, SHA-256 `d322ded1f1daffeab41bbacd43d6f62ac83a4a5d4d63a297aa39f345f506b358`; Konfiguration SHA-256 `f0cc2f4f53d60274a79bf6ec9d8d17c02e188ae3c7cc170f6d308a97526c351b`; MODEL_CARD: https://huggingface.co/rhasspy/piper-voices/blob/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/pl/pl_PL/gosia/medium/MODEL_CARD
- `pl_PL-darkman-medium`: https://huggingface.co/rhasspy/piper-voices/resolve/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/pl/pl_PL/darkman/medium/pl_PL-darkman-medium.onnx – 63221984 Byte, SHA-256 `cf757ee307e3a7c23d5d8f69934deab51683d01c1c6be376d3e13146020f1530`; Konfiguration SHA-256 `1208a7d257daba8d0a421e9f55ec8210db009d785cd4f7e0b0c9936b3168f1a0`; MODEL_CARD: https://huggingface.co/rhasspy/piper-voices/blob/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/pl/pl_PL/darkman/medium/MODEL_CARD

## Ukrainisch

lada (Apache-2.0 + CC BY) hat sehr hohe Grundfrequenz (ca. 300 Hz, evtl. schrill); ukrainian_tts-tetiana (CC0, von Grund auf) liegt bei ca. 200 Hz, ist im Rundlauf schlechter (10/38). Die -high-Stimmen (mykyta/oleksa/tetiana) haben laut Piper-Liste keine dokumentierte Basis („base not documented“) – nicht aufgenommen.

eSpeak-Stimme/Sprachcode: `uk (nur ukrainian_tts: keine Phoneme, Zeichen direkt)`

| Nr. | Stimme | Sprecher-ID | Geschlecht | Ampel | Satz / Absatz falsch | F0 | Lizenzkette | Nennung |
|---|---|---|---|---|---|---|---|---|
| 01 | **★** uk_UA-lada-medium – Lada | 0 | weiblich (geschätzt, F0 ca. 300 Hz, sehr hoch) | SAUBER (Apache-2.0 + CC BY, Nennung) | 2/5 / 6/38 | 306 Hz | Datensatz OpenTTS-Lada (speech-uk/opentts-lada, Apache-2.0); Ausgangsmodell hifi_tts_92 (CC BY 4.0) | Stimme „Lada“ (Piper): OpenTTS Ukrainian dataset (Apache-2.0); Ausgangsmodell Hi-Fi TTS (NVIDIA, CC BY 4.0) |
| 02 | uk_UA-ukrainian_tts-medium – ukrainian_tts Tetiana | 2 | weiblich (Name; F0 ca. 200 Hz) | SAUBER | 2/5 / 10/38 | 202 Hz | Datensatz CC0 (OHF-Voice/voice-datasets, 3 Sprecher: lada, mykyta, tetiana), von Grund auf trainiert; Zeichen statt Phoneme | Stimme „ukrainian_tts“ (Piper), CC0 |
| 03 | uk_UA-ukrainian_tts-medium – ukrainian_tts Lada | 0 | weiblich (Name; F0 ca. 300 Hz, sehr hoch) | SAUBER | 3/5 / 11/38 | 302 Hz | wie oben (CC0, von Grund auf) | Stimme „ukrainian_tts“ (Piper), CC0 |
| 04 | Supertonic 3 – Supertonic F1 | 0 | weiblich (Stimmen F1–F5, Grundfrequenz 180–230 Hz) | HEIKEL (OpenRAIL-M, nicht auf der Projektliste) | 1/5 / 5/38 | 184 Hz | Supertonic 3 (Supertone Inc.), Modell unter BigScience OpenRAIL-M: kommerzielle Nutzung erlaubt, aber Nutzungsbeschränkungen (Anhang A, u. a. kein medizinischer Rat, Kennzeichnungspflicht maschineller Inhalte) müssen vertraglich an alle Nutzer weitergegeben werden; Quellcode MIT; Trainingsdaten nicht offengelegt | Sprachsynthese: Supertonic 3 von Supertone Inc. (OpenRAIL-M, Nutzungsbeschränkungen siehe Lizenz) |
| 05 | Supertonic 3 – Supertonic F2 | 1 | weiblich (Stimmen F1–F5, Grundfrequenz 180–230 Hz) | HEIKEL (OpenRAIL-M, nicht auf der Projektliste) | 2/5 / 4/38 | 201 Hz | Supertonic 3 (Supertone Inc.), Modell unter BigScience OpenRAIL-M: kommerzielle Nutzung erlaubt, aber Nutzungsbeschränkungen (Anhang A, u. a. kein medizinischer Rat, Kennzeichnungspflicht maschineller Inhalte) müssen vertraglich an alle Nutzer weitergegeben werden; Quellcode MIT; Trainingsdaten nicht offengelegt | Sprachsynthese: Supertonic 3 von Supertone Inc. (OpenRAIL-M, Nutzungsbeschränkungen siehe Lizenz) |

Quellen (Revision `670c4b32`) und SHA-256 der Originaldateien:

- `uk_UA-lada-medium`: https://huggingface.co/rhasspy/piper-voices/resolve/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/uk/uk_UA/lada/medium/uk_UA-lada-medium.onnx – 63221984 Byte, SHA-256 `12a880820fa1088643a46c8d483624ca7df7bdca945c3496f5f9fa4386c75317`; Konfiguration SHA-256 `75fd595669f0777880f9a0d9d6548151ffe827e799fb67a069ce50af90a1993a`; MODEL_CARD: https://huggingface.co/rhasspy/piper-voices/blob/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/uk/uk_UA/lada/medium/MODEL_CARD
- `uk_UA-ukrainian_tts-medium`: https://huggingface.co/rhasspy/piper-voices/resolve/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/uk/uk_UA/ukrainian_tts/medium/uk_UA-ukrainian_tts-medium.onnx – 76735663 Byte, SHA-256 `7920419ac5f6fd8b6450520f24b52ed5a319cb53dd018fbcd71c9e079cbac84f`; Konfiguration SHA-256 `4e96e72917ca9b94edc77d6ccfee03a73f450ba2fc1ca93c2e562bc014e5aa55`; MODEL_CARD: https://huggingface.co/rhasspy/piper-voices/blob/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/uk/uk_UA/ukrainian_tts/medium/MODEL_CARD

## Russisch

Piper hat keine lizenzsaubere weibliche Stimme (irina: Lizenz unbekannt + Lessac; ruslan: NC + Lessac; denis/dmitri sind männlich). Weiblich nur über Supertonic 3 (OpenRAIL-M, heikel).

eSpeak-Stimme/Sprachcode: `ru`

| Nr. | Stimme | Sprecher-ID | Geschlecht | Ampel | Satz / Absatz falsch | F0 | Lizenzkette | Nennung |
|---|---|---|---|---|---|---|---|---|
| 01 | **★** ru_RU-denis-medium – Denis (männlich) | 0 | männlich (nach Name; F0 ca. 150 Hz) | SAUBER | 0/5 / 6/37 | 147 Hz | Datensatz CC0 (OHF-Voice/voice-datasets), Ausgangsmodell rdh (CC0): ganze Kette CC0 | Stimme „Denis“ (Piper), CC0 |
| 02 | ru_RU-dmitri-medium – Dmitri (männlich) | 0 | männlich (nach Name; F0 ca. 180 Hz, hoch für einen Mann) | SAUBER (CC BY, Nennung) | 3/5 / 5/37 | 179 Hz | Datensatz CC0; Ausgangsmodell hifi_tts_92 (CC BY 4.0) | Stimme „Dmitri“ (Piper), CC0; Ausgangsmodell Hi-Fi TTS (NVIDIA, CC BY 4.0) |
| 03 | Supertonic 3 – Supertonic F1 | 0 | weiblich (Stimmen F1–F5, Grundfrequenz 180–230 Hz) | HEIKEL (OpenRAIL-M, nicht auf der Projektliste) | 0/5 / 3/37 | 187 Hz | Supertonic 3 (Supertone Inc.), Modell unter BigScience OpenRAIL-M: kommerzielle Nutzung erlaubt, aber Nutzungsbeschränkungen (Anhang A, u. a. kein medizinischer Rat, Kennzeichnungspflicht maschineller Inhalte) müssen vertraglich an alle Nutzer weitergegeben werden; Quellcode MIT; Trainingsdaten nicht offengelegt | Sprachsynthese: Supertonic 3 von Supertone Inc. (OpenRAIL-M, Nutzungsbeschränkungen siehe Lizenz) |
| 04 | Supertonic 3 – Supertonic F2 | 1 | weiblich (Stimmen F1–F5, Grundfrequenz 180–230 Hz) | HEIKEL (OpenRAIL-M, nicht auf der Projektliste) | 0/5 / 0/37 | 198 Hz | Supertonic 3 (Supertone Inc.), Modell unter BigScience OpenRAIL-M: kommerzielle Nutzung erlaubt, aber Nutzungsbeschränkungen (Anhang A, u. a. kein medizinischer Rat, Kennzeichnungspflicht maschineller Inhalte) müssen vertraglich an alle Nutzer weitergegeben werden; Quellcode MIT; Trainingsdaten nicht offengelegt | Sprachsynthese: Supertonic 3 von Supertone Inc. (OpenRAIL-M, Nutzungsbeschränkungen siehe Lizenz) |

Quellen (Revision `670c4b32`) und SHA-256 der Originaldateien:

- `ru_RU-denis-medium`: https://huggingface.co/rhasspy/piper-voices/resolve/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/ru/ru_RU/denis/medium/ru_RU-denis-medium.onnx – 63221984 Byte, SHA-256 `879bc365cb14d1380e3f5ed6044162ccf54c99f6161871569b7f830aec3ce841`; Konfiguration SHA-256 `5891b94580ae739a8cdc5d17591db6800333f85164d13599aca893883d99b9eb`; MODEL_CARD: https://huggingface.co/rhasspy/piper-voices/blob/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/ru/ru_RU/denis/medium/MODEL_CARD
- `ru_RU-dmitri-medium`: https://huggingface.co/rhasspy/piper-voices/resolve/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/ru/ru_RU/dmitri/medium/ru_RU-dmitri-medium.onnx – 63221984 Byte, SHA-256 `9ed9941bac7373f2ec1be36627e0e71a349a59ca5522d4363fd50701db05193a`; Konfiguration SHA-256 `c3741c9c1558fc38e902fd80d39155c32a7d019d7d17e3a43eac66b7bd3fbe09`; MODEL_CARD: https://huggingface.co/rhasspy/piper-voices/blob/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/ru/ru_RU/dmitri/medium/MODEL_CARD

## Arabisch

Nur eine saubere Stimme, männlich und im Rundlauf schlecht (auch mit Vokalzeichen 32–38 % Fehler im Absatz). kareem hat Lessac-Basis. Empfehlung: Arabisch-Vorlesen weglassen oder mit deutlichem Hinweis; sonst Supertonic 3 (weiblich, ohne Vokalzeichen brauchbarer, aber OpenRAIL-M).

eSpeak-Stimme/Sprachcode: `ar`

| Nr. | Stimme | Sprecher-ID | Geschlecht | Ampel | Satz / Absatz falsch | F0 | Lizenzkette | Nennung |
|---|---|---|---|---|---|---|---|---|
| 01 | **★** ar_JO-clartts-medium – ClArTTS (männlich) | 0 | männlich (laut Karte; klassisches Hörbuch) | SAUBER (CC BY, Nennung) – Qualität schwach | ohne-vokalzeichen: 4/5 / 19/37; mit-vokalzeichen-handgesetzt: 2/5 / 14/37; mit-vokalzeichen-automatisch: 1/5 / 12/37 | 113 Hz | Datensatz ClArTTS (clartts.com, CC BY 4.0); Ausgangsmodell rdh (CC0) | Stimme „ClArTTS“ (Piper): ClArTTS Classical Arabic dataset (clartts.com), CC BY 4.0 |
| 02 | Supertonic 3 – Supertonic F1 | 0 | weiblich (Stimmen F1–F5, Grundfrequenz 180–230 Hz) | HEIKEL (OpenRAIL-M, nicht auf der Projektliste) | ohne-vokalzeichen: 0/5 / 10/37 | 190 Hz | Supertonic 3 (Supertone Inc.), Modell unter BigScience OpenRAIL-M: kommerzielle Nutzung erlaubt, aber Nutzungsbeschränkungen (Anhang A, u. a. kein medizinischer Rat, Kennzeichnungspflicht maschineller Inhalte) müssen vertraglich an alle Nutzer weitergegeben werden; Quellcode MIT; Trainingsdaten nicht offengelegt | Sprachsynthese: Supertonic 3 von Supertone Inc. (OpenRAIL-M, Nutzungsbeschränkungen siehe Lizenz) |
| 03 | Supertonic 3 – Supertonic F2 | 1 | weiblich (Stimmen F1–F5, Grundfrequenz 180–230 Hz) | HEIKEL (OpenRAIL-M, nicht auf der Projektliste) | ohne-vokalzeichen: 0/5 / 13/37; mit-vokalzeichen-handgesetzt: 1/5 / 10/37 | 198 Hz | Supertonic 3 (Supertone Inc.), Modell unter BigScience OpenRAIL-M: kommerzielle Nutzung erlaubt, aber Nutzungsbeschränkungen (Anhang A, u. a. kein medizinischer Rat, Kennzeichnungspflicht maschineller Inhalte) müssen vertraglich an alle Nutzer weitergegeben werden; Quellcode MIT; Trainingsdaten nicht offengelegt | Sprachsynthese: Supertonic 3 von Supertone Inc. (OpenRAIL-M, Nutzungsbeschränkungen siehe Lizenz) |

Quellen (Revision `670c4b32`) und SHA-256 der Originaldateien:

- `ar_JO-clartts-medium`: https://huggingface.co/rhasspy/piper-voices/resolve/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/ar/ar_JO/clartts/medium/ar_JO-clartts-medium.onnx – 63221984 Byte, SHA-256 `51b34b7b88800a6c76ec6e7ea9a6f968b7c8a76803ca7cf4410b0fc801bc8a09`; Konfiguration SHA-256 `45a33261eefcb92547bda8a2dd3b3071dc3be1b55a9bdaed266a0dd2deb189bd`; MODEL_CARD: https://huggingface.co/rhasspy/piper-voices/blob/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/ar/ar_JO/clartts/medium/MODEL_CARD

## Chinesisch

chaowen ist sauber, aber im Rundlauf mäßig (CER 12–19 %, Systemstimme 1,6 %). Das Lexikon lässt sich ohne Lizenzfrage selbst aus pypinyin (MIT) erzeugen. Kokoro-zh (heikel) liest deutlich verständlicher (CER 1,6 %).

eSpeak-Stimme/Sprachcode: `– (Pinyin-Lexikon; eSpeak cmn nicht nötig)`

| Nr. | Stimme | Sprecher-ID | Geschlecht | Ampel | Satz / Absatz falsch | F0 | Lizenzkette | Nennung |
|---|---|---|---|---|---|---|---|---|
| 01 | zh_CN-chaowen-medium – Chaowen (Lexikon der sherpa-Archive) | 0 | weiblich (geschätzt, F0 ca. 150 Hz – niedrig) | SAUBER (CC BY, Nennung) – Lexikon siehe Antwort Chinesisch | 5/11 / 12/64 | 147 Hz | Datensatz CC0 (OHF-Voice/voice-datasets); Ausgangsmodell hifi_tts_92 (CC BY 4.0); Pinyin per g2pW (Apache-2.0) | Stimme „Chaowen“ (Piper), CC0; Ausgangsmodell Hi-Fi TTS (NVIDIA, CC BY 4.0) |
| 02 | **★** zh_CN-chaowen-medium – Chaowen (eigenes Lexikon aus pypinyin) | 0 | weiblich (wie oben) | SAUBER (CC BY, Nennung) | 7/11 / 8/64 | 146 Hz | wie oben; Lexikon selbst erzeugt aus pypinyin 0.55.0 (MIT, Daten pinyin-data/phrase-pinyin-data MIT) | Stimme „Chaowen“ (Piper), CC0; Ausgangsmodell Hi-Fi TTS (NVIDIA, CC BY 4.0); Pinyin-Lexikon aus pypinyin (MIT) |
| 03 | Kokoro-82M v1.1-zh (sherpa int8) – Kokoro zf_001 | 3 | weiblich (zf = Frau; F0 ca. 260 Hz) | HEIKEL (Datenherkunft nur als Zusage belegt, synthetische Daten fremder TTS) | 2/11 / 1/64 | 264 Hz | Modell Apache-2.0 (hexgrad); Chinesisch-Daten „frei und permissiv“ von LongMaoData gestiftet (ohne Lizenztext), Basis Kokoro v1.0 mit synthetischen Daten geschlossener TTS-Dienste, dazu 3 h synthetisch Englisch | Kokoro-82M v1.1-zh (hexgrad, Apache-2.0) |
| 04 | Kokoro-82M v1.1-zh (sherpa int8) – Kokoro zf_002 | 4 | weiblich (zf = Frau; F0 ca. 215 Hz) | HEIKEL (wie zf_001) | 0/11 / 1/64 | 218 Hz | wie zf_001 | Kokoro-82M v1.1-zh (hexgrad, Apache-2.0) |

Quellen (Revision `670c4b32`) und SHA-256 der Originaldateien:

- `zh_CN-chaowen-medium`: https://huggingface.co/rhasspy/piper-voices/resolve/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/zh/zh_CN/chaowen/medium/zh_CN-chaowen-medium.onnx – 63221984 Byte, SHA-256 `83a5268616ad0aa2d3e2b67158824b5e23b24e0973473ce28859c059457b824e`; Konfiguration SHA-256 `48477042ba5f07dc1f10ac535a25f21bb6a0f9c40581d2f6d0ce5f51a1d347a6`; MODEL_CARD: https://huggingface.co/rhasspy/piper-voices/blob/670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05/zh/zh_CN/chaowen/medium/MODEL_CARD

## Türkisch

Keine lizenzsaubere Piper-Stimme (dfki: NC-SA + Lessac; fahrettin/fettah: CC0-Daten, aber Lessac-Basis). Nur Supertonic 3 (OpenRAIL-M) liest Türkisch gut (Absatz 0/37).

eSpeak-Stimme/Sprachcode: `tr`

| Nr. | Stimme | Sprecher-ID | Geschlecht | Ampel | Satz / Absatz falsch | F0 | Lizenzkette | Nennung |
|---|---|---|---|---|---|---|---|---|
| 01 | Supertonic 3 – Supertonic F1 | 0 | weiblich (Stimmen F1–F5, Grundfrequenz 180–230 Hz) | HEIKEL (OpenRAIL-M, nicht auf der Projektliste) | 1/5 / 0/37 | 189 Hz | Supertonic 3 (Supertone Inc.), Modell unter BigScience OpenRAIL-M: kommerzielle Nutzung erlaubt, aber Nutzungsbeschränkungen (Anhang A, u. a. kein medizinischer Rat, Kennzeichnungspflicht maschineller Inhalte) müssen vertraglich an alle Nutzer weitergegeben werden; Quellcode MIT; Trainingsdaten nicht offengelegt | Sprachsynthese: Supertonic 3 von Supertone Inc. (OpenRAIL-M, Nutzungsbeschränkungen siehe Lizenz) |
| 02 | Supertonic 3 – Supertonic F2 | 1 | weiblich (Stimmen F1–F5, Grundfrequenz 180–230 Hz) | HEIKEL (OpenRAIL-M, nicht auf der Projektliste) | 1/5 / 0/37 | 228 Hz | Supertonic 3 (Supertone Inc.), Modell unter BigScience OpenRAIL-M: kommerzielle Nutzung erlaubt, aber Nutzungsbeschränkungen (Anhang A, u. a. kein medizinischer Rat, Kennzeichnungspflicht maschineller Inhalte) müssen vertraglich an alle Nutzer weitergegeben werden; Quellcode MIT; Trainingsdaten nicht offengelegt | Sprachsynthese: Supertonic 3 von Supertone Inc. (OpenRAIL-M, Nutzungsbeschränkungen siehe Lizenz) |

## Zusatzpakete (heikel, aber stark)

- **supertonic3**: wofuer: alle Sprachen außer Chinesisch (31 Sprachen, u. a. ar, tr, uk, pl, ru, it, fr, es, en) mit 5 weiblichen und 5 männlichen Stimmen, ohne eSpeak, ohne Python; quelle: https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/sherpa-onnx-supertonic-3-tts-int8-2026-05-11.tar.bz2; sha256_archiv: 82fa96f91c4ef8abaae3a14a3f4153facf88bed821d1f7331cec2700f432c427; bytes_archiv: 128774318; modell_original: https://huggingface.co/Supertone/supertonic-3 @ 3cadd1ee6394adea1bd021217a0e650ede09a323; lizenz: BigScience OpenRAIL-M (Modell); MIT (Code, auch das LICENSE im sherpa-Archiv – dort fehlt der OpenRAIL-Text, er ist beizulegen: sha256 0d944a91…c2275e9f der HF-Datei); pflichten: Nutzungsbeschränkungen (Anhang A) als durchsetzbare Bestimmung in der Lizenz/den Nutzungsbedingungen weitergeben, Lizenztext mitliefern, Änderungen kennzeichnen; verboten u. a.: medizinischer Rat/Ergebnisdeutung, Verbreitung maschinell erzeugter Inhalte ohne Kennzeichnung, Deepfakes, Täuschung; messwerte: RTF ca. 0,2 auf M3 Pro (Piper 0,03), 44,1 kHz, Rundlauf: en 0/46, fr 1–3/52, es 1–3/45, it 0–4/46, pl 2–10/39, uk 4–5/38, ru 0–3/37, tr 0/37, ar 9–13/37 (Vergleich Systemstimme 4/37)
- **kokoro_zh**: wofuer: Chinesisch (und Englisch) mit 99 weiblichen und 92 männlichen Stimmen; quelle: https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/kokoro-int8-multi-lang-v1_1.tar.bz2; sha256_archiv: 259c9c8bc906d6078e4e0570421885dabb68b539c2f970fcbb890a58eeaf3e9c; modell_original: https://huggingface.co/hexgrad/Kokoro-82M-v1.1-zh (Apache-2.0); bedenken: Trainingsdaten: chinesische Aufnahmen von LongMaoData „frei und permissiv“ gestiftet (kein Lizenztext), Basis Kokoro v1.0 mit synthetischen Daten geschlossener TTS-Dienste (Nutzungsbedingungen dieser Dienste ungeklärt), dazu 3 h synthetisches Englisch; messwerte: sid 3 (zf_001) und sid 4 (zf_002): Absatz 1/64 Zeichen falsch (CER 1,6 %), RTF ca. 0,55

## Chinesisch – Lexikon

- **herkunft**: lexicon-zh-g2pw.txt (Release tts-models von k2-fsa/sherpa-onnx, 68 012 Zeilen, 2 064 505 Byte) wird von sherpa-onnx/scripts/piper/generate_lexicon_zh.py (Apache-2.0, Xiaomi) erzeugt: Wortliste = pypinyin.pinyin_dict (alle Zeichen 4E00–9FFF) + pypinyin.phrases_dict; Aussprache je Eintrag aus dem ChinesePhonemizer von piper1-gpl (Apache-2.0, g2pW-Modell g2pw.onnx aus rhasspy/piper-checkpoints; g2pW von GitYCC, Apache-2.0). Format „Wort Anlaut Auslaut Ton _“. In sherpa wird es dem chaowen-Paket als lexicon.txt beigelegt.
- **lizenzurteil**: unbedenklich: pypinyin und seine Daten (pinyin-data, phrase-pinyin-data) sind MIT; die Aussprachen sind die Ausgabe eines Apache-2.0-Modells; das Skript ist Apache-2.0. Nicht belegt: die Lizenz der Trainingsdaten des g2pW-Modells (CPP-Datensatz) – das betrifft nur die Gewichte, nicht die Lexikon-Ausgabe.
- **ohne_lexikon**: Eigenes Lexikon nur aus pypinyin (MIT): scripts/zhlex.py, gleiches Format, 68 035 Einträge, 95,8 % der Zeilen identisch zum sherpa-Lexikon (Abweichungen = Standardlesung bei Mehrfachlesungen statt g2pW-Kontextwahl, z. B. 一 y i 1 statt y i 4). Rundlauf Absatz 8/64 Zeichen (sherpa-Lexikon: 12/64) – gleichwertig. Fehlende Teile: Zahlen/Datum/Telefon aus number.fst/date.fst/phone.fst (aus dem sherpa-Archiv, Herkunft/Lizenz dieser Regeldateien: nicht belegt – sherpa/Apache-2.0 erzeugt, aber Quelle der Grammatik nicht geprüft) oder eigene Zahlwort-Umsetzung vor dem Lexikon.
- **tokens_hinweis**: Für die Lexikon-Wege darf die Umwandlung Pinyin-Token NICHT in Codepunkte abbilden (tokens.txt mit Klartext-Namen wie „zh“, „ang“), sonst „Unknown token“.
- **sha256**: lexikon_pypinyin `0bea938c28dca58899bab71009f11fa58ed29d08d08bf2b7f47c57e58443241a`, lexikon_sherpa `003e76f89fec389ec109b557f47cc315a1ac31a99091f0cc9d15949f9024416b`, number.fst `743f402181fcfebf76cc2f0546b71fa26476e626fbe4e460fb7b4c3a7a8bd5bd`, date.fst `eb8aa079ae3cb81d8f4404992f39d61a0cb990947512b5b8d1e54d1f6980e718`, phone.fst `1ac2b6fa56b1442320c4de7db08353bab8963a2b57f365eebcdd3a2d3562f8d7`

## Arabisch – Vokalisierung

- **espeak**: eSpeak NG ar rät Vokale für häufige Wörter („ʔˈajna ʔˈaqrab“ für أين أقرب), lässt sie bei anderen weg („ˈaħrs̪uː“ für احرصوا) – ohne Vokalzeichen unzuverlässig.
- **libtashkeel**: mush42/libtashkeel (MIT/Apache-2.0, Rust, Commit 9b91c2db…, 2025-10-05): Modell model.onnx 4,8 MB (SHA-256 52c40d42ca094ff9ff07a091d0a1eafd7baa5cf2388e60a9cc89bacd8e5e955f), läuft mit ONNX Runtime (haben wir ohnehin statisch), kein Python nötig, Rust-Kern + C-API vorhanden; Modelle aus mush42/hareef (MIT), „trainiert hauptsächlich auf MSA-Daten“. NICHT belegt: Lizenz des Trainingskorpus (Hareef verweist auf einen Google-Drive-Korpus ohne Lizenzangabe). Nachbau in Python getestet (scripts/tashkeel.py): Satz fast richtig vokalisiert; mit clartts Absatz-Fehler 19/37 → 12/37 (Systemstimme: 4/37), Satz 4/5 → 1/5.
- **wirkung**: Vokalisierung hilft, rettet clartts aber nicht (32 % Absatzfehler); auch von Hand gesetzte Vokalzeichen: 14/37. Supertonic 3 liest unvokalisiert 9–13/37, mit Vokalzeichen kaum besser.
- **weitere**: Nabra-82M (oddadmix, Apache-2.0, weiblich af_msa, sherpa-Archiv nabra-82m-arabic-int8 vorhanden) erwartet vokalisierten Text und eSpeak, Trainingsdaten in der Karte nicht genannt – nicht getestet. CAMeL-Tools (MIT, Daten groß, Python) – nicht geprüft. Mishkal (GPL), Farasa (NC) – ausgeschlossen.
- **empfehlung**: Arabisch-Vorlesen entweder weglassen oder als „Beta“ mit deutlichem Hinweis; falls angeboten: Piper clartts + libtashkeel-Vokalisierung (sauber, aber schwach und männlich) oder Supertonic 3 (heikel, weiblich, besser).

## Türkisch

Neu seit der Vorarbeit: nichts Lizenzsauberes. Piper (Stand 2026-12-01): nur tr_TR-dfki-medium (CC BY-NC-SA 4.0 + Lessac-Basis); keine tr_TR-Einträge in piper1-gpl COMMERCIAL_USE.md; OHF-Voice/voice-datasets enthält kein Türkisch; fahrettin/fettah (CC0-Daten) haben Lessac-Basis. Einziger gut lesender Weg: Supertonic 3 (OpenRAIL-M, Absatz 0/37, Satz 1–2/5; Vergleich Systemstimme 2/37).

## Nicht belegt

- Klang/Natürlichkeit/Sanftheit aller Stimmen (ungehört)
- Geschlecht vieler Stimmen nur aus F0 geschätzt (Karten nennen es meist nicht)
- Rundlauf misst nur Verständlichkeit für Whisper small, der in uk/pl/ar selbst 10 % Fehler macht
- Lizenz der g2pW-Trainingsdaten, des libtashkeel-Korpus, der LongMaoData-Zusage (Kokoro-zh), der Referenzstimme von Serena
- Herkunft der Regeldateien number/date/phone.fst
- Rechtliche Wirkung von OpenRAIL-M-Nutzungsbeschränkungen für ein Offline-Programm (keine Rechtsberatung)
- Laufzeit/RAM auf schwachen x86-Rechnern (Supertonic ca. 6× langsamer als Piper)
