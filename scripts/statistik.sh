#!/bin/sh
# Zeigt, wie oft die Dateien der Releases bei GitHub abgerufen wurden.
#
#   scripts/statistik.sh
#
# Funkloch selbst zählt und meldet nichts (keine Telemetrie). Diese Zahlen
# führt GitHub für jede Release-Datei; sie lassen sich so deuten:
#   funkloch-<system>…   Erstinstallationen von der Webseite + Selbstaktualisierungen
#   catalog.json         Katalogabrufe = ungefähr „Launcher gestartet oder
#                        nach Updates gesucht“ (auch Abrufe über die Webseite/Skripte)
# Grenzen: keine eindeutigen Nutzer, eigene Tests und Suchmaschinen zählen mit,
# Zahlen gelten je Release (nach einem neuen Release beginnt dessen Zähler bei 0).
# Braucht die GitHub-CLI `gh` (angemeldet).
set -eu
repo="${1:-ichrocke/funkloch}"
gh api "repos/$repo/releases?per_page=100" --jq '
  .[] | "\n\(.tag_name)  (\(.published_at[0:10])\(if .prerelease then ", Vorabversion" else "" end))",
  (.assets | sort_by(.name)[] | "  \(.download_count | tostring | (" " * (7 - length)) + .)  \(.name)")'
echo
gh api "repos/$repo/releases?per_page=100" --jq '
  [.[] | .assets[]] | group_by(.name)[] | "\(map(.download_count) | add)\t\(.[0].name)"' \
  | sort -rn | awk -F'\t' 'BEGIN{print "Summe über alle Releases:"} {printf "  %7d  %s\n",$1,$2}'
