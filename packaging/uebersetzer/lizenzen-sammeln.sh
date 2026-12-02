#!/usr/bin/env bash
# Erzeugt LIZENZEN.txt für bergamot-worker aus dem geholten Quellbaum:
#
#   packaging/uebersetzer/lizenzen-sammeln.sh <quellordner> <ausgabedatei>
#   (<quellordner> = Zielordner von bergamot-holen.sh, z. B. target/uebersetzer/quelle)
#
# Aufgeführt ist nur, was wirklich in das Programm gelinkt wird (geprüft an
# compile_commands.json der Bauten, Stand Commit 69c16b73). Gleiche Lizenztexte
# (z. B. Apache-2.0) stehen nur einmal im Anhang.
set -euo pipefail
q="${1:?Aufruf: lizenzen-sammeln.sh <quellordner> <ausgabedatei>}"
aus="${2:?Ausgabedatei fehlt}"
i="$q/inference"
m="$i/marian-fork/src/3rd_party"
hier="$(cd "$(dirname "$0")" && pwd)"
commit="$(sed -n 's/^TRANSLATIONS_COMMIT="\([0-9a-f]*\)".*/\1/p' "$hier/bergamot-holen.sh")"

# Name | Lizenz | Herkunft | Plattformen | Lizenztext (Datei oder Datei:von-bis)
komponenten=(
  "bergamot-worker (Funkloch)|MPL-2.0|packaging/uebersetzer/worker im Funkloch-Repository|alle|$q/LICENSE"
  "Bergamot translator (inference/src)|MPL-2.0|https://github.com/mozilla/translations @ $commit|alle|$q/LICENSE"
  "Marian NMT (marian-fork)|MIT|mozilla/translations inference/marian-fork|alle|$i/marian-fork/LICENSE.md"
  "yaml-cpp|MIT|marian-fork/src/3rd_party/yaml-cpp|alle|$m/yaml-cpp/LICENSE"
  "zlib (Kopie in Marian)|Zlib|marian-fork/src/3rd_party/zlib|alle|$m/zlib/zlib.h:1-29"
  "pathie-cpp|BSD-2-Clause|marian-fork/src/3rd_party/pathie-cpp|alle|$m/pathie-cpp/LICENSE"
  "faiss (Auszug: IndexLSH)|MIT|marian-fork/src/3rd_party/faiss|alle|$m/faiss/LICENSE"
  "cnpy|MIT|marian-fork/src/3rd_party/cnpy|alle|$m/cnpy/LICENSE"
  "phf|MIT|marian-fork/src/3rd_party/phf|alle|$m/phf/LICENSE"
  "spdlog (mit eingebettetem fmt)|MIT|marian-fork/src/3rd_party/spdlog|alle|$m/spdlog/LICENSE"
  "CLI11|BSD-3-Clause|marian-fork/src/3rd_party/CLI|alle|$m/CLI/LICENSE"
  "mio|MIT|marian-fork/src/3rd_party/mio|alle|$m/mio/LICENSE"
  "zstr|MIT|marian-fork/src/3rd_party/zstr|alle|$m/zstr/LICENSE"
  "umHalf (half_float)|BSD-3-Clause|marian-fork/src/3rd_party/half_float|alle|$m/half_float/umHalf.h:2-38"
  "ThreadPool (Progsch/Zeman)|Zlib|marian-fork/src/3rd_party/threadpool.h|alle|$m/threadpool.h:1-26"
  "sse_mathfun (Pommier)|Zlib|marian-fork/src/3rd_party/sse_mathfun.h|alle|$m/sse_mathfun.h:1-9"
  "avx_mathfun (Garberoglio)|Zlib|marian-fork/src/3rd_party/avx_mathfun.h|alle|$m/avx_mathfun.h:1-30"
  "ExceptionWithCallStack (Microsoft)|MIT|marian-fork/src/3rd_party/ExceptionWithCallStack.cpp|alle|$i/marian-fork/LICENSE.md"
  "SentencePiece (browsermt)|Apache-2.0|https://github.com/browsermt/sentencepiece|alle|$m/sentencepiece/LICENSE"
  "protobuf-lite (in SentencePiece)|BSD-3-Clause|sentencepiece/third_party/protobuf-lite|alle|$m/sentencepiece/third_party/protobuf-lite/LICENSE"
  "Abseil-Auszug (in SentencePiece)|Apache-2.0|sentencepiece/third_party/absl|alle|$m/sentencepiece/third_party/absl/LICENSE"
  "darts-clone (in SentencePiece)|BSD-2-Clause|sentencepiece/third_party/darts_clone|alle|$m/sentencepiece/third_party/darts_clone/LICENSE"
  "esaxx (in SentencePiece)|MIT|sentencepiece/third_party/esaxx|alle|$m/sentencepiece/third_party/esaxx/LICENSE"
  "ssplit-cpp (nur C++-Code; die LGPL-Präfixlisten werden nicht mitgeliefert)|Apache-2.0|https://github.com/browsermt/ssplit-cpp|alle|$i/3rd_party/ssplit-cpp/LICENSE.md:1-20"
  "PCRE2 10.39 (mit sljit)|BSD-3-Clause (mit Ausnahme für Binärdateien)|https://github.com/PhilipHazel/pcre2|alle|$i/3rd_party/ssplit-cpp/src/3rd-party/pcre2-10.39/LICENCE"
  "intgemm|MIT|https://github.com/kpu/intgemm|x86_64 (Linux, macOS, Windows)|$m/intgemm/LICENSE"
  "ruy|Apache-2.0|https://github.com/google/ruy|arm64 (Linux, macOS); x86_64 Linux/Windows als SGEMM|$m/ruy/LICENSE"
  "cpuinfo (in ruy)|BSD-2-Clause|ruy/third_party/cpuinfo|wie ruy|$m/ruy/third_party/cpuinfo/LICENSE"
  "simd_utils|BSD-2-Clause|https://github.com/browsermt/simd_utils|arm64 (Linux, macOS)|$m/simd_utils/LICENSE"
)

