#!/bin/sh
# Prüft, ob Module mit geändertem Inhalt auch eine neue Version haben.
#
#   scripts/versionen-pruefen.sh [--release] [<tag>]
#
# Jedes Modul aus packaging/module.list (Wiki, Karte, Freigabe, …) hat seine eigene Version in
# crates/<modul>/Cargo.toml. Der Katalog bietet ein Modul nur dann als Update
# an, wenn seine Version steigt. Damit nie zwei verschiedene Programme unter
# derselben Modulversion in Umlauf kommen, vergleicht dieses Skript mit dem
# letzten Release-Tag (Standard: der jüngste Tag v*, der nicht auf HEAD zeigt):
#
#   FEHLER  Dateien des Moduls geändert (crates/<modul>/, i18n/<kurz>.*.ftl,
#           der Ordner seines eigenen Paketierskripts, z. B. packaging/ki/, und
#           die „weiteren Ordner“ aus [package.metadata.funkloch] weitere_ordner,
#           z. B. crates/funkloch-xapian bei Funkloch Wiki),
#           Modulversion aber gleich geblieben.
#   WARNUNG funkloch-core oder design/theme.toml geändert (stecken in jedem
#           Programm). Das erzwingt keine Erhöhung, weil sonst fast jede
#           Änderung alle Module betreffen würde. Aber: Ändert sich dadurch das
#           Verhalten eines Moduls, bitte dessen Version erhöhen.
#
# Mit --release prüft es zusätzlich, dass die Launcher-Version über der des
# vorigen Tags liegt (der Tag vX.Y.Z bezeichnet die Launcher-Version).
#
# Gibt es noch keinen früheren Tag, oder hatte ein Crate dort noch keinen
# Stand, gibt es nichts zu vergleichen. Im Checkout muss die Tag-Historie da
# sein (GitHub Actions: fetch-depth: 0).
set -eu

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
info="$root/packaging/modul-info.py"

release=0
tag=""
for a in "$@"; do
  case "$a" in
    --release) release=1 ;;
    -*) echo "Unbekannte Option: $a" >&2; exit 2 ;;
    *) tag="$a" ;;
  esac
done

meldung() { # Art Text
  if [ -n "${GITHUB_ACTIONS:-}" ]; then echo "::$1::$2"; else echo "$1: $2"; fi
}

if [ -z "$tag" ]; then
  head="$(git rev-parse HEAD)"
  for t in $(git tag --list 'v*' --sort=-v:refname); do
    [ "$(git rev-parse "$t^{commit}")" = "$head" ] && continue
    tag="$t"; break
  done
fi
if [ -z "$tag" ]; then
  echo "Kein früherer Release-Tag gefunden – nichts zu vergleichen."
  exit 0
fi
echo "Vergleich mit $tag"

fehler=0

naechste() { # 0.2.0 -> 0.2.1
  echo "$1" | awk -F. '{ printf "%s.%s.%d", $1, $2, $3 + 1 }'
}

if [ "$release" = 1 ]; then
  neu="$("$info" funkloch-launcher version)"
  alt="$(printf '%s' "$tag" | sed 's/^v//')"
  if [ "$neu" = "$alt" ] || [ "$(printf '%s\n%s\n' "$alt" "$neu" | sort -V | tail -1)" != "$neu" ]; then
    meldung error "Launcher-Version $neu ist nicht höher als im vorigen Release $tag. Bitte in crates/funkloch-launcher/Cargo.toml erhöhen (z. B. auf $(naechste "$alt"))."
    fehler=1
  fi
fi

while IFS='|' read -r modul kurz name _ _ _ skript _; do
  case "$modul" in ''|'#'*) continue ;; esac
  neu="$("$info" "$modul" version)"
  if ! alt="$("$info" --bei "$tag" "$modul")"; then
    echo "$name: in $tag noch nicht vorhanden – übersprungen."
    continue
  fi
  # Ein eigenes Paketierskript (z. B. packaging/ki/ mit der gepinnten llama.cpp-Version)
  # gehört zum Inhalt des Moduls.
  extra=""
  [ "$skript" = "-" ] || extra="$(dirname "$skript")"
  # Weitere Ordner, die ins Programm eingehen (z. B. crates/funkloch-xapian).
  extra="$extra $("$info" "$modul" weitere_ordner)"
  # shellcheck disable=SC2086
  geaendert="$(git diff --name-only "$tag" -- "crates/$modul" "i18n/$kurz.*.ftl" $extra | sort -u)"
  if [ -z "$geaendert" ]; then
    echo "$name $neu: unverändert seit $tag ($alt)."
    continue
  fi
  if [ "$neu" = "$alt" ]; then
    liste="$(echo "$geaendert" | head -5 | tr '\n' ' ')"
    meldung error "$name: Dateien seit $tag geändert (${liste}…), aber die Version ist noch $neu. Bitte in crates/$modul/Cargo.toml erhöhen (z. B. auf $(naechste "$alt")), sonst bekommen Nutzer die Änderung nicht als Update."
    fehler=1
  else
    echo "$name: $alt -> $neu (geändert, Version erhöht) – in Ordnung."
  fi
done < packaging/module.list

gemeinsam="$(git diff --name-only "$tag" -- crates/funkloch-core design/theme.toml | sort -u)"
if [ -n "$gemeinsam" ]; then
  meldung warning "Seit $tag haben sich gemeinsame Teile geändert (funkloch-core, design/theme.toml), die in jedem Programm stecken. Wirkt das auf ein Modul, bitte dessen Version erhöhen (crates/<modul>/Cargo.toml)."
fi

exit "$fehler"
