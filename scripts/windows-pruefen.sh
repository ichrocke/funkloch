#!/bin/sh
# Prüft lokal (macOS/Linux), was sich ohne Windows prüfen lässt: Clippy mit
# `-D warnings` für das Ziel x86_64-pc-windows-msvc (Code, der nur unter Unix
# benutzt wird, „never used“-Hinweise, `large_enum_variant` wegen breiterer
# Pfade, nur unter Windows übersetzte Teile mit `#[cfg(windows)]` usw.).
#
#   scripts/windows-pruefen.sh [weitere cargo-Argumente, z. B. -p funkloch-ki]
#
# Wie: Die C/C++-Anteile der Abhängigkeiten (ring, libz-sys, Xapian, sherpa …)
# lassen sich ohne Windows-SDK nicht übersetzen. Da `cargo clippy` nichts
# linkt, ersetzt das Skript den C-Compiler und das Archivierprogramm für das
# Windows-Ziel durch Attrappen, die leere Dateien anlegen. Alles Rust wird
# dabei vollständig geprüft.
#
# Was es NICHT abdeckt:
#   - Tests AUSFÜHREN (Zeitverhalten, Ports, Pfadtrennzeichen, Dateisperren,
#     Abbruch von Verbindungen). Dafür gibt es nur die CI (Windows-Job).
#   - Linken, C/C++-Code (Xapian, sherpa-onnx, whisper) und Build-Skripte, die
#     auf dem Windows-Rechner Dinge prüfen.
#   - Hinweise, die von der Compilerversion abhängen: Die CI nutzt „stable“;
#     hier gilt, was lokal installiert ist (`rustup update stable`).
set -eu

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

ziel=x86_64-pc-windows-msvc
if command -v rustup >/dev/null 2>&1; then
  if ! rustup target list --installed | grep -qx "$ziel"; then
    echo "Installiere Rust-Ziel $ziel …"
    rustup target add "$ziel"
  fi
fi

attrappen="$(mktemp -d)"
trap 'rm -rf "$attrappen"' EXIT

cat >"$attrappen/cc" <<'E'
#!/bin/sh
# Attrappe: legt die Ausgabedatei (-o <datei>) leer an.
out=""
while [ $# -gt 0 ]; do
  case "$1" in
    -o) out="$2"; shift ;;
    -o*) out="${1#-o}" ;;
    /Fo*) out="${1#/Fo}" ;;
  esac
  shift
done
if [ -n "$out" ]; then mkdir -p "$(dirname "$out")"; : >"$out"; fi
exit 0
E
cat >"$attrappen/ar" <<'E'
#!/bin/sh
# Attrappe: legt die Archivdatei (erste Datei auf .a/.lib) leer an.
for a in "$@"; do
  case "$a" in
    /OUT:* | /out:* | -out:* | -OUT:*)
      f="${a#*:}"; mkdir -p "$(dirname "$f")"; : >"$f"; break ;;
    *.a | *.lib) mkdir -p "$(dirname "$a")"; : >"$a"; break ;;
  esac
done
exit 0
E
chmod +x "$attrappen/cc" "$attrappen/ar"

export CC_x86_64_pc_windows_msvc="$attrappen/cc"
export CXX_x86_64_pc_windows_msvc="$attrappen/cc"
export AR_x86_64_pc_windows_msvc="$attrappen/ar"
# Eigenes Zielverzeichnis, damit Attrappen-Ergebnisse nie in echte Bauten geraten.
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target/windows-pruefen}"

if [ $# -eq 0 ]; then
  set -- --workspace
fi

echo "cargo clippy --all-targets --target $ziel -- -D warnings"
cargo clippy "$@" --all-targets --target "$ziel" -- -D warnings
echo "Windows-Prüfung (nur Übersetzen, ohne Linken und ohne Tests) bestanden."
