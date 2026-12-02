#!/usr/bin/env python3
"""Erzeugt die Pakete von Funkloch Sprache in catalog/catalog.base.json.

Quellen (festgeschrieben, docs/sprache.md, Abschnitt „Modul“):
  packaging/sprache/erkennung.json  Whisper-Modelle (Hugging Face, feste Revision)
  packaging/sprache/stimmen.json    Piper-Stimmen; unter „ausgabe“ SHA-256 und Größe
                                    der vier Dateien, die stimme-umwandeln.py erzeugt

Einträge:
  sprache-erkennung-<stufe>   eine Datei, absolute Adresse bei Hugging Face
  stimme-<sprache>-<name>     vier Dateien mit RELATIVER Adresse (nur der Dateiname):
                              Der Release-Workflow lädt sie als Dateien des Releases
                              hoch und setzt beim Erzeugen des Katalogs die Adresse
                              des Releases davor (funkloch-pack packs --base-url).
  version   Erkennung: erste 7 Zeichen der Revision; Stimme: erste 7 Zeichen der
            piper-voices-Revision, bei „umwandlung“ > 1 mit „-u<n>“ dahinter. Sie
            hängt also nicht am Release-Tag: Der Launcher lädt eine Stimme nur neu,
            wenn sich ihre Quelle oder die Umwandlung ändert.

Aufruf (Arbeitsverzeichnis egal):
  packaging/sprache/katalog-erzeugen.py            Katalog schreiben
  packaging/sprache/katalog-erzeugen.py --pruefen  nur vergleichen (Exit 1, wenn anders)
  packaging/sprache/katalog-erzeugen.py --ausgabe-eintragen <ordner>
      SHA-256 und Größe der umgewandelten Stimmen aus <ordner> in stimmen.json
      übernehmen (nach einer gewollten Änderung der Umwandlung; dann auch
      „umwandlung“ anheben, damit die Paketversion wechselt)

Die Einträge stehen als zusammenhängender Block in "packs" (neu: am Ende); alles
andere in der Datei bleibt Zeichen für Zeichen, wie es ist. Nur Standardbibliothek.
"""

import hashlib
import json
import os
import sys

HIER = os.path.dirname(os.path.abspath(__file__))
WURZEL = os.path.normpath(os.path.join(HIER, "..", ".."))
ERKENNUNG = os.path.join(HIER, "erkennung.json")
STIMMEN = os.path.join(HIER, "stimmen.json")
KATALOG = os.path.join(WURZEL, "catalog", "catalog.base.json")

MODUL = "funkloch-sprache"
PRAEFIXE = ("sprache-erkennung-", "stimme-")
TEILE = [("onnx", ".onnx"), ("tokens", ".tokens.txt"), ("stimme", ".stimme.json"),
         ("model_card", ".MODEL_CARD.txt")]
SPRACHNAMEN = {
    "de": "Deutsch", "en": "Englisch", "fr": "Französisch", "es": "Spanisch",
    "it": "Italienisch", "pl": "Polnisch", "uk": "Ukrainisch", "ru": "Russisch",
    "ar": "Arabisch", "tr": "Türkisch", "zh-Hans": "Chinesisch",
}
STUFEN = {
    "klein": ("Spracherkennung klein", 10),
    "mittel": ("Spracherkennung mittel (empfohlen)", 0),
    "gross": ("Spracherkennung groß", 20),
}
MASCHINE = "Maschinelle Erkennung: Text vor dem Weitergeben prüfen."


def fehler(text):
    print("katalog-erzeugen: " + text, file=sys.stderr)
    sys.exit(1)


def mb(n):
    return f"{n / 1e6:.0f} MB" if n >= 1e8 else f"{n / 1e6:.1f} MB".replace(".", ",")


def lesen(pfad):
    with open(pfad, encoding="utf-8") as f:
        return json.load(f)


