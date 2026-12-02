#!/usr/bin/env python3
"""Liest Versionen aus den Cargo.toml der ausgelieferten Programme.

Jedes Programm hat seine eigene Version (Launcher und jedes Modul aus
packaging/module.list); jedes Modul legt in `[package.metadata.funkloch] min_launcher` fest,
welchen Launcher es mindestens braucht. Release-Workflow, Testskript und
scripts/versionen-pruefen.sh lesen alles von hier, damit nirgends eine
Version von Hand eingetragen wird.

  packaging/modul-info.py --env
      KEY=wert-Zeilen: LAUNCHER_VERSION und je Modul der Liste <KURZ>_VERSION
      und <KURZ>_MIN_LAUNCHER (z. B. WIKI_VERSION, FREIGABE_MIN_LAUNCHER; für
      `eval` oder $GITHUB_OUTPUT)
  packaging/modul-info.py <crate> version|min_launcher
      ein einzelner Wert
  packaging/modul-info.py <crate> freigabe
      der Abschnitt `[freigabe]` für module.toml aus
      `[package.metadata.funkloch.freigabe]` (pfad, name, schreibt); leer,
      wenn das Modul sich nicht freigeben lässt
  packaging/modul-info.py <crate> felder
      zusätzliche Schlüssel für module.toml aus `[package.metadata.funkloch]`:
      `needs_packs = false` (Standard true), `data_dir = true` und `suche = true`
      (Standard je false); Standardwerte werden weggelassen
  packaging/modul-info.py <crate> weitere_ordner
      zusätzliche Ordner, die zum Inhalt des Moduls zählen (aus
      `[package.metadata.funkloch] weitere_ordner`, z. B. crates/funkloch-xapian
      bei funkloch-wiki), mit Leerzeichen getrennt; leer, wenn keine – für
      scripts/versionen-pruefen.sh
  packaging/modul-info.py --freigabe-dir <ordner>
      schreibt <ordner>/<crate>.freigabe.toml und <ordner>/<crate>.felder.toml
      für jedes Modul (leere Datei, wenn nichts zu schreiben ist) – für
      Plattformen ohne Python (Windows-Runner)
  packaging/modul-info.py --bei <git-stand> <crate>
      die Version des Crates an einem Git-Stand (Tag); leer + Exit 3, wenn
      es das Crate dort nicht gab

Nur Python 3 (Standardbibliothek) und cargo. Kein jq, kein tomllib.
"""
import json
import re
import subprocess
import sys

import os

LAUNCHER = "funkloch-launcher"
LISTE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "module.list")
FORM = re.compile(r"^[0-9]+\.[0-9]+\.[0-9]+$")
FREIGABE_PFAD = re.compile(r"^[a-z0-9-]+$")


def fehler(text):
    print("Fehler: " + text, file=sys.stderr)
    sys.exit(1)


def modulliste():
    """{crate: KURZ} aus packaging/module.list (Spalten 1 und 2)."""
    module = {}
    try:
        zeilen = open(LISTE, encoding="utf-8").read().splitlines()
    except OSError as e:
        fehler("module.list nicht lesbar: %s" % e)
    for z in zeilen:
        if not z.strip() or z.lstrip().startswith("#"):
            continue
        felder = z.split("|")
        if len(felder) != 8 or not felder[0] or not felder[1]:
            fehler("module.list: Zeile braucht 8 Felder mit '|': %r" % z)
        if felder[7] not in ("universal", "je-architektur"):
            fehler("module.list: Spalte 8 muss universal oder je-architektur sein: %r" % z)
        module[felder[0]] = felder[1].upper()
    return module


MODULE = modulliste()
PFADE = {n: "crates/%s/Cargo.toml" % n for n in [LAUNCHER] + list(MODULE)}


def als_zahlen(version):
    return tuple(int(t) for t in version.split("."))


def cargo_metadata():
    try:
        roh = subprocess.run(
            ["cargo", "metadata", "--no-deps", "--format-version", "1"],
            check=True,
            stdout=subprocess.PIPE,
        ).stdout
    except (OSError, subprocess.CalledProcessError) as e:
        fehler("cargo metadata ging nicht: %s" % e)
    return {p["name"]: p for p in json.loads(roh)["packages"]}


