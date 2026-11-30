# Funkloch Freigabe (`funkloch-freigabe`)

Macht die laufenden Funkloch-Module im **Heimnetz** erreichbar: Handy oder
Tablet öffnen `http://<adresse-des-rechners>:8080/` im Browser und sehen eine
Übersicht „Funkloch im Netz“ mit Wiki, Karte usw. Es ist das einzige Modul, das
absichtlich im lokalen Netz lauscht; alle anderen bleiben auf `127.0.0.1`.

Stand: Stufe 1 (Modul selbst, eigene Version `0.1.0`). Release, Testkanal und
Katalog sind eingebunden; die Einbindung in den Launcher folgt.

## Aufbau

```
Handy ──HTTP──▶ funkloch-freigabe (0.0.0.0:8080)
                 ├─ /                Übersicht (eigene Seite, ohne Skripte)
                 ├─ /wiki/…  ──────▶ funkloch-wiki  127.0.0.1:<port>  (--base-path /wiki)
                 ├─ /karte/… ──────▶ funkloch-karte 127.0.0.1:<port>  (--base-path /karte)
                 ├─ /dateien/…       Ordner, nur lesen (optional)
                 └─ /health
```

- Rust, `tiny_http` (wie die anderen Module), ohne tokio. Jede Anfrage läuft in
  einem eigenen Thread (höchstens 256 gleichzeitig, sonst 503): Ein Handy lädt
  viele Kartenkacheln parallel, Ereignisströme bleiben lange offen.
- **Reverse-Proxy** (`src/proxy.rs`): eigener, kleiner HTTP/1.1-Client über
  `TcpStream`. `ureq` (aus `funkloch-core`) wurde geprüft und nicht genommen: Es
  folgt Weiterleitungen, bündelt Verbindungen, bringt TLS-Konfiguration mit und
  liefert den Inhalt nicht Block für Block an den Aufrufer weiter. Für reines
  `http://` auf Loopback braucht es davon nichts; ~400 Zeilen eigener Code geben
  volle Kontrolle über Status, Kopfzeilen und Pufferung.
  - Präfix wird entfernt (`/wiki/suche?q=x` → `/suche?q=x`), `/wiki` → 308 auf `/wiki/`.
  - `Host` wird auf die interne Adresse gesetzt (`127.0.0.1:<port>`), damit die
    strenge Host-Prüfung der Module greift. Beide Module funktionieren so: das
    Wiki erwartet Pfade ohne Präfix, die Karte nimmt beides.
  - Jede Anfrage über eine eigene Verbindung zum Modul (`Connection: close`).
  - Methoden generisch (GET, HEAD, POST …); Inhalt der Anfrage höchstens 16 MiB (413).
  - Antwort Byte für Byte: Status (auch 206, 304, 416), alle Kopfzeilen des Moduls
    (Content-Type, ETag, Cache-Control, CSP, Set-Cookie …). Hop-by-hop-Kopfzeilen
    (`Connection` und die dort genannten, `Keep-Alive`, `Transfer-Encoding`,
    `Upgrade`, `TE`, `Trailer`, `Proxy-*`) werden in beide Richtungen entfernt.
  - Gestreamt: Jeder gelesene Block geht sofort an den Browser (Server-Sent Events,
    große Dateien). Bekannte Länge bleibt `Content-Length`, sonst `chunked`.
  - `Location` bleibt im Präfix: `http://127.0.0.1:<port>/x` und `/x` werden zu
    `/wiki/x`; `/wiki/x` und relative oder fremde Adressen bleiben.
  - Zeitlimits: Verbindungsaufbau 3 s, Kopf 30 s, Pause mitten in der Antwort
    120 s (bei `text/event-stream` 30 min). Bricht der Browser ab, wird die
    Verbindung zum Modul sofort geschlossen.
  - Modul nicht erreichbar oder Unsinn → deutsche Fehlerseite 502 (Zeitlimit: 504).
  - Nicht unterstützt: WebSockets (`Upgrade`), HTTP/2.
- Eigene Seiten: Texte aus `i18n/freigabe.de.ftl`, Farben aus `design/theme.toml`
  (hell/dunkel), keine Skripte, CSP `default-src 'none'; style-src 'self'; img-src 'self'; form-action 'self'`.
- Adressen: Hauptadresse über den UDP-`connect`-Trick (es wird nichts gesendet),
  dazu alle Schnittstellen über das Crate `if-addrs` (MIT OR BSD-3-Clause, nutzt
  nur `libc`/`windows-sys`, die ohnehin im Projekt sind). Angezeigt werden nur
  Heimnetz-Adressen (privat, Link-lokal IPv4; IPv6 nur ULA).
