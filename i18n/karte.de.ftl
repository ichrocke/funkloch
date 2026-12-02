# Funkloch Karte – deutsche Oberflächentexte (Fluent-Format, https://projectfluent.org)
#
# Regeln wie in de.ftl: „du“-Form, kurze Sätze, einfache Wörter.
# Neue Sprachen: Datei kopieren (z. B. karte.en.ftl) und alle Texte übersetzen.
# Die Schlüssel (links vom =) dürfen nicht geändert werden.
# Texte mit { $… } werden im Browser ergänzt; die Platzhalter bitte stehen lassen.

## Seite

karte-titel = Funkloch Karte
karte-laedt = Karte wird geladen …
karte-paket-wahl = Kartenpaket
karte-alle-pakete = Alle zusammen
karte-ganze-karte = Ganze Karte
karte-zoom-rein = Vergrößern
karte-zoom-raus = Verkleinern
karte-karte-label = Karte. Mit den Pfeiltasten verschiebst du sie, mit Plus und Minus zoomst du.

## Orts- und Straßensuche

karte-suchen = Suchen
karte-schliessen = Schließen
karte-einklappen = Ein- oder ausklappen
karte-suche-label = Ort, Straße oder Koordinate suchen
karte-suche-platzhalter = Ort, Straße oder Koordinate
karte-suche-vorschlaege = Vorschläge
karte-suche-vorbereitung = Ortsverzeichnis wird vorbereitet …
karte-suche-strassen-vorbereitung = Straßen werden vorbereitet …
karte-suche-strassen-teilweise = Straßen großer Kartenpakete fehlen (kein Datenordner).
karte-suche-nichts = Nichts gefunden.
karte-suche-treffer = { $anzahl } Vorschläge. Mit den Pfeiltasten auswählen, mit Enter springen.
karte-suche-ziel = Ziel: { $name }

# Arten von Orten (aus OpenStreetMap)
karte-art-land = Land
karte-art-region = Region
karte-art-grossstadt = Großstadt
karte-art-stadt = Stadt
karte-art-dorf = Dorf
karte-art-stadtteil = Stadtteil
karte-art-ortsteil = Ortsteil
karte-art-weiler = Weiler
karte-art-viertel = Viertel
karte-art-einzelsiedlung = Einzelsiedlung
karte-art-hof = Hof
karte-art-kleingaerten = Kleingärten
karte-art-flurname = Flurname
karte-art-ort = Ort
# „Dorf bei Bielefeld“, „Stadtteil von Köln“
karte-ort-bei = { $art } bei { $ort }
karte-ort-von = { $art } von { $ort }
# Straßen: „Straße in Bielefeld“, „Straße in Berlin-Schöneberg“
karte-art-strasse = Straße
karte-strasse-in = Straße in { $ort }
# kurz für schmale Bildschirme: „Detmolder Straße  in Bielefeld-Sieker“
karte-strasse-in-kurz = in { $ort }
karte-ortsteil-name = { $ort }-{ $teil }
# Adressen (Hausnummernsuche, nur mit Adresspaket): „Adresse in 33602 Bielefeld“
karte-art-adresse = Adresse
karte-adresse-in = Adresse in { $ort }
# kurz für schmale Bildschirme
karte-adresse-in-kurz = in { $ort }
# Ausweichtreffer: gesuchte Nummer fehlt, nächstliegende vorhandene
karte-adresse-ausweich = Nr. { $gesucht } nicht gefunden – nächste: { $nummer }
karte-adresse-ausweich-in = Nr. { $gesucht } nicht gefunden – nächste: { $nummer }, { $ort }

## Position (Festbreitenschrift)

karte-zoomstufe = Zoom { $zoom }
karte-nord = N
karte-sued = S
karte-ost = O
karte-west = W

## Hinweise

karte-kein-paket = Es ist noch kein Kartenpaket da. Installiere im Funkloch-Launcher ein Kartenpaket, zum Beispiel „Karte Deutschland“.
karte-ausserhalb = Hier hat dieses Kartenpaket keine Daten.
karte-zu-nah = Genauer wird es mit diesem Kartenpaket nicht. Die Karte wird nur noch vergrößert.
karte-kein-webgl = Dein Browser kann die Karte nicht zeichnen, weil WebGL fehlt oder ausgeschaltet ist. Probiere einen anderen Browser, zum Beispiel Firefox oder Chrome.
karte-fehler = Die Karte konnte nicht geladen werden. Starte Funkloch Karte im Launcher neu.

