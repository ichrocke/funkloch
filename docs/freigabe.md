# Funkloch Freigabe (`funkloch-freigabe`)

Macht die laufenden Funkloch-Module im **Heimnetz** erreichbar: Handy oder
Tablet öffnen `http://funkloch.local:8080/` (oder die IP-Adresse des Rechners) im Browser und sehen eine
Übersicht „Funkloch im Netz“ mit Wiki, Karte usw. Es ist das einzige Modul, das
absichtlich im lokalen Netz lauscht; alle anderen bleiben auf `127.0.0.1`.

Stand: Stufe 1 (Modul selbst, eigene Version `0.1.2`; mDNS-Name `funkloch.local` seit 0.1.2). Release, Testkanal und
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
  - Ans Modul gehen `X-Forwarded-Host` (ursprünglicher `Host` samt Port, wie im Browser)
    und `X-Forwarded-Proto: http`; eingehende `X-Forwarded-*` und `Forwarded` des
    Browsers werden verworfen, `Origin` bleibt unverändert. Damit besteht ein Modul wie
    Notizen seine Herkunftsprüfung (`Origin` gegen `X-Forwarded-Host`), ohne dass die
    CSRF-Prüfung aufgeweicht wird: Das Modul darf dem Kopf nur trauen, weil es selbst
    nur auf Loopback lauscht und der Browser ihn durch die Freigabe nicht setzen kann.
  - Anfragekörper, die mit einer Fehlerseite (401/403/405/413) beantwortet werden,
    liest die Freigabe begrenzt (1 MiB) und verwirft sie vor dem Antworten: Schließt
    man eine Verbindung mit ungelesenen Bytes, meldet Windows dem Browser einen
    Verbindungsabbruch (RST) statt der Antwort.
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

## Name im Heimnetz (mDNS, ab 0.1.2)

Die Freigabe meldet sich per mDNS an: der Name `funkloch.local` (A-Einträge auf die
Heimnetz-Adressen dieses Rechners, folgt einem Netzwechsel) und ein Dienst
`_http._tcp` mit dem Instanznamen „Funkloch“ auf dem Port der Freigabe.

- **Crate `mdns-sd` 0.22** (Apache-2.0 OR MIT, reines Rust, ohne tokio, ohne
  Systemdienst; `default-features = false` lässt `async` und `log` weg). Zusätzliche
  Abhängigkeiten: `flume`, `mio`, `socket2`, `socket-pktinfo`, `fastrand`, `spin`
  (`if-addrs` war schon da); `cargo deny check` besteht ohne Änderung an `deny.toml`.
  Release-Build macOS arm64: 852 KB → 1,15 MB (+298 KB). Das ist mehr als die
  frühere Schätzung (+150–250 KB).
  Alternativen: `libmdns` (nur Antworten, kein Probing/Konflikterkennung, braucht
  tokio-Stack), Bonjour/Avahi über FFI (Systemdienst nötig, Linux ohne Avahi
  geht nicht). `mdns-sd` bindet 5353 mit `SO_REUSEPORT` und lebt deshalb neben
  mDNSResponder (macOS, Windows 10+) und Avahi.
- **Nur Heimnetz-Schnittstellen:** Angemeldet wird nur auf Schnittstellen mit
  Heimnetz-Adresse (dieselbe Auswahl wie bei der Anzeige; kein Loopback, kein
  Internet, bei `--bind 0.0.0.0` nur IPv4). Mit `--bind 127.0.0.1` oder ohne
  Heimnetz-Adresse gibt es keine Anmeldung.
- **Namenskonflikt:** Vor dem Anmelden prüft das Crate den Namen (Probing nach RFC
  6762). Ist `funkloch.local` im Netz schon mit einer **anderen** Adresse vergeben
  (zweiter Rechner mit Funkloch), nimmt die Freigabe `funkloch-2.local`, dann `-3` usw.
  und sagt das auf stderr; `name_url` nennt den endgültigen Namen. Der Dienstname
  wird entsprechend zu „Funkloch (2)“. Geprüft auf macOS mit `dns-sd -P` als zweitem
  Teilnehmer mit anderer IP. Zwei Freigaben auf **demselben** Rechner (gleiche IP)
  behalten beide `funkloch.local`; das ist kein Konflikt, und die Adresse mit
  Port unterscheidet sie. `--name <name>` setzt einen eigenen Namen.
- **Beenden:** Bei SIGTERM/SIGINT, Ende von stdin und Ende des Elternprozesses
  meldet die Freigabe Dienst und Name mit Goodbye-Paketen ab (höchstens 3 s
  Wartezeit). Bei hartem Abbruch (SIGKILL, Absturz) verschwinden die Einträge erst
  nach ihrer Lebensdauer (bis 2 Minuten).
