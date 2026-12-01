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
# Ohne Dateityp (z. B. funkloch-freigabe) steht `accepts_packs = []` in
# module.toml: das Modul braucht keine Pakete.
#
# Hat das Modul in seinem Cargo.toml `[package.metadata.funkloch.freigabe]`,
# kommt ein Abschnitt `[freigabe]` (pfad, name, schreibt) in module.toml. Er
# stammt aus der Datei, auf die FREIGABE_DATEI zeigt (Release-Workflow:
# `modul-info.py --freigabe-dir`), sonst fragt das Skript packaging/modul-info.py
# (braucht Python 3 und cargo).
#
# Ebenso kommen `needs_packs = false` und `data_dir = true` (nur wenn vom
# Standard abweichend) aus `[package.metadata.funkloch]`; FELDER_DATEI zeigt auf
# die Datei dafür (`modul-info.py --freigabe-dir` schreibt <crate>.felder.toml).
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

if [ -n "${FREIGABE_DATEI:-}" ]; then
  freigabe="$(cat "$FREIGABE_DATEI")"
else
  freigabe="$("$root/packaging/modul-info.py" "$id" freigabe)"
fi

if [ -n "${FELDER_DATEI:-}" ]; then
  felder="$(cat "$FELDER_DATEI")"
else
  felder="$("$root/packaging/modul-info.py" "$id" felder)"
fi

cp "$bin" "$work/$exe"
chmod 755 "$work/$exe"
cat > "$work/module.toml" <<TOML
id = "$id"
version = "$version"
executable = "$id"
accepts_packs = [$accepts]
TOML
if [ -n "$felder" ]; then
  printf '%s\n' "$felder" >> "$work/module.toml"
fi
if [ -n "$freigabe" ]; then
  printf '\n%s\n' "$freigabe" >> "$work/module.toml"
fi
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
