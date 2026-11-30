#!/bin/sh
# Schneller Testbuild NUR für macOS – ohne auf GitHub Actions zu warten.
#
#   scripts/test-release-mac.sh
#
# Baut Funkloch.app und die Module funkloch-wiki und funkloch-karte (Intel + Apple Silicon),
# erzeugt einen Katalog mit Launcher, Modul und den Inhaltspaketen aus
# catalog/catalog.base.json (Downloads direkt von Kiwix), signiert ihn mit dem
# lokalen Release-Schlüssel und lädt alles in das Vorab-Release „test“ hoch.
# Ein Launcher, der die Testquelle eingetragen hat, bietet den Build danach
# als Update an, dazu „Funkloch Wiki“, „Funkloch Karte“ und die Wikipedia-Pakete:
#
#   https://github.com/ichrocke/funkloch/releases/download/test/catalog.json
#   (im Launcher unter „Quellen“ einmal hinzufügen)
#
# Jedes Programm hat seine eigene Version (Cargo.toml des Crates). Testbuilds
# heißen <eigene Version>.<laufende Nummer>, z. B. Launcher 0.2.0.3 und Wiki
# 0.3.0.1: neuer als die Basisversion, älter als die nächste echte. Die Nummer
# zählt je Programm und Basisversion getrennt. Der min_launcher je Modul kommt
# aus dessen Cargo.toml. Echte Releases für alle Systeme entstehen weiterhin
# nur über einen Tag (siehe README).
set -eu

repo="ichrocke/funkloch"
key="${FUNKLOCH_RELEASE_KEY:-$HOME/.config/funkloch-release/release-secret.key}"
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

[ "$(uname -s)" = "Darwin" ] || { echo "Nur unter macOS." >&2; exit 1; }
[ -f "$key" ] || { echo "Geheimer Schlüssel fehlt: $key" >&2; exit 1; }
command -v cargo-about >/dev/null 2>&1 || {
  echo "cargo-about fehlt: cargo install cargo-about --locked --features cli" >&2; exit 1; }

eval "$(packaging/modul-info.py --env)"
keydir="$(dirname "$key")"
# Nächste laufende Nummer für ein Programm: nummer <crate> <basisversion>
nummer() {
  f="$keydir/test-$1-$2.count"
  echo $(( $(cat "$f" 2>/dev/null || echo 0) + 1 ))
}
n_launcher="$(nummer funkloch-launcher "$LAUNCHER_VERSION")"
n_wiki="$(nummer funkloch-wiki "$WIKI_VERSION")"
n_karte="$(nummer funkloch-karte "$KARTE_VERSION")"
ver="$LAUNCHER_VERSION.$n_launcher"
wiki_ver="$WIKI_VERSION.$n_wiki"
karte_ver="$KARTE_VERSION.$n_karte"
echo "== Testbuild: Launcher $ver, Funkloch Wiki $wiki_ver, Funkloch Karte $karte_ver"

for t in aarch64-apple-darwin x86_64-apple-darwin; do
  FUNKLOCH_VERSION_OVERRIDE="$ver" \
  FUNKLOCH_WIKI_VERSION_OVERRIDE="$wiki_ver" \
  FUNKLOCH_KARTE_VERSION_OVERRIDE="$karte_ver" \
  MACOSX_DEPLOYMENT_TARGET=10.13 \
    cargo build --release --locked -p funkloch-launcher -p funkloch-wiki -p funkloch-karte --target "$t"
done
cargo build --release --locked -p funkloch-pack

work="$root/target/test-release"
rm -rf "$work"; mkdir -p "$work/stage" "$work/dist" "$work/licenses"
for crate in funkloch-launcher funkloch-wiki funkloch-karte; do
  cargo about generate --locked -c packaging/licenses/about.toml \
    -m "crates/$crate/Cargo.toml" packaging/licenses/about.hbs \
    -o "$work/licenses/THIRD-PARTY-$crate.txt" 2>/dev/null
done
# Die Karte bettet MapLibre, pmtiles.js und Noto Sans ein → Lizenztexte anhängen.
{ printf '\n\n'; cat crates/funkloch-karte/assets/THIRD-PARTY.txt; } \
  >> "$work/licenses/THIRD-PARTY-funkloch-karte.txt"
