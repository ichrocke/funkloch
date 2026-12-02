# Abnahme des veröffentlichten Releases

Ein automatischer Test gegen das **echte** Release prüft, dass sich die veröffentlichten Module über den
normalen Weg installieren und starten lassen. Er benutzt nur die öffentlichen Funktionen von
`funkloch-core` (Katalog, Installer, Start, Freigabe), also genau das, was der Launcher tut.

```sh
cargo run --release -p funkloch-core --example abnahme -- [--katalog <url>] [--daten <ordner>] [--limit-minuten <n>] [--mit-ki-modell]
scripts/abnahme.sh   # wie oben, danach (macOS) codesign/xattr und module.toml der installierten Module
```

- Muss ein **Release-Build** sein: Der Entwicklungsschlüssel ist dort nicht vertraut, der offizielle Katalog
  wird nur mit dem eingebauten Release-Schlüssel geprüft (der erste Schritt bricht bei einem Debug-Build ab).
- `funkloch-brett` und `funkloch-vorsorge` (seit Dezember 2026 in der Abnahme) sind im veröffentlichten Katalog noch nicht
  enthalten; fehlen sie dort, melden die Schritte „noch nicht im Katalog (übersprungen)“ und gelten als ok. Sobald
  sie im Katalog stehen, werden sie installiert und geprüft: Brett – Startseite 200, Aushang über `/aushang` (Token, Origin)
  angelegt und auf der Startseite wiedergefunden, `/ablage` 200; Vorsorge – Startseite 200, Checkliste aus der Vorlage
  „auto“ über `/checklisten/neu` angelegt und unter der `Location` abgerufen; die Freigabe-Probe nimmt `/brett/` und
  `/vorsorge/` dazu. Diese Proben sind gegen den echten Katalog noch nicht gelaufen (Stand: Lauf gegen den
  Katalog ohne die beiden Module, 35 von 35 Schritten ok); der Ablauf der Proben wurde von Hand mit curl durch die Freigabe geprüft.
- `funkloch-uebersetzer` (seit Dezember 2026 in der Abnahme) ebenso: fehlt es im Katalog, werden Installation, das
  Paket `uebersetzer-de` und der Start übersprungen. Sonst: Modul und Grundpaket „Deutsch ⇄ Englisch“ (48 MB)
  installieren, starten (`--daten`, alle Paketdateien als `--pack`), `/health`, Startseite, `/api/sprachen` mit
  Paar de→en und ohne unbrauchbare Dateien, `POST /api/uebersetzen` „Der Zug fällt heute wegen des Sturms aus.“
  → Antwort muss „storm“ enthalten; die Freigabe-Probe nimmt `/uebersetzer/` dazu. Gegen einen echten Katalog
  noch nicht gelaufen (es gibt noch keinen mit dem Modul).
- `funkloch-sprache` (seit Dezember 2026 in der Abnahme) ebenso: fehlt es im Katalog, werden Installation, die
  Pakete und der Start übersprungen. Sonst: Modul, `sprache-erkennung-klein` (Whisper base, 60 MB) und
  `stimme-de-kerstin` (~63 MB) installieren, starten (alle Paketdateien als `--pack`, `--base-path /sprache`),
  `/health` (`modelle` und `stimmen` je ≥ 1), `/api/faehigkeiten` (Spracheingabe bereit, Vorlesen eingebaut und mit
  eSpeak, nichts Unbrauchbares), `POST /api/tts` mit „Guten Morgen. Das Wasser im Keller ist sauber.“ (WAV, über
  10 000 Byte) und dieselbe WAV an `POST /api/stt` (NDJSON; der erkannte Text muss „morgen“ und „wasser“ enthalten;
  Zeitlimit 180 s, weil die Erkennung erst den `whisper-server` startet). Die Freigabe-Probe nimmt `/sprache/`
  dazu, beim Aufräumen darf kein `whisper-server` übrig sein. Gegen einen echten Katalog noch nicht gelaufen (es
  gibt noch keinen mit dem Modul).
- Frischer Datenordner je Lauf (ein nicht leerer wird abgelehnt), Gesamtzeitlimit 40 Minuten, Zeitlimits für
  Netz (15/30 s), `ready`-Zeile (20 s) und jede HTTP-Anfrage (60 s). Downloads zeigen eine Fortschrittszeile.
