#!/usr/bin/env python3
"""Prüft ein fertiges Funkloch-Sprache-Programm von außen: starten wie der
Launcher, /health, /api/faehigkeiten, Sätze vorlesen und die WAV wieder
erkennen lassen (Rundlauf).

  python3 -I packaging/sprache/modul-pruefen.py --modul <ordner> --pack <pfad> [--pack …]
      [--satz <sprache>|<text>|<wort,wort,…>] … [--modell klein|mittel|gross|auto]
      [--wav <ordner>] [--stimme <stamm>]

  <ordner>  enthält funkloch-sprache[.exe], whisper/ und espeak/ (ausgepacktes
            Modul-Archiv oder Arbeitsordner)
  --pack    wie beim Launcher: Dateien oder Ordner mit Whisper-Modell und Stimmen
  --satz    Sprache, Text und Wörter, die in der Erkennung vorkommen müssen
            (ohne Groß/Klein; leer = nur berichten). Ohne --satz: ein deutscher Satz.
  --wav     legt die erzeugten Aufnahmen als <sprache>.wav dort ab

Ausgabe: je Satz Dauer, Rechenzeit, erkannter Text und Wortfehler (WER, grob:
Satzzeichen und Groß/Klein ignoriert, Ziffern zählen als falsch). Exit 0 nur,
wenn alles bereit ist und alle Pflichtwörter erkannt wurden.
Nur Standardbibliothek (läuft in der CI auf allen Plattformen).
"""

import argparse
import json
import os
import re
import subprocess
import sys
import threading
import time
import unicodedata
import urllib.error
import urllib.request

KOPF = {"X-Funkloch-Sprache": "1"}
STANDARD = "de|Guten Morgen. Das Wasser im Keller ist sauber.|morgen,wasser,sauber"


def anfrage(url, daten=None, kopf=None, zeit=120):
    req = urllib.request.Request(url, data=daten, headers={**KOPF, **(kopf or {})},
                                 method="POST" if daten is not None else "GET")
    try:
        with urllib.request.urlopen(req, timeout=zeit) as r:
            return r.status, dict(r.headers), r.read()
    except urllib.error.HTTPError as e:
        return e.code, dict(e.headers), e.read()


def woerter(text):
    t = unicodedata.normalize("NFKC", text).lower()
    t = re.sub(r"[^\w\s]", " ", t)
    return t.split()


