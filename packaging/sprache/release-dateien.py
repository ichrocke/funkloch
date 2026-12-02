#!/usr/bin/env python3
"""Release-Dateien der Pakete mit relativer Adresse (die Stimmen von Funkloch
Sprache) aus catalog/catalog.base.json.

  packaging/sprache/release-dateien.py               Dateinamen ausgeben (je Zeile einer)
  packaging/sprache/release-dateien.py --pruefen <ordner>
      prüft, dass jede Datei im Ordner liegt und SHA-256 und Größe genau zur
      Vorlage passen (Exit 1 sonst)

Der Release-Workflow lädt diese Dateien als Dateien des Releases hoch und setzt
beim Erzeugen des Katalogs die Adresse des Releases davor
(funkloch-pack packs --base-url). Nur Standardbibliothek.
"""

import hashlib
import json
import os
import sys

KATALOG = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "catalog", "catalog.base.json")


def relative():
    with open(KATALOG, encoding="utf-8") as f:
        kat = json.load(f)
    for p in kat["packs"]:
        for d in p["files"]:
            if "://" not in d["url"]:
                yield p["id"], d


def main(argv):
    if not argv:
        for _, d in relative():
            print(d["url"])
        return 0
    if len(argv) != 2 or argv[0] != "--pruefen":
        print(__doc__, file=sys.stderr)
        return 2
    fehler = 0
    for pid, d in relative():
        pfad = os.path.join(argv[1], d["url"])
        if not os.path.isfile(pfad):
            print(f"::error::{d['url']} ({pid}) fehlt unter den Release-Dateien")
            fehler += 1
            continue
        h = hashlib.sha256()
        with open(pfad, "rb") as f:
            for block in iter(lambda: f.read(1 << 20), b""):
                h.update(block)
        if (h.hexdigest(), os.path.getsize(pfad)) != (d["sha256"], d["size"]):
            print(f"::error::{d['url']} ({pid}) passt nicht zu SHA-256/Größe der Vorlage")
            fehler += 1
        else:
            print(f"ok  {d['size']:>10}  {d['url']}")
    return 1 if fehler else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
