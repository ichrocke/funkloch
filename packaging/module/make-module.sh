#!/bin/sh
# Packt ein fertiges Modul-Programm als Modul-Archiv (FUNKLOCH.md §6).
#
#   packaging/module/make-module.sh <id> <version> <plattform> <programm> \
#     <third-party-lizenzen.txt> <zielordner> [dateityp …]
#
# Beispiel:
#   packaging/module/make-module.sh funkloch-wiki 0.2.0 linux-x86_64 \
#     target/release/funkloch-wiki target/THIRD-PARTY-LICENSES.txt dist zim
#
# Ergebnis (fester Name ohne Version): <zielordner>/<id>-<plattform>.tar.gz,
# unter Windows .zip. Inhalt: module.toml, Programm, LICENSE-MIT,
# LICENSE-APACHE, THIRD-PARTY-LICENSES.txt.
set -eu
# macOS: keine ._-Dateien und erweiterten Attribute ins Archiv.
export COPYFILE_DISABLE=1

id="$1"; version="$2"; platform="$3"; bin="$4"; third="$5"; out="$6"
shift 6
root="$(cd "$(dirname "$0")/../.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

accepts=""
for t in "$@"; do
  accepts="${accepts:+$accepts, }\"$t\""
done

exe="$id"
case "$platform" in
  windows-*) exe="$id.exe" ;;
esac

cp "$bin" "$work/$exe"
chmod 755 "$work/$exe"
cat > "$work/module.toml" <<TOML
id = "$id"
version = "$version"
executable = "$id"
accepts_packs = [$accepts]
TOML
cp "$root/LICENSE-MIT" "$root/LICENSE-APACHE" "$work/"
cp "$third" "$work/THIRD-PARTY-LICENSES.txt"

mkdir -p "$out"
out="$(cd "$out" && pwd)"
files="module.toml $exe LICENSE-MIT LICENSE-APACHE THIRD-PARTY-LICENSES.txt"
case "$platform" in
  windows-*)
    rm -f "$out/$id-$platform.zip"
    (cd "$work" && 7z a -tzip "$out/$id-$platform.zip" $files >/dev/null)
    echo "$out/$id-$platform.zip"
    ;;
  *)
    tar -czf "$out/$id-$platform.tar.gz" -C "$work" $files
    echo "$out/$id-$platform.tar.gz"
    ;;
esac
