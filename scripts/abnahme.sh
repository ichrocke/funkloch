#!/usr/bin/env bash
# Abnahme des veröffentlichten Releases (Maintainer): installiert und startet alle
# Module aus dem offiziellen Katalog in einem frischen Datenordner und prüft sie.
# Danach (macOS) Signatur, Quarantäne-Attribute und module.toml der installierten
# Programme. Aufruf: scripts/abnahme.sh [--katalog <url>] [--daten <ordner>]
# Ohne --daten: neuer Ordner unter ${TMPDIR:-/tmp}. Exit-Code ≠ 0 bei Fehlern.
set -u
cd "$(dirname "$0")/.."
daten=""
args=("$@")
for ((i = 0; i < ${#args[@]}; i++)); do
  [ "${args[$i]}" = "--daten" ] && daten="${args[$((i + 1))]:-}"
done
if [ -z "$daten" ]; then
  daten="$(mktemp -d "${TMPDIR:-/tmp}/funkloch-abnahme.XXXXXX")"
  args+=(--daten "$daten")
fi
cargo run --release -p funkloch-core --example abnahme -- "${args[@]}"
rc=$?
echo
echo "== Von Hand prüfen: $daten"
if [ "$(uname -s)" = "Darwin" ]; then
  for exe in "$daten"/modules/*/*/funkloch-* "$daten"/modules/*/*/llama/llama-server; do
    [ -f "$exe" ] && [ -x "$exe" ] || continue
    case "$exe" in *.txt|*.toml) continue ;; esac
    printf '%s: ' "${exe#"$daten"/}"
    codesign --verify --strict "$exe" 2>&1 && printf 'Signatur ok; '
    printf 'xattr: [%s]\n' "$(xattr "$exe" | tr '\n' ' ')"
  done
fi
for t in "$daten"/modules/*/*/module.toml; do
  [ -f "$t" ] && { echo "--- ${t#"$daten"/}"; cat "$t"; }
done
echo "Größe des Datenordners: $(du -sh "$daten" | cut -f1)"
exit $rc