- Rechnername für den Hinweis „Die Seiten kommen von …“: `gethostname` (Unix,
  `libc`) bzw. `COMPUTERNAME` (Windows).

## Aufruf

```
funkloch-freigabe [--bind 0.0.0.0] [--port 8080] [--lang de]
                  [--dienst <pfad>=<name>=<adresse>]… [--ordner <pfad>] [--code <text>]
                  [--alle-quellen]
```

- `--dienst wiki="Funkloch Wiki"=http://127.0.0.1:53412/`: Pfadsegment
  (`a–z`, `0–9`, `-`; nicht `dateien`, `health`), Anzeigename, interne Adresse.
  Nur Loopback (`127.x`, `localhost`, `[::1]`), nur `http`, kein Pfad.
- `--port`: Standard 8080. Belegt → verständliche Meldung, Code 1; `--port 0` wählt
  einen freien Port.
- stdout: genau eine Zeile
  `{"event":"ready","url":"http://192.168.178.20:8080/","urls":["http://192.168.178.20:8080/",…,"http://127.0.0.1:8080/"]}`.
  `url` ist die erste Heimnetz-Adresse (ohne Netz: `127.0.0.1`); die
  Loopback-Adresse steht immer zuletzt in `urls`.
- `GET /health` → `{"status":"ok","version":"0.1.0"}` (auch ohne Anmeldung).
- Beenden wie bei der Karte: SIGTERM/SIGINT, Ende der stdin-Pipe, Ende des
  Elternprozesses (Unix). Es gibt nichts zu speichern.
- Version: eigene Crate-Version (`crates/funkloch-freigabe/Cargo.toml`,
  `[package.metadata.funkloch] min_launcher = "0.2.0"`); für Testbuilds zur
  Bauzeit überschreibbar mit `FUNKLOCH_FREIGABE_VERSION_OVERRIDE=…`.

## Sicherheitsmodell und Grenzen

Gedacht für das **eigene Heimnetz**, nicht für öffentliche WLANs oder das Internet.

1. **Quelladresse**: Nur 127/8, 10/8, 172.16/12, 192.168/16, 169.254/16, ::1,
   fc00::/7, fe80::/10 (auch als IPv4-in-IPv6). Sonst 403 mit Erklärung.
   Abschaltbar nur mit `--alle-quellen` (Warnung auf stderr). Hinweis: Wer per
   Portweiterleitung oder VPN mit privaten Adressen kommt, gilt als „Heimnetz“.
2. **Host-Kopf** (DNS-Rebinding): IP-Adressen, `localhost`, `*.local`; jeder andere
   Name → 403. So kann eine Webseite aus dem Internet den Browser im Heimnetz
   nicht als Brücke benutzen.
3. **Zugangscode** (`--code`, optional): Ohne gültige Sitzung zeigt jede Seite
   (auch vor den Modulen) die Anmeldeseite (401). Vergleich in konstanter Zeit
   (SHA-256 + Vergleich ohne frühes Abbrechen). Sitzung = 256 Bit Zufall im Cookie
   (`HttpOnly; SameSite=Strict; Path=/`, 30 Tage), im Speicher nur der Hash; nach
   einem Neustart sind alle abgemeldet. Jeder Fehlversuch kostet 1 s, ab dem 5.
   wird die Quelladresse gesperrt (30 s, doppelt je weiterem Fehlversuch, bis
   16 min). Das Sitzungs-Cookie wird nicht an die Module weitergegeben.
   Ohne `--code` ist alles offen für jedes Gerät im Heimnetz.