- **Fehlschlag** (Port 5353 gesperrt, keine Multicast-Schnittstelle, Firewall,
  keine Bestätigung nach 5 s): Die Freigabe läuft normal weiter, nur die IP-Adresse
  gilt; die Meldung steht auf stderr, `name_url` fehlt in der `ready`-Zeile.
  Der Start verzögert sich um die Probing-Zeit (~1–2 s) beziehungsweise bei Fehlschlag
  bis zu 5 s.
- **Sicherheit:** Es wird nichts Neues erreichbar; die `Host`-Prüfung erlaubt
  `*.local` schon länger. Der Name ist nur eine Bequemlichkeit.
- **Ungeprüft:** Windows und Linux (nur gebaut wurde auf macOS), ein echtes zweites
  Gerät (Handy), Android. Linux mit und ohne laufendes Avahi ist offen.

## Aufruf

```
funkloch-freigabe [--bind 0.0.0.0] [--port 8080] [--lang de]
                  [--dienst <pfad>=<name>=<adresse>]… [--ordner <pfad>] [--code <text>]
                  [--code-auch-lokal] [--alle-quellen] [--name <name>] [--kein-mdns]
```

Der Zugangscode kommt bevorzugt aus der Umgebungsvariable `FUNKLOCH_FREIGABE_CODE`
(Befehlszeilen sind für andere lokale Benutzer in der Prozessliste sichtbar, die
Umgebung eines fremden Prozesses ist es nicht). `--code` gibt es weiter (Kompatibilität),
ist **unsicherer** und hat Vorrang, wenn beides gesetzt ist. Eine leere Variable gilt als
nicht gesetzt.

- `--dienst wiki="Funkloch Wiki"=http://127.0.0.1:53412/`: Pfadsegment
  (`a–z`, `0–9`, `-`; nicht `dateien`, `health`), Anzeigename, interne Adresse.
  Nur Loopback (`127.x`, `localhost`, `[::1]`), nur `http`, kein Pfad.
- `--name <name>`: Name im Heimnetz ohne `.local`, Standard `funkloch`; nur `a–z`,
  `0–9`, `-` (nicht am Anfang/Ende), höchstens 63 Zeichen. `--kein-mdns`: keine Anmeldung.
- `--port`: Standard 8080. Belegt → verständliche Meldung, Code 1; `--port 0` wählt
  einen freien Port.
- stdout: genau eine Zeile
  `{"event":"ready","url":"http://192.168.178.20:8080/","urls":["http://192.168.178.20:8080/",…,"http://127.0.0.1:8080/"],"name_url":"http://funkloch.local:8080/"}`.
  `url` ist die erste Heimnetz-Adresse (ohne Netz: `127.0.0.1`); die
  Loopback-Adresse steht immer zuletzt in `urls`. `name_url` steht **nur**, wenn die
  mDNS-Anmeldung geklappt hat (bei Port 80 ohne `:80`); `url` und `urls` bleiben
  unverändert, ältere Launcher ignorieren das neue Feld.
- `GET /health` → `{"status":"ok","version":"0.1.2"}` (auch ohne Anmeldung).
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
3. **Zugangscode** (`FUNKLOCH_FREIGABE_CODE` oder `--code`, optional): Ohne gültige Sitzung zeigt jede Seite
   (auch vor den Modulen) die Anmeldeseite (401). Vergleich in konstanter Zeit
   (SHA-256 + Vergleich ohne frühes Abbrechen). Sitzung = 256 Bit Zufall im Cookie
   (`HttpOnly; SameSite=Strict; Path=/`, 30 Tage), im Speicher nur der Hash; nach
   einem Neustart sind alle abgemeldet. Jeder Fehlversuch kostet 1 s, ab dem 5.
   wird die Quelladresse gesperrt (30 s, doppelt je weiterem Fehlversuch, bis
   16 min). Das Sitzungs-Cookie wird nicht an die Module weitergegeben.
   Ohne Code ist alles offen für jedes Gerät im Heimnetz (schreibende Module wie Notizen nur
   lesend, siehe „Schreibzugriffe“ unten).
   **Vom eigenen Rechner (Loopback) ist kein Code nötig** („Hier öffnen“ im Launcher):
   Lokal ist ohnehin alles direkt auf den Modulen erreichbar, der Code schützt nur vor
   anderen Geräten. Die Ausnahme gilt nur, wenn Quelladresse **und** `Host` Loopback
   sind und weder `X-Forwarded-For`, `Forwarded` noch `X-Real-IP` mitkommen (ein Proxy
   oder Tunnel auf diesem Rechner würde Fremde sonst als Loopback durchwinken).
   `--code-auch-lokal` hebt die Ausnahme auf (auch für Tests).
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
- Langsame Clients (Handy im Ruhezustand) halten einen Thread, bis TCP aufgibt. Das
  lässt sich ausnutzen (Sicherheitsprüfung zum Brett, noch offen): Ein Gerät, das große
  Antworten anfordert und nicht liest, belegt Plätze, bis alle 256 voll sind (dann 503
  für alle); auch die Verbindung zum Modul bleibt so lange offen. Es fehlt ein Zeitlimit
  für stockende Empfänger und eine Grenze je Gerät.
