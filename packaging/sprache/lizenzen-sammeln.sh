#!/usr/bin/env bash
# Stellt die Lizenztexte der Fremdteile von Funkloch Sprache zusammen:
#
#   packaging/sprache/lizenzen-sammeln.sh <quellordner> <cache-ordner> <ausgabeordner>
#   (<quellordner> = Zielordner von quellen-holen.sh)
#
# Ergebnis im Ausgabeordner:
#   LIZENZEN.txt                       whisper-server und die in funkloch-sprache
#                                      statisch gelinkten Teile (sherpa-onnx & Co.)
#   LIZENZEN-onnxruntime-Drittteile.txt  ThirdPartyNotices von ONNX Runtime
# eSpeak NG (GPL-3.0-or-later) steht NICHT darin, sondern getrennt im Ordner
# espeak/ (COPYING, QUELLE.txt) – es ist ein eigenes Programm.
#
# Aufgeführt ist nur, was wirklich in den Programmen steckt (geprüft an den
# Bibliotheken/Symbolen der Bauten, Stand sherpa-onnx 2.0.3, whisper.cpp v1.9.6).
# Die Lizenztexte der sherpa-onnx-Abhängigkeiten kommen aus deren
# Quellarchiven in genau der Version, die sherpa-onnx 2.0.3 benutzt
# (cmake/*.cmake), mit festgeschriebener SHA-256. ONNX Runtime liegt nur als
# vorgebaute Bibliothek vor (csukuangfj/onnxruntime-libs v1.28.2, enthalten in
# den sherpa-onnx-Archiven); LICENSE und ThirdPartyNotices.txt stammen aus dem
# offiziellen Python-Paket onnxruntime 1.28.0 (PyPI, nächste veröffentlichte
# Fassung mit diesen Dateien).
set -euo pipefail
hier="$(cd "$(dirname "$0")" && pwd)"
. "$hier/pins.sh"
q="$(cd "${1:?Aufruf: lizenzen-sammeln.sh <quellordner> <cache> <ausgabeordner>}" && pwd)"
cache="${2:?Cache-Ordner fehlt}"; mkdir -p "$cache"; cache="$(cd "$cache" && pwd)"
aus="${3:?Ausgabeordner fehlt}"; mkdir -p "$aus"; aus="$(cd "$aus" && pwd)"
w="$q/whisper.cpp"

# Name | Quell-URL | SHA-256 | Lizenzdatei im Archiv (relativ zum obersten Ordner)
archive=(
  "sherpa-onnx|https://github.com/k2-fsa/sherpa-onnx/archive/refs/tags/v2.0.3.tar.gz|40e2ded061e16eda9750a49d1dee78ba308d5c37fc544108d8a660611d3b4c8d|LICENSE"
  "kaldi-native-fbank|https://github.com/csukuangfj/kaldi-native-fbank/archive/refs/tags/v1.23.1.tar.gz|c9722d55bf791d591baf6f79c8db8c66b7eeacf3bec59a4ac37864eacf2e8f37|LICENSE"
  "kissfft|https://github.com/mborgerding/kissfft/archive/febd4caeed32e33ad8b2e0bb5ea77542c40f18ec.zip|497103e664168ebe39580b757adbe616f6cf85a16572af581ca7bc42d0ab13fd|COPYING"
  "kaldi_native_io|https://github.com/csukuangfj/kaldi_native_io/archive/refs/tags/v1.23.2.tar.gz|8c0eadd3aa2d9cafe62e82c2e3075a57bc41cac7e83f9553671413f07b070426|LICENSE"
  "openfst|https://github.com/csukuangfj/openfst/archive/refs/tags/v1.8.5-2026-07-09.tar.gz|2ff712a32952fcb01d351121a6bc8ccf4fdc6b2aa06ce8df2b3095dedd518c0e|COPYING"
  "utf8proc|https://github.com/JuliaStrings/utf8proc/archive/refs/tags/v2.12.0.tar.gz|f564011d38b2888d583d510b08e69ffa15aa117155db1b9b49ef1dfe1fa25111|LICENSE.md"
  "kaldifst|https://github.com/k2-fsa/kaldifst/archive/refs/tags/v1.9.0.tar.gz|225d8377d1d262e3aedab23558fead106b4cbc83462fb29f1c5e7d9e3b0c14dd|LICENSE"
  "kaldi-decoder|https://github.com/k2-fsa/kaldi-decoder/archive/refs/tags/v0.4.0.tar.gz|078f2ebb9927c19445096549f880b4ac6db14b7eeb263062f50697873901c955|LICENSE"
  "kaldi-hmm-gmm|https://github.com/csukuangfj/kaldi-hmm-gmm/archive/refs/tags/v1.2.1.tar.gz|8344681ef464373bab54d548877ffa1cc82c16097e4f0975ce7b497c2e5b6e33|LICENSE"
  "simple-sentencepiece|https://github.com/pkufool/simple-sentencepiece/archive/refs/tags/v0.7.tar.gz|1748a822060a35baa9f6609f84efc8eb54dc0e74b9ece3d82367b7119fdc75af|LICENSE"
  "hclust-cpp|https://github.com/csukuangfj/hclust-cpp/archive/refs/tags/2026-02-25.tar.gz|8f14e024c709d73afb40ae69cb22de4b73dba67cbce40f2e518813da8139ab56|LICENSE"
  "nlohmann-json|https://github.com/nlohmann/json/archive/refs/tags/v3.12.0.tar.gz|4b92eb0c06d10683f7447ce9406cb97cd4b453be18d7279320f7b2f025c10187|LICENSE.MIT"
  "eigen|https://gitlab.com/libeigen/eigen/-/archive/5.0.1/eigen-5.0.1.tar.gz|e9c326dc8c05cd1e044c71f30f1b2e34a6161a3b6ecf445d56b53ff1669e3dec|COPYING.MPL2"
)
ORT_WHEEL_URL="https://files.pythonhosted.org/packages/8f/74/1c440be7af1e026280b139caa1be5d11bd4dc368011ddbe8f5362b58e12f/onnxruntime-1.28.0-cp311-cp311-win_arm64.whl"
ORT_WHEEL_SHA256="0faf85fb447a663c9cdadc39bd6b19bdf7bedded6699e45731b9b36c46fd993d"

