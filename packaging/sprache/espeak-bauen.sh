#!/usr/bin/env bash
# Baut das eSpeak-NG-Programm (GPL-3.0-or-later) samt Daten aus dem Quellbaum
# von quellen-holen.sh. Es wird als GETRENNTES Programm ausgeliefert und nur
# über die Kommandozeile aufgerufen (Text -> IPA), siehe docs/sprache.md.
#
#   packaging/sprache/espeak-bauen.sh <plattform> <quellordner> <zielordner> [bauordner]
#
# Plattformen: linux-x86_64, linux-aarch64, windows-x86_64, macos-arm64,
#              macos-x86_64 (nur das Programm; die Daten sind
#              plattformunabhängig und kommen aus dem arm64-Bau)
#
# Ergebnis im Zielordner (= Ordner espeak/ im Modul-Archiv):
#   espeak-ng[.exe]          das Programm (statisch gegen libespeak-ng gelinkt)
#   espeak-ng-data/          Daten, nur die Wörterbücher aus ESPEAK_SPRACHEN
#   COPYING                  GPL-3.0-Text aus den Quellen
#   QUELLE.txt               genaue Quelle (URL, Commit) und Hinweis auf das Quellarchiv
# Abgeschaltet: mbrola, sonic, pcaudio (keine Tonausgabe nötig), speechPlayer,
# asynchrone Ausgabe. Klatt bleibt (Standard, gehört zum Kern).
set -euo pipefail
plattform="${1:?Aufruf: espeak-bauen.sh <plattform> <quellordner> <zielordner> [bauordner]}"
hier="$(cd "$(dirname "$0")" && pwd)"
. "$hier/pins.sh"
quelle="$(cd "${2:?Quellordner fehlt}" && pwd)/espeak-ng"
ziel="${3:?Zielordner fehlt}"
bau="${4:-$(dirname "$quelle")/bau-espeak-$plattform}"

jobs="$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 4)"
opts=(
  -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF
  -DUSE_MBROLA=OFF -DUSE_LIBSONIC=OFF -DUSE_LIBPCAUDIO=OFF -DUSE_SPEECHPLAYER=OFF
  -DUSE_ASYNC=OFF -DENABLE_TESTS=OFF -DESPEAK_COMPAT=OFF -DESPEAK_BUILD_MANPAGES=OFF
)
nur_programm=0
case "$plattform" in
  linux-*) ;;
  windows-x86_64)
    opts+=(-G Ninja -DCMAKE_POLICY_DEFAULT_CMP0091=NEW -DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded) ;;
  macos-arm64)
    opts+=(-DCMAKE_OSX_ARCHITECTURES=arm64 -DCMAKE_OSX_DEPLOYMENT_TARGET=11.0) ;;
  macos-x86_64)
    opts+=(-DCMAKE_OSX_ARCHITECTURES=x86_64 -DCMAKE_OSX_DEPLOYMENT_TARGET=10.15)
    nur_programm=1 ;;
  *) echo "Unbekannte Plattform: $plattform" >&2; exit 2 ;;
esac

cmake -S "$quelle" -B "$bau" "${opts[@]}"
if [ "$nur_programm" = 1 ]; then
  cmake --build "$bau" --config Release -j "$jobs" --target espeak-ng-bin
else
  cmake --build "$bau" --config Release -j "$jobs"
fi

rm -rf "$ziel"; mkdir -p "$ziel"
exe="$bau/src/espeak-ng"
case "$plattform" in windows-*) exe="$exe.exe" ;; esac
cp "$exe" "$ziel/"
case "$plattform" in
  linux-*) strip --strip-unneeded "$ziel/espeak-ng" ;;
  macos-*) strip -x "$ziel/espeak-ng" ;;
esac

if [ "$nur_programm" = 0 ]; then
  d="$bau/espeak-ng-data"
  z="$ziel/espeak-ng-data"
  mkdir -p "$z"
  for f in phondata phonindex phontab intonations; do cp "$d/$f" "$z/"; done
  cp -R "$d/lang" "$z/"
  mkdir -p "$z/voices"; cp -R "$d/voices/!v" "$z/voices/"
  for s in $ESPEAK_SPRACHEN; do
    if [ ! -f "$d/${s}_dict" ]; then echo "Wörterbuch fehlt: ${s}_dict" >&2; exit 1; fi
    cp "$d/${s}_dict" "$z/"
  done
fi

cp "$quelle/COPYING" "$ziel/COPYING"
cat > "$ziel/QUELLE.txt" <<EOF
eSpeak NG $ESPEAK_VERSION – Aussprache-Hilfe für Funkloch Sprache
=================================================================

Dieses Programm (espeak-ng) und seine Daten (espeak-ng-data) stehen unter der
GNU General Public License, Version 3 oder später (GPL-3.0-or-later), Text in
COPYING. Es ist ein eigenständiges Programm; Funkloch Sprache ruft es nur über
die Kommandozeile auf (Text hinein, Lautschrift heraus).

Quelltext:  $ESPEAK_REPO
Commit:     $ESPEAK_COMMIT
            https://github.com/espeak-ng/espeak-ng/tree/$ESPEAK_COMMIT
Gebaut ohne Änderungen am Quelltext, mit CMake und diesen Optionen:
  ${opts[*]}
Mitgeliefert sind nur die Wörterbücher: $ESPEAK_SPRACHEN

Das vollständige Quellarchiv (espeak-ng-$ESPEAK_COMMIT.tar.gz) liegt als Datei
neben jeder Funkloch-Veröffentlichung, die dieses Programm enthält; erzeugt mit
packaging/sprache/espeak-quellarchiv.sh im Funkloch-Repository. Auf Anfrage
stellen wir den Quelltext auch auf anderem Weg bereit (GPL-3.0, Abschnitt 6).
EOF
echo "eSpeak NG ($plattform):"
ls -l "$ziel"
[ -d "$ziel/espeak-ng-data" ] && du -sh "$ziel/espeak-ng-data"
true