## Koordinaten (Punkt antippen; Eingabe im Suchfeld)

karte-werkzeuge = Werkzeuge
karte-koord-mitte = Koordinaten der Kartenmitte
karte-koord-titel = Punkt
karte-koord-dezimal = Dezimalgrad
karte-koord-gms = Grad, Minuten, Sekunden
karte-koord-utm = UTM (WGS84)
karte-koord-mgrs = MGRS / UTMREF
karte-koord-mgrs-10 = 10 m
karte-koord-mgrs-1 = 1 m
karte-koord-kopieren = Kopieren
karte-koord-kopiert = Kopiert.
karte-koord-nicht-kopiert = Kopieren ging nicht. Markiere den Text und kopiere ihn selbst.
karte-koord-polar = In den Polargebieten (südlich 80° S, nördlich 84° N) gibt es kein UTM und MGRS, dort gilt UPS. Das kann die Karte nicht.
karte-koord-hinweis = Tippe auf die Karte, um einen anderen Punkt zu sehen. Eingeben kannst du Koordinaten im Suchfeld, z. B. 52,0215 8,5350 oder 32U 468123 5763456.
# Zusatz in der Trefferliste, wenn im Suchfeld eine Koordinate steht
karte-koord-form-dezimal = Koordinate (Dezimalgrad)
karte-koord-form-gms = Koordinate (Grad, Minuten, Sekunden)
karte-koord-form-utm = Koordinate (UTM)
karte-koord-form-mgrs = Koordinate (MGRS, Mitte des Rasterfelds)

## Messen (Entfernung und Richtung)

karte-messen = Messen
karte-messen-anleitung = Tippe nacheinander auf die Punkte, zwischen denen du messen willst. Mit der Tastatur: Karte verschieben und „Kartenmitte als Punkt“ wählen.
karte-messen-mitte = Kartenmitte als Punkt
karte-messen-zurueck = Rückgängig
karte-messen-fertig = Fertig
# { $nr } = Nummer der Teilstrecke, { $entfernung } z. B. „1,23 km“, { $grad } z. B. „66“, { $richtung } z. B. „ONO“
karte-messen-teil = { $nr }. { $entfernung } · Richtung { $grad }° ({ $richtung })
karte-messen-summe = Gesamt: { $entfernung }
karte-messen-ein-punkt = Erster Punkt gesetzt. Tippe auf den nächsten.
karte-messen-nord = Die Richtung ist rechtweisend: 0° ist geografisch Nord. Ein Magnetkompass zeigt nach magnetisch Nord und weicht je nach Ort und Jahr davon ab (Missweisung). Die Entfernung ist die kürzeste Linie über die Erdoberfläche (Luftlinie), nicht der Weg.

## Eigene Orte (gespeichert im Datenordner)

karte-eigene = Eigene Orte
karte-eigene-leer = Noch keine eigenen Orte. Tippe auf die Karte und wähle „Als eigenen Ort speichern“.
karte-eigene-speichern-als = Als eigenen Ort speichern
karte-eigene-name = Name
karte-eigene-notiz = Notiz (freiwillig)
karte-eigene-speichern = Speichern
karte-eigene-abbrechen = Abbrechen
karte-eigene-aendern = Ändern
karte-eigene-entfernen = Entfernen
karte-eigene-entfernen-frage = „{ $name }“ wirklich entfernen?
karte-eigene-gespeichert = Gespeichert.
karte-eigene-entfernt = Entfernt.
karte-eigene-export = Als GPX herunterladen
karte-eigene-import = GPX-Datei übernehmen …
karte-eigene-importiert = { $neu } übernommen, { $weg } übersprungen (schon vorhanden oder ungültig).
karte-eigene-nur-lesen-hinweis = Hier kannst du eigene Orte nur ansehen. Ändern geht am Rechner, auf dem Funkloch läuft, oder mit dem Zugangscode der Freigabe.
karte-eigene-hinweis = Gespeichert als { $datei } im Datenordner der Karte. Wasserstellen, Treffpunkte und Sammelpunkte trägst du selbst ein – die Karte kennt keine offiziellen Sammelpunkte.
# Zusatz in der Trefferliste
karte-art-eigen = Eigener Ort
# Fehlermeldungen
karte-eigene-kaputt = Die Datei { $datei } im Datenordner lässt sich nicht lesen. Sie bleibt unverändert; Speichern ist gesperrt, bis sie repariert oder entfernt ist.
karte-eigene-nur-lesen = Über das Heimnetz ohne Zugangscode kannst du nichts ändern.
karte-eigene-sicherheit = Abgelehnt: Die Anfrage kam nicht von dieser Seite oder die Seite ist veraltet. Lade die Seite neu.
karte-eigene-kein-ordner = Eigene Orte gehen nur mit Datenordner (im Launcher immer vorhanden).
karte-eigene-gpx-zu-gross = Die Datei ist zu groß (höchstens 1 MB).
karte-eigene-zu-viele = Zu viele Orte (höchstens 2000).
karte-eigene-gpx-ungueltig = Das ist keine lesbare GPX-Datei.
karte-eigene-anfrage = Ungültige Anfrage.
karte-eigene-name-fehlt = Bitte gib einen Namen ein.
karte-eigene-nicht-gefunden = Diesen Ort gibt es nicht mehr. Lade die Seite neu.
karte-eigene-schreibfehler = Speichern ging nicht (Datenordner voll oder schreibgeschützt?).