sha() { if command -v sha256sum >/dev/null 2>&1; then sha256sum | cut -d' ' -f1; else shasum -a 256 | cut -d' ' -f1; fi; }
text() {
  local spec="$1" datei bereich
  datei="${spec%%:*}"
  # Windows-Laufwerksbuchstaben (C:/…) nicht als Bereich deuten
  if [[ "$spec" =~ :([0-9]+-[0-9]+)$ ]]; then
    bereich="${BASH_REMATCH[1]}"; datei="${spec%:*}"
    sed -n "${bereich%-*},${bereich#*-}p" "$datei"
  else
    cat "$spec"
  fi
}

{
  echo "bergamot-worker (Funkloch Übersetzer) – enthaltene Software und Lizenzen"
  echo "========================================================================"
  echo
  echo "Gebaut aus mozilla/translations, Commit $commit (Ordner inference/),"
  echo "mit den Patches aus packaging/uebersetzer/patches/ (Quelltext im"
  echo "Funkloch-Repository, MPL-2.0 Abschnitt 3.2: Quelltext ist dort verfügbar)."
  echo "Systembibliotheken (libc, libstdc++/libc++, Accelerate, Windows-CRT statisch)"
  echo "sind nicht aufgeführt. Kein GPL-Code."
  echo
  echo "Die Übersetzungsmodelle (eigene Pakete) stehen unter MPL-2.0 (Mozilla)."
  echo
  n=0
  for k in "${komponenten[@]}"; do
    IFS='|' read -r name lizenz herkunft plattformen _ <<<"$k"
    n=$((n + 1))
    printf '%2d. %s\n    Lizenz: %s\n    Herkunft: %s\n    Plattformen: %s\n' "$n" "$name" "$lizenz" "$herkunft" "$plattformen"
  done
  echo
  echo "Lizenztexte"
  echo "==========="
  gesehen=""   # Zeilen "hash name" (ohne assoziative Felder: macOS hat bash 3.2)
  for k in "${komponenten[@]}"; do
    IFS='|' read -r name lizenz _ _ spec <<<"$k"
    inhalt="$(text "$spec")"
    h="$(printf '%s' "$inhalt" | sha)"
    echo
    echo "------------------------------------------------------------------------"
    echo "$name ($lizenz)"
    echo "------------------------------------------------------------------------"
    frueher="$(printf '%s\n' "$gesehen" | sed -n "s/^$h //p" | head -n 1)"
    if [ -n "$frueher" ]; then
      echo "(gleicher Text wie bei: $frueher)"
    else
      gesehen="$gesehen
$h $name"
      printf '%s\n' "$inhalt"
    fi
  done
} > "$aus"
echo "Geschrieben: $aus ($(wc -c < "$aus") Bytes)"
