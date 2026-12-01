# Funkloch Brett (`funkloch-brett`)

Ein schwarzes Brett und eine Dateiablage für das Heimnetz: Wenn das Internet weg
ist, können Leute im selben WLAN (Haus, Nachbarschaft) über
`http://funkloch.local:8080/brett/` Nachrichten aushängen und Dateien teilen.
Das Modul läuft auf dem Rechner mit Funkloch (nur auf `127.0.0.1`); andere Geräte
erreichen es über die [Freigabe](freigabe.md).

## Entwurf

**Name.** „Brett“ bleibt: kurz, ein Wort wie Wiki, Karte, Notizen; „schwarzes Brett“
ist der übliche Begriff für Aushänge, und der Pfad `/brett` lässt sich leicht
weitersagen. „Pinnwand“ wäre ebenso verständlich, ist aber länger.

**Was es kann.** Aushänge lesen und schreiben (reiner Text, optional mit Namen,
neueste zuerst); Dateien hochladen, auflisten und herunterladen. **Bewusst nicht:**
Konten, Antworten/Fäden, Bearbeiten fremder Aushänge, Markdown/HTML, Vorschau von
Bildern oder Dokumenten im Browser, Verschlüsselung, Abgleich zwischen mehreren
Rechnern.

**Datenablage** (von Hand lesbar, wie bei den Notizen), im Datenordner
`moduldaten/funkloch-brett/`:

- `aushaenge/<JJJJMMTT-hhmmss>-<zufall>.txt` – eine Textdatei je Aushang: Kopfzeilen
  `Von:` (optional) und `Zeit:` (UTC), Leerzeile, dann der Text (UTF-8).
- `ablage/<dateiname>` – hochgeladene Dateien, unverändert. Angefangene Uploads liegen
  als versteckte `.hochladen-*.part` daneben und werden nie angezeigt.
- `entfernt/` – was vom Rechner aus entfernt wurde (von Hand wiederherstellbar oder
  zu löschen).

**Wer darf schreiben?** Wer den Zugangscode der Freigabe kennt. Die Freigabe gibt ein
Modul mit `schreibt = true` ohne Zugangscode für andere Geräte nur lesend frei: Sie lässt
dann nur GET/HEAD/OPTIONS durch und setzt `X-Funkloch-Nur-Lesen: 1`; einen Wert vom
Browser verwirft sie (`funkloch-freigabe/src/server.rs` `route`, `src/proxy.rs`
`anfrage_kopfzeilen`). Das Brett beachtet den Kopf zusätzlich selbst: Alle Schreibwege
antworten dann 403, Formulare und Knöpfe fehlen in der Seite. Ohne Code kann man also
mitlesen und herunterladen, mit Code aushängen und hochladen. Vom Rechner selbst geht
alles.

**Löschen** nur vom Rechner selbst: Die Freigabe schickt jeder weitergeleiteten Anfrage
`X-Forwarded-Host` und `X-Forwarded-Proto` mit und verwirft solche Köpfe vom Browser.
Fehlen `X-Forwarded-*`, `Forwarded` und `X-Real-IP`, kam die Anfrage direkt auf
Loopback an – also vom eigenen Rechner (das Modul lauscht nur dort, `Host` wird
geprüft). Nur dann gibt es „Entfernen“. Über die Freigabe (auch mit Code, auch von
`funkloch.local` auf dem eigenen Rechner) wird nie gelöscht – so kann niemand im Netz
die Aushänge anderer entfernen. **Altern:** Aushänge älter als 30 Tage (`--tage`)
werden ausgeblendet und zählen nicht mehr zur Obergrenze; die Datei bleibt liegen.

