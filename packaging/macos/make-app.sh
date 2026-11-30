#!/bin/sh
# Baut Funkloch.app aus einem fertigen (universellen) Programm und signiert
# das Bündel ad hoc. Wird vom Release-Workflow benutzt, geht aber auch lokal.
#
#   packaging/macos/make-app.sh <programm> <version> <zielordner> [third-party.txt]
#
# Ergebnis: <zielordner>/Funkloch.app (Lizenztexte der Bibliotheken, falls
# angegeben, als Contents/Resources/THIRD-PARTY-LICENSES.txt)
set -eu

bin="$1"
version="$2"
out="$3"
third="${4:-}"
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
app="$out/Funkloch.app"

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin" "$app/Contents/MacOS/funkloch"
chmod 755 "$app/Contents/MacOS/funkloch"
sed "s/@VERSION@/$version/g" "$here/Info.plist" > "$app/Contents/Info.plist"
printf 'APPL????' > "$app/Contents/PkgInfo"
cp "$root/LICENSE-MIT" "$root/LICENSE-APACHE" "$app/Contents/Resources/"
if [ -n "$third" ]; then
  cp "$third" "$app/Contents/Resources/THIRD-PARTY-LICENSES.txt"
fi
cp "$root/packaging/icon/funkloch.icns" "$app/Contents/Resources/funkloch.icns"

# lipo und das Kopieren machen eine vorhandene Signatur ungültig → neu (ad hoc) signieren.
codesign --force --deep -s - "$app"
codesign --verify --deep --strict "$app"
echo "$app"