- Jede weitergereichte Anfrage wird erst ganz gelesen (bis 16 MiB). 256 gleichzeitige
  große Anfragen brauchen also bis zu 4 GiB Arbeitsspeicher (gemessen: 12 hängende
  Anfragen ≈ 200 MB). Bei schreibenden Modulen braucht es dafür den Zugangscode, bei
  nur lesenden Modulen ohne Code nicht.
- Offene Verbindungen (ab 0.1.5 entschärft): tiny_http beendet seine Annahme-Schleife
  beim ersten Fehler endgültig. Unter macOS (256 offene Dateien je Programm, zwei je
  Verbindung) reichten dafür rund 127 offene Verbindungen eines beliebigen Geräts, auch
  ohne Zugangscode; das Programm lief dann weiter, ohne erreichbar zu sein. Jetzt hebt
  es die Grenze beim Start auf 2048 an und beendet sich mit Meldung und Status 1, wenn
  trotzdem nichts mehr angenommen wird. Rechnerisch legen rund 1000 offene Verbindungen die
  Freigabe also weiterhin lahm (sie endet dann sichtbar); eine Grenze je Gerät fehlt.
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
3. `funkloch-freigabe --port 8080 --dienst … [--ordner …]` starten, den Code über die
   Umgebungsvariable `FUNKLOCH_FREIGABE_CODE` übergeben (nicht mehr `--code`)
   (stdin als Pipe offen halten wie bei den anderen Modulen). Startet oder stoppt
   ein Modul, die Freigabe neu starten (Stufe 1 kennt kein Nachladen; Neustart
   dauert Millisekunden, angemeldete Geräte müssen den Code dann neu eingeben).
4. Aus der `ready`-Zeile: `name_url` (falls vorhanden, sonst `url`) groß anzeigen, die
   IP-Adresse klein als Ausweichadresse; „Adresse kopieren“ kopiert die Hauptadresse;
   `ModuleProcess::name_url()` im Kern wertet das Feld aus (nur `http://<name>.local[:port]/`
   ohne Anmeldedaten und Pfad). Der **QR-Code enthält die IP-Adresse**: Chrome und
   andere Android-Browser überlassen `.local` dem System, und das löst mDNS erst seit
   Android 12 (DNS-Resolver, Ende 2021) auf, nicht auf Android 10/11 und laut Berichten
   auch auf neueren Geräten je nach Update, Hersteller und „Privatem DNS“ nicht
   verlässlich. Der QR-Code ist der Weg ohne Tippen und muss überall klappen; die
   IP kann sich zwar ändern (DHCP), wird aber unmittelbar vor dem Scannen angezeigt.
   iOS und macOS lösen `.local` zuverlässig auf. Zum lokalen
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
- Katalogeintrag mit **eigener Version** (`0.1.1`) und `min_launcher` aus
  `[package.metadata.funkloch]` in `crates/funkloch-freigabe/Cargo.toml`.
- Lizenzhinweise: neue Abhängigkeit `if-addrs` (MIT OR BSD-3-Clause), `libc`
  direkt (MIT OR Apache-2.0, war schon im Baum); beides erfasst `cargo about`.
- Neue Abhängigkeit seit 0.1.2: `mdns-sd` (Apache-2.0 OR MIT) mit `flume`, `mio`,
  `socket2`, `socket-pktinfo`, `fastrand`, `spin`; `cargo about` erfasst sie.
- Größe: Release-Build auf macOS arm64 rund 1,15 MB (vor mDNS 0,85 MB; Archiv entsprechend größer).

## Nächste Stufen

