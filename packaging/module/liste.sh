# shellcheck shell=sh
# Hilfsfunktionen für packaging/module.list. Mit `. packaging/module/liste.sh`
# einbinden, Arbeitsverzeichnis = Repo-Wurzel. Nur POSIX-sh (läuft auch in der
# Git-Bash der Windows-Runner), kein Python nötig.
#
#   MODUL_CRATES        alle Crate-Namen, mit Leerzeichen getrennt
#   MODUL_P             "-p funkloch-wiki -p funkloch-karte …" für cargo build
#   modul_var <kürzel> <SUFFIX>   Wert von ${KÜRZEL}_${SUFFIX} (z. B. WIKI VERSION)
#   modul_typen <typen>           Pakettypen für make-module.sh ("-" → nichts)
#   modul_dateien       Dateinamen aller Modul-Archive aller vier Plattformen

MODUL_LISTE="packaging/module.list"

MODUL_CRATES=""
MODUL_P=""
while IFS='|' read -r _crate _rest; do
  case "$_crate" in ''|'#'*) continue ;; esac
  MODUL_CRATES="${MODUL_CRATES:+$MODUL_CRATES }$_crate"
  MODUL_P="${MODUL_P:+$MODUL_P }-p $_crate"
done < "$MODUL_LISTE"

modul_var() {
  _k="$(printf '%s' "$1" | tr 'a-z' 'A-Z')"
  eval "printf '%s' \"\${${_k}_$2}\""
}

modul_typen() {
  [ "$1" = "-" ] || printf '%s' "$1" | tr ',' ' '
}

modul_dateien() {
  for _c in $MODUL_CRATES; do
    for _p in linux-x86_64 linux-aarch64 macos-universal; do
      echo "$_c-$_p.tar.gz"
    done
    echo "$_c-windows-x86_64.zip"
  done
}
