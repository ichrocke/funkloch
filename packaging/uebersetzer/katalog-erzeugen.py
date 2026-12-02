#!/usr/bin/env python3
"""Erzeugt die Sprachpakete von Funkloch Übersetzer in catalog/catalog.base.json.

Quelle ist allein packaging/uebersetzer/vorarbeit/modelle.json (festgeschriebene,
gegen Mozillas Register translations-models-v2 geprüfte Liste, Desktop-Release).
Das Format steht in docs/uebersetzer.md, Abschnitt 6 „Paketformat“:

  id        uebersetzer-<sprache in Kleinbuchstaben>
  files     erst en→xx, dann xx→en; je Richtung model, lex, dann vocab bzw.
            srcvocab, trgvocab; Adresse mit #datei=<von>-<nach>.<name>.zst
  version   Mozilla-Version beider Richtungen, sonst <en→xx>-<xx→en>
  order     Grundpaket (de) 0, die anderen 10, 20, … nach deutschem Namen

Aufruf (Arbeitsverzeichnis egal):
  packaging/uebersetzer/katalog-erzeugen.py            Katalog schreiben
  packaging/uebersetzer/katalog-erzeugen.py --pruefen  nur vergleichen (Exit 1, wenn anders)

Die Einträge stehen als zusammenhängender Block in "packs" (neu: am Ende); alles
andere in der Datei bleibt Zeichen für Zeichen, wie es ist. Nur Standardbibliothek.
"""

import json
import os
import sys

HIER = os.path.dirname(os.path.abspath(__file__))
WURZEL = os.path.normpath(os.path.join(HIER, "..", ".."))
MODELLE = os.path.join(HIER, "vorarbeit", "modelle.json")
KATALOG = os.path.join(WURZEL, "catalog", "catalog.base.json")

MODUL = "funkloch-uebersetzer"
PRAEFIX = "uebersetzer-"
GRUNDPAKET = "de"
CDN = "https://firefox-settings-attachments.cdn.mozilla.net/"
ARTEN = ["model", "lex", "vocab", "srcvocab", "trgvocab"]
# Desktop-Release: kein Filter oder ausdrücklich „nicht Android“.
FILTER_ERLAUBT = {"", "env.appinfo.OS != 'Android'"}

# Kurze, ehrliche Hinweise aus den Proben (vorarbeit/proben.md, Rundlauf-Urteile).
QUALITAET = {
    "tr": "Kleines Modell und in den Proben die schwächste Sprache: "
    "Uhrzeiten und Zahlen gingen verloren – dabei nicht darauf verlassen.",
    "ar": "In den Proben nur bei einfachen Sätzen verlässlich; "
    "bei längeren gingen Satzteile verloren.",
}
MASCHINE = "Maschinenübersetzung: Fehler sind möglich, bei Gesundheit und Notfällen nicht darauf verlassen."


def fehler(text):
    print("katalog-erzeugen: " + text, file=sys.stderr)
    sys.exit(1)


def mb(n):
    return f"{n / 1e6:.1f}".replace(".", ",") + " MB"


def richtung_dateien(sprache, richtung):
    """Dateien einer Richtung in fester Reihenfolge, mit Prüfung auf Vollständigkeit."""
    dateien = [d for d in sprache["dateien"] if d["richtung"] == richtung]
    arten = sorted(d["art"] for d in dateien)
    if arten not in (["lex", "model", "vocab"], ["lex", "model", "srcvocab", "trgvocab"]):
        fehler(f"{richtung}: unvollständig oder doppelt ({arten})")
    info = sprache["richtungen"][richtung]
    if info["filter_expression"] not in FILTER_ERLAUBT or "a" in info["version"]:
        fehler(f"{richtung}: keine Desktop-Release-Fassung ({info})")
    for d in dateien:
        if not d["url"].startswith(CDN) or "#" in d["url"]:
            fehler(f"{richtung}: unerwartete Adresse {d['url']}")
        if len(d["sha256"]) != 64 or d["groesse"] <= 0:
            fehler(f"{richtung}: Prüfsumme oder Größe fehlt ({d['name']})")
    return sorted(dateien, key=lambda d: ARTEN.index(d["art"]))


