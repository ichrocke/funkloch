#!/usr/bin/env bash
# Selbsttest der drei Fremdteile von Funkloch Sprache auf dem laufenden Rechner:
#
#   packaging/sprache/selbsttest.sh <ordner> <testdaten> [sprache-selbsttest]
#
#   <ordner>     enthält whisper/ (whisper-server …) und espeak/ (espeak-ng, Daten)
#   <testdaten>  Ordner von testdaten-holen.sh
#   [sprache-selbsttest]  Rust-Testprogramm (selbsttest/), mit sherpa-onnx gelinkt;
#                fehlt es, wird der TTS-Teil übersprungen
#
# Prüft: eSpeak gibt für „Guten Morgen“ IPA aus (und liest UTF-8 von stdin);
# whisper-server startet auf 127.0.0.1, erkennt testdaten/probe-de.wav,
# /load ist abgeschaltet; sherpa-onnx erzeugt aus eSpeak-Phonemen eine WAV,
# die whisper-server wieder erkennt (Rundlauf).
set -euo pipefail
hier="$(cd "$(dirname "$0")" && pwd)"
o="$(cd "${1:?Aufruf: selbsttest.sh <ordner> <testdaten> [sprache-selbsttest]}" && pwd)"
t="$(cd "${2:?Testdaten fehlen}" && pwd)"
st="${3:-}"
exe=""; case "$(uname -s)" in MINGW*|MSYS*|CYGWIN*) exe=".exe" ;; esac
py=python3; "$py" -c 'import sys' 2>/dev/null || py=python
export PYTHONIOENCODING=utf-8
fehler=0
pruefe() { # pruefe <name> <datei> <muster…>: alle Muster (ohne Groß/Klein) müssen vorkommen
  local name="$1" datei="$2"; shift 2
  for m in "$@"; do
    if ! grep -qi -- "$m" "$datei"; then echo "FEHLER [$name]: '$m' fehlt" >&2; fehler=1; return; fi
  done
  echo "OK [$name]"
}
arbeit="$(mktemp -d)"
cd "$arbeit"

echo "== eSpeak NG"
"$o/espeak/espeak-ng$exe" "--path=$o/espeak" --version
"$o/espeak/espeak-ng$exe" "--path=$o/espeak" -q --ipa -v de "Guten Morgen" | tee espeak.txt
pruefe "eSpeak Guten Morgen" espeak.txt "ɡˈuːtən" "mˈɔɾɡən"
printf 'Schöne Grüße' | "$o/espeak/espeak-ng$exe" "--path=$o/espeak" -q --ipa -v de | tee espeak2.txt
pruefe "eSpeak UTF-8 über stdin" espeak2.txt "ʃˈøːnə" "ɡɾˈyːsə"

echo "== whisper-server"
port=$((18000 + RANDOM % 2000))
"$o/whisper/whisper-server$exe" --host 127.0.0.1 --port "$port" -m "$t/ggml-tiny-q5_1.bin" -t 2 > server.log 2>&1 &
pid=$!
trap 'kill $pid 2>/dev/null || true' EXIT
bereit=0
for _ in $(seq 120); do
  if curl -sf "http://127.0.0.1:$port/health" 2>/dev/null | grep -q ok; then bereit=1; break; fi
  kill -0 $pid 2>/dev/null || break
  sleep 0.5
done
if [ "$bereit" != 1 ]; then echo "FEHLER: whisper-server nicht bereit" >&2; cat server.log >&2; exit 1; fi
grep -E "system_info|backend|CPU" server.log | head -n 5 || true
cp "$hier/testdaten/probe-de.wav" probe.wav
s0=$(date +%s)
curl -sS "http://127.0.0.1:$port/inference" -F file=@probe.wav -F language=de -F response_format=json | tee stt.txt
echo " ($(( $(date +%s) - s0 )) s)"
pruefe "Spracheingabe probe-de.wav" stt.txt "morgen" "keller"
code=$(curl -s -o /dev/null -w '%{http_code}' -X POST "http://127.0.0.1:$port/load" -F model=probe.wav)
if [ "$code" = 200 ]; then echo "FEHLER: /load antwortet 200" >&2; fehler=1; else echo "OK [/load abgeschaltet, HTTP $code]"; fi

if [ -n "$st" ]; then
  echo "== sherpa-onnx (Vorlesen)"
  "$py" -I "$hier/selbsttest/stimme.py" phoneme "$o/espeak/espeak-ng$exe" "$o/espeak" de \
    "$t/stimme/cluster.json" "Guten Morgen. Das Wasser im Keller ist sauber." phoneme.txt
  "$st" "$t/stimme/model.onnx" "$t/stimme/tokens.txt" phoneme.txt tts.wav | tee tts.txt
  ls -l tts.wav
  curl -sS "http://127.0.0.1:$port/inference" -F file=@tts.wav -F language=de -F response_format=json | tee rundlauf.txt
  echo
  pruefe "Rundlauf Vorlesen -> Spracheingabe" rundlauf.txt "morgen" "wasser" "sauber"
fi

kill $pid 2>/dev/null || true
wait $pid 2>/dev/null || true
cd /; rm -rf "$arbeit"
if [ "$fehler" != 0 ]; then echo "Selbsttest FEHLGESCHLAGEN" >&2; exit 1; fi
echo "Selbsttest bestanden"