lipo -create -output "$work/stage/funkloch" \
  target/aarch64-apple-darwin/release/funkloch \
  target/x86_64-apple-darwin/release/funkloch
packaging/macos/make-app.sh "$work/stage/funkloch" "$ver" "$work/stage" \
  "$work/licenses/THIRD-PARTY-funkloch-launcher.txt" >/dev/null
ditto -c -k --keepParent --norsrc --noextattr "$work/stage/Funkloch.app" \
  "$work/dist/funkloch-macos-universal.zip"

# Module: universell, ad hoc signiert (lipo macht die Signaturen ungültig).
for m in funkloch-wiki funkloch-karte; do
  lipo -create -output "$work/stage/$m" \
    "target/aarch64-apple-darwin/release/$m" \
    "target/x86_64-apple-darwin/release/$m"
  codesign --force -s - "$work/stage/$m"
  codesign --verify --strict "$work/stage/$m"
done
packaging/module/make-module.sh funkloch-wiki "$wiki_ver" macos-universal \
  "$work/stage/funkloch-wiki" "$work/licenses/THIRD-PARTY-funkloch-wiki.txt" \
  "$work/dist" zim >/dev/null
packaging/module/make-module.sh funkloch-karte "$karte_ver" macos-universal \
  "$work/stage/funkloch-karte" "$work/licenses/THIRD-PARTY-funkloch-karte.txt" \
  "$work/dist" pmtiles >/dev/null

pack="target/release/funkloch-pack"
base_url="https://github.com/$repo/releases/download/test/"
"$pack" launcher --dir "$work/dist" --version "$ver" --name "Funkloch Testkanal" \
  --base-url "$base_url" --out "$work/dist/catalog.json"
"$pack" module --dir "$work/dist" --id funkloch-wiki --version "$wiki_ver" \
  --name "Funkloch Wiki" \
  --description "Liest Wikipedia und andere ZIM-Archive offline im Browser." \
  --min-launcher "$WIKI_MIN_LAUNCHER" --base-url "$base_url" \
  --catalog "$work/dist/catalog.json" --out "$work/dist/catalog.json"
"$pack" module --dir "$work/dist" --id funkloch-karte --version "$karte_ver" \
  --name "Funkloch Karte" \
  --description "Zeigt Offline-Karten (PMTiles) im Browser." \
  --min-launcher "$KARTE_MIN_LAUNCHER" --base-url "$base_url" \
  --catalog "$work/dist/catalog.json" --out "$work/dist/catalog.json"
"$pack" packs --template catalog/catalog.base.json \
  --catalog "$work/dist/catalog.json" --out "$work/dist/catalog.json"
"$pack" sign --key "$key" "$work/dist/catalog.json"
"$pack" verify "$work/dist/catalog.json"

if ! gh release view test --repo "$repo" >/dev/null 2>&1; then
  gh release create test --repo "$repo" --prerelease --target main \
    --title "Testkanal (nur macOS)" \
    --notes "Schnelle Testbuilds nur für macOS, nicht für den normalen Gebrauch. Die richtigen Downloads stehen im neuesten Release."
fi
gh release upload test --repo "$repo" --clobber \
  "$work/dist/funkloch-macos-universal.zip" \
  "$work/dist/funkloch-wiki-macos-universal.tar.gz" \
  "$work/dist/funkloch-karte-macos-universal.tar.gz" \
  "$work/dist/catalog.json" "$work/dist/catalog.json.sig"

echo "$n_launcher" > "$keydir/test-funkloch-launcher-$LAUNCHER_VERSION.count"
echo "$n_wiki" > "$keydir/test-funkloch-wiki-$WIKI_VERSION.count"
echo "$n_karte" > "$keydir/test-funkloch-karte-$KARTE_VERSION.count"
echo "== Fertig im Testkanal: Launcher $ver, Funkloch Wiki $wiki_ver, Funkloch Karte $karte_ver (und Wikipedia-Pakete)."
echo "   Lokal: $work/stage/Funkloch.app"