- Ablauf: Katalog laden und Signatur prüfen → je Modul installieren (`funkloch-wiki`, `-karte`, `-notizen`,
  `-brett`, `-vorsorge`, `-uebersetzer`, `-sprache`, `-ki`, `-freigabe`) → Pakete `wikipedia-de-probe`, `karte-bielefeld`, `karte-welt`,
  `uebersetzer-de`, `sprache-erkennung-klein`, `stimme-de-kerstin` → Module starten wie der
  Launcher (`--bind 127.0.0.1 --port 0 --pack … --lang de`, `--daten` bei `data_dir`, `--base-path /<pfad>`
  bei `[freigabe]`, `--wiki-url` für die KI, stdin-Pipe offen) → `ready`-Zeile, `/health` (Version = Katalog),
  inhaltliche Probe → Freigabe mit den laufenden Modulen als Diensten, Abruf über Loopback → alles beenden
  (stdin schließen), keine Prozesse übrig (auch kein `llama-server` und `whisper-server`).
- Exit-Code 0 = alles ok, 1 = mindestens ein Fehler. Heruntergeladen werden rund 225 MB.
- **KI und Sprachmodell:** Die KI braucht ein Modell und ist ohne bewusst nicht startbar (Entscheidung des
  Maintainers). Gibt es im Katalog kein Paket für `funkloch-ki`, ist „Start gesperrt“ das erwartete Ergebnis
  (ok, mit Hinweis „KI: installiert, ohne Sprachmodell nicht startbar – im Katalog fehlt ein Modell“); ein
  zusätzlicher Diagnose-Start ohne Sperre prüft das Modul trotzdem. Steht ein KI-Modell im Katalog, wird das
  kleinste nur gemeldet, nicht geladen. Mit `--mit-ki-modell` wird es installiert, die KI regulär gestartet,
  das Modell geladen und eine kurze Frage gestellt (dieser Pfad ist noch nie gelaufen, da es kein Modell gibt).

## Lauf vom 2026-12-01 (macOS arm64, Release-Build)

**Katalogstand:** `https://github.com/ichrocke/funkloch/releases/latest/download/catalog.json` (Release
`v0.2.1`), Katalog „Funkloch“, erzeugt `2026-12-01T01:00:48Z`, Signatur mit dem eingebauten Release-Schlüssel
gültig, 28 Pakete (21 Karte, 7 Wiki, **0 KI**). Launcher 0.2.1.

**Ergebnis: 31 von 31 Schritten ok, Exit-Code 0** (Lauf 4, nach Anpassung an die KI-Entscheidung; die ersten drei Läufe hatten bei strengerer Prüfung genau einen Fehler, siehe „Befund 1“). Gesamtdauer 11 bis 15 s (je nach
Download-Geschwindigkeit), heruntergeladen 224,2 MB (Module 19,8 MB, Pakete 204,2 MB). Drei Läufe
(`scripts/abnahme.sh`/Beispiel) mit frischem Ordner brachten dasselbe Ergebnis.

