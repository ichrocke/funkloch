#!/bin/sh
# Erzeugt packaging/licenses/schriften-modul.txt: die Lizenzangaben der
# Oberflächenschriften, die alle Module mit Web-Oberfläche einbetten
# (Barlow, Barlow Condensed, JetBrains Mono; SIL OFL 1.1).
#
# Die Datei steht in Spalte 6 von packaging/module.list (Anhang an die
# THIRD-PARTY-LICENSES.txt des Modul-Archivs) bei Freigabe, Notizen und KI.
# Brett, Vorsorge und Karte führen die Schriften in ihrer eigenen Anhangdatei,
# Wiki hinten in crates/funkloch-xapian/THIRD-PARTY.txt (Spalte 6 nimmt nur
# eine Datei auf).
#
# Aufruf (Repo-Wurzel): packaging/licenses/schriften-modul.sh
# Die Lizenztexte kommen unverändert aus crates/funkloch-notizen/assets/schriften/
# (in allen Modulen byte-gleich). Ändern sich die OFL-Dateien, das Skript neu
# laufen lassen und denselben Text hinten an crates/funkloch-xapian/THIRD-PARTY.txt
# (Wiki) nachziehen.
set -eu
cd "$(dirname "$0")/../.."
d=crates/funkloch-notizen/assets/schriften
{
  cat <<'KOPF'
Eingebettete Schriften der Oberfläche – SIL Open Font License 1.1
=================================================================

Die Oberfläche dieses Moduls im Browser nutzt diese Schriften. Sie sind
unverändert eingebettet (WOFF2, lateinischer Zeichensatz) und werden vom
Modul selbst ausgeliefert; die Lizenztexte zeigt das Modul auch selbst an
(/static/schriften/OFL-Barlow.txt und OFL-JetBrainsMono.txt bzw. die
Lizenzseite). Die Lizenz erlaubt die Weitergabe.

1. Barlow (Regular, Medium, SemiBold) und Barlow Condensed (SemiBold, Bold)
   SIL Open Font License 1.1
   Copyright 2017 The Barlow Project Authors
   Quelle: https://github.com/jpt/barlow

2. JetBrains Mono (Regular)
   SIL Open Font License 1.1
   Copyright 2020 The JetBrains Mono Project Authors
   Quelle: https://github.com/JetBrains/JetBrainsMono

Lizenztexte:

KOPF
  printf -- '--- Barlow und Barlow Condensed ---\n\n'
  cat "$d/OFL-Barlow.txt"
  printf '\n\n--- JetBrains Mono ---\n\n'
  cat "$d/OFL-JetBrainsMono.txt"
  printf '\n'
} > packaging/licenses/schriften-modul.txt