- **Port 80 statt 8080** (Einschätzung, nicht umgesetzt): Mit Port 80 wäre die Adresse
  `http://funkloch.local/`. Geprüft/recherchiert:
  - macOS: Seit Mojave (2018) darf jedes Programm Port 80 binden; auf diesem Mac
    (normaler Benutzer) hat `funkloch-freigabe --port 80` ohne Rechte geklappt.
  - Windows: Es gibt keine „privilegierten“ Ports; ein Normalbenutzer darf Port 80
    binden. Häufig ist er aber schon belegt (IIS, Dienst „WWW-Publishing“,
    Entwicklungswerkzeuge, VPN-/Sync-Programme); auch hier fragt die Firewall wie bei 8080.
    Nicht auf Windows geprüft.
  - Linux: Ports unter 1024 sind für Normalbenutzer gesperrt
    (`net.ipv4.ip_unprivileged_port_start = 1024`), außer ein Administrator senkt den
    Wert oder gibt dem Programm `CAP_NET_BIND_SERVICE`. Beides geht nicht ohne
    Administratorrechte; ein Launcher sollte das nicht selbst versuchen. Manche
    Distributionen und Container setzen den Wert auf 0, aber nicht die üblichen Desktops.
  - Der Launcher erlaubt in den Einstellungen bisher nur 1024–65535; Port 80 wäre also
    eine neue Ausnahme in der Eingabeprüfung (und in `share::port_available`).
  - Empfehlung: **Keine** Einstellung „Port 80 versuchen“ für alle. Standard bleibt 8080 –
    stabil und überall gleich. Falls gewünscht: Ein Schalter „Kurze Adresse
    (Port 80), falls möglich“, der nur auf macOS und Windows angeboten wird und bei
    belegtem Port stillschweigend auf 8080 zurückfällt (Adresse und QR-Code zeigen immer
    den tatsächlichen Port). Wert: nur Tippkomfort bei der Namensadresse; der QR-Code
    braucht ihn nicht. Das Risiko (belegter Port, Firewall-Fragen, wechselnde Adresse je
    nach Rechner) ist höher als der Nutzen, deshalb erst nach Rückmeldung aus der Praxis.
- **QR-Code im Launcher**: Crate `qrcode` (MIT OR Apache-2.0, ohne
  Standardfunktionen keine Abhängigkeiten, ~50 KB) oder `qrcodegen` (MIT, eine
  Datei). Der Launcher zeichnet die Module als Rechtecke in egui – kein Bild-Crate
  nötig. Inhalt: `url` aus der `ready`-Zeile; mit Zugangscode wahlweise ein
  einmaliger Anmelde-Link (`/_freigabe/anmelden?einmal=…`), damit niemand den
  Code abtippen muss.
- **Schreibzugriffe (Notizen)**: Notizen sind das erste Modul mit `schreibt = true`; der
  Proxy reicht POST/PUT/DELETE durch, `Origin` und `X-Forwarded-Host` passen (siehe oben),
  Speichern über die Freigabe mit Zugangscode ist Ende-zu-Ende geprüft. Weiter offen:
  - Ohne Zugangscode: **umgesetzt (Freigabe 0.1.3)** – Module mit `schreibt = true` werden
    nur lesend freigegeben. Der Launcher übergibt `--schreibend <pfad>`; ohne Code lässt der
    Proxy für diese Dienste von anderen Geräten nur GET, HEAD und OPTIONS durch (sonst 403 mit
    Hinweistext, vom eigenen Rechner ohne Weiterleitungskopf bleibt alles erlaubt) und setzt
    `X-Funkloch-Nur-Lesen: 1` ans Modul (Wert vom Browser wird verworfen). Notizen ab 0.1.1
    blendet damit seine Bearbeiten-Knöpfe aus. Mit Code ändert sich nichts. Grenze: Die
    Sperre geht über die Methode; ein Modul, das über GET Daten ändert, wäre nicht
    geschützt (Wiki, Karte und Notizen tun das nicht). WebSockets reicht die Freigabe
    ohnehin nicht durch (`Upgrade` wird verworfen). Einen Launcher mit älterer Freigabe
    (< 0.1.3) gilt weiter: ohne Code kein schreibendes Modul.
  - Die Karte ist seit 0.2.3 ebenfalls ein schreibendes Modul (`schreibt = true`, eigene Orte): Über das Heimnetz ohne Zugangscode ist sie nur lesbar (Orte ansehen und als GPX laden; Speichern, Ändern, Entfernen und Import gehen nur mit Code oder am eigenen Rechner).
  - CSRF: `SameSite=Strict` hilft; zusätzlich sollte die Freigabe für
    nicht-lesende Methoden `Origin`/`Sec-Fetch-Site` prüfen (nur gleicher Ursprung).
  - Wer schreibt: Die Freigabe könnte dem Modul einen Kopf mit einem Gerätenamen
    oder der Sitzung mitgeben (nach dem Entfernen eines gleichnamigen Kopfes vom
    Browser), damit Änderungen nachvollziehbar sind.
  - Unverschlüsseltes HTTP wiegt bei Schreibzugriffen schwerer; spätestens dann
    HTTPS mit einem im Launcher erzeugten Zertifikat prüfen.
- Nachladen der Dienste ohne Neustart (z. B. Steuerzeilen über stdin), Anzeige
  „läuft gerade nicht“ auf der Startseite, WebSockets falls ein Modul sie braucht.
