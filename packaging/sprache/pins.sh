# shellcheck shell=bash disable=SC2034
# Festgeschriebene Quellen und Prüfsummen für Funkloch Sprache.
# Wird von den Skripten in packaging/sprache/ mit "." eingelesen.
# Änderungen hier ändern den Bau – danach docs/sprache.md („Bau“) und
# LIZENZEN.txt (lizenzen-sammeln.sh) nachziehen.

# --- whisper.cpp (MIT) – Spracheingabe, Programm whisper-server ------------
WHISPER_REPO="https://github.com/ggml-org/whisper.cpp.git"
WHISPER_TAG="v1.9.6"                                       # 2026-11-23
WHISPER_COMMIT="96ec4d9823e9d0211944172da35f9f29134af990"

# --- eSpeak NG (GPL-3.0-or-later) – getrenntes Programm, nur Text -> IPA ----
# Letzte Veröffentlichung mit Tag ist 1.52.0 (Dez. 2024); die Piper-1.5-Stimmen
# passen zur Phonemliste von 1.53 (docs/sprache.md, Abschnitt 3). Deshalb ein
# fester Commit von master (Versionsangabe im Quelltext: 1.53.0).
ESPEAK_REPO="https://github.com/espeak-ng/espeak-ng.git"
ESPEAK_VERSION="1.53.0"
ESPEAK_COMMIT="ee9fa7cc4704d683020526f47a9655f14c8d5f4c"     # master, 2026-11-19
# Wörterbücher, die ins Modul kommen (eSpeak-Namen; zh = cmn).
ESPEAK_SPRACHEN="de en fr es it pl ru ar uk tr cmn"

# --- sherpa-onnx (Apache-2.0) mit onnxruntime (MIT), statisch gelinkt -------
# Offizielle vorgebaute statische Bibliotheken der Veröffentlichung v2.0.3.
# Genau diese Dateien lädt auch der Crate sherpa-onnx-sys 2.0.3 (build.rs),
# dort aber ohne Prüfsumme – wir holen sie selbst und setzen
# SHERPA_ONNX_LIB_DIR, dann lädt der Crate nichts.
SHERPA_VERSION="2.0.3"
SHERPA_URL="https://github.com/k2-fsa/sherpa-onnx/releases/download/v${SHERPA_VERSION}"
# Crate sherpa-onnx-sys 2.0.3 (crates.io), SHA-256 der .crate-Datei
SHERPA_CRATE_SHA256="10f04396502e412187635ed9f0eb1b6ee9f9680d9bd04cdfdd4c8b709019c1f1"
sherpa_datei() {
  case "$1" in
    linux-x86_64)   echo "sherpa-onnx-v${SHERPA_VERSION}-linux-x64-static-lib.tar.bz2 f927e695d29b8c7ea3fda97eed215204b210fd57f9faf990a93377bac098ad57" ;;
    linux-aarch64)  echo "sherpa-onnx-v${SHERPA_VERSION}-linux-aarch64-static-lib.tar.bz2 11f9860fd4dc18af397a493ee9bcb88d18c6ba1b235fb3041ec1a3ef6522364b" ;;
    macos-arm64)    echo "sherpa-onnx-v${SHERPA_VERSION}-osx-arm64-static-lib.tar.bz2 c86468ad8f79b679550f0865cc1a67747f58b8cc8780623ed7d8367fd4b541a3" ;;
    macos-x86_64)   echo "sherpa-onnx-v${SHERPA_VERSION}-osx-x64-static-lib.tar.bz2 aa2669f175bc3b496788308e211e1bbb792ca7ba654f79db69bf20bef1d597a0" ;;
    windows-x86_64) echo "sherpa-onnx-v${SHERPA_VERSION}-win-x64-static-MT-Release-lib.tar.bz2 2dfaeacf899e8d21584caab54a55933b481b5dccbb3615e92daecc6f0618e781" ;;
    *) return 1 ;;
  esac
}

# --- Testdaten für den Selbsttest (werden nicht ausgeliefert) ---------------
# Kleinstes Whisper-Modell, MIT (OpenAI), Hugging Face ggerganov/whisper.cpp
WHISPER_TEST_URL="https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-tiny-q5_1.bin"
WHISPER_TEST_SHA256="818710568da3ca15689e31a743197b520007872ff9576237bda97bd1b469c3d7"
# Piper-Stimme Thorsten (CC0), rhasspy/piper-voices, feste Revision
PIPER_REV="670c4b326e8dfbdbbe6c14a9c5f56d4bb93dcd05"
PIPER_BASIS="https://huggingface.co/rhasspy/piper-voices/resolve/${PIPER_REV}/de/de_DE/thorsten/medium"
PIPER_ONNX_SHA256="fd270eb3d1ebf91d763f8a0f949b1b1bebdfefaea18c3aaf8577dd34536e064f"
PIPER_JSON_SHA256="e5bb7410dcbbcc0be6f4544f6bc66612b315ab5cb3099ec44bb46d860bc7cca9"

sha256() {
  # über stdin: sha256sum setzt sonst bei Windows-Pfaden (Backslash) ein "\" davor
  if command -v sha256sum >/dev/null 2>&1; then sha256sum < "$1" | cut -d' ' -f1
  else shasum -a 256 < "$1" | cut -d' ' -f1; fi
}

# laden <url> <datei> <sha256>: lädt (falls nötig) und prüft die Prüfsumme.
laden() {
  local url="$1" datei="$2" soll="$3" ist
  if [ ! -f "$datei" ]; then
    echo "Lade $url" >&2
    mkdir -p "$(dirname "$datei")"
    curl -fsSL --retry 3 -o "$datei.part" "$url"
    mv "$datei.part" "$datei"
  fi
  ist="$(sha256 "$datei")"
  if [ "$ist" != "$soll" ]; then
    echo "SHA-256 stimmt nicht für $datei: $ist (erwartet $soll)" >&2
    rm -f "$datei"
    return 1
  fi
}
