#!/usr/bin/env python3
"""Selbsttest für bergamot-worker (Funkloch Übersetzer).

    python3 -I packaging/uebersetzer/worker-pruefen.py <bergamot-worker> <modellordner>

Braucht mindestens das Paar de-en im Modellordner. Liegen auch en-de und en-fr
dort, werden zusätzlich en→de und de→fr (über Englisch) geprüft.
Gibt die Übersetzungen wörtlich aus; Rückgabewert 0 = alles bestanden.
"""
import json
import os
import subprocess
import sys
import time

programm, modelle = sys.argv[1], sys.argv[2]
# Windows-Konsole ist sonst cp1252 (Emoji in der Ausgabe → Absturz)
sys.stdout.reconfigure(encoding="utf-8", errors="replace")
fehler = []


def lauf(zeilen, *args, eingabe_roh=None):
    """Startet den Worker, schickt Zeilen, liefert (Antworten, Rückgabewert, stderr, Sekunden)."""
    daten = eingabe_roh if eingabe_roh is not None else "".join(z + "\n" for z in zeilen).encode("utf-8")
    t = time.time()
    p = subprocess.run(
        [programm, "--modelle", modelle, "--threads", "2", "--max-zeichen", "2000", *args],
        input=daten, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=300,
    )
    antworten = [json.loads(z) for z in p.stdout.decode("utf-8").splitlines() if z.strip()]
    return antworten, p.returncode, p.stderr.decode("utf-8", "replace"), time.time() - t


def pruefe(name, bedingung, info=""):
    print(("ok    " if bedingung else "FEHLER") + " " + name + ("" if bedingung else "  " + str(info)))
    if not bedingung:
        fehler.append(name)


def anfrage(id_, von, nach, text, **mehr):
    d = {"id": id_, "von": von, "nach": nach, "text": text}
    d.update(mehr)
    return json.dumps(d, ensure_ascii=False)


satz = "Der Zug fällt heute wegen des Sturms aus."
absatz = "Die Feuerwehr bittet alle Anwohner, Fenster und Türen geschlossen zu halten. " * 25  # ~1900 Zeichen
lang = "Das ist ein Satz. " * 200  # 3600 Zeichen > --max-zeichen 2000
zeilen = [
    anfrage(1, "de", "en", satz),
    anfrage("zwei", "de", "en", "Für drei Tage braucht jede Person mindestens 6 Liter Wasser."),
    anfrage(3, "de", "es", "Hallo"),                        # Modell fehlt
    "{kein json",                                          # ungültiges JSON
    "",                                                    # Leerzeile: keine Antwort
    anfrage(5, "de", "en", ""),                            # leerer Text
    anfrage(6, "de", "en", lang),                          # zu lang
    anfrage(7, "../..", "en", "x"),                        # ungültiger Sprachcode
    anfrage(8, "de", "en", "<p>Guten <b>Morgen</b>!</p>", html=True),
    anfrage(10, "de", "en", absatz),                       # langer Text knapp unter der Grenze
    json.dumps({"id": 9, "von": "de", "nach": "en", "text": "Grüße 😀 aus Köln"}),
]
antworten, rc, err, sek = lauf(zeilen)
nach_id = {json.dumps(a.get("id")): a for a in antworten}
print("Antworten:")
for a in antworten:
    zeile = json.dumps(a, ensure_ascii=False)
    print("  " + (zeile[:160] + " …" if len(zeile) > 160 else zeile))
