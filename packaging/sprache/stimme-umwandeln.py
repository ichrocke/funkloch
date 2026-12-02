#!/usr/bin/env python3
"""Wandelt eine Piper-Stimme in ein Stimmen-Paket für Funkloch Sprache um.

  python3 -I packaging/sprache/stimme-umwandeln.py [--holen] <stimme> <eingabe> <ausgabe>

  <stimme>   Name aus packaging/sprache/stimmen.json, z. B. de_DE-kerstin-medium
  <eingabe>  Ordner mit <stimme>.onnx, <stimme>.onnx.json und <stimme>.MODEL_CARD
             (mit --holen werden fehlende Dateien von Hugging Face geladen,
             Revision aus stimmen.json)
  <ausgabe>  Zielordner; dort entstehen genau vier Dateien (docs/sprache.md,
             Abschnitt „Modul“, „Stimmen-Paket“):
               <stimme>.onnx            Modell mit Metadaten für sherpa-onnx
               <stimme>.tokens.txt      Token-Liste (Symbol Leerzeichen Nummer)
               <stimme>.stimme.json     Beschreibung (Sprache, Name, Lizenz …)
               <stimme>.MODEL_CARD.txt  MODEL_CARD aus piper-voices, unverändert

Nur Python-Standardbibliothek (kein onnx-Paket). Prüft die SHA-256 aller
Eingaben gegen stimmen.json und bricht bei Abweichung ab. Die Ausgabe ist
reproduzierbar: gleiche Eingaben ergeben bytegleiche Dateien (keine Zeitstempel,
feste Reihenfolge); am Ende stehen die SHA-256 der vier Dateien.

Umwandlung (wie scripts/piper/add_meta_data.py von sherpa-onnx, plus Piper 1.5):
- Metadaten: Vorhandene Einträge in ModelProto.metadata_props (Feld 14) werden
  entfernt, dann model_type, comment, language, voice, version, has_espeak,
  has_g2pw, n_speakers, sample_rate in dieser Reihenfolge angehängt. Angehängte
  Felder sind gültiges Protobuf; der Rest der Datei bleibt bytegleich.
- Doppellaute: Piper-1.5-Stimmen fassen Vokal-Cluster (aɪ, aʊ, eɪ, oʊ, ɔɪ …) zu
  einem Token zusammen; sherpa-onnx kann im Phonem-Weg nur ein Zeichen je Token.
  Jedes Symbol aus mehr als einem Zeichen bekommt deshalb der Reihe nach einen
  Codepunkt aus dem privaten Bereich ab U+E000. Die Zuordnung steht in
  stimme.json unter "cluster" (z. B. "aɪ": "U+E000"); das Modul ersetzt die Folgen in der Lautschrift
  von eSpeak (längste zuerst), bevor es die Codepunkte an sherpa-onnx gibt.
- Die Zeile für "\\n" (Piper-intern) entfällt; ein Symbol mit mehreren IDs
  bekommt die erste.
"""
import hashlib
import json
import os
import sys
import time
import urllib.request

FORMAT = 1
HIER = os.path.dirname(os.path.abspath(__file__))
PUA = 0xE000


