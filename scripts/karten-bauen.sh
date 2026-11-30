#!/bin/sh
# karten-bauen.sh - schneidet Kartenpakete (PMTiles) aus einem Protomaps-Planet-Build zu.
#
# Was das Skript tut:
#   1. bestimmt den Planet-Build (angegebene URL oder den neuesten laut Build-Liste),
#   2. holt fuer jedes gewaehlte Gebiet die Grenze (Geofabrik-.poly, umgewandelt in GeoJSON),
#   3. schneidet das Gebiet mit `pmtiles extract` aus dem Planeten (nur die noetigen
#      Bereiche werden per HTTP-Range geladen, nicht der ganze Planet),
#   4. prueft jede Datei mit `pmtiles verify`,
#   5. gibt je Datei Dateiname, SHA-256 und Groesse im Format fuer einen Katalogeintrag aus.
# Es wird NICHTS hochgeladen.
#
# Voraussetzungen: pmtiles (go-pmtiles, `brew install pmtiles`), curl, awk,
#                  sha256sum oder shasum.
#
# Aufruf:
#   sh scripts/karten-bauen.sh [-b BUILD] [-o ORDNER] [-n] [-l] GEBIET...
#     -b BUILD   Build-URL (https://build.protomaps.com/JJJJMMTT.pmtiles), nur der
#                Dateiname (JJJJMMTT.pmtiles) oder "neueste" (Standard)
#     -o ORDNER  Ausgabeordner (Standard: ./karten-ausgabe)
#     -n         trocken: nur Groesse und Kachelzahl melden, nichts schreiben
#     -l         Gebietstabelle anzeigen und beenden
#     GEBIET     Name aus der Tabelle unten, oder "alle"
# Beispiel:
#   sh scripts/karten-bauen.sh -o /tmp/karten bielefeld bremen
#
# Zu Lizenz und Hinweisen siehe notizen/kartendaten.md (OpenStreetMap ODbL,
# Protomaps-Basiskarte, Natural Earth, ESA WorldCover).

set -eu

# ---------------------------------------------------------------------------
# Gebietstabelle: NAME | QUELLE | MAXZOOM
#   QUELLE "welt"                     = ganze Erde (nur sinnvoll mit niedrigem Zoom)
#   QUELLE "poly:PFAD"                = Grenzpolygon von download.geofabrik.de/PFAD.poly
#   QUELLE "bbox:W,S,O,N"             = Rechteck (Laenge/Breite West,Sued,Ost,Nord)
# Der NAME wird im Dateinamen verwendet: karte-NAME-JJJJ-MM.pmtiles
# Zoomstufen: 15 = volle Detailtiefe, 14 = etwa halbe Groesse (Messwerte: notizen/kartendaten.md)
# ---------------------------------------------------------------------------
GEBIETE='
welt|welt|6
europa|poly:europe|10
dach|poly:europe/dach|13
deutschland|poly:europe/germany|14
baden-wuerttemberg|poly:europe/germany/baden-wuerttemberg|15
bayern|poly:europe/germany/bayern|15
berlin|poly:europe/germany/berlin|15
brandenburg|poly:europe/germany/brandenburg|15
bremen|poly:europe/germany/bremen|15
hamburg|poly:europe/germany/hamburg|15
hessen|poly:europe/germany/hessen|15
mecklenburg-vorpommern|poly:europe/germany/mecklenburg-vorpommern|15
niedersachsen|poly:europe/germany/niedersachsen|15
nordrhein-westfalen|poly:europe/germany/nordrhein-westfalen|15
rheinland-pfalz|poly:europe/germany/rheinland-pfalz|15
saarland|poly:europe/germany/saarland|15
sachsen|poly:europe/germany/sachsen|15
sachsen-anhalt|poly:europe/germany/sachsen-anhalt|15
schleswig-holstein|poly:europe/germany/schleswig-holstein|15
thueringen|poly:europe/germany/thueringen|15
bielefeld|bbox:8.40,51.90,8.70,52.10|15
'

