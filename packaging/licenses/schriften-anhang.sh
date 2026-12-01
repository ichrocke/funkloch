#!/bin/sh
# Hängt die Lizenzen der eingebetteten Launcher-Schriften an die Lizenzliste an.
# Aufruf (Repo-Wurzel): packaging/licenses/schriften-anhang.sh <THIRD-PARTY-….txt>
# Die Texte kommen unverändert aus crates/funkloch-launcher/assets/schriften/.
set -eu
ziel="$1"
d=crates/funkloch-launcher/assets/schriften
{
  printf '\n\n'
  cat <<'KOPF'
Eingebettete Schriften des Launchers – SIL Open Font License 1.1
================================================================

Die Schriftdateien sind unverändert eingebettet (Herkunft und Prüfsummen:
crates/funkloch-launcher/assets/schriften/QUELLEN.toml im Quellcode).

1. Barlow (Regular, Medium, SemiBold) und Barlow Condensed (SemiBold, Bold)
   Copyright 2017 The Barlow Project Authors
   Quelle: https://github.com/jpt/barlow

2. JetBrains Mono (Regular, Medium)
   Copyright 2020 The JetBrains Mono Project Authors
   Quelle: https://github.com/JetBrains/JetBrainsMono

Lizenztexte:

KOPF
  printf -- '--- Barlow und Barlow Condensed ---\n\n'
  cat "$d/OFL-Barlow.txt"
  printf '\n\n--- JetBrains Mono ---\n\n'
  cat "$d/OFL-JetBrainsMono.txt"
} >> "$ziel"