pruefe("Rückgabewert 0 bei EOF", rc == 0, (rc, err[-2000:]))
pruefe("10 Antworten (Leerzeile ohne Antwort)", len(antworten) == 10, len(antworten))
a1 = nach_id.get("1", {})
pruefe("de→en übersetzt", "storm" in a1.get("text", "").lower(), a1)
a2 = nach_id.get('"zwei"', {})
pruefe("id als Text zurück, Zahl erhalten", "6" in a2.get("text", "") and "water" in a2.get("text", "").lower(), a2)
pruefe("fehlendes Modell → Fehler", "Modell fehlt" in nach_id.get("3", {}).get("fehler", ""), nach_id.get("3"))
pruefe("ungültiges JSON → Fehler mit id null", any(a.get("id") is None and "JSON" in a.get("fehler", "") for a in antworten))
pruefe("leerer Text → leere Antwort", nach_id.get("5") == {"id": 5, "text": ""}, nach_id.get("5"))
pruefe("zu langer Text → Fehler", "zu lang" in nach_id.get("6", {}).get("fehler", ""), nach_id.get("6"))
pruefe("ungültiger Sprachcode → Fehler", "fehler" in nach_id.get("7", {}), nach_id.get("7"))
a8 = nach_id.get("8", {}).get("text", "")
pruefe("HTML bleibt HTML", a8.startswith("<p>") and "<b>" in a8 and a8.endswith("</p>"), a8)
pruefe("Emoji/Umlaute überstehen", "\U0001F600" in nach_id.get("9", {}).get("text", ""), nach_id.get("9"))
a10 = nach_id.get("10", {}).get("text", "")
pruefe("langer Text (~1900 Zeichen) vollständig", a10.lower().count("fire") >= 20, a10[:200])
print(f"Zeit (Start, Laden, 7 Übersetzungen): {sek:.2f} s")

# Ungültiges UTF-8 und eine ganz ohne Zeilenende endende Eingabe
roh = b'{"id":1,"von":"de","nach":"en","text":"\xff\xfe"}\n{"id":2,"von":"de","nach":"en","text":"Ja"}'
antworten, rc, err, _ = lauf(None, eingabe_roh=roh)
pruefe("ungültiges UTF-8 → Fehler", len(antworten) == 2 and "UTF-8" in antworten[0].get("fehler", ""), antworten)
pruefe("letzte Zeile ohne \\n wird bearbeitet", len(antworten) == 2 and "text" in antworten[1], antworten)

# Leere Eingabe: sofort EOF
antworten, rc, err, _ = lauf([], eingabe_roh=b"")
pruefe("leere Eingabe → Ende ohne Ausgabe", rc == 0 and antworten == [], (rc, antworten, err[-500:]))

# Fehlender Modellordner → Nutzungsfehler (Rückgabe 2)
p = subprocess.run([programm, "--modelle", os.path.join(modelle, "gibt-es-nicht")],
                   input=b"", stdout=subprocess.PIPE, stderr=subprocess.PIPE)
pruefe("fehlender Modellordner → Rückgabe 2", p.returncode == 2, p.returncode)

voll = all(os.path.isdir(os.path.join(modelle, d)) for d in ("en-de", "en-fr"))
if voll:
    zeilen = [
        anfrage(1, "en", "de", "Keep calm: the water supply will be restored by Monday at 8 a.m."),
        anfrage(2, "de", "fr", "Für drei Tage braucht jede Person mindestens 6 Liter Wasser."),
        anfrage(3, "fr", "de", "Bonjour, où est la gare ?"),
    ]
    antworten, rc, err, sek = lauf(zeilen, "--max-modelle", "2")
    for a in antworten:
        print("  " + json.dumps(a, ensure_ascii=False))
    nach_id = {a.get("id"): a for a in antworten}
    pruefe("en→de übersetzt", "Wasser" in nach_id.get(1, {}).get("text", ""), nach_id.get(1))
    pruefe("de→fr über en", "eau" in nach_id.get(2, {}).get("text", ""), nach_id.get(2))
    t3 = nach_id.get(3, {})
    pruefe("fr→de über en (Modelle verdrängt und neu geladen)", "text" in t3 or "Modell fehlt" in t3.get("fehler", ""), t3)
    print(f"Zeit (Pivot-Lauf): {sek:.2f} s")
else:
    print("(en-de/en-fr nicht vorhanden – Pivot-Prüfung übersprungen)")

if fehler:
    print(f"{len(fehler)} Prüfung(en) fehlgeschlagen: {', '.join(fehler)}")
    sys.exit(1)
print("Alle Prüfungen bestanden.")