def sha256(pfad):
    h = hashlib.sha256()
    with open(pfad, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def varint(n):
    out = bytearray()
    while True:
        b = n & 0x7F
        n >>= 7
        if n:
            out.append(b | 0x80)
        else:
            out.append(b)
            return bytes(out)


def lies_varint(d, i):
    r = s = 0
    while True:
        b = d[i]
        i += 1
        r |= (b & 0x7F) << s
        s += 7
        if b < 0x80:
            return r, i


def ohne_metadaten(d):
    """Gibt die Bytes ohne Feld 14 (metadata_props) der obersten Ebene zurück."""
    teile = []
    i = 0
    entfernt = 0
    while i < len(d):
        anfang = i
        k, i = lies_varint(d, i)
        feld, typ = k >> 3, k & 7
        if typ == 0:
            _, i = lies_varint(d, i)
        elif typ == 2:
            n, i = lies_varint(d, i)
            i += n
        elif typ == 5:
            i += 4
        elif typ == 1:
            i += 8
        else:
            raise SystemExit("unerwarteter Protobuf-Typ %d – ist das eine ONNX-Datei?" % typ)
        if i > len(d):
            raise SystemExit("ONNX-Datei ist abgeschnitten")
        if feld == 14:
            entfernt += 1
        else:
            teile.append(d[anfang:i])
    return b"".join(teile), entfernt


def eintrag(schluessel, wert):
    def zk(feld, s):
        b = s.encode("utf-8")
        return varint((feld << 3) | 2) + varint(len(b)) + b

    inhalt = zk(1, schluessel) + zk(2, wert)
    return varint((14 << 3) | 2) + varint(len(inhalt)) + inhalt


def tokens_und_cluster(cfg):
    cluster = {}
    zeilen = []
    pua = PUA
    for sym, ids in cfg["phoneme_id_map"].items():
        if sym == "\n":
            continue
        i = ids[0] if isinstance(ids, list) else ids
        if len(sym) > 1:
            cluster[sym] = chr(pua)
            sym = chr(pua)
            pua += 1
        if sym.isspace() and sym != " ":
            raise SystemExit("Leerraum-Symbol %r lässt sich nicht in tokens.txt schreiben" % sym)
        zeilen.append("%s %d" % (sym, i))
    return zeilen, cluster


def holen(basis, rev, pfad, name, ziel, soll):
    """Lädt mit bis zu drei Versuchen; behalten wird nur eine Datei mit passender SHA-256."""
    url = "%s/%s/%s/%s" % (basis, rev, pfad, name)
    teil = ziel + ".part"
    grund = ""
    for versuch in range(1, 4):
        print("Lade", url, "(Versuch %d)" % versuch if versuch > 1 else "", file=sys.stderr)
        try:
            with urllib.request.urlopen(url, timeout=120) as r, open(teil, "wb") as f:
                laenge = r.headers.get("Content-Length")
                n = 0
                while True:
                    b = r.read(1 << 20)
                    if not b:
                        break
                    f.write(b)
                    n += len(b)
            if laenge is not None and int(laenge) != n:
                grund = "abgebrochen (%d von %s Byte)" % (n, laenge)
            elif sha256(teil) != soll:
                grund = "SHA-256 stimmt nicht"
            else:
                os.replace(teil, ziel)
                return
        except OSError as e:
            grund = str(e)
        print("  fehlgeschlagen: %s" % grund, file=sys.stderr)
        if os.path.exists(teil):
            os.remove(teil)
        time.sleep(3 * versuch)
    raise SystemExit("Laden fehlgeschlagen: %s (%s)" % (url, grund))


def main(argv):
    laden = False
    if argv and argv[0] == "--holen":
        laden = True
        argv = argv[1:]
    if len(argv) != 3:
        raise SystemExit(__doc__)
    name, ein, aus = argv
    with open(os.path.join(HIER, "stimmen.json"), encoding="utf-8") as f:
        liste = json.load(f)
    e = next((s for s in liste["stimmen"] if s["stimme"] == name), None)
    if e is None:
        raise SystemExit("Stimme %s steht nicht in stimmen.json" % name)

    quellen = {
        "onnx": (name + ".onnx", name + ".onnx"),
        "json": (name + ".onnx.json", name + ".onnx.json"),
        "model_card": ("MODEL_CARD", name + ".MODEL_CARD"),
    }
    os.makedirs(ein, exist_ok=True)
    pfade = {}
    for art, (fern, lokal) in quellen.items():
        p = os.path.join(ein, lokal)
        if laden and os.path.isfile(p) and sha256(p) != e["sha256"][art]:
            os.remove(p)  # kaputte oder veraltete Eingabe: neu laden
        if not os.path.isfile(p):
            if not laden:
                raise SystemExit("Eingabe fehlt: %s (mit --holen laden)" % p)
            holen(liste["basis"], liste["revision"], e["pfad"], fern, p, e["sha256"][art])
        ist = sha256(p)
        if ist != e["sha256"][art]:
            raise SystemExit("SHA-256 stimmt nicht für %s: %s (erwartet %s)" % (p, ist, e["sha256"][art]))
        pfade[art] = p

    with open(pfade["json"], encoding="utf-8") as f:
        cfg = json.load(f)
    art = cfg.get("phoneme_type", "espeak")
    if art not in ("espeak", "text"):
        raise SystemExit("phoneme_type %r wird (noch) nicht unterstützt" % art)
    espeak = cfg.get("espeak", {}).get("voice", "")
    if art == "espeak" and not espeak:
        raise SystemExit("eSpeak-Stimme fehlt in %s" % pfade["json"])
    zeilen, cluster = tokens_und_cluster(cfg)
    sprecher = int(cfg.get("num_speakers", 1))
    # Sprecher: aus stimmen.json, wenn dort festgelegt (Mehrsprecher-Modelle wie
    # es_ES-sharvard: Sprecherin „F“ = 1), sonst der Standard der Piper-Konfiguration.
    standard = int(e.get("sprecher_standard", cfg.get("default_speaker_id") or 0))
    if not 0 <= standard < max(sprecher, 1):
        raise SystemExit("sprecher_standard %d passt nicht zu %d Sprechern" % (standard, sprecher))
    rate = int(cfg["audio"]["sample_rate"])
    inferenz = cfg.get("inference", {})

    os.makedirs(aus, exist_ok=True)
    ziel = {
        "onnx": os.path.join(aus, name + ".onnx"),
        "tokens": os.path.join(aus, name + ".tokens.txt"),
        "stimme": os.path.join(aus, name + ".stimme.json"),
        "model_card": os.path.join(aus, name + ".MODEL_CARD.txt"),
    }
    with open(ziel["tokens"], "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(zeilen) + "\n")

    with open(pfade["onnx"], "rb") as f:
        d = f.read()
    d, entfernt = ohne_metadaten(d)
    meta = [
        ("model_type", "vits"),
        ("comment", "piper"),
        ("language", cfg.get("language", {}).get("name_english", "")),
        ("voice", espeak),
        ("version", "1"),
        ("has_espeak", "1" if art == "espeak" else "0"),
        ("has_g2pw", "0"),
        ("n_speakers", str(sprecher)),
        ("sample_rate", str(rate)),
    ]
    with open(ziel["onnx"], "wb") as f:
        f.write(d)
        for k, v in meta:
            f.write(eintrag(k, v))

    with open(pfade["model_card"], "rb") as f:
        karte = f.read()
    with open(ziel["model_card"], "wb") as f:
        f.write(karte)

    beschreibung = {
        "format": FORMAT,
        "stimme": name,
        "sprache": e["sprache"],
        "name": e["name"],
        "phoneme": "espeak" if art == "espeak" else "zeichen",
        "espeak_stimme": espeak,
        "abtastrate": rate,
        "sprecher": sprecher,
        "sprecher_standard": standard,
        "cluster": {k: "U+%04X" % ord(v) for k, v in cluster.items()},
        "inferenz": {
            "noise_scale": float(inferenz.get("noise_scale", 0.667)),
            "length_scale": float(inferenz.get("length_scale", 1.0)),
            "noise_w": float(inferenz.get("noise_w", 0.8)),
        },
        "lizenz": e["lizenz"],
        "nennung": e["nennung"],
        "quelle": {
            "url": "%s/%s/%s/" % (liste["basis"], liste["revision"], e["pfad"]),
            "revision": liste["revision"],
            "sha256": e["sha256"],
            "piper_version": cfg.get("piper_version", ""),
        },
    }
    if e.get("hinweis"):
        beschreibung["hinweis"] = e["hinweis"]
    with open(ziel["stimme"], "w", encoding="utf-8", newline="\n") as f:
        json.dump(beschreibung, f, ensure_ascii=False, indent=2, sort_keys=True)
        f.write("\n")

    print("Stimme %s umgewandelt (%s, %d Hz, %d Sprecher, %d alte Metadaten entfernt)"
          % (name, art, rate, sprecher, entfernt))
    if cluster:
        print("Doppellaute:", " ".join("%s→U+%04X" % (k, ord(v)) for k, v in cluster.items()))
    falsch = []
    soll = e.get("ausgabe", {})
    for art, p in ziel.items():
        ist = [sha256(p), os.path.getsize(p)]
        print("%s  %10d  %s" % (ist[0], ist[1], os.path.basename(p)))
        if art in soll and soll[art] != ist:
            falsch.append(os.path.basename(p))
    # stimmen.json hält unter "ausgabe" SHA-256 und Größe der vier Dateien fest
    # (daraus entsteht der Katalog, packaging/sprache/katalog-erzeugen.py).
    if soll and (falsch or set(soll) != set(ziel)):
        raise SystemExit("Ausgabe weicht von stimmen.json („ausgabe“) ab: %s – "
                         "Umwandlung geändert? Dann „ausgabe“ und „umwandlung“ in stimmen.json "
                         "anheben (katalog-erzeugen.py --ausgabe-eintragen)" % (", ".join(falsch) or "Dateiliste"))


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    main(sys.argv[1:])