def erkennung_pakete():
    e = lesen(ERKENNUNG)
    rev = e["revision"]
    if len(rev) != 40:
        fehler("erkennung.json: Revision ist kein voller Commit")
    out = []
    for m in e["modelle"]:
        stufe = m["stufe"]
        if stufe not in STUFEN or len(m["sha256"]) != 64 or m["size"] <= 0:
            fehler(f"erkennung.json: Eintrag {m} unvollständig")
        if not (m["datei"].startswith("ggml-") and m["datei"].endswith(".bin")):
            fehler(f"erkennung.json: {m['datei']} ist keine ggml-Datei")
        titel, order = STUFEN[stufe]
        g = mb(m["size"])
        ram, wer = m["ram_gb"], m["wer_prozent"]
        if stufe == "mittel":
            text = (f"Empfohlen für die meisten Rechner. Whisper „small“: {g} Download, braucht "
                    f"beim Erkennen etwa {ram} GB Arbeitsspeicher. In unserer Probe (alter "
                    f"Gedichttext) etwa {wer} % falsche Wörter, kurze klare Sätze fehlerfrei.")
        elif stufe == "klein":
            text = (f"Für schwache Rechner. Whisper „base“: {g} Download, etwa {ram} GB "
                    f"Arbeitsspeicher, schnell – aber bei echter Sprache deutlich mehr Fehler "
                    f"(in unserer Probe etwa {wer} % falsche Wörter).")
        else:
            text = (f"Für starke Rechner. Whisper „large-v3-turbo“: {g} Download, etwa {ram} GB "
                    f"Arbeitsspeicher, langsamer, dafür die wenigsten Fehler (in unserer Probe "
                    f"etwa {wer} %). Nur am Rechner selbst wählbar, nicht über die Freigabe.")
        p = {
            "id": "sprache-erkennung-" + stufe,
            "module": MODUL,
            "name": {"de": titel},
            "description": {"de": f"{text} 99 Sprachen. {MASCHINE}"},
            "version": rev[:7],
            "files": [
                {"url": f"{e['basis']}/{rev}/{m['datei']}", "sha256": m["sha256"], "size": m["size"]}
            ],
            "license": "MIT",
            "source": "OpenAI Whisper, umgewandelt von whisper.cpp (huggingface.co/ggerganov/whisper.cpp)",
            "attribution": "Whisper: OpenAI (MIT)",
            "group": {"de": "Spracherkennung"},
            "order": order,
        }
        if stufe == "mittel":
            p["group_note"] = {"de": "Eine Größe genügt – „mittel“ passt für die meisten Rechner."}
        out.append(p)
    return sorted(out, key=lambda p: p["order"])


def stimmen_pakete():
    s = lesen(STIMMEN)
    rev = s["revision"]
    if len(rev) != 40:
        fehler("stimmen.json: Revision ist kein voller Commit")
    umw = int(s.get("umwandlung", 1))
    version = rev[:7] if umw <= 1 else f"{rev[:7]}-u{umw}"
    eintraege = []
    for e in s["stimmen"]:
        stamm, sprache = e["stimme"], e["sprache"]
        if sprache not in SPRACHNAMEN:
            fehler(f"{stamm}: unbekannte Sprache {sprache}")
        aus = e.get("ausgabe")
        if not aus or sorted(aus) != sorted(k for k, _ in TEILE):
            fehler(f"{stamm}: „ausgabe“ fehlt in stimmen.json (--ausgabe-eintragen)")
        teile = stamm.split("-")
        if len(teile) != 3:
            fehler(f"{stamm}: Name nicht im Piper-Schema <sprache>-<name>-<qualität>")
        kurz = teile[1].replace("_", "-").lower()
        sprachname = SPRACHNAMEN[sprache]
        anzeige = e["name"].replace(" (Beta)", "")
        groesse = sum(aus[k][1] for k, _ in TEILE)
        text = (f"Liest {sprachname} vor: Piper-Stimme „{anzeige}“, offline auf diesem Rechner. "
                f"{mb(groesse)} Download.")
        if e.get("sprecher_standard"):
            text += " Aus einem Modell mit zwei Stimmen ist die weibliche gewählt."
        if e.get("hinweis"):
            text += " " + e["hinweis"]
        titel = f"Stimme {sprachname} ({anzeige})"
        if e.get("hinweis", "").startswith("Beta"):
            titel += " – Beta"
        eintraege.append((sprache, {
            "id": f"stimme-{sprache.lower()}-{kurz}",
            "module": MODUL,
            "name": {"de": titel},
            "description": {"de": text},
            "version": version,
            "language": sprache,
            "files": [
                {"url": stamm + endung, "sha256": aus[k][0], "size": aus[k][1]}
                for k, endung in TEILE
            ],
            "license": e["lizenz"],
            "source": "rhasspy/piper-voices, für Funkloch umgewandelt (packaging/sprache/stimme-umwandeln.py)",
            "attribution": e["nennung"],
            "group": {"de": "Stimmen zum Vorlesen"},
        }))
    # Deutsch zuerst, dann nach deutschem Sprachnamen
    eintraege.sort(key=lambda t: (t[0] != "de", SPRACHNAMEN[t[0]]))
    out = []
    for i, (_, p) in enumerate(eintraege):
        p["order"] = 100 + 10 * i
        out.append(p)
    out[0]["group_note"] = {
        "de": "Eine Stimme je Sprache – nur laden, was vorgelesen werden soll. "
        "Für Türkisch und Chinesisch gibt es noch keine Stimme."
    }
    return out


