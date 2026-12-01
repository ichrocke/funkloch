#!/bin/sh
# Baut Xapian (xapian-core, statisch, statische C-Laufzeit -MT) unter Windows
# mit MSVC – für die Volltextsuche von Funkloch Wiki (docs/volltext.md).
#
#   packaging/xapian/windows-bauen.sh <zielordner>
#
# Läuft in einer MSYS2-Shell, in der die MSVC-Werkzeuge (cl, lib, link, nmake)
# im PATH stehen (CI: ilammy/msvc-dev-cmd, dann msys2/setup-msys2 mit
# path-type: inherit; von Hand: „x64 Native Tools Command Prompt“, darin
# `msys2_shell.cmd -use-full-path`). Braucht make und curl.
#
# Das ist der Weg, den Xapian selbst für MSVC dokumentiert (INSTALL, Abschnitt
# „MSVC“): das normale configure mit cl über das mitgelieferte compile-Skript.
# Quellen: crates/funkloch-xapian/vendor/xapian-core-<version>.tar.xz (SHA-256
# geprüft). zlib wird nur für configure gebraucht (Kopfdateien, Linktest); ins
# Programm kommt zlib aus libz-sys.
#
# Ergebnis: <zielordner>/include/xapian.h, <zielordner>/include/xapian/*.h,
# <zielordner>/lib/<bibliothek> (libxapian.lib, xapian.lib oder libxapian.a).
# Danach: FUNKLOCH_XAPIAN_DIR=<zielordner> und
# RUSTFLAGS="-C target-feature=+crt-static" für cargo.
set -eu

ziel="$1"
root="$(cd "$(dirname "$0")/../.." && pwd)"
XAPIAN_VERSION=1.4.32
XAPIAN_SHA256=c4fd64e81127311756adf5579268d14a79f285ce8ac4ead0930c96195897aece
ZLIB_VERSION=1.3.1
ZLIB_SHA256=9a93b2b7dfdac77ceba5a558a580e74667dd6fede4585b91eefb60f03b72df23

fehler() {
  echo "windows-bauen.sh: FEHLER: $*" >&2
  exit 1
}

command -v cl >/dev/null 2>&1 ||
  fehler "cl.exe nicht gefunden – die MSVC-Umgebung fehlt (vcvars64.bat bzw. ilammy/msvc-dev-cmd, MSYS2 mit path-type inherit)."
command -v make >/dev/null 2>&1 || fehler "make fehlt (MSYS2: pacman -S make)."
# MSYS2 hat ein eigenes link.exe (coreutils). Die MSVC-Werkzeuge müssen vorn
# im PATH stehen, sonst ruft cl das falsche link auf.
msvc_bin="$(dirname "$(command -v cl)")"
PATH="$msvc_bin:$PATH"
export PATH
echo "MSVC: $(command -v cl), $(command -v link), $(command -v lib)"

mkdir -p "$ziel"
ziel="$(cd "$ziel" && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cd "$work"

tarball="$root/crates/funkloch-xapian/vendor/xapian-core-$XAPIAN_VERSION.tar.xz"
echo "$XAPIAN_SHA256  $tarball" | sha256sum -c - || fehler "Prüfsumme der Xapian-Quellen stimmt nicht."
tar -xJf "$tarball"

echo "== zlib $ZLIB_VERSION (nur für configure)"
curl -fsSL -o zlib.tar.gz \
  "https://github.com/madler/zlib/releases/download/v$ZLIB_VERSION/zlib-$ZLIB_VERSION.tar.gz"
echo "$ZLIB_SHA256  zlib.tar.gz" | sha256sum -c - || fehler "Prüfsumme von zlib stimmt nicht."
tar -xzf zlib.tar.gz
zdir="$work/zlib-$ZLIB_VERSION"
(
  cd "$zdir"
  for f in adler32 compress crc32 deflate gzclose gzlib gzread gzwrite infback \
           inffast inflate inftrees trees uncompr zutil; do
    cl -nologo -MT -O2 -W1 -c "$f.c" >/dev/null
  done
  lib -nologo -out:zlib.lib ./*.obj
  cp zlib.lib z.lib
)

echo "== Xapian $XAPIAN_VERSION konfigurieren"
cd "$work/xapian-core-$XAPIAN_VERSION"
./configure \
  CC="cl -nologo" \
  CXX="$PWD/compile cl -nologo" \
  CFLAGS="-MT -O2" \
  CXXFLAGS="-EHsc -MT -O2" \
  CPPFLAGS="-I$zdir" \
  LDFLAGS="-L$zdir" \
  AR=lib LD=link NM=dumpbin \
  --disable-shared --enable-static \
  --disable-backend-chert --disable-backend-remote --disable-backend-inmemory \
  --disable-documentation --disable-dependency-tracking ||
  {
    echo "--- config.log (Ende) ---" >&2
    tail -n 80 config.log >&2 || true
    fehler "configure ist fehlgeschlagen (siehe config.log oben)."
  }

echo "== Xapian bauen"
make -j"$(nproc 2>/dev/null || echo 4)" libxapian.la || fehler "make libxapian.la ist fehlgeschlagen."

mkdir -p "$ziel/include/xapian" "$ziel/lib"
cp include/xapian.h "$ziel/include/"
cp include/xapian/*.h "$ziel/include/xapian/"
gefunden=""
for f in .libs/libxapian.lib .libs/xapian.lib .libs/libxapian.a libxapian.lib xapian.lib; do
  if [ -f "$f" ]; then
    cp "$f" "$ziel/lib/"
    gefunden="$f"
    break
  fi
done
[ -n "$gefunden" ] || {
  ls -la .libs >&2 || true
  fehler "keine statische Bibliothek gefunden (erwartet .libs/libxapian.lib o. ä.)."
}
grep -E '^XAPIAN_LIBS =' Makefile || true
echo "Fertig: $ziel (Bibliothek: $gefunden)"
ls -la "$ziel/lib"
