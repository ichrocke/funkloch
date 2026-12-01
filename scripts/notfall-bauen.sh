#!/bin/sh
# notfall-bauen.sh - baut das Funkloch Notfall-Paket (ZIM fuer Funkloch Wiki) und das Druck-PDF.
#
# Was das Skript tut:
#   1. baut aus inhalte/notfall/ mit `funkloch-pack zim` das ZIM-Archiv
#      notfall-de-JJJJ-MM.zim (JJJJ-MM aus `datum` in paket.toml, nicht "jetzt"),
#   2. baut es ein zweites Mal und vergleicht die Bytes (reproduzierbar?),
#   3. erzeugt die Druckfassung (HTML) und daraus mit Chrome/Chromium headless
#      das PDF notfall-de-JJJJ-MM.pdf; mit pdftotext (poppler) werden in einem
#      zweiten Durchgang die Seitenzahlen ins Inhaltsverzeichnis eingetragen,
#   4. gibt Dateiname, Groesse und SHA-256 im Format fuer einen Katalogeintrag aus.
# Es wird NICHTS hochgeladen. Das PDF ist nicht bytegleich reproduzierbar
# (Chrome schreibt ein Erstellungsdatum hinein), das ZIM schon.
#
# Voraussetzungen: cargo; fuer das PDF Google Chrome oder Chromium
#                  (Pfad in CHROME, sonst gesucht); optional pdftotext.
#
# Aufruf:
#   sh scripts/notfall-bauen.sh [-q QUELLE] [-o ORDNER] [-n]
#     -q QUELLE  Quellordner mit paket.toml (Standard: inhalte/notfall)
#     -o ORDNER  Ausgabeordner (Standard: inhalte-ausgabe, von Git ausgeschlossen)
#     -n         ohne PDF

set -eu

QUELLE="inhalte/notfall"
AUSGABE="inhalte-ausgabe"
PDF=1

fehler() { echo "Fehler: $*" >&2; exit 1; }

while getopts "q:o:nh" opt; do
  case "$opt" in
    q) QUELLE=$OPTARG ;;
    o) AUSGABE=$OPTARG ;;
    n) PDF=0 ;;
    *) sed -n '2,24p' "$0"; exit 2 ;;
  esac
done

[ -f "$QUELLE/paket.toml" ] || fehler "$QUELLE/paket.toml fehlt"
DATUM=$(sed -n 's/^datum *= *"\([0-9-]*\)".*/\1/p' "$QUELLE/paket.toml" | head -n 1)
case "$DATUM" in
  [0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]) ;;
  *) fehler "datum in $QUELLE/paket.toml fehlt oder ist nicht JJJJ-MM-TT" ;;
esac
VERSION=$(echo "$DATUM" | cut -c1-7)
NAME="notfall-de-$VERSION"
mkdir -p "$AUSGABE"
ZIM="$AUSGABE/$NAME.zim"
DRUCK="$AUSGABE/$NAME-druck.html"
PDFDATEI="$AUSGABE/$NAME.pdf"

sha256() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1
  else shasum -a 256 "$1" | cut -d' ' -f1; fi
}
groesse() { wc -c < "$1" | tr -d ' '; }

TMPDIR_BAU=$(mktemp -d)
trap 'rm -rf "$TMPDIR_BAU"' EXIT

cargo build -q -p funkloch-pack
PACK=$(cargo metadata --format-version 1 --no-deps 2>/dev/null \
  | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')/debug/funkloch-pack
[ -x "$PACK" ] || PACK="target/debug/funkloch-pack"

echo "== ZIM bauen ($ZIM)"
"$PACK" zim --quelle "$QUELLE" --aus "$ZIM" --druck "$DRUCK" > "$TMPDIR_BAU/pack.log" \
  || { cat "$TMPDIR_BAU/pack.log" >&2; fehler "funkloch-pack zim"; }
TEILE=$(sed -n 's/^Teile: *//p' "$TMPDIR_BAU/pack.log")

echo "== Reproduzierbar? (zweiter Bau, Bytevergleich)"
"$PACK" zim --quelle "$QUELLE" --aus "$TMPDIR_BAU/zweit.zim" > /dev/null
cmp -s "$ZIM" "$TMPDIR_BAU/zweit.zim" || fehler "zweiter Bau liefert andere Bytes"
echo "   ja, gleiche Bytes"

if [ "$PDF" = 1 ]; then
  CHROME_BIN=${CHROME:-}
  if [ -z "$CHROME_BIN" ]; then
    for c in "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" \
             "/Applications/Chromium.app/Contents/MacOS/Chromium" \
             google-chrome google-chrome-stable chromium chromium-browser; do
      if [ -x "$c" ] || command -v "$c" >/dev/null 2>&1; then CHROME_BIN=$c; break; fi
    done
  fi
  [ -n "$CHROME_BIN" ] || fehler "Chrome/Chromium nicht gefunden (CHROME=... setzen oder -n)"

  drucken() {
    ABS=$(cd "$(dirname "$DRUCK")" && pwd)/$(basename "$DRUCK")
    "$CHROME_BIN" --headless=new --disable-gpu --no-first-run --no-pdf-header-footer \
      --user-data-dir="$TMPDIR_BAU/profil" --print-to-pdf="$PDFDATEI" "file://$ABS" \
      > "$TMPDIR_BAU/chrome.log" 2>&1 || { cat "$TMPDIR_BAU/chrome.log" >&2; fehler "Chrome"; }
    [ -s "$PDFDATEI" ] || fehler "PDF wurde nicht erzeugt"
  }

  echo "== PDF drucken ($PDFDATEI)"
  drucken
  if command -v pdftotext >/dev/null 2>&1 && [ -n "$TEILE" ]; then
    echo "== Seitenzahlen fuer das Inhaltsverzeichnis"
    pdftotext -layout "$PDFDATEI" "$TMPDIR_BAU/text.txt"
    # Seiten sind durch Seitenvorschub (\f) getrennt; je Teil die erste Seite mit "Teil i von n".
    SEITEN=$(awk -v n="$TEILE" 'BEGIN { RS = "\f" }
      { for (i = 1; i <= n; i++) if (!(i in s) && index($0, "TEIL " i " VON " n) > 0) s[i] = NR }
      END { for (i = 1; i <= n; i++) { if (!(i in s)) { print "FEHLT"; exit } printf "%s%s", (i > 1 ? "," : ""), s[i] } }' \
      "$TMPDIR_BAU/text.txt")
    case "$SEITEN" in
      *FEHLT*|"") echo "   Seitenzahlen nicht gefunden - Inhaltsverzeichnis bleibt ohne Zahlen" ;;
      *)
        "$PACK" zim --quelle "$QUELLE" --aus "$TMPDIR_BAU/dritt.zim" --druck "$DRUCK" \
          --druck-seiten "$SEITEN" > /dev/null
        drucken
        echo "   eingetragen"
        ;;
    esac
  else
    echo "   (pdftotext fehlt: Inhaltsverzeichnis ohne Seitenzahlen)"
  fi
fi

echo
echo "== Ergebnis"
LISTE="$ZIM"
[ "$PDF" = 1 ] && LISTE="$ZIM $PDFDATEI"
for f in $LISTE; do
  echo "$(basename "$f")"
  echo "  size   $(groesse "$f")"
  echo "  sha256 $(sha256 "$f")"
done
echo
echo "Katalog (files):"
echo "  { \"url\": \"https://funkloch.chaosinstitut.de/inhalte/$NAME.zim\", \"sha256\": \"$(sha256 "$ZIM")\", \"size\": $(groesse "$ZIM") }"
echo "Version: $VERSION"