BUILD="neueste"
AUSGABE="./karten-ausgabe"
TROCKEN=0
LISTE=0

fehler() { echo "Fehler: $*" >&2; exit 1; }

while getopts "b:o:nlh" opt; do
  case "$opt" in
    b) BUILD=$OPTARG ;;
    o) AUSGABE=$OPTARG ;;
    n) TROCKEN=1 ;;
    l) LISTE=1 ;;
    *) sed -n '2,30p' "$0"; exit 2 ;;
  esac
done
shift $((OPTIND - 1))

if [ "$LISTE" -eq 1 ]; then
  echo "$GEBIETE" | awk -F'|' 'NF==3 { printf "%-24s maxzoom %-3s %s\n", $1, $3, $2 }'
  exit 0
fi

[ "$#" -ge 1 ] || fehler "Kein Gebiet angegeben. Mit -l sieht man die Tabelle."
command -v pmtiles >/dev/null 2>&1 || fehler "pmtiles nicht gefunden (brew install pmtiles)."
command -v curl >/dev/null 2>&1 || fehler "curl nicht gefunden."

# SHA-256 je nach System
if command -v sha256sum >/dev/null 2>&1; then
  sha256() { sha256sum "$1" | awk '{print $1}'; }
elif command -v shasum >/dev/null 2>&1; then
  sha256() { shasum -a 256 "$1" | awk '{print $1}'; }
else
  fehler "Weder sha256sum noch shasum gefunden."
fi

# --- Build bestimmen -------------------------------------------------------
case "$BUILD" in
  neueste)
    # Build-Liste der Protomaps-Metadaten; die lexikografisch letzte JJJJMMTT.pmtiles ist die neueste.
    NAME=$(curl -fsS https://build-metadata.protomaps.dev/builds.json \
      | grep -o '"key":"[0-9]*\.pmtiles"' | sed 's/"key":"//; s/"$//' | sort | tail -1) \
      || fehler "Build-Liste nicht abrufbar."
    [ -n "$NAME" ] || fehler "Keine Build-Datei in der Liste gefunden."
    QUELLE="https://build.protomaps.com/$NAME" ;;
  http*) QUELLE=$BUILD; NAME=${BUILD##*/} ;;
  *)     NAME=$BUILD; QUELLE="https://build.protomaps.com/$BUILD" ;;
esac
DATUM=${NAME%.pmtiles}                       # JJJJMMTT
case "$DATUM" in
  [0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9]) ;;
  *) fehler "Build-Name '$NAME' hat nicht die Form JJJJMMTT.pmtiles." ;;
esac
STAND=$(echo "$DATUM" | awk '{ printf "%s-%s", substr($0,1,4), substr($0,5,2) }')   # JJJJ-MM
echo "Build: $QUELLE (Stand $STAND)"

mkdir -p "$AUSGABE"
REGIONEN="$AUSGABE/.regionen"
mkdir -p "$REGIONEN"
: > "$AUSGABE/katalog-zeilen.txt"   # Katalogzeilen dieses Laufs sammeln

# --- Geofabrik-.poly in GeoJSON (MultiPolygon) umwandeln ---------------------
# .poly-Format: Zeile 1 = Name, dann je Ring: Kopfzeile (bei Loechern mit "!"),
# Zeilen "Laenge Breite", Abschluss "END"; die Datei endet mit einem weiteren "END".
poly_zu_geojson() {
  awk '
    NR == 1 { next }
    {
      if ($1 == "END") {
        if (inring) {
          if (fx != lx || fy != ly) out = out ",[" fx "," fy "]"
          out = out "]"; inring = 0
        }
        next
      }
      if (NF == 1) {
        inring = 1; n = 0
        if (substr($1, 1, 1) != "!") {          # neues Aussenpolygon
          if (npoly > 0) out = out "]"
          out = out (npoly > 0 ? "," : "") "["; npoly++; nring = 0
        }
        out = out (nring > 0 ? "," : "") "["; nring++
        next
      }
      if (NF == 2 && inring) {
        if (n == 0) { fx = $1; fy = $2 } else { out = out "," }
        out = out "[" $1 "," $2 "]"; lx = $1; ly = $2; n++
      }
    }
    END {
      if (npoly > 0) out = out "]"
      printf "{\"type\":\"Feature\",\"properties\":{},\"geometry\":{\"type\":\"MultiPolygon\",\"coordinates\":[%s]}}\n", out
    }
  ' "$1"
}