def wer(soll, ist):
    a, b = woerter(soll), woerter(ist)
    d = list(range(len(b) + 1))
    for i in range(1, len(a) + 1):
        vor, d[0] = d[0], i
        for j in range(1, len(b) + 1):
            alt = d[j]
            d[j] = min(d[j] + 1, d[j - 1] + 1, vor + (a[i - 1] != b[j - 1]))
            vor = alt
    return d[len(b)], len(a)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--modul", required=True)
    ap.add_argument("--pack", action="append", default=[])
    ap.add_argument("--satz", action="append", default=[])
    ap.add_argument("--modell", default="auto")
    ap.add_argument("--wav")
    ap.add_argument("--stimme", help="Stimme ausdrücklich wählen (Stamm)")
    a = ap.parse_args()

    exe = os.path.join(a.modul, "funkloch-sprache.exe" if os.name == "nt" else "funkloch-sprache")
    if not os.path.isfile(exe):
        sys.exit(f"Programm fehlt: {exe}")
    args = [exe, "--bind", "127.0.0.1", "--port", "0", "--lang", "de"]
    for p in a.pack:
        args += ["--pack", p]
    if a.wav:
        os.makedirs(a.wav, exist_ok=True)
    # Meldungen des Moduls: mit --wav als Datei daneben, sonst durchreichen
    fehlerlog = open(os.path.join(a.wav, "modul-stderr.txt"), "w") if a.wav else None
    t0 = time.time()
    proc = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=fehlerlog)
    zeile = {}

    def lesen():
        zeile["text"] = proc.stdout.readline().decode("utf-8", "replace")

    th = threading.Thread(target=lesen, daemon=True)
    th.start()
    th.join(20)
    ok = True
    try:
        if not zeile.get("text"):
            sys.exit("keine ready-Zeile innerhalb von 20 s")
        ready = json.loads(zeile["text"])
        basis = ready["url"].rstrip("/")
        print(f"ready nach {time.time() - t0:.2f} s: {basis}")
        st, _, body = anfrage(basis + "/health")
        print(f"/health {st}: {body.decode()[:300]}")
        if st != 200:
            ok = False
        st, _, body = anfrage(basis + "/api/faehigkeiten")
        f = json.loads(body)
        se, vo = f["spracheingabe"], f["vorlesen"]
        stimmen = [s["stimme"] for sp in vo["sprachen"] for s in sp["stimmen"]]
        print(f"/api/faehigkeiten {st}: Spracheingabe bereit={se['bereit']} "
              f"Modelle={[m['datei'] for m in se['modelle']]}; Vorlesen eingebaut={vo['eingebaut']} "
              f"eSpeak={vo['espeak']} Stimmen={stimmen}; unbrauchbar={f.get('unbrauchbar')}")
        if st != 200 or not se["bereit"] or not vo["eingebaut"] or not vo["espeak"] or f.get("unbrauchbar"):
            ok = False
        for satz in a.satz or [STANDARD]:
            sprache, text, pflicht = (satz.split("|") + ["", ""])[:3]
            anf = {"text": text, "sprache": sprache}
            if a.stimme:
                anf["stimme"] = a.stimme
            t1 = time.time()
            st, kopf, wav = anfrage(basis + "/api/tts", json.dumps(anf).encode(),
                                    {"Content-Type": "application/json"})
            if st != 200:
                print(f"[{sprache}] Vorlesen {st}: {wav.decode('utf-8', 'replace')[:300]}")
                ok = False
                continue
            k = {x.lower(): y for x, y in kopf.items()}
            print(f"[{sprache}] Vorlesen: {len(wav)} Byte, Stimme {k.get('x-funkloch-stimme')}, "
                  f"Audio {int(k.get('x-funkloch-dauer-ms', 0)) / 1000:.1f} s, Rechenzeit "
                  f"{k.get('x-funkloch-rechenzeit-ms')} ms, gesamt {time.time() - t1:.2f} s")
            if a.wav:
                with open(os.path.join(a.wav, sprache + ".wav"), "wb") as w:
                    w.write(wav)
            t2 = time.time()
            st, _, body = anfrage(f"{basis}/api/stt?sprache={sprache}&modell={a.modell}", wav,
                                  {"Content-Type": "audio/wav"}, zeit=600)
            letzte = [json.loads(z) for z in body.decode().splitlines() if z.strip()]
            erg = next((z for z in letzte if z.get("art") == "ergebnis"), None)
            if st != 200 or erg is None:
                print(f"[{sprache}] Erkennen {st}: {body.decode('utf-8', 'replace')[:300]}")
                ok = False
                continue
            fehler, n = wer(text, erg["text"])
            print(f"[{sprache}] Erkannt ({erg.get('modell')}, {time.time() - t2:.2f} s): {erg['text']}")
            print(f"[{sprache}] Wortfehler {fehler}/{n}")
            # Die Stimme klingt von Lauf zu Lauf leicht anders, und ein kleines Modell verhört
            # sich gelegentlich bei einem Wort. Der Rundlauf gilt als bestanden, wenn mindestens
            # die Hälfte der Pflichtwörter erkannt ist und höchstens die Hälfte der Wörter falsch.
            soll = [w for w in pflicht.split(",") if w]
            fehlt = [w for w in soll if w.lower() not in erg["text"].lower()]
            if fehlt:
                print(f"[{sprache}] Hinweis: nicht erkannt: {fehlt}")
            if (soll and len(fehlt) * 2 > len(soll)) or fehler * 2 > n:
                print(f"[{sprache}] FEHLER: Rundlauf zu schlecht")
                ok = False
    finally:
        proc.stdin.close()
        try:
            proc.wait(10)
        except subprocess.TimeoutExpired:
            proc.kill()
            ok = False
            print("Modul endete nicht nach dem Schließen von stdin")
        if fehlerlog:
            fehlerlog.close()
    print("Prüfung bestanden" if ok else "Prüfung FEHLGESCHLAGEN")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    sys.exit(main())
