# Funkloch Vorsorge

Modul `funkloch-vorsorge` (0.1.0): sechs nüchterne Werkzeuge für die private
Vorsorge. Es läuft wie die Notizen als kleines lokales Web-Programm
(FUNKLOCH.md §6), lädt nichts aus dem Internet und schreibt nur in seinen
Datenordner. **Stand:** fertig gebaut und getestet, aber noch nicht im Katalog
und nicht in Launcher, Freigabe und Paketierung eingetragen. Die Vorlagen Notgepäck,
Hausvorrat, Stromausfall und Dokumente sowie die Richtwerte des Wasser-Rechners sind am
02.12.2026 gegen BBK und Umweltbundesamt geprüft (siehe „Richtwerte und Quellen“); die
Vorlage „Auto“ ist noch ein Entwurf.

Aufruf von Hand:
`funkloch-vorsorge --bind 127.0.0.1 --port 0 --lang de --daten <ordner> [--base-path /vorsorge] [--nur-lesen]`
– Seiten: `/` (Start), `/checklisten`, `/vorrat`, `/wasser`, `/energie`, `/funk`, `/garten`, dazu `/health`.

## Umfang

| Bereich | Was er kann |
|---|---|
| **Checklisten** | Mitgelieferte Vorlagen (vier gegen das BBK geprüft, „Auto“ als Entwurf gekennzeichnet) ansehen und drucken; daraus oder leer eigene Listen anlegen; Punkte abhaken, ergänzen, entfernen; Liste zurücksetzen, drucken, löschen (wandert in `papierkorb/`). |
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

## Richtwerte und Quellen

Geprüft am 02.12.2026; Abruf der Quellen am selben Tag. Alle Formulierungen sind eigene, es
wurde kein Text übernommen. Die Oberfläche kennzeichnet jeden Wert als **Richtwert** (durch
eine amtliche Quelle belegt) oder als **Annahme** (eigene Festlegung ohne Quelle). Alle
Werte sind einstellbar. Die Konstanten stehen in `crates/funkloch-vorsorge/src/rechnen.rs`
(Wasser, Energie) und `seiten_vorrat.rs` (Vorwarnzeit).

| Wert | Stand | Quelle |
|---|---|---|
| 2 l je Person und Tag zum Trinken und Kochen (mindestens 1,5 l Flüssigkeit plus etwa 0,5 l zum Kochen) | Richtwert, belegt | BBK-Ratgeber [1], Seite „Essen und Trinken bevorraten“ [2] |
| 10 Tage Vorrat, mindestens 3 Tage | Richtwert, belegt | [1], [2] |
| 2 l Wasser je Person und Tag für Hygiene | **Annahme**: die BBK-Quellen nennen dafür keine Menge (die 15 l je Person und Tag der Trinkwassernotversorgung gelten für den Verteidigungsfall [4], nicht für den Haushaltsvorrat) | – |
| Wasser abkochen: einmal sprudelnd aufkochen, etwa 10 Minuten abkühlen lassen | belegt (gilt, wenn das Gesundheitsamt Abkochen anordnet; bei Trübung entscheidet das Amt) | Umweltbundesamt [3], Anhang A.3 |
| Stromerzeuger nicht in Innenräumen, sondern gut belüftet im Freien (Erstickungsgefahr durch Abgase) | belegt | BBK, „Stromausfall, Vorsorge und Selbsthilfe“ [5] |
| 20 % Abschlag für Verluste beim Akku | **Annahme**, keine Quelle | – |
| 3,7 V Zellspannung bei mAh-Angaben | **Annahme** (übliche Nennspannung von Lithium-Zellen), keine amtliche Quelle | – |
| 8 Wochen Vorwarnzeit bei „läuft bald ab“ | **Annahme**, keine Quelle (das BBK rät nur zu regelmäßiger Prüfung, zum Beispiel jährlich, und zum zuerst Verbrauchen des früher Ablaufenden [2]) | – |

Quellen (alle abgerufen am 02.12.2026):

1. BBK, Ratgeber „Vorsorgen für Krisen und Katastrophen“, 2. Auflage 11/2025:
   https://www.bbk.bund.de/SharedDocs/Downloads/DE/Mediathek/Publikationen/Buergerinformationen/Ratgeber/BBK-Vorsorgen-fuer-Krisen-und-Katastrophen.pdf