def lesen():
    pakete = cargo_metadata()
    werte = {}
    for name in [LAUNCHER] + list(MODULE):
        if name not in pakete:
            fehler("Crate %s fehlt im Workspace" % name)
        v = pakete[name]["version"]
        if not FORM.match(v):
            fehler("%s: Version %r muss die Form X.Y.Z haben" % (name, v))
        werte[name] = {"version": v}
    for name in MODULE:
        meta = (pakete[name].get("metadata") or {}).get("funkloch") or {}
        mini = meta.get("min_launcher")
        if not mini or not FORM.match(str(mini)):
            fehler(
                "%s: [package.metadata.funkloch] min_launcher fehlt oder ist nicht "
                "von der Form X.Y.Z (steht in crates/%s/Cargo.toml)" % (name, name)
            )
        if als_zahlen(mini) > als_zahlen(werte[LAUNCHER]["version"]):
            # Probelauf des Release-Workflows (FUNKLOCH_PROBELAUF=true): Die Launcher-Version
            # hebt erst das echte Release an – nur warnen, damit der Probelauf alles baut.
            if os.environ.get("FUNKLOCH_PROBELAUF") == "true":
                print(
                    "Warnung (Probelauf): %s: min_launcher %s ist höher als die "
                    "Launcher-Version %s" % (name, mini, werte[LAUNCHER]["version"]),
                    file=sys.stderr,
                )
                werte[name]["min_launcher"] = mini
                continue
            fehler(
                "%s: min_launcher %s ist höher als die Launcher-Version %s – "
                "erst den Launcher erhöhen"
                % (name, mini, werte[LAUNCHER]["version"])
            )
        werte[name]["min_launcher"] = mini
    return werte


def freigabe_abschnitt(paket, name):
    """`[freigabe]`-Text für module.toml oder "" (Modul nicht freigebbar)."""
    meta = (paket.get("metadata") or {}).get("funkloch") or {}
    f = meta.get("freigabe")
    if f is None:
        return ""
    where = "%s: [package.metadata.funkloch.freigabe]" % name
    if not isinstance(f, dict):
        fehler("%s muss eine Tabelle sein" % where)
    unbekannt = set(f) - {"pfad", "name", "schreibt"}
    if unbekannt:
        fehler("%s: unbekannte Felder %s" % (where, sorted(unbekannt)))
    pfad = f.get("pfad")
    if not isinstance(pfad, str) or not FREIGABE_PFAD.match(pfad):
        fehler("%s: pfad fehlt oder ist kein Pfadsegment (a-z, 0-9, -)" % where)
    anzeige = f.get("name")
    if (
        not isinstance(anzeige, str)
        or not anzeige.strip()
        or any(c in anzeige for c in '"\\')
        or any(ord(c) < 32 for c in anzeige)
    ):
        fehler("%s: name fehlt oder enthält Anführungszeichen, \\ oder Steuerzeichen" % where)
    schreibt = f.get("schreibt", False)
    if not isinstance(schreibt, bool):
        fehler("%s: schreibt muss true oder false sein" % where)
    return '[freigabe]\npfad = "%s"\nname = "%s"\nschreibt = %s\n' % (
        pfad,
        anzeige,
        "true" if schreibt else "false",
    )


def felder_abschnitt(paket, name):
    """Zusätzliche Schlüssel für module.toml (needs_packs, data_dir, suche) oder ""."""
    meta = (paket.get("metadata") or {}).get("funkloch") or {}
    out = ""
    for schluessel, standard in (("needs_packs", True), ("data_dir", False), ("suche", False)):
        wert = meta.get(schluessel, standard)
        if not isinstance(wert, bool):
            fehler(
                "%s: [package.metadata.funkloch] %s muss true oder false sein"
                % (name, schluessel)
            )
        if wert != standard:
            out += "%s = %s\n" % (schluessel, "true" if wert else "false")
    return out