x="$cache/lizenzen-x"
rm -rf "$x"; mkdir -p "$x"
lizenzdatei() { # lizenzdatei <name> -> Pfad der entpackten Lizenzdatei
  local e n url sha datei arc
  for e in "${archive[@]}"; do
    IFS='|' read -r n url sha datei <<< "$e"
    [ "$n" = "$1" ] || continue
    arc="$cache/lizenz-$n.${url##*.}"
    laden "$url" "$arc" "$sha" >&2
    mkdir -p "$x/$n"
    case "$url" in *.zip) unzip -q -o "$arc" -d "$x/$n" ;; *) tar -xzf "$arc" -C "$x/$n" ;; esac
    ls -d "$x/$n"/*/"$datei"
    return
  done
  echo "unbekannt: $1" >&2; return 1
}
laden "$ORT_WHEEL_URL" "$cache/onnxruntime-1.28.0.whl" "$ORT_WHEEL_SHA256"
( cd "$x" && unzip -q -o "$cache/onnxruntime-1.28.0.whl" onnxruntime/LICENSE onnxruntime/ThirdPartyNotices.txt )

mit() { # mit <Copyright-Zeile>: MIT-Text mit dieser Zeile
  cat <<EOF
MIT License

$1

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
EOF
}

# Name | Lizenz | Herkunft | Teil | Text (Datei, Datei:von-bis oder "mit:<Copyright>")
komponenten=(
  "whisper.cpp und ggml|MIT|$WHISPER_REPO @ $WHISPER_TAG ($WHISPER_COMMIT), Patch packaging/sprache/patches/|whisper-server|$w/LICENSE"
  "llamafile sgemm (in ggml)|MIT|ggml/src/ggml-cpu/llamafile|whisper-server|$w/ggml/src/ggml-cpu/llamafile/sgemm.cpp:1-20"
  "cpp-httplib|MIT|whisper.cpp examples/server/httplib.h|whisper-server|mit:Copyright (c) 2025 Yuji Hirose. All rights reserved."
  "JSON for Modern C++ 3.11.2 (nlohmann/json)|MIT|whisper.cpp examples/json.hpp|whisper-server|mit:Copyright (c) 2013-2022 Niels Lohmann <https://nlohmann.me>"
  "miniaudio|Public Domain (Unlicense) oder MIT-0, gewählt: MIT-0|whisper.cpp examples/miniaudio.h|whisper-server|$w/examples/miniaudio.h:95795-95844"
  "stb_vorbis|Public Domain oder MIT, gewählt: MIT|whisper.cpp examples/stb_vorbis.c|whisper-server|$w/examples/stb_vorbis.c:5544-5584"
  "sherpa-onnx 2.0.3|Apache-2.0|https://github.com/k2-fsa/sherpa-onnx v2.0.3 (vorgebaute statische Bibliotheken)|funkloch-sprache|arc:sherpa-onnx"
  "ONNX Runtime 1.28.2 (Microsoft)|MIT, Drittteile siehe LIZENZEN-onnxruntime-Drittteile.txt|https://github.com/microsoft/onnxruntime, gebaut von csukuangfj/onnxruntime-libs v1.28.2|funkloch-sprache|$x/onnxruntime/LICENSE"
  "kaldi-native-fbank 1.23.1|Apache-2.0|https://github.com/csukuangfj/kaldi-native-fbank|funkloch-sprache|arc:kaldi-native-fbank"
  "kaldi-native-io 1.23.2|Apache-2.0|https://github.com/csukuangfj/kaldi_native_io|funkloch-sprache|arc:kaldi_native_io"
  "kaldi-decoder 0.4.0|Apache-2.0|https://github.com/k2-fsa/kaldi-decoder|funkloch-sprache|arc:kaldi-decoder"
  "kaldi-hmm-gmm 1.2.1|Apache-2.0|https://github.com/csukuangfj/kaldi-hmm-gmm|funkloch-sprache|arc:kaldi-hmm-gmm"
  "kaldifst 1.9.0|Apache-2.0|https://github.com/k2-fsa/kaldifst|funkloch-sprache|arc:kaldifst"
  "OpenFst 1.8.5 (Fassung csukuangfj)|Apache-2.0|https://github.com/csukuangfj/openfst|funkloch-sprache|arc:openfst"
  "simple-sentencepiece 0.7|Apache-2.0|https://github.com/pkufool/simple-sentencepiece|funkloch-sprache|arc:simple-sentencepiece"
  "kissfft|BSD-3-Clause|https://github.com/mborgerding/kissfft @ febd4cae|funkloch-sprache|arc:kissfft"
  "utf8proc 2.12.0|MIT (mit Unicode-Daten, Unicode-Lizenz)|https://github.com/JuliaStrings/utf8proc|funkloch-sprache|arc:utf8proc"
  "hclust-cpp (fastcluster)|BSD-2-Clause|https://github.com/csukuangfj/hclust-cpp|funkloch-sprache|arc:hclust-cpp"
  "JSON for Modern C++ 3.12.0 (nlohmann/json)|MIT|https://github.com/nlohmann/json|funkloch-sprache|arc:nlohmann-json"
  "Eigen 5.0.1 (nur Header)|MPL-2.0|https://gitlab.com/libeigen/eigen|funkloch-sprache|arc:eigen"
)

text() {
  local spec="$1" datei bereich
  case "$spec" in
    mit:*) mit "${spec#mit:}"; return ;;
    arc:*) cat "$(lizenzdatei "${spec#arc:}")"; return ;;
  esac
  if [[ "$spec" =~ :([0-9]+-[0-9]+)$ ]]; then
    bereich="${BASH_REMATCH[1]}"; datei="${spec%:*}"
    sed -n "${bereich%-*},${bereich#*-}p" "$datei"
  else
    cat "$spec"
  fi
}

linie="------------------------------------------------------------------------"
{
  echo "Funkloch Sprache – enthaltene Fremdsoftware und Lizenzen"
  echo "========================================================"
  echo
  echo "whisper-server: whisper.cpp $WHISPER_TAG (Commit $WHISPER_COMMIT), gebaut aus"
  echo "Quellen mit dem Patch aus packaging/sprache/patches/ (Funkloch-Repository)."
  echo "funkloch-sprache: statisch gelinkt mit sherpa-onnx $SHERPA_VERSION (offizielle"
  echo "vorgebaute Bibliotheken, SHA-256 in packaging/sprache/pins.sh) samt ONNX Runtime."
  echo "Systembibliotheken (libc, libstdc++/libc++, Accelerate/Metal, Windows-CRT"
  echo "statisch) sind nicht aufgeführt."
  echo
  echo "NICHT in dieser Datei: eSpeak NG $ESPEAK_VERSION (GPL-3.0-or-later). Es ist ein"
  echo "eigenes Programm im Ordner espeak/ mit eigenem Lizenztext (COPYING) und"
  echo "Quellangabe (QUELLE.txt); Funkloch Sprache ruft es nur als Werkzeug auf."
  echo
  echo "Modelle und Stimmen sind eigene Pakete mit eigenen Lizenzangaben."
  echo
  i=0
  for k in "${komponenten[@]}"; do
    IFS='|' read -r name lizenz herkunft teil _ <<< "$k"
    i=$((i + 1))
    printf '%2d. %s\n    Lizenz: %s\n    Herkunft: %s\n    In: %s\n' "$i" "$name" "$lizenz" "$herkunft" "$teil"
  done
  # Gleiche Texte nur einmal
  gesehen=""   # Zeilen "<sha256> <name>" (ohne assoziative Felder, läuft auch mit Bash 3)
  for k in "${komponenten[@]}"; do
    IFS='|' read -r name lizenz _ _ spec <<< "$k"
    t="$(text "$spec")"
    printf '%s\n' "$t" > "$x/text"
    h="$(sha256 "$x/text")"
    printf '\n\n%s\n%s (%s)\n%s\n\n' "$linie" "$name" "$lizenz" "$linie"
    frueher="$(printf '%s\n' "$gesehen" | sed -n "s/^$h //p" | head -n 1)"
    if [ -n "$frueher" ]; then
      echo "Lizenztext wie bei: $frueher"
    else
      gesehen="$gesehen
$h $name"
      printf '%s\n' "$t"
    fi
  done
} | tr -d '\r' > "$aus/LIZENZEN.txt"

{
  echo "ONNX Runtime – Hinweise zu Drittsoftware (ThirdPartyNotices.txt)"
  echo "Quelle: Python-Paket onnxruntime 1.28.0 (PyPI), SHA-256 $ORT_WHEEL_SHA256"
  echo "Gilt für die in funkloch-sprache statisch gelinkte ONNX Runtime 1.28.2."
  echo "$linie"
  echo
  cat "$x/onnxruntime/ThirdPartyNotices.txt"
} | tr -d '\r' > "$aus/LIZENZEN-onnxruntime-Drittteile.txt"
rm -rf "$x"
ls -l "$aus"/LIZENZEN*.txt