# --- ein Gebiet bauen ------------------------------------------------------
baue() {
  g=$1
  zeile=$(echo "$GEBIETE" | awk -F'|' -v g="$g" '$1 == g { print; exit }')
  [ -n "$zeile" ] || fehler "Gebiet '$g' steht nicht in der Tabelle (siehe -l)."
  quelle=$(echo "$zeile" | cut -d'|' -f2)
  zoom=$(echo "$zeile" | cut -d'|' -f3)
  datei="karte-$g-$STAND.pmtiles"
  ziel="$AUSGABE/$datei"

  case "$quelle" in
    welt)   bereich="" ;;
    bbox:*) bereich="--bbox=${quelle#bbox:}" ;;
    poly:*)
      pfad=${quelle#poly:}
      pfadname=$(echo "$pfad" | tr '/' '_')
      poly="$REGIONEN/$pfadname.poly"
      json="$REGIONEN/$pfadname.geojson"
      if [ ! -s "$json" ]; then
        curl -fsSL -o "$poly" "https://download.geofabrik.de/$pfad.poly" \
          || fehler "Grenze fuer '$g' nicht ladbar ($pfad.poly)."
        poly_zu_geojson "$poly" > "$json"
      fi
      bereich="--region=$json" ;;
    *) fehler "Unbekannte Quelle '$quelle' bei '$g'." ;;
  esac

  start=$(date +%s)
  if [ "$TROCKEN" -eq 1 ]; then
    echo "== $g (maxzoom $zoom): trocken =="
    # shellcheck disable=SC2086
    pmtiles extract "$QUELLE" /dev/null $bereich --maxzoom="$zoom" --dry-run 2>&1 \
      | grep -E 'Region tiles|archive size' || true
    return 0
  fi

  echo "== $g (maxzoom $zoom) -> $datei =="
  rm -f "$ziel.teil"
  # Erst in eine .teil-Datei schreiben, damit keine halbfertige Datei liegen bleibt.
  # shellcheck disable=SC2086
  pmtiles extract -q "$QUELLE" "$ziel.teil" $bereich --maxzoom="$zoom" \
    || { rm -f "$ziel.teil"; fehler "Zuschnitt '$g' fehlgeschlagen."; }
  pmtiles verify -q "$ziel.teil" >/dev/null 2>&1 \
    || { rm -f "$ziel.teil"; fehler "pmtiles verify meldet Fehler bei '$g'."; }
  mv "$ziel.teil" "$ziel"
  ende=$(date +%s)

  groesse=$(wc -c < "$ziel" | tr -d ' ')
  summe=$(sha256 "$ziel")
  echo "   fertig in $((ende - start)) s, verify ok"
  # Zeile im Format fuer einen Katalogeintrag
  printf '{"url": "%s", "sha256": "%s", "size": %s}\n' "$datei" "$summe" "$groesse" >> "$AUSGABE/katalog-zeilen.txt"
  printf '   {"url": "%s", "sha256": "%s", "size": %s}\n' "$datei" "$summe" "$groesse"
}

if [ "$1" = "alle" ]; then
  alle=$(echo "$GEBIETE" | awk -F'|' 'NF==3 { print $1 }')
  set -- $alle
fi

for g in "$@"; do
  baue "$g"
done

if [ "$TROCKEN" -eq 0 ]; then
  echo
  echo "Katalogzeilen (auch in $AUSGABE/katalog-zeilen.txt, nichts wurde hochgeladen):"
  cat "$AUSGABE/katalog-zeilen.txt"
  echo "Build $NAME; Quelle der Grenzen: Geofabrik (OSM-Daten, ODbL)."
fi
