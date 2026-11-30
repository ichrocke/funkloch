#!/usr/bin/env python3
"""Liest Versionen aus den Cargo.toml der ausgelieferten Programme.

Jedes Programm hat seine eigene Version (Launcher, Funkloch Wiki, Funkloch
Karte); jedes Modul legt in `[package.metadata.funkloch] min_launcher` fest,
welchen Launcher es mindestens braucht. Release-Workflow, Testskript und
scripts/versionen-pruefen.sh lesen alles von hier, damit nirgends eine
Version von Hand eingetragen wird.

  packaging/modul-info.py --env
      KEY=wert-Zeilen: LAUNCHER_VERSION, WIKI_VERSION, WIKI_MIN_LAUNCHER,
      KARTE_VERSION, KARTE_MIN_LAUNCHER (für `eval` oder $GITHUB_OUTPUT)
  packaging/modul-info.py <crate> version|min_launcher
      ein einzelner Wert
  packaging/modul-info.py --bei <git-stand> <crate>
      die Version des Crates an einem Git-Stand (Tag); leer + Exit 3, wenn
      es das Crate dort nicht gab

Nur Python 3 (Standardbibliothek) und cargo. Kein jq, kein tomllib.
"""
import json
import re
import subprocess
import sys

LAUNCHER = "funkloch-launcher"
MODULE = {"funkloch-wiki": "WIKI", "funkloch-karte": "KARTE"}
PFADE = {
    "funkloch-launcher": "crates/funkloch-launcher/Cargo.toml",
    "funkloch-wiki": "crates/funkloch-wiki/Cargo.toml",
    "funkloch-karte": "crates/funkloch-karte/Cargo.toml",
}
FORM = re.compile(r"^[0-9]+\.[0-9]+\.[0-9]+$")


def fehler(text):
    print("Fehler: " + text, file=sys.stderr)
    sys.exit(1)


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
            fehler(
                "%s: min_launcher %s ist höher als die Launcher-Version %s – "
                "erst den Launcher erhöhen"
                % (name, mini, werte[LAUNCHER]["version"])
            )
        werte[name]["min_launcher"] = mini
    return werte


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