def paket(sprache, order):
    xx = sprache["sprache"]
    name = sprache["name"]
    hin, rueck = f"en-{xx}", f"{xx}-en"
    if set(sprache["richtungen"]) != {hin, rueck}:
        fehler(f"{xx}: Richtungen {sorted(sprache['richtungen'])} statt {hin} und {rueck}")
    dateien = richtung_dateien(sprache, hin) + richtung_dateien(sprache, rueck)
    gepackt = sum(d["groesse"] for d in dateien)
    entpackt = sum(d["groesse_entpackt"] for d in dateien)
    if gepackt != sprache["paketgroesse_gepackt"] or entpackt != sprache["paketgroesse_entpackt"]:
        fehler(f"{xx}: Paketgröße passt nicht zur Summe der Dateien")
    v_hin = sprache["richtungen"][hin]["version"]
    v_rueck = sprache["richtungen"][rueck]["version"]
    version = v_hin if v_hin == v_rueck else f"{v_hin}-{v_rueck}"
    groesse = f"{mb(gepackt)} Download, entpackt {mb(entpackt)}."
    if xx == GRUNDPAKET:
        titel = "Deutsch ⇄ Englisch (Grundpaket)"
        text = (
            "Übersetzt zwischen Deutsch und Englisch, in beide Richtungen. Grundpaket: "
            "Jede weitere Sprache wird über Englisch mit Deutsch verbunden und braucht "
            f"dieses Paket. {groesse} {MASCHINE}"
        )
    else:
        titel = f"{name} ⇄ Englisch"
        text = (
            f"Übersetzt zwischen {name} und Englisch; mit dem Grundpaket „Deutsch ⇄ Englisch“ "
            f"auch zwischen {name} und Deutsch (über Englisch, ungenauer). {groesse}"
        )
        if xx in QUALITAET:
            text += " " + QUALITAET[xx]
        text += " " + MASCHINE
    p = {
        "id": PRAEFIX + xx.lower(),
        "module": MODUL,
        "name": {"de": titel},
        "description": {"de": text},
        "version": version,
        "language": xx,
        "files": [
            {
                "url": f"{d['url']}#datei={d['richtung']}.{d['name']}.zst",
                "sha256": d["sha256"],
                "size": d["groesse"],
            }
            for d in dateien
        ],
        "license": "MPL-2.0",
        "source": "Mozilla Firefox Translations (Remote Settings translations-models-v2)",
        "attribution": "Übersetzungsmodelle: Mozilla (Firefox Translations), MPL-2.0",
        "group": {"de": "Sprachen"},
        "order": order,
    }
    if xx == GRUNDPAKET:
        p["group_note"] = {
            "de": "Zuerst „Deutsch ⇄ Englisch“ laden; jede weitere Sprache ist ein eigenes Paket."
        }
    return p


def pakete():
    with open(MODELLE, encoding="utf-8") as f:
        m = json.load(f)
    if m.get("lizenz") != "MPL-2.0":
        fehler("modelle.json: Lizenz ist nicht MPL-2.0")
    sprachen = m["sprachen"]
    grund = [s for s in sprachen if s["sprache"] == GRUNDPAKET]
    andere = sorted((s for s in sprachen if s["sprache"] != GRUNDPAKET), key=lambda s: s["name"])
    if len(grund) != 1:
        fehler("modelle.json: Grundpaket de fehlt")
    out = [paket(grund[0], 0)] + [paket(s, 10 * (i + 1)) for i, s in enumerate(andere)]
    ids = [p["id"] for p in out]
    if len(set(ids)) != len(ids):
        fehler(f"doppelte Kennungen: {ids}")
    return out


def block(eintraege):
    teile = []
    for e in eintraege:
        text = json.dumps(e, indent=2, ensure_ascii=False)
        teile.append("\n".join("    " + z for z in text.split("\n")))
    return ",\n".join(teile)


EINTRAG = ',\n    {\n      "id": "'


def neuer_text(alt, eintraege):
    """Ersetzt den eigenen Block an seiner Stelle (oder hängt ihn hinten an).

    Dahinter dürfen andere Blöcke stehen (die Pakete von Funkloch Sprache,
    packaging/sprache/katalog-erzeugen.py arbeitet genauso)."""
    ende = "\n  ]\n}\n"
    if not alt.endswith(ende):
        fehler("catalog.base.json endet nicht wie erwartet mit „]“ und „}“")
    kopf = alt[: -len(ende)]
    # Anfänge aller Einträge (außer dem ersten der Liste, der kein Komma davor hat)
    anf = []
    i = kopf.find(EINTRAG)
    while i >= 0:
        anf.append(i)
        i = kopf.find(EINTRAG, i + 1)
    eigen = lambda i: kopf.startswith(PRAEFIX, i + len(EINTRAG))  # noqa: E731
    start = next((i for i in anf if eigen(i)), None)
    neu = ",\n" + block(eintraege)
    if start is None:
        return kopf + neu + ende
    stop = next((i for i in anf if i > start and not eigen(i)), len(kopf))
    return kopf[:start] + neu + kopf[stop:] + ende


def main():
    pruefen = "--pruefen" in sys.argv[1:]
    eintraege = pakete()
    with open(KATALOG, encoding="utf-8") as f:
        alt = f.read()
    neu = neuer_text(alt, eintraege)
    # Gegenprobe: alle anderen Pakete unverändert, unsere genau wie erzeugt.
    a, n = json.loads(alt), json.loads(neu)
    fremd = lambda k: [p for p in k["packs"] if p["module"] != MODUL]  # noqa: E731
    if fremd(a) != fremd(n) or {k: v for k, v in a.items() if k != "packs"} != {
        k: v for k, v in n.items() if k != "packs"
    }:
        fehler("andere Einträge würden sich ändern – Übersetzer-Block nicht zusammenhängend?")
    if [p for p in n["packs"] if p["module"] == MODUL] != eintraege:
        fehler("Gegenprobe der erzeugten Einträge fehlgeschlagen")
    if neu == alt:
        print(f"catalog.base.json ist aktuell ({len(eintraege)} Sprachpakete).")
        return 0
    if pruefen:
        print("catalog.base.json weicht von modelle.json ab – katalog-erzeugen.py ausführen.")
        return 1
    tmp = KATALOG + ".neu"
    with open(tmp, "w", encoding="utf-8") as f:
        f.write(neu)
    os.replace(tmp, KATALOG)
    for p in eintraege:
        groesse = sum(f["size"] for f in p["files"])
        print(f"{p['id']:<22} {p['version']:<8} {len(p['files'])} Dateien {mb(groesse)}")
    print(f"catalog.base.json geschrieben ({len(eintraege)} Sprachpakete).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