2. BBK, „Essen und Trinken bevorraten“:
   https://www.bbk.bund.de/DE/Warnung-Vorsorge/Vorsorge/So-koennen-Sie-sich-vorbereiten/Bevorraten/bevorraten_node.html
3. Umweltbundesamt, „Vollzug der §§ 62 bis 68 TrinkwV“ (Stand 04/2026), Anhang A.3 „Empfehlung Abkochgebot“:
   https://www.umweltbundesamt.de/system/files/document/260417_UBA_Empfehlungen_%C2%A7%C2%A762-68_nach_Freigabe_final_clean.pdf
4. BBK, „Wassersicherstellung“:
   https://www.bbk.bund.de/DE/Themen/Kritische-Infrastrukturen/Sektoren-Branchen/Wasser/Wassersicherstellung/wassersicherstellung_node.html
5. BBK, „Stromausfall, Vorsorge und Selbsthilfe“ (Stand 2026):
   https://www.bbk.bund.de/SharedDocs/Downloads/DE/Mediathek/Publikationen/Buergerinformationen/stromausfall-vorsorge-selbsthilfe.pdf

**Vorlagen.** Notgepäck, Hausvorrat, Stromausfall und Dokumente sind mit den Checklisten und
Kapiteln des BBK-Ratgebers [1] (und für den Stromausfall mit [5]) abgeglichen: Auswahl und
Wortlaut sind eigen, die Listen sind bewusst nicht vollständig. Eigene Zusätze ohne
BBK-Entsprechung (Wiki und Karten laden, Nachbarn absprechen) sind unbedenkliche Praxisposten.
„Auto“ hat im BBK-Ratgeber keine Entsprechung (nur „Tank voll halten“) und bleibt Entwurf. Die
Vorlagen liegen als Markdown unter `crates/funkloch-vorsorge/vorlagen/de/`; ob eine Vorlage
als geprüft gilt, steht im Feld `geprueft` in `src/vorlagen.rs`. Vor einer Veröffentlichung
Quellen erneut abrufen, denn Ratgeber werden neu aufgelegt.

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

## Suche (`GET /api/search`, ab 0.2.0)

`GET /api/search?q=…&limit=…` liefert das einheitliche Suchformat Version 1
(`docs/suche.md`): `[{"title","snippet","url","art"}]`; `/health` meldet `"suche": 1`.
Code in `src/suche.rs`, gemeinsame Bausteine in `funkloch_core::suche`.

| Quelle | `art` | `url` | Durchsucht |
|---|---|---|---|
| Checklisten | `checkliste` | `/liste/<id>` | Titel und alle Zeilen (Punkte, Zwischenüberschriften) |
| Vorräte | `vorrat` | `/vorrat` | Name, Menge/Einheit, Kategorie, Ort, Notiz |
| Geräte (Energie-Rechner) | `geraet` | `/energie` | Name |
| Funk-Seiten | `funk` | `/funk`, `/funk/buchstabieren`, `/funk/morse`, `/funk/frequenzen` | Seitentitel, Einleitung und feste Stichwörter für die Tabellen (PMR446, CB, Freenet, LPD, ICAO, DIN 5009 …); einzelne Tabellenzeilen werden nicht einzeln gefunden |
| Garten | `garten` | `/garten/kalender` | Name der Kultur, Hinweis (Auszug nennt Aussaat und Erntezeit) |

Anker gibt es auf den Seiten nicht, die Adressen führen auf die Seite. Alle Wörter müssen
vorkommen, umlauttolerant (`Müller` = `Mueller`). Treffer mit passendem Titel stehen vor
Treffern nur im Text, sonst in der Reihenfolge der Tabelle. `q` leer → `[]`, über 200 Zeichen
gekürzt; `limit` Standard 20, auf 1 bis 50 begrenzt. Nicht lesbare Dateien (`vorrat.toml`,
`energie.toml`, einzelne Checklisten) fehlen still in den Treffern; die Fehlermeldung steht auf
den Seiten. Nur GET, schreibt nichts, kein Token, gleiche `Host`-Prüfung; die Antwort ist JSON
(`no-store`), Nutzertext steht unverändert darin (der Launcher setzt ihn nie als HTML ein).
Auch im Nur-Lesen-Modus und für andere Geräte über die Freigabe nutzbar, wie alle Lesen-Seiten.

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