4. **Dateiordner** (`--ordner`): nur GET/HEAD (sonst 405); Pfade werden Teil für
   Teil geprüft (kein `..`, keine kodierten `/` oder `\`, keine Laufwerksangaben,
   keine Steuerzeichen), dann über `canonicalize` aufgelöst: Symbolische Links, die
   aus dem Ordner herausführen, gibt es nicht (404). Versteckte Dateien (`.name`,
   auch als Linkziel) werden weder angezeigt noch ausgeliefert. `nosniff` immer;
   alle Dateien außer PDF mit `Content-Security-Policy: sandbox; …` (eigener,
   leerer Ursprung, keine Skripte); HTML/XML und Unbekanntes nur als Download;
   JavaScript/CSS als `text/plain`. Range/206, ETag, 304.
5. **Eigene Seiten** ohne Skripte, mit strenger CSP, `X-Frame-Options: DENY`.

Grenzen (ehrlich):

- **Unverschlüsseltes HTTP.** Wer im selben WLAN mitliest, sieht Inhalte, den
  Zugangscode bei der Eingabe und das Sitzungs-Cookie. Der Code schützt vor
  Neugierigen, nicht vor Angreifern im selben Netz. Selbstsignierte Zertifikate
  würden auf Handys abschreckende Warnungen erzeugen; deshalb vorerst kein HTTPS.
- Alle Module teilen sich **einen Ursprung** (`http://<rechner>:8080`). Ein Modul,
  das fremde Inhalte mit Skripten ausliefert, könnte auf die anderen zugreifen. Die
  Module müssen ihre CSP deshalb selbst streng halten (Wiki: Archivinhalte ohne
  Skripte in der Sandbox; Karte: nur eigene Skripte). Cookies der Module sind für
  alle Module sichtbar.
- Die Bremse für Fehlversuche gilt je Quelladresse; ein Angreifer mit vielen
  Adressen im Netz kommt schneller voran. Ein guter Code ist länger als 6 Zeichen.
- Ein Modul, das mitten in einer Antwort mit bekannter Länge abbricht: Der Browser
  merkt das erst an seinem eigenen Zeitlimit (`tiny_http` lässt sich die
  Verbindung nicht aus der Hand nehmen).
- Langsame Clients (Handy im Ruhezustand) halten einen Thread, bis TCP aufgibt.
- macOS: Die Anwendungs-Firewall fragt beim ersten Start, ob eingehende
  Verbindungen erlaubt sind; ohne Zustimmung erreicht kein anderes Gerät die
  Freigabe (Loopback geht weiter). Bei einem signierten Release fragt sie einmal.
  Windows-Firewall: ähnlich beim ersten Lauschen auf `0.0.0.0`.

## Einbindung in den Launcher (nächster Schritt)

1. Module, die freigegeben werden sollen, mit `--base-path /<pfad>` starten
   (`funkloch_core::launch::LaunchPlan::with_base_path`). Sie bleiben auf
   `127.0.0.1`. Achtung: Mit `--base-path` erzeugt das Wiki Links mit Präfix
   (`/wiki/…`), versteht sie direkt aufgerufen aber nicht (es erwartet, dass der
   Proxy das Präfix entfernt); die Karte nimmt beides. Solange die Freigabe läuft,
   sollte der Launcher die Module deshalb lokal **über die Freigabe** öffnen
   (`http://127.0.0.1:<port>/wiki/`). Alternative (zu entscheiden): Module ohne
   Präfix starten und beim Einschalten der Freigabe mit Präfix neu starten, oder
   das Wiki wie die Karte Pfade mit Präfix annehmen lassen (kleine Änderung im Wiki).
2. Aus den `ready`-Zeilen der laufenden Module `--dienst`-Argumente bilden:
   `--dienst <pfad>=<name>=<url aus ready>`.
3. `funkloch-freigabe --port 8080 --dienst … [--ordner …] [--code …]` starten
   (stdin als Pipe offen halten wie bei den anderen Modulen). Startet oder stoppt
   ein Modul, die Freigabe neu starten (Stufe 1 kennt kein Nachladen; Neustart
   dauert Millisekunden, angemeldete Geräte müssen den Code dann neu eingeben).
4. Aus der `ready`-Zeile: `url` (Heimnetz-Adresse) groß anzeigen; zum lokalen
   Öffnen den letzten Eintrag von `urls` (`127.0.0.1`) nehmen – der Launcher öffnet
   bisher nur Loopback-Adressen.
5. Port belegt (Code 1, Meldung auf stderr): einen anderen Port anbieten oder `--port 0`.

### Vorschlag: Feld in `module.toml`

Damit künftige Module (KI, Notizen …) automatisch in der Freigabe erscheinen,
ohne dass der Launcher sie kennt:

```toml
id = "funkloch-wiki"
version = "0.2.0"
executable = "funkloch-wiki"
accepts_packs = ["zim"]

[freigabe]
pfad = "wiki"             # Pfadsegment unter der Freigabe (a–z, 0–9, -)
name = "Funkloch Wiki"    # Anzeigename (später: name.de / name.en)
schreibt = false          # true: Modul ändert Daten (Notizen) – siehe unten
```

Fehlt `[freigabe]`, wird das Modul nicht freigegeben. `ModuleManifest` lehnt
unbekannte Felder nicht ab; alte Launcher ignorieren den Abschnitt also. Kommt
derselbe Pfad doppelt vor, gewinnt das zuerst installierte Modul (Meldung).

## Release und Katalog (Auslieferung eingebunden)

- **Modulliste:** `funkloch-freigabe` steht in `packaging/module.list`
  (`funkloch-freigabe|freigabe|Funkloch Freigabe|Wiki, Karte und mehr auf Handy
  und Tablet im Heimnetz.|-|-`). Daraus bauen Release-Workflow (Linux
  x86_64/aarch64, macOS universal ad hoc signiert, Windows x86_64),
  Testkanal-Skript und `scripts/versionen-pruefen.sh`. Archive:
  `funkloch-freigabe-<plattform>.tar.gz` bzw. `.zip`, mit `module.toml`,
  `LICENSE-*` und `THIRD-PARTY-LICENSES.txt` (cargo-about).
- **module.toml** schreibt `packaging/module/make-module.sh`:
  `id = "funkloch-freigabe"`, `accepts_packs = []` (das Modul braucht keine
  Pakete; `ModuleManifest` und `funkloch-pack module` kommen damit ohne
  Änderung zurecht), kein `[freigabe]`-Abschnitt.
- **`[freigabe]` der anderen Module:** Der oben vorgeschlagene Abschnitt kommt
  aus den Crate-Metadaten `[package.metadata.funkloch.freigabe]` (`pfad`,
  `name`, `schreibt`, Standard `false`). Eingetragen für Wiki (`wiki`) und Karte
  (`karte`); `make-module.sh` schreibt ihn in `module.toml`,
  `packaging/modul-info.py` prüft die Werte (Pfadsegment a–z, 0–9, `-`).
- Katalogeintrag mit **eigener Version** (`0.1.0`) und `min_launcher` aus
  `[package.metadata.funkloch]` in `crates/funkloch-freigabe/Cargo.toml`.
- Lizenzhinweise: neue Abhängigkeit `if-addrs` (MIT OR BSD-3-Clause), `libc`
  direkt (MIT OR Apache-2.0, war schon im Baum); beides erfasst `cargo about`.
- Größe: Release-Build auf macOS arm64 rund 0,85 MB (universell, Archiv ~0,9 MB).

## Nächste Stufen

- **mDNS-Name `funkloch.local`**: Crate `mdns-sd` (MIT OR Apache-2.0, reines Rust,
  ohne tokio; bringt `flume`, `socket2`, `if-addrs`, `log` mit; geschätzt
  +150–250 KB). Einen `A`-Eintrag `funkloch.local` (bei Kollision
  `funkloch-2.local`) und einen Dienst `_http._tcp` ankündigen. Die Host-Prüfung
  lässt `*.local` schon zu. Android-Browser lösen `.local` erst seit einigen
  Versionen auf – die IP-Adresse bleibt deshalb immer sichtbar.
- **QR-Code im Launcher**: Crate `qrcode` (MIT OR Apache-2.0, ohne
  Standardfunktionen keine Abhängigkeiten, ~50 KB) oder `qrcodegen` (MIT, eine
  Datei). Der Launcher zeichnet die Module als Rechtecke in egui – kein Bild-Crate
  nötig. Inhalt: `url` aus der `ready`-Zeile; mit Zugangscode wahlweise ein
  einmaliger Anmelde-Link (`/_freigabe/anmelden?einmal=…`), damit niemand den
  Code abtippen muss.
- **Schreibzugriffe für spätere Module (Notizen)**: Der Proxy reicht POST/PUT/
  DELETE schon durch. Dann gilt:
  - Ohne Zugangscode könnte jedes Gerät im Heimnetz Notizen ändern oder löschen.
    Vorschlag: Module mit `schreibt = true` nur freigeben, wenn ein Code gesetzt ist
    (oder sie nur lesend freigeben, z. B. per Kopf `X-Funkloch-Nur-Lesen: 1`, den
    das Modul auswertet).
  - CSRF: `SameSite=Strict` hilft; zusätzlich sollte die Freigabe für
    nicht-lesende Methoden `Origin`/`Sec-Fetch-Site` prüfen (nur gleicher Ursprung).
  - Wer schreibt: Die Freigabe könnte dem Modul einen Kopf mit einem Gerätenamen
    oder der Sitzung mitgeben (nach dem Entfernen eines gleichnamigen Kopfes vom
    Browser), damit Änderungen nachvollziehbar sind.
  - Unverschlüsseltes HTTP wiegt bei Schreibzugriffen schwerer; spätestens dann
    HTTPS mit einem im Launcher erzeugten Zertifikat prüfen.
- Nachladen der Dienste ohne Neustart (z. B. Steuerzeilen über stdin), Anzeige
  „läuft gerade nicht“ auf der Startseite, WebSockets falls ein Modul sie braucht.