## Nützliche Punkte (aus den Kartendaten, OpenStreetMap)

karte-nuetzlich = Nützliche Punkte
karte-nuetzlich-wasser = Trinkwasser
karte-nuetzlich-krankenhaus = Krankenhaus, Klinik
karte-nuetzlich-apotheke = Apotheke
karte-nuetzlich-feuerwehr = Feuerwehr
karte-nuetzlich-polizei = Polizei
karte-nuetzlich-unterstand = Unterstand, Schutzhütte
karte-nuetzlich-hinweis = Aus OpenStreetMap, ohne Gewähr: Es kann fehlen oder veraltet sein. Trinkwasser und Unterstände erscheinen erst nah herangezoomt. Unterstände sind auch Wartehäuschen.

## Namensnennung (Pflicht, immer sichtbar)

karte-osm = © OpenStreetMap-Mitwirkende
karte-weitere-quellen = weitere Quellen und Lizenzen

## Seite „Lizenzen“

lizenzen-titel = Lizenzen und Quellen
lizenzen-zurueck = Zurück zur Karte
lizenzen-daten-titel = Kartendaten
lizenzen-daten-text = Die Kartendaten stammen von OpenStreetMap und wurden von Protomaps aufbereitet. © OpenStreetMap-Mitwirkende. Die Daten stehen unter der Open Database License (ODbL 1.0). Du darfst sie nutzen, weitergeben und verändern, wenn du OpenStreetMap als Quelle nennst und Veränderungen unter derselben Lizenz weitergibst.
lizenzen-daten-mehr = Mehr dazu (im Internet): openstreetmap.org/copyright
lizenzen-weitere-titel = Weitere Datenquellen
lizenzen-esa = Bewuchs in den Übersichtsstufen (Zoom 0 bis 7): © ESA WorldCover Projekt 2021, enthält veränderte Copernicus-Sentinel-Daten (2021), verarbeitet vom ESA-WorldCover-Konsortium. Lizenz: CC BY 4.0. Quelle (im Internet): esa-worldcover.org
lizenzen-natural-earth = Übersichtsdaten für kleine Zoomstufen: Natural Earth (gemeinfrei). Quelle (im Internet): naturalearthdata.com
lizenzen-protomaps = Aufbereitung der Kartendaten: Protomaps Basemap (Schichtschema; Kartenstil von Funkloch, angelehnt an das Schema von Protomaps, BSD-3-Clause).
lizenzen-pakete-titel = Geladene Kartenpakete
lizenzen-paket-angabe = Angabe im Paket: { $angabe }
lizenzen-keine-pakete = Es ist kein Kartenpaket geladen.
# Nur sichtbar, wenn Adresspakete (Hausnummern) geladen sind.
lizenzen-adressen-titel = Geladene Adresspakete (Hausnummern)
lizenzen-adressen-text = Die Hausnummern stammen wie die Kartendaten von OpenStreetMap. © OpenStreetMap-Mitwirkende, Open Database License (ODbL 1.0), es gilt dasselbe wie oben.
lizenzen-adressen-angabe = Gebiet { $gebiet } · Datenstand { $stand } · { $lizenz }
lizenzen-teile-titel = Mitgelieferte Programmteile
lizenzen-teile-text = Diese Bausteine stecken in Funkloch Karte. Alle sind frei weitergebbar. Die vollständigen Lizenztexte stehen darunter.
lizenzen-volltexte = Lizenztexte

## Fehlerseiten

fehler-nicht-gefunden = Diese Seite gibt es nicht.
fehler-host = Zugriff abgelehnt: Funkloch Karte beantwortet nur Anfragen an diesen Rechner.
