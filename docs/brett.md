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
