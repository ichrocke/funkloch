"""Hilfsmittel für den Selbsttest (nur Python-Standardbibliothek).

  python -I stimme.py umwandeln <stimme.onnx> <stimme.onnx.json> <ausgabeordner>
  python -I stimme.py phoneme <espeak-ng> <espeak-ordner> <stimme> <cluster.json> <text> <ausgabe>

"umwandeln" ist eine Minimalfassung der Stimmen-Umwandlung aus Arbeitspaket 2
(docs/sprache.md, Abschnitt 3): tokens.txt mit Codepunkten aus dem privaten
Bereich für Mehrzeichen-Symbole (Piper-1.5-Vokal-Cluster), cluster.json und
model.onnx mit den Metadaten, die sherpa-onnx für Piper/VITS erwartet. Die
Metadaten werden als Feld 14 (metadata_props) an die Protobuf-Datei angehängt –
das ist gültiges Protobuf und braucht kein onnx-Paket. Voraussetzung: das
Modell hat noch keine Metadaten (wird geprüft).

"phoneme" ruft eSpeak NG als eigenes Programm auf (Text -> IPA) und schreibt
eine Zeile Phoneme (NFD, Cluster ersetzt) für das Rust-Testprogramm.
"""
import json
import os
import subprocess
import sys
import unicodedata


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


def hat_metadaten(d):
    i = 0
    while i < len(d):
        k, i = lies_varint(d, i)
        feld, typ = k >> 3, k & 7
        if feld == 14:
            return True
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
            raise SystemExit("unerwarteter Protobuf-Typ %d" % typ)
    return False


def eintrag(schluessel, wert):
    def zk(feld, s):
        b = s.encode("utf-8")
        return varint((feld << 3) | 2) + varint(len(b)) + b
    inhalt = zk(1, schluessel) + zk(2, wert)
    return varint((14 << 3) | 2) + varint(len(inhalt)) + inhalt


def umwandeln(onnx, cfg_pfad, aus):
    os.makedirs(aus, exist_ok=True)
    with open(cfg_pfad, encoding="utf-8") as f:
        cfg = json.load(f)
    pua = 0xE000
    cluster = {}
    zeilen = []
    for sym, ids in cfg["phoneme_id_map"].items():
        if sym == "\n":
            continue
        i = ids[0] if isinstance(ids, list) else ids
        if len(sym) > 1:
            cluster[sym] = chr(pua)
            sym = chr(pua)
            pua += 1
        zeilen.append("%s %d" % (sym, i))
    with open(os.path.join(aus, "tokens.txt"), "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(zeilen) + "\n")
    with open(os.path.join(aus, "cluster.json"), "w", encoding="utf-8") as f:
        json.dump({"cluster": cluster, "voice": cfg.get("espeak", {}).get("voice")}, f,
                  ensure_ascii=False)
    with open(onnx, "rb") as f:
        d = f.read()
    if hat_metadaten(d):
        raise SystemExit("Modell hat schon Metadaten – volle Umwandlung (Paket 2) nötig")
    meta = {
        "model_type": "vits", "comment": "piper",
        "language": cfg.get("language", {}).get("name_english", ""),
        "voice": cfg.get("espeak", {}).get("voice", ""),
        "version": 1, "has_espeak": 1, "has_g2pw": 0,
        "n_speakers": cfg["num_speakers"], "sample_rate": cfg["audio"]["sample_rate"],
    }
    with open(os.path.join(aus, "model.onnx"), "wb") as f:
        f.write(d)
        for k, v in meta.items():
            f.write(eintrag(k, str(v)))
    print("umgewandelt:", aus, "Cluster:", " ".join(cluster))


def phoneme(espeak, ordner, stimme, cluster_pfad, text, aus):
    with open(cluster_pfad, encoding="utf-8") as f:
        cluster = json.load(f)["cluster"]
    r = subprocess.run([espeak, "--path=" + ordner, "-q", "--ipa", "-v", stimme],
                       input=text.encode("utf-8"), capture_output=True, check=True)
    p = " ".join(r.stdout.decode("utf-8").split())
    # Satzzeichen am Ende bleibt als Token erhalten (wie bei Piper)
    if text.strip()[-1:] in (".", "!", "?"):
        p += text.strip()[-1]
    s = unicodedata.normalize("NFD", p)
    for k in sorted(cluster, key=len, reverse=True):
        s = s.replace(k, cluster[k])
    with open(aus, "w", encoding="utf-8", newline="\n") as f:
        f.write(s + "\n")
    print("eSpeak IPA:", p)


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    if len(sys.argv) == 5 and sys.argv[1] == "umwandeln":
        umwandeln(*sys.argv[2:5])
    elif len(sys.argv) == 8 and sys.argv[1] == "phoneme":
        phoneme(*sys.argv[2:8])
    else:
        raise SystemExit(__doc__)
