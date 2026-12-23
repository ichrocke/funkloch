#!/usr/bin/env bash
# Holt die Quellen für bergamot-worker (Funkloch Übersetzer) mit festen
# Commits, prüft sie und legt einen sauberen Quellbaum ohne .git an:
#
#   packaging/uebersetzer/bergamot-holen.sh <zielordner>
#
# Ergebnis: <zielordner>/inference (Bergamot + Marian-Fork mit den nötigen
# Untermodulen), <zielordner>/LICENSE (MPL-2.0 von mozilla/translations),
# PCRE2 als Quell-Tarball (SHA-256 geprüft) im ssplit-Ordner und die Patches
# aus packaging/uebersetzer/patches/ angewendet. Eine Stempeldatei merkt sich
# Commit + Patch-Stand; passt sie, macht das Skript nichts.
#
# Es werden nur Quelltexte geholt, keine fertigen Programme.
# Benötigt: git, curl, tar, patch (Git für Windows bringt alles mit).
set -euo pipefail
shopt -s nullglob
# git-Einstellungen für alle Aufrufe hier, auch für die Untermodul-Klone. Nur an dieser
# einen Stelle setzen: Ein zweiter Block mit GIT_CONFIG_KEY_0 überschreibt den ersten.
export GIT_CONFIG_COUNT=4
# Keine Zeilenende-Umwandlung (Windows-Runner haben core.autocrlf=true), sonst passen
# die Patches nicht.
export GIT_CONFIG_KEY_0=core.autocrlf GIT_CONFIG_VALUE_0=false
# Kein automatisches Aufräumen im Hintergrund: Nach einem Fetch startet git sonst
# "gc --auto"/"maintenance" als abgelösten Prozess, der noch in .git schreibt, während
# unten schon gelöscht wird ("rm: … Directory not empty", so im Release-Lauf v0.4.0 zweimal).
export GIT_CONFIG_KEY_1=gc.auto GIT_CONFIG_VALUE_1=0
export GIT_CONFIG_KEY_2=maintenance.auto GIT_CONFIG_VALUE_2=false
export GIT_CONFIG_KEY_3=gc.autoDetach GIT_CONFIG_VALUE_3=false

# mozilla/translations, Stand 2026-11-19 (siehe docs/uebersetzer.md)
TRANSLATIONS_REPO="https://github.com/mozilla/translations.git"
TRANSLATIONS_COMMIT="69c16b73f5e907466799d79e14b8df2241479c41"

# Untermodule, die der Bau wirklich braucht (Pfad unter inference/ = Commit).
# Die Commits stehen im Baum von mozilla/translations; das Skript prüft,
# dass genau diese ausgecheckt wurden. Nicht geholt werden: emsdk (WASM),
# fbgemm/nccl/onnxjs/simple-websocket-server (abgeschaltet).
UNTERMODULE=(
  "3rd_party/ssplit-cpp=a311f9865ade34db1e8e080e6cc146f55dafb067"
  "marian-fork/src/3rd_party/sentencepiece=ae41b7740d7006596bb9257e83340b2620db9d00"
  "marian-fork/src/3rd_party/intgemm=f7401513da71758dacce52fed1c7855549abee59"
  "marian-fork/src/3rd_party/ruy=2d950b3bfa7ebfbe7a97ecb44b1cc4da5ac1d6f0"
  "marian-fork/src/3rd_party/simd_utils=d0793d86aea9036a5bc77b9ca7791dff024168ca"
)
# Untermodul von ruy
CPUINFO_COMMIT="5916273f79a21551890fd3d56fc5375a78d1598d"

# PCRE2 für ssplit (statt einer Systembibliothek), offizieller Quell-Tarball
PCRE2_VERSION="10.39"
PCRE2_SHA256="0781bd2536ef5279b1943471fdcdbd9961a2845e1d2c9ad849b9bd98ba1a9bd4"
PCRE2_URL="https://github.com/PhilipHazel/pcre2/releases/download/pcre2-${PCRE2_VERSION}/pcre2-${PCRE2_VERSION}.tar.gz"

ziel="${1:?Aufruf: bergamot-holen.sh <zielordner>}"
hier="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$ziel"
ziel="$(cd "$ziel" && pwd)"

sha256() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1
  else shasum -a 256 "$1" | cut -d' ' -f1; fi
}

