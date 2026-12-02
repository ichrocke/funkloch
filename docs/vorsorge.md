# Funkloch Vorsorge

Modul `funkloch-vorsorge` (0.1.0): sechs nüchterne Werkzeuge für die private
Vorsorge. Es läuft wie die Notizen als kleines lokales Web-Programm
(FUNKLOCH.md §6), lädt nichts aus dem Internet und schreibt nur in seinen
Datenordner. **Stand:** fertig gebaut und getestet, aber noch nicht im Katalog
und nicht in Launcher, Freigabe und Paketierung eingetragen; die Vorlagen der
Checklisten sind ein Entwurf und fachlich noch nicht geprüft.

Aufruf von Hand:
`funkloch-vorsorge --bind 127.0.0.1 --port 0 --lang de --daten <ordner> [--base-path /vorsorge] [--nur-lesen]`
– Seiten: `/` (Start), `/checklisten`, `/vorrat`, `/wasser`, `/energie`, `/funk`, `/garten`, dazu `/health`.

## Umfang

| Bereich | Was er kann |
|---|---|
| **Checklisten** | Mitgelieferte Vorlagen (als ENTWURF gekennzeichnet, fachlich noch nicht geprüft) ansehen und drucken; daraus oder leer eigene Listen anlegen; Punkte abhaken, ergänzen, entfernen; Liste zurücksetzen, drucken, löschen (wandert in `papierkorb/`). |
| **Vorräte** | Einträge mit Name, Menge + Einheit, Kategorie (frei, mit Vorschlägen), Ort (frei), „haltbar bis“ (Monat/Jahr, optional), Notiz. Sortierbar (Haltbarkeit, Name, Kategorie, Ort). Zustand je Eintrag als Zeichen **und** Text: „abgelaufen“, „läuft bald ab“ (in den nächsten N Wochen, N einstellbar), „haltbar“, „ohne Angabe“. Summen je Kategorie und Einheit. Druckansicht. |
| **Wasser-Rechner** | Personen × Tage × Liter je Person und Tag, getrennt „Trinken und Kochen“ und „Hygiene“. Vergleich mit dem Vorrat der Kategorie „Wasser“ (nur Einträge in Litern oder Millilitern; andere Einheiten werden genannt, aber nicht mitgerechnet). |
| **Energie-Rechner** | Geräteliste (Watt × Stunden je Tag → Wattstunden je Tag); Akku/Powerbank (Wh oder mAh × Volt) → Reichweite in Tagen; Stromerzeuger (Tankinhalt ÷ Verbrauch) → Laufzeit. Jede Rechnung wird Schritt für Schritt gezeigt („So wurde gerechnet“); ein einstellbarer Abschlag steht für Verluste. |
| **Funk** (Entwurf) | Seiten `/funk`, `/funk/buchstabieren`, `/funk/morse`, `/funk/frequenzen`. Buchstabiertafeln ICAO, DIN 5009:2022 und ältere postalische Tafel (Daten in `src/tafeln.rs`) mit Werkzeug „Text → buchstabiert“. Morsetabelle und Umsetzer Text ⇄ Morse (`src/morse.rs`; Eingabe `<SOS>` u. a. für Betriebszeichen; Morse → Text: Zeichen durch Leerzeichen, Wörter durch `/`). Trainer (nur mit JavaScript, `web/vorsorge.js`): Ton über die Web Audio API (600 Hz, Tempo 5/8/12 Wörter je Minute, Strich = 3 Punkte) und Blinklicht; die Content-Security-Policy erlaubt das unverändert, weil Web Audio keine Quelle lädt. Frequenzen und Regeln (PMR446, CB-Funk, Freenet, LPD/SRD 433 MHz, Hinweise zu Amateurfunk und Radio) zum Nachschlagen, jede Tabelle mit Quelle und Prüfdatum. |
| **Garten** (Entwurf) | Aussaat- und Erntekalender für 24 gängige Gemüse- und Kräuterarten in Mitteleuropa. Seite `/garten` („Was steht diesen Monat an?“, Monat wählbar mit `?monat=1…12`, Vorgabe der heutige Monat, serverseitig wie die Rechner) und `/garten/kalender` (Tabelle Kulturen × Monate mit den Phasen Vorziehen, Aussaat ins Freiland, Pflanzen, Ernte; jedes Zeichen ist Buchstabe **und** Form mit Text in der Legende, nicht nur Farbe). Am schmalen Bildschirm steht eine Liste je Kultur statt der Tabelle; gedruckt wird die Tabelle auf einer A4-Seite im Querformat. Immer mit dem Hinweis „Richtwerte für mildes bis mittleres Klima …; maßgeblich sind die Angaben auf der Saatguttüte“, Quellenliste mit Abrufdatum und dem Satz, dass man zum Haltbarmachen geprüfte Anleitungen braucht (keine Anleitung im Modul). |