**Grenzen** (Standard, per Argument änderbar): Aushang höchstens 2000 Zeichen
(`--max-zeichen`), Name 60 Zeichen; höchstens 300 sichtbare Aushänge
(`--max-aushaenge`); Datei höchstens 10 MB (`--max-datei-mb`; die Freigabe nimmt
Anfragen bis 16 MiB an, mehr geht über das Heimnetz ohnehin nicht); Ablage zusammen
höchstens 500 MB (`--max-ablage-mb`) und 1000 Dateien. Ist eine Grenze erreicht, wird
abgelehnt (nie Älteres verdrängt). Die Größe wird schon beim Empfangen geprüft: Der
Upload strömt in eine Zwischendatei und bricht ab, sobald die Grenze überschritten ist.
Ist der Datenträger voll, wird die Zwischendatei gelöscht und eine Meldung gezeigt.

**Schutz.** Wie die Notizen: `Host` nur Loopback mit eigenem Port (DNS-Rebinding),
schreibende Anfragen nur per POST mit passender Herkunft (`Origin` gegen `Host` bzw.
`X-Forwarded-Host`) **und** Sitzungs-Token (CSRF), strenge CSP, keine externen
Ressourcen. Aushänge sind reiner Text: HTML wird maskiert, Links sind nicht anklickbar.
Dateien werden **nur zum Herunterladen** ausgeliefert: `Content-Type:
application/octet-stream`, `Content-Disposition: attachment`, `X-Content-Type-Options:
nosniff`, CSP `default-src 'none'; sandbox` – eine hochgeladene HTML-Datei läuft also
nie im Browser. Dateinamen werden bereinigt: nur der letzte Pfadteil, keine Steuer- und
Sonderzeichen (`/ \ : * ? " < > |`), keine führenden Punkte (keine versteckten Dateien
wie `.htaccess`), höchstens 120 Zeichen (Endung bleibt), reservierte Windows-Namen
bekommen ein `_`, doppelte Namen werden zu `Name (2).ext`. Gelesen werden nur normale
Dateien direkt in `ablage/` (keine Unterordner, keine Verknüpfungen).

**Privates.** Die Seite sagt deutlich: Alle im Netz können mitlesen, die Verbindung
ist unverschlüsselt (`http://`) – nichts Privates aushängen oder ablegen.

## Aufbau

Ein Programm (Rust, ohne tokio, `tiny_http`) nach dem Muster der Notizen. Eigene
Version `0.1.0`, `min_launcher = "0.2.0"`; `module.toml` mit `data_dir = true` und
`[freigabe] pfad = "brett"`, `schreibt = true`.

| Datei | Aufgabe |
|---|---|
| `src/main.rs` | Ablauf: Argumente → Datenordner → Server → `ready`-Zeile → warten → beenden |
| `src/args.rs` | Befehlszeile samt Grenzen |
| `src/speicher.rs` | Aushänge: lesen, aushängen, entfernen, Grenzen, Altern |
| `src/ablage.rs` | Dateiablage: Namen bereinigen, Upload strömend (multipart), Liste, Entfernen |
| `src/server.rs` | Routen, Host-/Herkunfts-/Token-Prüfung, Nur-Lesen, „direkt vom Rechner“, CSP, Download |
| `src/seiten.rs` | HTML (ohne Skript, ohne Inline-CSS) |
| `src/texte.rs` | Texte aus `i18n/brett.de.ftl` (eingebettet) |
| `src/zeit.rs` | Zeitpunkte in UTC ohne Zusatz-Crate |
| `src/wache.rs` | Beenden über stdin-Ende, SIGTERM/Strg+C, Elternprozess (wie Notizen) |
| `web/brett.css`, `assets/schriften/` | Design „Topografie“; Barlow, Barlow Condensed, JetBrains Mono (SIL OFL 1.1, Lizenztexte unter `/static/schriften/OFL-*.txt`, verlinkt in der Fußzeile) |

Kein JavaScript: Alles geht mit Links und Formularen (auch das Hochladen). Zeiten
stehen in UTC.

## Aufruf

```
funkloch-brett --bind 127.0.0.1 --port 0 --lang de [--daten <ordner>] [--base-path /brett] [--nur-lesen]
               [--max-zeichen 2000] [--max-aushaenge 300] [--tage 30] [--max-datei-mb 10] [--max-ablage-mb 500]
```

