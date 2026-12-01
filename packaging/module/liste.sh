# shellcheck shell=sh
# Hilfsfunktionen für packaging/module.list. Mit `. packaging/module/liste.sh`
# einbinden, Arbeitsverzeichnis = Repo-Wurzel. Nur POSIX-sh (läuft auch in der
# Git-Bash der Windows-Runner), kein Python nötig.
#
#   MODUL_CRATES        alle Crate-Namen, mit Leerzeichen getrennt
#   MODUL_P             "-p funkloch-wiki -p funkloch-karte …" für cargo build
#   modul_var <kürzel> <SUFFIX>   Wert von ${KÜRZEL}_${SUFFIX} (z. B. WIKI VERSION)
#   modul_typen <typen>           Pakettypen für make-module.sh ("-" → nichts)
#   modul_feld <crate> <n>        Spalte n der Modulliste
#   modul_macos <crate>           "universal" oder "je-architektur" (Spalte 8)
#   MODUL_VULKAN        Crates, die zusätzlich Vulkan-Varianten (Grafikkarte) packen:
#                       <crate>-<plattform>-vulkan.tar.gz|zip für jede Plattform in
#                       MODUL_VULKAN_PLATTFORMEN (das Paketierskript aus Spalte 7
#                       muss die Plattform <plattform>-vulkan kennen, siehe
#                       packaging/ki/make-ki-module.sh); die normale Variante
#                       derselben Plattform wird immer mitgebaut
#   modul_dateien       Dateinamen aller Modul-Archive aller Plattformen
#                       (mit den Vulkan-Varianten)
#   modul_packen <crate> <plattform> <programm> <lizenzen.txt> <zielordner>
#                       packt ein Archiv: mit make-module.sh oder dem eigenen
#                       Paketierskript des Moduls (Spalte 7). Version aus
#                       ${KÜRZEL}_VERSION, oder ${KÜRZEL}_TESTVERSION bei
#                       MODUL_VERSION_ART=TESTVERSION. Ist MODUL_META gesetzt,
#                       liegt dort <crate>.freigabe.toml und <crate>.felder.toml
#                       (modul-info.py --freigabe-dir).

MODUL_LISTE="packaging/module.list"

MODUL_CRATES=""
MODUL_P=""
while IFS='|' read -r _crate _rest; do
  case "$_crate" in ''|'#'*) continue ;; esac
  MODUL_CRATES="${MODUL_CRATES:+$MODUL_CRATES }$_crate"
  MODUL_P="${MODUL_P:+$MODUL_P }-p $_crate"
done < "$MODUL_LISTE"

MODUL_VULKAN="funkloch-ki"
MODUL_VULKAN_PLATTFORMEN="linux-x86_64 linux-aarch64 windows-x86_64"

modul_var() {
  _k="$(printf '%s' "$1" | tr 'a-z' 'A-Z')"
  eval "printf '%s' \"\${${_k}_$2}\""
}

modul_typen() {
  [ "$1" = "-" ] || printf '%s' "$1" | tr ',' ' '
}

modul_feld() {
  grep "^$1|" "$MODUL_LISTE" | cut -d'|' -f"$2"
}

modul_macos() {
  modul_feld "$1" 8
}

modul_dateien() {
  for _c in $MODUL_CRATES; do
    for _p in linux-x86_64 linux-aarch64; do
      echo "$_c-$_p.tar.gz"
    done
    if [ "$(modul_macos "$_c")" = "je-architektur" ]; then
      echo "$_c-macos-aarch64.tar.gz"
      echo "$_c-macos-x86_64.tar.gz"
    else
      echo "$_c-macos-universal.tar.gz"
    fi
    echo "$_c-windows-x86_64.zip"
  done
  for _c in $MODUL_VULKAN; do
    for _p in $MODUL_VULKAN_PLATTFORMEN; do
      case "$_p" in
        windows-*) echo "$_c-$_p-vulkan.zip" ;;
        *) echo "$_c-$_p-vulkan.tar.gz" ;;
      esac
    done
  done
}

modul_packen() {
  _crate="$1"; _plattform="$2"; _prog="$3"; _lizenz="$4"; _ziel="$5"
  _version="$(modul_var "$(modul_feld "$_crate" 2)" "${MODUL_VERSION_ART:-VERSION}")"
  _skript="$(modul_feld "$_crate" 7)"
  if [ -n "${MODUL_META:-}" ]; then
    FREIGABE_DATEI="$MODUL_META/$_crate.freigabe.toml"
    FELDER_DATEI="$MODUL_META/$_crate.felder.toml"
    export FREIGABE_DATEI FELDER_DATEI
  fi
  if [ "$_skript" = "-" ]; then
    # shellcheck disable=SC2046
    packaging/module/make-module.sh "$_crate" "$_version" "$_plattform" \
      "$_prog" "$_lizenz" "$_ziel" $(modul_typen "$(modul_feld "$_crate" 5)")
  else
    "$_skript" "$_version" "$_plattform" "$_prog" "$_lizenz" "$_ziel"
  fi
}