| Schritt | Ergebnis | Dauer |
|---|---|---|
| Release-Build, nur Release-Schlüssel vertraut | ok | 0,0 s |
| Katalog laden, Signatur prüfen | ok | 0,2 bis 1,1 s |
| Modul `funkloch-wiki` 0.2.0 (macos-universal, 1,0 MB) | ok | 0,1 bis 0,4 s |
| Modul `funkloch-karte` 0.2.0 (macos-universal, 3,4 MB) | ok | 0,2 bis 0,5 s |
| Modul `funkloch-notizen` 0.1.0 (macos-universal, 0,9 MB) | ok | 0,1 bis 0,4 s |
| Modul `funkloch-ki` 0.1.1 (**macos-aarch64**, 13,6 MB) | ok | 0,6 bis 1,1 s |
| Modul `funkloch-freigabe` 0.1.1 (macos-universal, 0,9 MB) | ok | 0,1 bis 0,4 s |
| Paket `wikipedia-de-probe` 2026-10 (136,4 MB) | ok | 4,6 s |
| Paket `karte-bielefeld` 2026-11 (22,7 MB) | ok | 0,9 bis 1,0 s |
| Paket `karte-welt` 2026-11 (45,1 MB) | ok | 1,4 s |
| Wiki: Start, `/health` = 0.2.0, Suche „Berlin“ (20 Treffer), erster Artikel 200 (mit und ohne Präfix `/wiki`) | ok | 0,1 s |
| Karte: Start (2 Pakete), `/health` = 0.2.0, Ortsverzeichnis nach ca. 2 s, „Bielefeld“ gefunden, Range auf beide `.pmtiles` = 206 mit PMTiles-Kopf | ok | 2,0 s |
| Notizen: Start (`--daten`, `--base-path /notizen`), `/health` = 0.1.0, Startseite 200, Notiz über `/neu` mit Token und Origin angelegt (303 → 200), Datei im Datenordner | ok | 0,0 s |
| KI: Start nach den Regeln des Launchers: gesperrt, weil kein Sprachmodell im Katalog (**erwartet**; Hinweis: „KI: installiert, ohne Sprachmodell nicht startbar – im Katalog fehlt ein Modell“) | ok | 0,0 s |
| KI: Start ohne Paket-Sperre (Diagnose), `/health` = 0.1.1, Startseite 200, `/api/status`: Zustand „aus“, `wiki: true`, 0 Modelle | ok | 0,1 s |
| Freigabe: Start mit 3 Diensten (Wiki, Karte, Notizen; Zugangscode über Umgebung), `/health` = 0.1.1, Loopback `/`, `/wiki/`, `/karte/`, `/notizen/` = 200, Suche und Artikel durch den Proxy mit Präfix `/wiki/…` | ok | 0,1 s |
| Alle Module beenden (stdin schließen) | ok, je ca. 0,03 s, keines musste hart beendet werden | 0,1 s |
| Keine Prozesse übrig (kein Modul, kein `llama-server`) | ok | 0,1 s |

Katalogversionen: Wiki 0.2.0, Karte 0.2.0, Notizen 0.1.0, KI 0.1.1, Freigabe 0.1.1, Launcher 0.2.1. Alle
`/health`-Versionen stimmen mit dem Katalog überein. Das Wiki 0.2.0 des Releases trägt `[freigabe]` in
`module.toml` und nimmt Pfade mit **und** ohne Präfix an (geprüft); die eingebaute Vorgabe „Wiki ab 0.2.1“ greift
hier nicht, weil `[freigabe]` Vorrang hat.

### Befund 1 (geklärt): KI ohne Modell nicht startbar

`module.toml` von `funkloch-ki` 0.1.1 hat kein `needs_packs = false`, daher sperrt `launch::can_start` den Start
ohne `.gguf`-Paket (Launcher: `app.rs`, `has_packs`). Der Katalog enthält kein KI-Paket, die KI ist also
installierbar, aber nicht startbar. **Das ist gewollt** (Entscheidung des Maintainers; der Launcher weist darauf
hin, zuerst ein Inhaltspaket zu laden). Der Test wertet es deshalb als erwartet, solange kein KI-Modell im Katalog
steht, und meldet es deutlich in der Zusammenfassung. Das Modul selbst läuft ohne Modell einwandfrei
(Diagnose-Start: ready-Zeile, `/health`, Startseite, `/api/status`).

### Nebenbefunde (keine Fehler)

- `funkloch-freigabe` hat `needs_packs = true` (Standard) bei `accepts_packs = []`, also nach `can_start`
  ebenfalls „nicht startbar“. Der Launcher nimmt die Freigabe davon aus (`is_share`, `app.rs` Zeile 1511) und
  startet sie über `share::plan`; die Abnahme tut dasselbe. Wer die Freigabe künftig über den allgemeinen
  Weg starten wollte, stieße auf dieselbe Sperre wie die KI.
- Bei einem Zugangscode lässt die Freigabe Loopback-Anfragen ohne Anmeldung zu (`lokal_ohne_code`); die Abnahme
  prüft deshalb die Anmeldung über das Netz nicht.
- Ein hartes Beenden wird erkannt, wenn ein Modul länger als die Gnadenfrist (3 s) braucht; kam nicht vor.

## Von Hand geprüft (macOS, Lauf 3, Datenordner `…/scratchpad/abnahme/lauf3`)