**Garten – Daten und Pflege.** Die Zeiträume stehen in `crates/funkloch-vorsorge/daten/garten.toml`
(in das Programm eingebettet): je Kultur und Phase die Monate (`"3-5,9-10"`) und die Quellen
(`[[quelle]]` mit Titel, Adresse und Abrufdatum). Es sind Fakten aus den Quellen in eigener Schreibweise,
auf ganze Monate gerundet (ein Monat zählt, wenn der Zeitraum seine Mitte erfasst); Texte und Tabellen
der Quellen sind nicht übernommen. Beim Zusammenführen gilt für Vorziehen, Aussaat und Pflanzen der
**späteste Beginn** und die längste Endangabe, für die Ernte die Vereinigung; Abweichungen und Annahmen
stehen als `hinweis` je Kultur und erscheinen im Kalender. Was keine Quelle belegt, fehlt. Der Test
`datendatei_ist_vollstaendig_und_plausibel` prüft Monate 1–12, dass jede Phase Quellen hat und jede Quelle
vorkommt, sowie einfache Plausibilität (nichts Frostempfindliches vor Mai im Freien, keine Aussaat im
Winter). Der Kalender ist rein lesend (nur GET, kein Speichern) und geht daher auch im Nur-Lesen-Modus.
Vor einer Veröffentlichung gegen die Quellen prüfen und das Abrufdatum erneuern. Bewusst fehlt: eine
eigene Notiz je Kultur, Mischkultur/Fruchtfolge, regionale Anpassung, Anleitungen zum Haltbarmachen.

Funk schreibt nichts: alle Seiten sind GET-Seiten und gehen daher auch im
Nur-Lesen-Modus. Die Zahlen der Frequenztabellen stehen als Texte in
`i18n/vorsorge.de.ftl` (Abschnitt „Frequenzen und Regeln“), die Kanallisten in
`src/seiten_funk.rs`. **Pflege:** Regeln ändern sich; vor einer Veröffentlichung gegen die
aktuellen Allgemeinzuteilungen der Bundesnetzagentur prüfen und das Prüfdatum
(„Geprüft am …“, Schlüssel `vorsorge-funk-geprueft`) anpassen. Bewusst fehlen:
Frequenzlisten für Amateurfunk, Rundfunk-Senderfrequenzen, Hinweise zu Reichweite
über die Grenzen hinaus und zu nicht zugelassenen Geräten.

Alles Wesentliche geht mit normalen Formularen ohne JavaScript. Das Skript
ergänzt nur Komfort (Abhaken ohne „Speichern“, Sofort-Rechnen, Druckknopf).
Gerechnet wird ausschließlich im Rust-Code (`rechnen.rs`, `datum.rs`), die
Oberfläche zeigt nur an.

## Richtwerte

Richtwerte sind als solche gekennzeichnet und einstellbar: 2 Liter Wasser je
Person und Tag zum Trinken und Kochen, 2 Liter für sparsame Hygiene, 10 Tage,
20 % Abschlag für Verluste beim Akku, 3,7 Volt Zellspannung bei mAh-Angaben,
8 Wochen Vorwarnzeit bei der Haltbarkeit. Die Rechner-Richtwerte stehen als
Konstanten in `crates/funkloch-vorsorge/src/rechnen.rs`, die Vorwarnzeit in
`seiten_vorrat.rs`. Texte amtlicher Stellen werden nicht übernommen; alle
Formulierungen sind eigene. Die Vorlagen liegen als Markdown unter
`crates/funkloch-vorsorge/vorlagen/de/` und lassen sich dort direkt prüfen
und ändern.

