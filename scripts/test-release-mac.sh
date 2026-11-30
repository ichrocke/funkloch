#!/bin/sh
# Schneller Testbuild NUR für macOS – ohne auf GitHub Actions zu warten.
#
#   scripts/test-release-mac.sh
#
# Baut Funkloch.app und alle Module aus packaging/module.list (Intel + Apple Silicon),
# erzeugt einen Katalog mit Launcher, Modul und den Inhaltspaketen aus
# catalog/catalog.base.json (Downloads direkt von Kiwix), signiert ihn mit dem
# lokalen Release-Schlüssel und lädt alles in das Vorab-Release „test“ hoch.
# Ein Launcher, der die Testquelle eingetragen hat, bietet den Build danach
# als Update an, dazu „Funkloch Wiki“, „Funkloch Karte“, „Funkloch Freigabe“ und
# die Wikipedia-Pakete:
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

# shellcheck source=packaging/module/liste.sh
. packaging/module/liste.sh
eval "$(packaging/modul-info.py --env)"
keydir="$(dirname "$key")"
# Nächste laufende Nummer für ein Programm: nummer <crate> <basisversion>
nummer() {
  f="$keydir/test-$1-$2.count"
  echo $(( $(cat "$f" 2>/dev/null || echo 0) + 1 ))
}
n_launcher="$(nummer funkloch-launcher "$LAUNCHER_VERSION")"
ver="$LAUNCHER_VERSION.$n_launcher"
zusammen="Launcher $ver"
# Je Modul: Testversion <eigene Version>.<Nummer>, <KURZ>_TESTVERSION und <KURZ>_NR.
# FUNKLOCH_<KURZ>_VERSION_OVERRIDE bringt sie zur Bauzeit ins Programm.
for crate in $MODUL_CRATES; do
  kurz="$(grep "^$crate|" "$MODUL_LISTE" | cut -d'|' -f2)"
  name="$(grep "^$crate|" "$MODUL_LISTE" | cut -d'|' -f3)"
  K="$(printf '%s' "$kurz" | tr 'a-z' 'A-Z')"
  basis="$(modul_var "$kurz" VERSION)"
  n="$(nummer "$crate" "$basis")"
  eval "${K}_NR=$n; ${K}_TESTVERSION=$basis.$n"
  export "FUNKLOCH_${K}_VERSION_OVERRIDE=$basis.$n"
  zusammen="$zusammen, $name $basis.$n"
done
echo "== Testbuild: $zusammen"

for t in aarch64-apple-darwin x86_64-apple-darwin; do
  FUNKLOCH_VERSION_OVERRIDE="$ver" \
  MACOSX_DEPLOYMENT_TARGET=10.13 \
    # shellcheck disable=SC2086
    cargo build --release --locked -p funkloch-launcher $MODUL_P --target "$t"
done
cargo build --release --locked -p funkloch-pack

work="$root/target/test-release"
rm -rf "$work"; mkdir -p "$work/stage" "$work/dist" "$work/licenses"
for crate in funkloch-launcher $MODUL_CRATES; do
  cargo about generate --locked -c packaging/licenses/about.toml \
    -m "crates/$crate/Cargo.toml" packaging/licenses/about.hbs \
    -o "$work/licenses/THIRD-PARTY-$crate.txt" 2>/dev/null
done
# Module mit eingebetteten Dateien (Karte: MapLibre, pmtiles.js, Noto Sans) haben in
# Spalte 6 der Modulliste zusätzliche Lizenztexte → hinten anhängen.
while IFS='|' read -r crate _ _ _ _ extra; do
  case "$crate" in ''|'#'*) continue ;; esac
  if [ "$extra" != "-" ]; then
    { printf '\n\n'; cat "$extra"; } >> "$work/licenses/THIRD-PARTY-$crate.txt"
  fi
done < "$MODUL_LISTE"
# Freigabe-Angaben ([freigabe] in module.toml) aus den Crate-Metadaten.
packaging/modul-info.py --freigabe-dir "$work/meta"
lipo -create -output "$work/stage/funkloch" \
  target/aarch64-apple-darwin/release/funkloch \
  target/x86_64-apple-darwin/release/funkloch
packaging/macos/make-app.sh "$work/stage/funkloch" "$ver" "$work/stage" \
  "$work/licenses/THIRD-PARTY-funkloch-launcher.txt" >/dev/null
ditto -c -k --keepParent --norsrc --noextattr "$work/stage/Funkloch.app" \
  "$work/dist/funkloch-macos-universal.zip"

# Module: universell, ad hoc signiert (lipo macht die Signaturen ungültig).
for m in $MODUL_CRATES; do
  lipo -create -output "$work/stage/$m" \
    "target/aarch64-apple-darwin/release/$m" \
    "target/x86_64-apple-darwin/release/$m"
  codesign --force -s - "$work/stage/$m"
  codesign --verify --strict "$work/stage/$m"
  kurz="$(grep "^$m|" "$MODUL_LISTE" | cut -d'|' -f2)"
  typen="$(grep "^$m|" "$MODUL_LISTE" | cut -d'|' -f5)"
  # shellcheck disable=SC2046
  FREIGABE_DATEI="$work/meta/$m.freigabe.toml" \
  packaging/module/make-module.sh "$m" "$(modul_var "$kurz" TESTVERSION)" macos-universal \
    "$work/stage/$m" "$work/licenses/THIRD-PARTY-$m.txt" "$work/dist" \
    $(modul_typen "$typen") >/dev/null
done

pack="target/release/funkloch-pack"
base_url="https://github.com/$repo/releases/download/test/"
"$pack" launcher --dir "$work/dist" --version "$ver" --name "Funkloch Testkanal" \
  --base-url "$base_url" --out "$work/dist/catalog.json"
while IFS='|' read -r crate kurz name beschr _ _; do
  case "$crate" in ''|'#'*) continue ;; esac
  "$pack" module --dir "$work/dist" --id "$crate" \
    --version "$(modul_var "$kurz" TESTVERSION)" \
    --name "$name" --description "$beschr" \
    --min-launcher "$(modul_var "$kurz" MIN_LAUNCHER)" --base-url "$base_url" \
    --catalog "$work/dist/catalog.json" --out "$work/dist/catalog.json"
done < "$MODUL_LISTE"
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
  "$work"/dist/funkloch-*-macos-universal.tar.gz \
  "$work/dist/catalog.json" "$work/dist/catalog.json.sig"

echo "$n_launcher" > "$keydir/test-funkloch-launcher-$LAUNCHER_VERSION.count"
for crate in $MODUL_CRATES; do
  kurz="$(grep "^$crate|" "$MODUL_LISTE" | cut -d'|' -f2)"
  { modul_var "$kurz" NR; echo; } > "$keydir/test-$crate-$(modul_var "$kurz" VERSION).count"
done
echo "== Fertig im Testkanal: $zusammen (und Wikipedia-Pakete)."
echo "   Lokal: $work/stage/Funkloch.app"
