#!/usr/bin/env python3
"""Pflegt die Kiwix-Paketeinträge in catalog/catalog.base.json.

Für jeden Paketeintrag, dessen Datei auf https://download.kiwix.org/zim/...
zeigt, wird in der Verzeichnisliste der Rubrik die neueste Monatsdatei der
selben Reihe (<reihe>_JJJJ-MM[a].zim) gesucht. Prüfsumme kommt aus der von
Kiwix veröffentlichten Datei "<datei>.zim.sha256", die Größe aus Content-Length
(HEAD, Weiterleitungen werden verfolgt). Es wird nichts heruntergeladen.

Aufruf:
  scripts/katalog-pflegen.py --pruefen    nur melden, nichts ändern
  scripts/katalog-pflegen.py --schreiben  Katalog aktualisieren

Exit-Codes: 0 = alles aktuell bzw. erfolgreich geschrieben,
            1 = Fehler (tote Links, Netzfehler, Prüfsumme fehlt, ungültiger Katalog),
            2 = nur bei --pruefen: es gibt neuere Stände.

Nur Python-3-Standardbibliothek. Geschrieben wird erst, wenn ALLE Einträge
erfolgreich ermittelt wurden (atomar per Temp-Datei + Umbenennen). Die Datei
wird textuell geändert, damit Formatierung und Feldreihenfolge erhalten bleiben.
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request

KATALOG = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "catalog", "catalog.base.json")
PRAEFIX = "https://download.kiwix.org/zim/"
NAME_RE = re.compile(r"^(?P<reihe>.+)_(?P<datum>\d{4}-\d{2})(?P<zusatz>[a-z]?)\.zim$")
SHA_RE = re.compile(r"^[0-9a-fA-F]{64}$")
TIMEOUT = 40
VERSUCHE = 3
UA = "funkloch-katalog-pflege/1 (+https://github.com/ichrocke/funkloch)"


class Fehler(Exception):
    pass


def anfrage(url, methode="GET"):
    """Führt eine Anfrage mit Wiederholungen aus; liefert (Kopfzeilen, Inhalt)."""
    letzter = None
    for versuch in range(1, VERSUCHE + 1):
        try:
            req = urllib.request.Request(url, method=methode, headers={"User-Agent": UA})
            with urllib.request.urlopen(req, timeout=TIMEOUT) as r:
                if r.status != 200:
                    raise Fehler(f"HTTP {r.status}")
                inhalt = r.read() if methode == "GET" else b""
                return r.headers, inhalt
        except urllib.error.HTTPError as e:
            letzter = f"HTTP {e.code}"
            if 400 <= e.code < 500 and e.code != 429:
                break  # endgültig, nicht wiederholen
        except (urllib.error.URLError, OSError, Fehler) as e:
            letzter = str(getattr(e, "reason", e))
        if versuch < VERSUCHE:
            time.sleep(2 * versuch)
    raise Fehler(f"{url}: {letzter}")


def groesse(url):
    kopf, _ = anfrage(url, "HEAD")
    wert = kopf.get("Content-Length")
    if wert is None or not wert.isdigit():
        raise Fehler(f"{url}: keine Content-Length")
    return int(wert)


def neueste_datei(verzeichnis_url, reihe):
    """Neueste Datei der Reihe in der Verzeichnisliste: (name, datum+zusatz)."""
    _, roh = anfrage(verzeichnis_url)
    text = roh.decode("utf-8", "replace")
    gefunden = []
    for name in set(re.findall(r'href="([^"/?]+\.zim)"', text)):
        name = urllib.parse.unquote(name)
        m = NAME_RE.match(name)
        if m and m.group("reihe") == reihe:
            gefunden.append(((m.group("datum"), m.group("zusatz")), name))
    if not gefunden:
        raise Fehler(f"{verzeichnis_url}: keine Datei der Reihe '{reihe}' gefunden")
    schluessel, name = max(gefunden)
    return name, schluessel[0] + schluessel[1]


def pruefsumme(url):
    _, roh = anfrage(url + ".sha256")
    teile = roh.decode("utf-8", "replace").split()
    if not teile or not SHA_RE.match(teile[0]):
        raise Fehler(f"{url}.sha256: keine gültige SHA-256")
    if len(teile) > 1 and teile[-1].lstrip("*") != url.rsplit("/", 1)[1]:
        raise Fehler(f"{url}.sha256: Dateiname in der Prüfsummendatei passt nicht")
    return teile[0].lower()


def ermitteln(paket):
    """Prüft einen Eintrag. Liefert dict mit Ergebnis oder None (nicht von Kiwix)."""
    datei = paket["files"][0]
    url = datei["url"]
    if not url.startswith(PRAEFIX) or len(paket["files"]) != 1:
        return None
    verz, name = url.rsplit("/", 1)
    m = NAME_RE.match(name)
    if not m:
        raise Fehler(f"{name}: Dateiname passt nicht zu <reihe>_JJJJ-MM.zim")
    erg = {"id": paket["id"], "alt_version": paket.get("version"), "alt_url": url,
           "tot": None, "neu": False}
    try:
        gr = groesse(url)
        erg["groesse_aktuell"] = gr
        if gr != datei["size"]:
            erg["abweichung"] = f"Größe im Katalog {datei['size']}, auf dem Server {gr}"
    except Fehler as e:
        erg["tot"] = str(e)
    neu_name, neu_ver = neueste_datei(verz + "/", m.group("reihe"))
    erg["neu_version"] = neu_ver
    if neu_name != name:
        neu_url = verz + "/" + neu_name
        erg.update(neu=True, neu_url=neu_url, neu_sha=pruefsumme(neu_url), neu_size=groesse(neu_url))
    return erg


def block_grenzen(text, pid):
    """Textbereich des Pakets mit der ID pid (bis zum nächsten Paket)."""
    start = text.index(f'"id": "{pid}"')
    ende = len(text)
    for m in re.finditer(r'"id":\s*"', text[start + 1:]):
        pos = start + 1 + m.start()
        # Paket-IDs stehen direkt vor '"module"'
        if re.match(r'"id":\s*"[^"]+",\s*"module"', text[pos:pos + 200]):
            ende = pos
            break
    return start, ende


def ersetzen(text, pid, erg, alt_sha, alt_size):
    start, ende = block_grenzen(text, pid)
    b = text[start:ende]

    def einmal(muster, neu):
        nonlocal b
        b2, n = re.subn(muster, lambda _m: neu, b, count=1)
        if n != 1:
            raise Fehler(f"{pid}: Textstelle zum Ersetzen nicht gefunden ({muster})")
        b = b2

    einmal(r'"version":\s*"[^"]*"', f'"version": "{erg["neu_version"]}"')
    einmal(re.escape(erg["alt_url"]), erg["neu_url"])
    einmal(re.escape(alt_sha), erg["neu_sha"])
    b2, n = re.subn(r'("size":\s*)' + str(alt_size) + r"\b",
                    lambda m: m.group(1) + str(erg["neu_size"]), b, count=1)
    if n != 1:
        raise Fehler(f"{pid}: Größe nicht gefunden")
    b = b2
    return text[:start] + b + text[ende:]


def katalog_pruefen(daten):
    """Einfache Strukturprüfung (ersetzt kein Schema, ergänzt die Rust-Prüfung)."""
    ids = set()
    for p in daten["packs"]:
        if p["id"] in ids:
            raise Fehler(f"doppelte Paket-ID {p['id']}")
        ids.add(p["id"])
        for f in p["files"]:
            if not SHA_RE.match(f["sha256"]) or not isinstance(f["size"], int) or f["size"] <= 0:
                raise Fehler(f"{p['id']}: ungültige Prüfsumme oder Größe")


def rust_pruefung(pfad):
    """Prüft den Katalog mit funkloch-pack (nutzt dieselbe Katalog-Validierung wie das Release)."""
    cargo = shutil.which("cargo")
    if not cargo:
        print("Hinweis: cargo nicht gefunden, Prüfung mit funkloch-pack übersprungen.")
        return
    wurzel = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    with tempfile.TemporaryDirectory() as tmp:
        leer = os.path.join(tmp, "catalog.json")
        with open(leer, "w", encoding="utf-8") as f:
            f.write('{"schema":1,"name":"Pruefung","modules":[],"packs":[]}')
        r = subprocess.run(
            [cargo, "run", "-q", "-p", "funkloch-pack", "--", "packs", "--template", pfad,
             "--catalog", leer, "--out", os.path.join(tmp, "out.json")],
            cwd=wurzel, capture_output=True, text=True)
        if r.returncode != 0:
            raise Fehler("Katalogprüfung mit funkloch-pack fehlgeschlagen:\n" + (r.stderr or r.stdout))
    print("Katalogprüfung mit funkloch-pack: in Ordnung.")


def main():
    ap = argparse.ArgumentParser(description="Pflegt die Kiwix-Einträge in catalog/catalog.base.json.")
    g = ap.add_mutually_exclusive_group(required=True)
    g.add_argument("--pruefen", action="store_true", help="nur melden, nichts ändern")
    g.add_argument("--schreiben", action="store_true", help="Katalog aktualisieren")
    ap.add_argument("--katalog", default=KATALOG, help="Pfad zur catalog.base.json")
    ap.add_argument("--ohne-cargo", action="store_true", help="Prüfung mit funkloch-pack überspringen")
    a = ap.parse_args()
    pfad = os.path.abspath(a.katalog)

    with open(pfad, encoding="utf-8") as f:
        text = f.read()
    daten = json.loads(text)
    katalog_pruefen(daten)

    fehler, ergebnisse = [], []
    for p in daten["packs"]:
        try:
            erg = ermitteln(p)
        except Fehler as e:
            fehler.append(f"{p['id']}: {e}")
            print(f"[FEHLER]  {p['id']}: {e}")
            continue
        if erg is None:
            print(f"[ÜBERSPRUNGEN] {p['id']}: nicht von download.kiwix.org")
            continue
        ergebnisse.append((p, erg))
        if erg["tot"]:
            fehler.append(f"{p['id']}: Link nicht erreichbar ({erg['tot']})")
            print(f"[TOT]     {p['id']}: aktueller Link nicht erreichbar ({erg['tot']})")
        if erg["neu"]:
            print(f"[VERALTET] {p['id']}: {erg['alt_version']} -> {erg['neu_version']} "
                  f"({erg['neu_size']} Bytes)")
        elif not erg["tot"]:
            print(f"[AKTUELL] {p['id']}: {erg['alt_version']}")
        if erg.get("abweichung"):
            print(f"[ACHTUNG] {p['id']}: {erg['abweichung']}")
            fehler.append(f"{p['id']}: {erg['abweichung']}")

    veraltet = [(p, e) for p, e in ergebnisse if e["neu"]]
    if fehler:
        print("\nProbleme:\n  " + "\n  ".join(fehler))
        if a.schreiben:
            print("Es wurde nichts geschrieben.")
        return 1

    if a.pruefen:
        if veraltet:
            print(f"\n{len(veraltet)} Eintrag/Einträge veraltet. Aktualisieren mit --schreiben.")
            return 2
        print("\nAlles aktuell.")
        return 0

    if not veraltet:
        print("\nNichts zu tun, alles aktuell.")
        return 0
    neu_text = text
    for p, e in veraltet:
        neu_text = ersetzen(neu_text, p["id"], e, p["files"][0]["sha256"], p["files"][0]["size"])
    # Gegenprobe: genau die erwarteten Felder haben sich geändert
    erwartet = json.loads(text)
    for p in erwartet["packs"]:
        for q, e in veraltet:
            if q["id"] == p["id"]:
                p["version"] = e["neu_version"]
                p["files"][0].update(url=e["neu_url"], sha256=e["neu_sha"], size=e["neu_size"])
    if json.loads(neu_text) != erwartet:
        raise Fehler("interner Fehler: Ergebnis weicht von der Erwartung ab, nichts geschrieben")
    katalog_pruefen(json.loads(neu_text))

    verz = os.path.dirname(pfad)
    fd, tmp = tempfile.mkstemp(prefix=".catalog-", suffix=".tmp", dir=verz)
    try:
        with os.fdopen(fd, "w", encoding="utf-8", newline="") as f:
            f.write(neu_text)
        if not a.ohne_cargo:
            rust_pruefung(tmp)
        os.replace(tmp, pfad)
    except BaseException:
        if os.path.exists(tmp):
            os.unlink(tmp)
        raise
    print(f"\n{len(veraltet)} Eintrag/Einträge aktualisiert: {pfad}")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Fehler as e:
        print(f"Fehler: {e}", file=sys.stderr)
        sys.exit(1)
    except KeyboardInterrupt:
        sys.exit(130)