# Stempel: Commit + Inhalt aller Patches + dieses Skripts
stempel="$TRANSLATIONS_COMMIT"
for f in "$hier"/bergamot-holen.sh "$hier"/patches/*.patch; do
  stempel="$stempel $(sha256 "$f")"
done
if [ -f "$ziel/.stempel" ] && [ "$(cat "$ziel/.stempel")" = "$stempel" ] && [ -d "$ziel/inference" ]; then
  echo "Quellen sind aktuell: $ziel"
  exit 0
fi

rm -rf "$ziel/git" "$ziel/inference" "$ziel/LICENSE" "$ziel/.stempel"
git_dir="$ziel/git"
git init -q "$git_dir"
cd "$git_dir"
git remote add origin "$TRANSLATIONS_REPO"
echo "Hole mozilla/translations $TRANSLATIONS_COMMIT"
git fetch -q --depth 1 origin "$TRANSLATIONS_COMMIT"
git -c advice.detachedHead=false checkout -q FETCH_HEAD
test "$(git rev-parse HEAD)" = "$TRANSLATIONS_COMMIT"

for eintrag in "${UNTERMODULE[@]}"; do
  pfad="inference/${eintrag%%=*}"; soll="${eintrag#*=}"
  ist="$(git ls-tree HEAD "$pfad" | awk '{print $3}')"
  if [ "$ist" != "$soll" ]; then
    echo "Untermodul $pfad: Baum nennt $ist, erwartet $soll" >&2; exit 1
  fi
  echo "Hole $pfad ($soll)"
  git submodule update -q --init --depth 1 -- "$pfad"
  test "$(git -C "$pfad" rev-parse HEAD)" = "$soll"
done
ruy="inference/marian-fork/src/3rd_party/ruy"
test "$(git -C "$ruy" ls-tree HEAD third_party/cpuinfo | awk '{print $3}')" = "$CPUINFO_COMMIT"
git -C "$ruy" submodule update -q --init --depth 1 -- third_party/cpuinfo
test "$(git -C "$ruy/third_party/cpuinfo" rev-parse HEAD)" = "$CPUINFO_COMMIT"

# Sauberer Quellbaum ohne .git: Sonst ruft der CMake-Bau von Bergamot/Marian
# selbst "git submodule update --init --recursive" auf und holt alles nach.
cd "$ziel"
tar -C "$git_dir" --exclude=.git -cf - inference LICENSE | tar -xf -
# Zur Sicherheit mit Wiederholung löschen.
for versuch in 1 2 3 4 5; do
  rm -rf "$git_dir" 2>/dev/null && break
  sleep 2
done
rm -rf "$git_dir"

# PCRE2 dorthin, wo ssplit es sucht (dann lädt CMake nichts selbst)
pcre_tar="$ziel/pcre2-${PCRE2_VERSION}.tar.gz"
if [ ! -f "$pcre_tar" ]; then
  echo "Hole PCRE2 $PCRE2_VERSION"
  curl -fsSL --retry 3 -o "$pcre_tar.part" "$PCRE2_URL"
  mv "$pcre_tar.part" "$pcre_tar"
fi
ist="$(sha256 "$pcre_tar")"
if [ "$ist" != "$PCRE2_SHA256" ]; then
  echo "SHA-256 von PCRE2 stimmt nicht: $ist" >&2; rm -f "$pcre_tar"; exit 1
fi
pcre_dir="$ziel/inference/3rd_party/ssplit-cpp/src/3rd-party"
tar -C "$pcre_dir" -xzf "$pcre_tar"
test -f "$pcre_dir/pcre2-${PCRE2_VERSION}/configure"

# Eigene Korrekturen (Begründung steht jeweils oben in der Patch-Datei)
for p in "$hier"/patches/*.patch; do
  echo "Wende an: $(basename "$p")"
  # --binary: keine CRLF-Umwandlung durch das msys-patch der Git-Bash (Patch 04)
  # Zur Sicherheit erst trocken prüfen, notfalls ohne Leerraum-Vergleich (-l).
  if patch --binary --dry-run -s -p1 -N -d "$ziel/inference" < "$p" >/dev/null; then
    patch --binary -s -p1 -N -d "$ziel/inference" < "$p"
  else
    echo "  (passt nicht wörtlich, versuche ohne Leerraum-Vergleich)"
    patch --binary -l -s -p1 -N -d "$ziel/inference" < "$p"
  fi
done

echo "$stempel" > "$ziel/.stempel"
echo "Quellen fertig: $ziel"