Eingebettete Schriften (Barlow, Barlow Condensed, JetBrains Mono, SIL OFL 1.1):
Lizenztexte unter `/static/schriften/OFL-*.txt` und gesammelt in
`crates/funkloch-vorsorge/assets/THIRD-PARTY.txt`.

## Datenablage

Alles liegt im Datenordner (`--daten`, sonst
`<Datenverzeichnis>/moduldaten/funkloch-vorsorge`) in Dateien, die man mit
jedem Texteditor lesen und ändern kann:

- `listen/<Name>.md` – eine Checkliste je Datei: `# Titel`, dann Punkte als
  `- [ ] offen` / `- [x] erledigt`. Alle anderen Zeilen bleiben beim Speichern
  unverändert stehen.
- `vorrat.toml` – Vorräte als `[[eintrag]]`-Blöcke.
- `energie.toml` – Geräteliste als `[[geraet]]`-Blöcke.
- `papierkorb/` – gelöschte Checklisten (werden nie automatisch entfernt).

Geschrieben wird atomar (Temp-Datei, dann umbenennen). Jede Änderung trägt die
Kennung der gelesenen Fassung; hat sich die Datei inzwischen geändert (anderes
Fenster, Texteditor), wird nichts geschrieben. Eine Datei, die sich nicht lesen
lässt (kein UTF-8, kein gültiges TOML, unbekannte Felder), wird angezeigt bzw.
gemeldet, aber **nie überschrieben**. Kommentare in den TOML-Dateien gehen beim
Speichern über die Oberfläche verloren (steht im Dateikopf).

Bei einer nicht lesbaren Datei steht ein deutscher Satz (Datei genannt, „es wurde
nichts verändert“, was man tun kann); der Grund des TOML-Lesers (meist englisch) steht
nur klein darunter als „Technische Angabe“.

**Rückfragen:** „Entfernen“ eines Listenpunkts, „Eintrag löschen“ (Vorräte) und
„Entfernen“ eines Geräts löschen nicht sofort. Sie führen auf eine Seite „Wirklich
entfernen?“ (ohne JavaScript, wie beim Löschen einer ganzen Liste): erst der Knopf
„Ja, …“ schreibt, „Abbrechen“ ist ein Link zurück. Die Rückfrage trägt die Fassung der
Datei; ist sie inzwischen geändert, wird nichts geschrieben. Beim Listenpunkt werden
die gesetzten Haken vorher gespeichert.

## Heimnetz

Schreibendes Modul (`[freigabe] pfad = "vorsorge"`, `schreibt = true`): ohne
Zugangscode sehen andere Geräte alles nur lesend (`X-Funkloch-Nur-Lesen: 1`
oder `--nur-lesen`); die Rechner bleiben nutzbar, weil sie nichts speichern.

## Was bewusst fehlt

- Keine medizinischen Ratschläge, keine Dosierungen, keine Anleitung zur
  Wasseraufbereitung (nur der Hinweis „abkochen“ und der Verweis auf das
  Notfall-Paket).
- Keine amtlichen Mengenlisten, keine Kalorien- oder Bedarfsrechnung für
  Lebensmittel, keine Markennamen.
- Keine Erinnerungen/Benachrichtigungen, kein Strichcode-Scanner, keine
  Datenbank, kein Abgleich zwischen Geräten.
- Rechner-Eingaben (außer der Geräteliste) werden nicht gespeichert; sie
  stehen in der Adresse und lassen sich als Lesezeichen ablegen.
- Das Datum kommt von der Uhr des Rechners (UTC); die Haltbarkeit gilt bis zum
  letzten Tag des angegebenen Monats.
- Keine Solar-Ertragsrechnung, keine Auslegung von Leitungen oder Sicherungen.
