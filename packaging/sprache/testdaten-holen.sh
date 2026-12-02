#!/usr/bin/env bash
# Holt die Testdaten für selbsttest.sh mit festen SHA-256 (pins.sh) und
# wandelt die Stimme minimal für sherpa-onnx um. Wird NICHT ausgeliefert.
#
#   packaging/sprache/testdaten-holen.sh <ordner>
#
# Ergebnis: <ordner>/ggml-tiny-q5_1.bin (Whisper tiny, MIT),
#           <ordner>/stimme/{model.onnx,tokens.txt,cluster.json}
#           (Piper-Stimme de_DE thorsten medium, CC0, rhasspy/piper-voices)
set -euo pipefail
hier="$(cd "$(dirname "$0")" && pwd)"
. "$hier/pins.sh"
d="${1:?Aufruf: testdaten-holen.sh <ordner>}"
mkdir -p "$d"
d="$(cd "$d" && pwd)"

laden "$WHISPER_TEST_URL" "$d/ggml-tiny-q5_1.bin" "$WHISPER_TEST_SHA256"
laden "$PIPER_BASIS/de_DE-thorsten-medium.onnx" "$d/piper/de_DE-thorsten-medium.onnx" "$PIPER_ONNX_SHA256"
laden "$PIPER_BASIS/de_DE-thorsten-medium.onnx.json" "$d/piper/de_DE-thorsten-medium.onnx.json" "$PIPER_JSON_SHA256"

py=python3
"$py" -c 'import sys' 2>/dev/null || py=python
"$py" -I "$hier/selbsttest/stimme.py" umwandeln \
  "$d/piper/de_DE-thorsten-medium.onnx" "$d/piper/de_DE-thorsten-medium.onnx.json" "$d/stimme"
ls -l "$d" "$d/stimme"