- Genau **eine** Zeile auf stdout: `{"event":"ready","url":"http://127.0.0.1:<port>/"}`;
  alles andere nach stderr. `GET /health` → `{"status":"ok","version":"0.1.0"}`.
- `--bind` nur Loopback; `--pack` wird angenommen und ignoriert.
- Ohne `--daten`: `<Funkloch-Datenverzeichnis>/moduldaten/funkloch-brett`.
- Beim Start werden übrig gebliebene `.hochladen-*.part` gelöscht.

| Weg | Was |
|---|---|
| `GET /` | Brett: Formular und Aushänge |
| `POST /aushang` | Aushängen (`text`, `von`, `token`) → 303 `/?neu=1` |
| `POST /aushang/<id>/entfernen` | nur direkt am Rechner |
| `GET /ablage` | Dateiliste und Formular |
| `POST /ablage/hochladen?token=…` | `multipart/form-data`, Feld `datei` → 303 `/ablage?hochgeladen=<name>` |
| `GET /ablage/<name>` | Herunterladen (immer Anhang) |
| `POST /ablage/<name>/entfernen` | nur direkt am Rechner |

Das Token des Uploads steht in der Adresse, damit es **vor** dem Körper geprüft wird.
Fehler: 400 (leer, keine Datei, abgebrochen), 403 (Token/Herkunft, nur lesen, Entfernen
über die Freigabe), 413 (zu lang/zu groß), 507 (Brett/Ablage voll, Datenträger voll).

## Tests

`cargo test -p funkloch-brett`: Einheitstests (Namen, Zeit, Grenzen, multipart in
kleinen Stücken, Kollisionen, Altern) und Ende-zu-Ende-Tests mit dem echten Programm:
ready/health/Host/CSP, aushängen und lesen (HTML bleibt Text), Grenzen (413/507),
CSRF, Nur-Lesen-Kopf und `--nur-lesen` (403, keine Formulare), Entfernen nur ohne
Weiterleitungsköpfe, Upload mit bösen Namen (`../../x.html`, `.htaccess`, 400 Zeichen,
doppelt), HTML-Datei nur als `application/octet-stream`-Anhang mit `sandbox`, kein
Pfadausbruch beim Herunterladen, Größengrenze mit `Content-Length` und ohne
(`Transfer-Encoding: chunked`, Abbruch beim Strömen, keine Reste), Beenden.

## Grenzen dieser Fassung

- Kein Schutz gegen Fluten innerhalb der Grenzen (keine Begrenzung je Gerät): Wer den
  Code kennt, kann das Brett bis zur Obergrenze füllen. Abhilfe am Rechner: entfernen.
- Gleichzeitige Uploads können die Gesamtgröße um bis zu vier Dateien überschreiten
  (vier Arbeits-Threads, geprüft wird vor dem Empfang).
- Über die Freigabe gehen höchstens 16 MiB je Anfrage (`MAX_KOERPER` der Freigabe, die
  den Körper vor dem Weiterleiten ganz liest); `--max-datei-mb` darüber wirkt nur am
  Rechner selbst.

## Einbindung (noch offen)

Das Crate ist im Workspace; ausgeliefert wird es erst mit diesen Schritten (getrennt,
weil parallel ein Release läuft):

- `packaging/module.list`: Zeile
  `funkloch-brett|brett|Funkloch Brett|Schwarzes Brett und Dateiablage für das Heimnetz, über die Freigabe im Browser.|-|-|-|universal`
  – Release-Workflow, `modul-info.py`, `liste.sh` und `versionen-pruefen.sh` lesen die
  Liste; Katalogeintrag und `module.toml` entstehen daraus.
- Launcher `src/icons.rs`: Symbol `BRETT` (`M4 5h16v14H4z M12 5V3 M8 10h8 M8 14h5`) und
  `"funkloch-brett" => BRETT` in `for_module`.
- Freigabe `src/seiten.rs` `dienst_symbol`: `"brett" => …` mit demselben Pfad (sonst
  neutrales Kästchen; Versionssprung der Freigabe nötig).