- **Signatur:** `codesign --verify --strict` gültig für alle fünf Modulprogramme und `llama/llama-server`; alle
  nur **ad hoc** signiert (`Signature=adhoc`, `TeamIdentifier=not set`). Wiki, Karte, Notizen, Freigabe sind
  universelle Mach-O (x86_64 + arm64); KI und `llama-server` nur arm64 (`linker-signed`).
- **Quarantäne:** `xattr` liefert für alle installierten Programme **nichts** (kein `com.apple.quarantine`). Der
  Download über den Kern setzt es nicht; `install.rs` entfernt es zusätzlich (`remove_quarantine`). Auf dieser
  Maschine ließen sich alle Module ohne Gatekeeper-Abfrage starten. **Nicht geprüft:** Verhalten, wenn das
  Archiv per Browser geladen wurde (anderer Weg) oder auf einem Rechner mit strengerer Richtlinie.
- **`module.toml` der installierten Module:**

  | Modul | `[freigabe]` | `needs_packs` | `data_dir` | `accepts_packs` |
  |---|---|---|---|---|
  | wiki 0.2.0 | `wiki` / „Funkloch Wiki“ / schreibt=false | (Standard true) | (aus) | `["zim"]` |
  | karte 0.2.0 | `karte` / „Funkloch Karte“ / schreibt=false | (Standard true) | `true` | `["pmtiles"]` |
  | notizen 0.1.0 | `notizen` / „Funkloch Notizen“ / schreibt=**true** | `false` | `true` | `[]` |
  | ki 0.1.1 | **fehlt** (nicht freigebbar, laut Konzept so) | fehlt (Standard true, gewollt) | (aus) | `["gguf"]` |
  | freigabe 0.1.1 | fehlt (wird nie freigegeben) | (Standard true, siehe Nebenbefund) | (aus) | `[]` |

  Die KI trägt kein `uses`; die Kopplung ans Wiki kommt aus der eingebauten Vorgabe
  (`launch::BUILTIN_HELPERS`) und hat funktioniert (`--wiki-url http://127.0.0.1:<port>/`, Status `wiki: true`).
- **Speicherort der Notizen:** `<datenordner>/moduldaten/funkloch-notizen/<Titel>.md` (plus `papierkorb/`), nicht
  unter `modules/…`. Die Karte legt `moduldaten/funkloch-karte/orte/` an (Ortsverzeichnis-Cache).
- **Größe des Datenordners nach dem Lauf:** 250,5 MB (`du`: 253 MB): `packs/` 209 MB (Wiki 144 MB laut `du`,
  Karten 22 + 43 MB), `modules/` 43 MB (KI 33 MB wegen `llama/`), `downloads/` leer, `catalog/` leer (der Test
  legt keine Katalogkopie an).

## Was der Test nicht abdeckt

- Oberfläche des Launchers (Bibliothek, Schaltflächen, Hinweise, Sperre „braucht Paket“ nur aus dem Kern abgeleitet,
  „Im Browser öffnen“, Fortschrittsanzeige).
- Windows und Linux (nur die Plattform dieses Rechners: `macos-aarch64`; die KI-Variante `macos-x86_64` und
  alle anderen Archive bleiben ungeprüft).
- Ein zweites Gerät im Heimnetz: Freigabe wurde nur über Loopback abgerufen (`0.0.0.0` gebunden, keine
  Firewall-Abfrage geprüft, keine Anmeldung per Code, kein Zugriff von außen, keine QR-/Adressanzeige).
- Die KI **mit** Modell (der Pfad `--mit-ki-modell` ist implementiert, aber nie gelaufen; `llama-server` wurde nie gestartet; Beenden des Kindprozesses, Speicherbedarf, Chat und
  Wiki-Nachschlagen sind ungeprüft), da der Katalog kein Modell enthält.
- Launcher-Selbstaktualisierung, Stick-Weitergabe, Update bestehender Installationen, Abbruch und Fortsetzen von
  Downloads, Offline-Verhalten.
- Alle weiteren 25 Pakete des Katalogs (nur ein kleines je Modul), Wikipedia-Inhalt über Berlin hinaus,
  Kartendarstellung im Browser (nur Dateizugriff und Ortssuche).
- Dauerbetrieb: Nach dem Beenden gibt es keine Stabilitätsprüfung (Speicherlecks, lange Laufzeit).