def version_bei(rev, crate):
    def git_show(pfad):
        r = subprocess.run(
            ["git", "show", "%s:%s" % (rev, pfad)],
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
        )
        return r.stdout.decode("utf-8") if r.returncode == 0 else None

    def abschnitt(text, kopf):
        m = re.search(r"^\[%s\]\s*$(.*?)(?=^\[|\Z)" % re.escape(kopf), text, re.M | re.S)
        return m.group(1) if m else ""

    toml = git_show(PFADE[crate])
    if toml is None:
        return None
    paket = abschnitt(toml, "package")
    m = re.search(r'^version\s*=\s*"([^"]+)"', paket, re.M)
    if m:
        return m.group(1)
    if re.search(r"^version\.workspace\s*=\s*true", paket, re.M):
        wurzel = git_show("Cargo.toml")
        m = wurzel and re.search(
            r'^version\s*=\s*"([^"]+)"', abschnitt(wurzel, "workspace.package"), re.M
        )
        if m:
            return m.group(1)
    return None


def main(argv):
    if argv == ["--env"]:
        w = lesen()
        print("LAUNCHER_VERSION=%s" % w[LAUNCHER]["version"])
        for name, kurz in MODULE.items():
            print("%s_VERSION=%s" % (kurz, w[name]["version"]))
            print("%s_MIN_LAUNCHER=%s" % (kurz, w[name]["min_launcher"]))
    elif len(argv) == 2 and argv[0] == "--freigabe-dir":
        pakete = cargo_metadata()
        os.makedirs(argv[1], exist_ok=True)
        for name in MODULE:
            if name not in pakete:
                fehler("Crate %s fehlt im Workspace" % name)
            with open(os.path.join(argv[1], name + ".freigabe.toml"), "w", encoding="utf-8") as d:
                d.write(freigabe_abschnitt(pakete[name], name))
            with open(os.path.join(argv[1], name + ".felder.toml"), "w", encoding="utf-8") as d:
                d.write(felder_abschnitt(pakete[name], name))
    elif len(argv) == 2 and argv[1] == "freigabe":
        pakete = cargo_metadata()
        if argv[0] not in MODULE or argv[0] not in pakete:
            fehler("unbekanntes Modul: %s" % argv[0])
        sys.stdout.write(freigabe_abschnitt(pakete[argv[0]], argv[0]))
    elif len(argv) == 2 and argv[1] == "felder":
        pakete = cargo_metadata()
        if argv[0] not in MODULE or argv[0] not in pakete:
            fehler("unbekanntes Modul: %s" % argv[0])
        sys.stdout.write(felder_abschnitt(pakete[argv[0]], argv[0]))
    elif len(argv) == 2 and argv[1] == "weitere_ordner":
        pakete = cargo_metadata()
        if argv[0] not in MODULE or argv[0] not in pakete:
            fehler("unbekanntes Modul: %s" % argv[0])
        meta = (pakete[argv[0]].get("metadata") or {}).get("funkloch") or {}
        ordner = meta.get("weitere_ordner") or []
        if not isinstance(ordner, list) or not all(
            isinstance(o, str) and re.match(r"^[A-Za-z0-9_./-]+$", o) and ".." not in o
            for o in ordner
        ):
            fehler("%s: weitere_ordner muss eine Liste von Pfaden sein" % argv[0])
        print(" ".join(ordner))
    elif len(argv) == 3 and argv[0] == "--bei":
        if argv[2] not in PFADE:
            fehler("unbekanntes Crate: %s" % argv[2])
        v = version_bei(argv[1], argv[2])
        if v is None:
            sys.exit(3)
        print(v)
    elif len(argv) == 2 and argv[1] in ("version", "min_launcher"):
        w = lesen()
        if argv[0] not in w or argv[1] not in w[argv[0]]:
            fehler("%s hat kein %s" % (argv[0], argv[1]))
        print(w[argv[0]][argv[1]])
    else:
        print(__doc__, file=sys.stderr)
        sys.exit(2)


main(sys.argv[1:])
