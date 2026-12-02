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
# Ebenso kommen `needs_packs = false`, `data_dir = true` und `suche = true` (nur wenn vom
# Standard abweichend) aus `[package.metadata.funkloch]`; FELDER_DATEI zeigt auf
# die Datei dafür (`modul-info.py --freigabe-dir` schreibt <crate>.felder.toml).
#
# Ergebnis (fester Name ohne Version): <zielordner>/<id>-<plattform>.tar.gz,
# unter Windows .zip. Inhalt: module.toml, Programm, LICENSE-MIT,
# LICENSE-APACHE, THIRD-PARTY-LICENSES.txt.
#
# Steht im Cargo.toml des Moduls eine GPL-Lizenz (Funkloch Wiki wegen Xapian,
# docs/volltext.md), kommen LICENSE-GPL und QUELLCODE.txt dazu (GPL §6: wo es
# den Quellcode gibt – Repository, Stand/Commit, Tag). Den Stand nimmt das
# Skript aus GITHUB_SHA (CI) oder `git rev-parse HEAD`, die Adresse aus
# GITHUB_SERVER_URL/GITHUB_REPOSITORY, sonst github.com/ichrocke/funkloch.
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
extra=""
if grep -q '^license = "GPL' "$root/crates/$id/Cargo.toml" 2>/dev/null; then
  repo="${GITHUB_SERVER_URL:-https://github.com}/${GITHUB_REPOSITORY:-ichrocke/funkloch}"
  commit="${GITHUB_SHA:-$(git -C "$root" rev-parse HEAD 2>/dev/null || echo unbekannt)}"
  tag=""
  case "${GITHUB_REF:-}" in
    refs/tags/*) tag="${GITHUB_REF#refs/tags/}" ;;
  esac
  # Ausgabedatum (UTC) für die Frist des schriftlichen Angebots.
  datum="$(date -u +%Y-%m-%d)"
  cp "$root/LICENSE-GPL" "$work/"
  {
    echo "$id $version – Quellcode"
    echo
    echo "Dieses Programm ist freie Software unter der GNU General Public License,"
    echo "Version 3 oder neuer (LICENSE-GPL). Es enthält die Suchbibliothek Xapian"
    echo "(GPL-2.0-or-later). Den vollständigen Quellcode, aus dem es gebaut wurde,"
    echo "gibt es kostenlos hier:"
    echo
    echo "  Repository:   $repo"
    echo "  Stand:        $commit"
    if [ -n "$tag" ]; then
      echo "  Release-Tag:  $tag"
    fi
    echo "  Als Archiv:   $repo/archive/$commit.tar.gz"
    echo
    echo "Darin: der Code von $id (crates/$id), die unveränderten Xapian-Quellen"
    echo "(crates/funkloch-xapian/vendor/), alle Bau- und Paketierskripte und die"
    echo "Bauanleitung (README.md, docs/volltext.md). Die Rust-Bibliotheken sind in"
    echo "Cargo.lock mit Version und Prüfsumme festgelegt und kommen von crates.io"
    echo "(\"cargo vendor\" lädt sie alle). Der Quellcode bleibt dort verfügbar,"
    echo "solange dieses Programm angeboten wird."
    echo
    echo "Schriftliches Angebot (GPLv3, Abschnitt 6 b)"
    echo "--------------------------------------------"
    echo "Das Chaosinstitut (https://chaosinstitut.de, Projekt Funkloch:"
    echo "https://funkloch.chaosinstitut.de) bietet jeder Person, die dieses Programm"
    echo "besitzt, für mindestens drei Jahre ab dem $datum – und so lange, wie es"
    echo "dieses Programm anbietet – den vollständigen zugehörigen Quellcode von"
    echo "$id $version (Stand $commit) an: kostenlos zum Herunterladen von"
    echo "$repo (Adressen oben)."
    echo
    echo "Weitergabe, z. B. auf einem USB-Stick: Wer dieses Archiv gelegentlich und"
    echo "nicht gewerblich weitergibt, gibt diese Datei mit (sie steckt im Archiv)"
    echo "und erfüllt damit Abschnitt 6 c der GPL. Wer gewerblich weitergibt (z. B."
    echo "Sticks verkauft), muss den Quellcode selbst beilegen oder anbieten"
    echo "(Abschnitt 6 a oder 6 b)."
    echo
    echo "This program is free software under the GNU General Public License,"
    echo "version 3 or later. Complete corresponding source: see above. Written"
    echo "offer (GPLv3 section 6b): for at least three years from $datum the"
    echo "corresponding source is available to anyone possessing this program, at"
    echo "no charge, from $repo (commit $commit)."
  } > "$work/QUELLCODE.txt"
  extra="LICENSE-GPL QUELLCODE.txt"
fi

mkdir -p "$out"
out="$(cd "$out" && pwd)"
files="module.toml $exe LICENSE-MIT LICENSE-APACHE THIRD-PARTY-LICENSES.txt $extra"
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