def pakete():
    out = erkennung_pakete() + stimmen_pakete()
    ids = [p["id"] for p in out]
    if len(set(ids)) != len(ids):
        fehler(f"doppelte Kennungen: {ids}")
    namen = [f["url"].rsplit("/", 1)[-1] for p in out for f in p["files"]]
    if len(set(namen)) != len(namen):
        fehler("doppelte Dateinamen")
    return out


def block(eintraege):
    teile = []
    for e in eintraege:
        text = json.dumps(e, indent=2, ensure_ascii=False)
        teile.append("\n".join("    " + z for z in text.split("\n")))
    return ",\n".join(teile)


EINTRAG = ',\n    {\n      "id": "'


def neuer_text(alt, eintraege):
    """Ersetzt den eigenen Block an seiner Stelle (oder hängt ihn hinten an)."""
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
    eigen = lambda i: kopf.startswith(PRAEFIXE, i + len(EINTRAG))  # noqa: E731
    start = next((i for i in anf if eigen(i)), None)
    neu = ",\n" + block(eintraege)
    if start is None:
        return kopf + neu + ende
    stop = next((i for i in anf if i > start and not eigen(i)), len(kopf))
    return kopf[:start] + neu + kopf[stop:] + ende


def ausgabe_eintragen(ordner):
    with open(STIMMEN, encoding="utf-8") as f:
        s = json.load(f)
    for e in s["stimmen"]:
        aus = {}
        for k, endung in TEILE:
            p = os.path.join(ordner, e["stimme"] + endung)
            if not os.path.isfile(p):
                fehler(f"fehlt: {p}")
            with open(p, "rb") as f:
                d = f.read()
            aus[k] = [hashlib.sha256(d).hexdigest(), len(d)]
        e["ausgabe"] = aus
    tmp = STIMMEN + ".neu"
    with open(tmp, "w", encoding="utf-8", newline="\n") as f:
        f.write(json.dumps(s, ensure_ascii=False, indent=2) + "\n")
    os.replace(tmp, STIMMEN)
    print(f"stimmen.json: „ausgabe“ für {len(s['stimmen'])} Stimmen eingetragen.")


def main():
    args = sys.argv[1:]
    if args[:1] == ["--ausgabe-eintragen"] and len(args) == 2:
        ausgabe_eintragen(args[1])
        return 0
    if args not in ([], ["--pruefen"]):
        print(__doc__, file=sys.stderr)
        return 2
    pruefen = args == ["--pruefen"]
    eintraege = pakete()
    with open(KATALOG, encoding="utf-8") as f:
        alt = f.read()
    neu = neuer_text(alt, eintraege)
    # Gegenprobe: alle anderen Pakete unverändert und in derselben Reihenfolge,
    # unsere genau wie erzeugt.
    a, n = json.loads(alt), json.loads(neu)
    fremd = lambda k: [p for p in k["packs"] if p["module"] != MODUL]  # noqa: E731
    if fremd(a) != fremd(n) or {k: v for k, v in a.items() if k != "packs"} != {
        k: v for k, v in n.items() if k != "packs"
    }:
        fehler("andere Einträge würden sich ändern – Sprache-Block nicht zusammenhängend?")
    if [p for p in n["packs"] if p["module"] == MODUL] != eintraege:
        fehler("Gegenprobe der erzeugten Einträge fehlgeschlagen")
    if neu == alt:
        print(f"catalog.base.json ist aktuell ({len(eintraege)} Pakete für Funkloch Sprache).")
        return 0
    if pruefen:
        print("catalog.base.json weicht von erkennung.json/stimmen.json ab – "
              "packaging/sprache/katalog-erzeugen.py ausführen.")
        return 1
    tmp = KATALOG + ".neu"
    with open(tmp, "w", encoding="utf-8", newline="\n") as f:
        f.write(neu)
    os.replace(tmp, KATALOG)
    for p in eintraege:
        groesse = sum(f["size"] for f in p["files"])
        print(f"{p['id']:<26} {p['version']:<8} {len(p['files'])} Datei(en) {mb(groesse)}")
    print(f"catalog.base.json geschrieben ({len(eintraege)} Pakete für Funkloch Sprache).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
