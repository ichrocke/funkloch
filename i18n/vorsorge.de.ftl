# Funkloch Vorsorge – deutsche Oberflächentexte (Fluent-Format, https://projectfluent.org)
#
# Regeln wie in de.ftl: „du“-Form, kurze Sätze, einfache Wörter. Sachlich bleiben:
# keine Panikmache, keine medizinischen Ratschläge, keine Dosierungen.
# Neue Sprachen: Datei kopieren (z. B. vorsorge.en.ftl) und alle Texte übersetzen.
# Die Schlüssel (links vom =) dürfen nicht geändert werden.

## Allgemein

vorsorge-name = Funkloch Vorsorge
vorsorge-seitentitel = { $titel } – Funkloch Vorsorge
vorsorge-fuss = Funkloch Vorsorge { $version } · Alles bleibt auf diesem Gerät.
vorsorge-schriften = Schriften: Barlow, Barlow Condensed und JetBrains Mono (SIL Open Font License 1.1). Lizenztexte:
vorsorge-nav-label = Bereiche
vorsorge-nav-checklisten = Checklisten
vorsorge-nav-vorrat = Vorräte
vorsorge-nav-wasser = Wasser
vorsorge-nav-energie = Energie
vorsorge-nav-funk = Funk
vorsorge-nav-garten = Garten
vorsorge-nur-lesen = Du kannst hier alles nur ansehen. Ändern geht am Gerät selbst oder mit dem Zugangscode.
vorsorge-stand = Stand: { $datum }
vorsorge-drucken = Drucken
vorsorge-drucken-ohne-js = Zum Drucken die Druckfunktion des Browsers nehmen.
vorsorge-zur-startseite = Zur Startseite
vorsorge-abbrechen = Abbrechen
vorsorge-datei = Datei:
vorsorge-ordner = Datenordner:

## Startseite

vorsorge-start-titel = Vorsorge
vorsorge-start-text = Sechs einfache Werkzeuge, um in Ruhe vorzubereiten, was man im Ernstfall braucht. Papier hilft, wenn der Akku leer ist: Listen lassen sich drucken.
vorsorge-start-daten = Deine Daten liegen als einfache Textdateien im Datenordner. Du kannst sie mit jedem Editor lesen, ändern und sichern.
vorsorge-bereich-checklisten = Checklisten
vorsorge-bereich-checklisten-text = Listen zum Abhaken – aus Vorlagen oder ganz eigene.
vorsorge-bereich-vorrat = Vorräte
vorsorge-bereich-vorrat-text = Was ist da, wo liegt es, und wie lange ist es haltbar?
vorsorge-bereich-wasser = Wasser-Rechner
vorsorge-bereich-wasser-text = Wie viel Wasser brauchen wir für einige Tage?
vorsorge-bereich-energie = Energie-Rechner
vorsorge-bereich-energie-text = Wie lange reichen Akku, Powerbank oder Stromerzeuger?
vorsorge-bereich-funk = Funk
vorsorge-bereich-funk-text = Buchstabieren, Morsezeichen und Frequenzen zum Nachschlagen – für den Fall, dass das Netz ausfällt.

vorsorge-bereich-garten = Garten
vorsorge-bereich-garten-text = Aussaat- und Erntekalender für gängige Gemüsearten: Was steht diesen Monat an?

## Checklisten

vorsorge-checklisten-titel = Checklisten
vorsorge-eigene-listen = Eigene Listen
vorsorge-keine-listen = Noch keine eigene Liste. Lege eine leere an oder nimm unten eine Vorlage.
vorsorge-leere-liste = Leere Liste anlegen – Name
vorsorge-neue-liste = Neue Liste
vorsorge-anlegen = Anlegen
vorsorge-vorlagen = Vorlagen
vorsorge-vorlage = Vorlage
vorsorge-entwurf = Entwurf
vorsorge-vorlagen-text = Kurze Listen zum Übernehmen. Vier davon sind mit den Ratgebern des BBK abgeglichen; „Auto“ ist noch ein Entwurf und nicht fachlich geprüft.
vorsorge-vorlage-hinweis = Diese Vorlage ist ein Entwurf und noch nicht fachlich geprüft. Sie ist ein Anfang, keine vollständige Liste: Passe sie an deinen Haushalt an.
vorsorge-vorlage-geprueft = Diese Vorlage ist mit den Ratgebern des BBK abgeglichen, aber keine vollständige Liste: Passe sie an deinen Haushalt an.
vorsorge-vorlage-quellen = Quellen (abgerufen am 02.12.2026): BBK, Ratgeber „Vorsorgen für Krisen und Katastrophen“, 2. Auflage 11/2025, www.bbk.bund.de/SharedDocs/Downloads/DE/Mediathek/Publikationen/Buergerinformationen/Ratgeber/BBK-Vorsorgen-fuer-Krisen-und-Katastrophen.pdf; BBK, „Stromausfall, Vorsorge und Selbsthilfe“ (Stand 2026), www.bbk.bund.de/SharedDocs/Downloads/DE/Mediathek/Publikationen/Buergerinformationen/stromausfall-vorsorge-selbsthilfe.pdf. Auswahl und Wortlaut sind eigene.
vorsorge-aus-vorlage = Als eigene Liste anlegen – Name
vorsorge-alle-checklisten = Alle Checklisten
vorsorge-punkte-anzahl = { $anzahl ->
        [one] ein Punkt
       *[other] { $anzahl } Punkte
    }
vorsorge-stand-kurz = { $erledigt }/{ $gesamt }
vorsorge-stand-lang = { $erledigt } von { $gesamt } erledigt
vorsorge-nicht-lesbar-kurz = nicht lesbar
vorsorge-nicht-lesbar-text = An dieser Datei wird nichts überschrieben. Öffne sie mit einem Texteditor und speichere sie als UTF-8-Text, oder lösche sie hier (sie wandert in den Papierkorb).
vorsorge-keine-punkte = Diese Liste hat noch keine Punkte.
vorsorge-haken-speichern = Haken speichern
vorsorge-entfernen = Entfernen
vorsorge-entfernen-label = Punkt „{ $punkt }“ entfernen
vorsorge-punkt-neu = Eigener Punkt
vorsorge-ergaenzen = Ergänzen
vorsorge-zuruecksetzen = Alle Haken entfernen
vorsorge-liste-loeschen = Liste löschen
vorsorge-loeschen-frage = Die Liste „{ $titel }“ löschen?
vorsorge-loeschen-papierkorb = Die Datei wird in den Ordner „papierkorb“ im Datenordner verschoben und nicht endgültig gelöscht.
vorsorge-loeschen-ja = Ja, löschen
vorsorge-geloescht = Die Liste liegt jetzt im Ordner „papierkorb“.
vorsorge-punkt-entfernen-titel = Punkt entfernen
vorsorge-punkt-entfernen-frage = Den Punkt „{ $punkt }“ aus der Liste „{ $liste }“ entfernen?
vorsorge-punkt-entfernen-hinweis = Der Punkt wird aus der Datei gestrichen. Zum Wiederholen musst du ihn neu eintippen.
vorsorge-punkt-entfernen-ja = Ja, entfernen
vorsorge-punkt-entfernt = Der Punkt ist entfernt.

## Vorräte

vorsorge-vorrat-titel = Vorräte
vorsorge-alle-vorraete = Alle Vorräte
vorsorge-vorrat-leer = Noch nichts eingetragen.
vorsorge-vorrat-neu = Neuer Eintrag
vorsorge-vorrat-aendern = Eintrag ändern
vorsorge-eintragen = Eintragen
vorsorge-speichern = Speichern
vorsorge-aendern = Ändern
vorsorge-eintrag-loeschen = Eintrag löschen
vorsorge-eintrag-geloescht = Der Eintrag ist gelöscht.
vorsorge-eintrag-loeschen-frage = Den Eintrag „{ $name }“ löschen?
vorsorge-eintrag-loeschen-hinweis = Der Eintrag wird aus der Datei vorrat.toml gestrichen. Zum Wiederholen musst du ihn neu eintragen.
vorsorge-eintrag-loeschen-ja = Ja, löschen
vorsorge-gespeichert = Gespeichert.
vorsorge-eintraege = { $anzahl ->
        [0] keine Einträge
        [one] ein Eintrag
       *[other] { $anzahl } Einträge
    }
vorsorge-feld-name = Name
vorsorge-feld-menge = Menge
vorsorge-feld-einheit = Einheit
vorsorge-feld-kategorie = Kategorie
vorsorge-feld-ort = Ort
vorsorge-feld-haltbar = Haltbar bis
vorsorge-feld-haltbar-muster = JJJJ-MM
vorsorge-feld-notiz = Notiz
vorsorge-spalte-zustand = Zustand
# Vorschläge für die Felder (mit Komma getrennt); alles andere darf man frei eintippen.
vorsorge-kategorie-wasser = Wasser
vorsorge-kategorien = Lebensmittel, Getränke, Hygiene, Hausapotheke, Licht und Strom, Brennstoff, Werkzeug, Sonstiges
vorsorge-einheiten = Liter, Stück, kg, g, Dosen, Flaschen, Gläser, Packungen
vorsorge-ohne-kategorie = ohne Kategorie
vorsorge-sortieren = Sortieren nach
vorsorge-sort-haltbar = Haltbarkeit
vorsorge-sort-name = Name
vorsorge-sort-kategorie = Kategorie
vorsorge-sort-ort = Ort
vorsorge-vorwarnzeit = Vorwarnzeit in Wochen
vorsorge-richtwert = Richtwert
vorsorge-annahme = Annahme
vorsorge-anzeigen = Anzeigen
vorsorge-zustand-abgelaufen = abgelaufen
vorsorge-zustand-bald = läuft bald ab
vorsorge-zustand-haltbar = haltbar
vorsorge-zustand-ohne = ohne Angabe
vorsorge-vorrat-abgelaufen = { $anzahl ->
        [one] Ein Eintrag ist abgelaufen.
       *[other] { $anzahl } Einträge sind abgelaufen.
    }
vorsorge-vorrat-bald = { $anzahl ->
        [one] Ein Eintrag läuft
       *[other] { $anzahl } Einträge laufen
    } { $wochen ->
        [0] diesen Monat ab.
        [one] in der nächsten Woche ab.
       *[other] in den nächsten { $wochen } Wochen ab.
    }
vorsorge-summen = Summen je Kategorie
vorsorge-summen-hinweis = Verschiedene Einheiten werden nicht verrechnet. „Haltbar bis“ gilt bis zum Ende des Monats; „abgelaufen“ heißt nur, dass das Datum vorbei ist.

## Rechner (gemeinsam)

vorsorge-rechnen = Rechnen
vorsorge-rechnung = So wurde gerechnet
vorsorge-rechner-unvollstaendig = Bitte alle Felder ausfüllen.
# Mehrzahl: `$anzahl` ist die Zahl (wählt die Form), `$text` die schon mit Komma geschriebene Anzeige.
vorsorge-tage = { $anzahl ->
        [one] { $text } Tag
       *[other] { $text } Tage
    }
vorsorge-stunden = { $anzahl ->
        [one] { $text } Stunde
       *[other] { $text } Stunden
    }
vorsorge-stunden-je-tag = { $anzahl ->
        [one] { $text } Stunde je Tag
       *[other] { $text } Stunden je Tag
    }
vorsorge-wh-je-tag = { $wh } Wh je Tag

## Wasser-Rechner

vorsorge-wasser-text = Wie viel Wasser braucht dein Haushalt für einige Tage? Trinken und Kochen sind getrennt von der Hygiene gerechnet.
vorsorge-rechner-personen = Personen
vorsorge-rechner-tage = Tage
vorsorge-rechner-trinken = Trinken und Kochen (Liter je Person und Tag)
vorsorge-rechner-hygiene = Hygiene (Liter je Person und Tag)
vorsorge-wasser-bedarf = Bedarf
vorsorge-wasser-bedarf-text = für { $personen_anzahl ->
        [one] { $personen } Person
       *[other] { $personen } Personen
    } und { $tage_anzahl ->
        [one] { $tage } Tag
       *[other] { $tage } Tage
    }
vorsorge-wasser-zusammen = Zusammen
vorsorge-wasser-rechnung-text = Gerechnet wird: Personen × Tage × Liter je Person und Tag.
vorsorge-wasser-vergleich = Vergleich mit dem Vorrat
vorsorge-wasser-kein-vorrat = In der Vorratsliste steht nichts in der Kategorie „Wasser“.
vorsorge-zu-den-vorraeten = Zu den Vorräten
vorsorge-wasser-vorrat-unlesbar = Die Datei mit den Vorräten lässt sich gerade nicht lesen. Deshalb gibt es keinen Vergleich.
vorsorge-wasser-im-vorrat = { $anzahl ->
        [one] Im Vorrat (Kategorie „Wasser“, ein Eintrag)
       *[other] Im Vorrat (Kategorie „Wasser“, { $anzahl } Einträge)
    }
vorsorge-wasser-fehlt = fehlen noch
vorsorge-wasser-reicht = mehr als der Bedarf – der Vorrat reicht
vorsorge-wasser-fehlt-zeile = Es fehlen
vorsorge-wasser-reicht-zeile = Es bleiben übrig
vorsorge-wasser-reichweite = Der Vorrat reicht bei diesem Verbrauch für
vorsorge-wasser-reichweite-trinken = Nur zum Trinken und Kochen reicht er für
vorsorge-wasser-andere = Nicht mitgerechnet, weil die Einheit nicht Liter oder ml ist:
vorsorge-wasser-richtwert-text = Trinken und Kochen: 2 Liter je Person und Tag (mindestens 1,5 Liter zum Trinken, etwa 0,5 Liter zum Kochen) und möglichst 10 Tage Vorrat entsprechen der Empfehlung des BBK, schon 3 Tage helfen. Die 2 Liter für Hygiene sind eine eigene Annahme; in den BBK-Quellen steht dafür keine Menge. Der Bedarf hängt von Wetter, Alter, Gesundheit und Tätigkeit ab; das ist keine medizinische Empfehlung. Stell die Werte so ein, wie es für deinen Haushalt passt.
vorsorge-wasser-abkochen = Ordnet das Gesundheitsamt das Abkochen von Leitungswasser an, gilt nach Empfehlung des Umweltbundesamts: einmal sprudelnd aufkochen und etwa 10 Minuten abkühlen lassen. Bei starker Trübung oder Verfärbung gelten die Hinweise des Gesundheitsamts. Mehr steht im Notfall-Paket (Funkloch Wiki).
vorsorge-wasser-quellen = Quellen (abgerufen am 02.12.2026): BBK, Ratgeber „Vorsorgen für Krisen und Katastrophen“, 2. Auflage 11/2025, www.bbk.bund.de/SharedDocs/Downloads/DE/Mediathek/Publikationen/Buergerinformationen/Ratgeber/BBK-Vorsorgen-fuer-Krisen-und-Katastrophen.pdf; BBK, Seite „Essen und Trinken bevorraten“, www.bbk.bund.de/DE/Warnung-Vorsorge/Vorsorge/So-koennen-Sie-sich-vorbereiten/Bevorraten/bevorraten_node.html; Umweltbundesamt, „Vollzug der §§ 62 bis 68 TrinkwV“ (Stand 04/2026), Anhang A.3 „Empfehlung Abkochgebot“, www.umweltbundesamt.de/system/files/document/260417_UBA_Empfehlungen_%C2%A7%C2%A762-68_nach_Freigabe_final_clean.pdf

## Energie-Rechner

vorsorge-energie-text = Wie viel Strom brauchen deine wichtigsten Geräte am Tag, und wie lange reichen Akku, Powerbank oder Stromerzeuger?
vorsorge-energie-geraete = Geräte
vorsorge-energie-geraete-leer = Noch kein Gerät eingetragen.
vorsorge-energie-geraet = Gerät
vorsorge-energie-watt = Watt
vorsorge-energie-stunden = Stunden je Tag
vorsorge-energie-wh = Wattstunden je Tag
vorsorge-energie-geraet-neu = Gerät eintragen
vorsorge-energie-geraet-entfernen-titel = Gerät entfernen
vorsorge-energie-geraet-entfernen-frage = Das Gerät „{ $name }“ aus der Liste entfernen?
vorsorge-energie-geraet-entfernen-hinweis = Das Gerät wird aus der Datei energie.toml gestrichen. Zum Wiederholen musst du es neu eintragen.
vorsorge-energie-geraet-entfernen-ja = Ja, entfernen
vorsorge-energie-geraet-entfernt = Das Gerät ist entfernt.
vorsorge-energie-watt-hilfe = Die Watt-Angabe steht auf dem Typenschild oder Netzteil des Geräts.
vorsorge-energie-bedarf-text = brauchen alle Geräte zusammen je Tag (Watt × Stunden je Tag)
vorsorge-energie-eingabe-akku = Akku oder Powerbank
vorsorge-energie-eingabe-erzeuger = Stromerzeuger
vorsorge-rechner-wh = Kapazität in Wattstunden (Wh)
vorsorge-rechner-mah = oder Kapazität in mAh
vorsorge-rechner-volt = Spannung zur mAh-Angabe (Volt)
vorsorge-rechner-abschlag = Abschlag für Verluste (%)
vorsorge-rechner-tank = Tankinhalt (Liter)
vorsorge-rechner-verbrauch = Verbrauch (Liter je Stunde)
vorsorge-rechner-betrieb = Betrieb (Stunden je Tag)
vorsorge-energie-mah-hilfe = Eine Angabe in Wh ist am genauesten. Bei Powerbanks bezieht sich die mAh-Angabe meist auf die Spannung der Zellen (oft 3,7 Volt), nicht auf die 5 Volt am USB-Ausgang – was gilt, steht auf dem Gerät.
vorsorge-energie-akku = Akku oder Powerbank: Ergebnis
vorsorge-energie-akku-leer = Trag oben die Kapazität ein (Wh, oder mAh und Volt).
vorsorge-energie-kapazitaet = Kapazität
vorsorge-energie-nutzbar = Nutzbar nach Abschlag
vorsorge-energie-nutzbar-text = nutzbar nach Abschlag
vorsorge-energie-reichweite = Reichweite
vorsorge-energie-reicht = reicht der Akku für die eingetragenen Geräte
vorsorge-energie-ohne-geraete = Trag Geräte ein, um zu sehen, wie viele Tage das reicht.
vorsorge-energie-wh-vorrang = Es sind Wh und mAh eingetragen; gerechnet wurde mit den Wh.
vorsorge-energie-erzeuger = Stromerzeuger: Ergebnis
vorsorge-energie-erzeuger-leer = Trag oben Tankinhalt und Verbrauch ein.
vorsorge-energie-laufzeit = Laufzeit mit einer Tankfüllung
vorsorge-energie-laufzeit-text = läuft der Stromerzeuger mit einer Tankfüllung
vorsorge-energie-erzeuger-tage = Das reicht für
vorsorge-energie-verluste = Der Abschlag ist eine eigene Annahme ohne amtliche Quelle, und das Ergebnis eine Abschätzung. In der Praxis sind die Verluste oft höher: beim Wandeln und Laden, bei Kälte und bei älteren Akkus. Plane lieber mit Reserve.
vorsorge-energie-erzeuger-hinweis = Der Verbrauch eines Stromerzeugers hängt von der Last ab; die Angabe des Herstellers gilt für eine bestimmte Auslastung. Stromerzeuger nur im Freien betreiben, an einem gut belüfteten, trockenen Platz, nie in Innenräumen (Erstickungsgefahr durch Abgase); beim Tanken nichts verschütten und heiße Teile meiden (Brandgefahr).
vorsorge-energie-quellen = Quelle für den Satz zum Stromerzeuger (abgerufen am 02.12.2026): BBK, „Stromausfall, Vorsorge und Selbsthilfe“ (Stand 2026), www.bbk.bund.de/SharedDocs/Downloads/DE/Mediathek/Publikationen/Buergerinformationen/stromausfall-vorsorge-selbsthilfe.pdf. Abschlag und Zellspannung (3,7 V) sind eigene Annahmen ohne amtliche Quelle.

## Fehler

vorsorge-fehler-titel = Das hat nicht geklappt
vorsorge-fehler-anfrage = Die Anfrage war nicht in Ordnung.
vorsorge-fehler-seite = Diese Seite gibt es nicht.
vorsorge-fehler-nicht-gefunden = Das gibt es nicht (mehr).
vorsorge-fehler-nur-lesen = Hier kann nur angesehen, nicht geändert werden.
vorsorge-fehler-sicherheit = Die Anfrage wurde aus Sicherheitsgründen abgelehnt. Lade die Seite neu und versuche es noch einmal.
vorsorge-fehler-zu-gross = Die Datei ist zu groß.
vorsorge-fehler-kein-utf8 = Die Datei ist kein lesbarer Text (kein UTF-8).
vorsorge-fehler-konflikt = Die Datei wurde inzwischen geändert (anderes Fenster oder Texteditor). Es wurde nichts gespeichert. Hier ist der aktuelle Stand.
vorsorge-fehler-name = Bitte einen Namen eintragen.
vorsorge-fehler-zahl = Das ist keine Zahl. Erlaubt sind Zahlen ab 0, zum Beispiel 12 oder 1,5.
vorsorge-fehler-stunden = Stunden je Tag müssen zwischen 0 und 24 liegen.
vorsorge-fehler-haltbar =„Haltbar bis“ bitte als Monat und Jahr angeben, zum Beispiel 03/2027.
vorsorge-datei-unlesbar = Die Datei „{ $datei }“ lässt sich nicht lesen. Es wurde nichts verändert.
vorsorge-datei-unlesbar-allgemein = Eine Datei im Datenordner lässt sich nicht lesen. Es wurde nichts verändert.
vorsorge-datei-unlesbar-hilfe = Die Datei liegt im Datenordner dieses Moduls. Öffne sie mit einem Texteditor und behebe die Stelle, die unter „Technische Angabe“ steht; danach lade die Seite neu. Wenn du neu anfangen willst, benenne die Datei um oder verschiebe sie: Beim nächsten Eintrag wird eine neue angelegt, die alte bleibt erhalten.
vorsorge-technische-angabe = Technische Angabe (vom Programm, oft auf Englisch):
vorsorge-fehler-datei = Fehler beim Lesen oder Schreiben: { $grund }

## Funk
# Alles in diesem Abschnitt ist ein ENTWURF und fachlich noch nicht geprüft.
# Zahlen stammen aus den genannten Quellen (geprüft am 01.12.2026); im Zweifel gilt die Bundesnetzagentur.

vorsorge-funk-titel = Funk
vorsorge-funk-text = Hilfen für den Fall, dass Handy und Internet nicht gehen: Buchstaben und Zeichen richtig durchgeben, Morsezeichen und die wichtigsten Regeln für Funkgeräte, die jeder ohne Anmeldung benutzen darf. Alles hier ist ein Entwurf und noch nicht fachlich geprüft.
vorsorge-funk-nav-label = Funk
vorsorge-funk-nav-start = Übersicht
vorsorge-funk-nav-buchstabieren = Buchstabieren
vorsorge-funk-nav-morse = Morsezeichen
vorsorge-funk-nav-frequenzen = Frequenzen
vorsorge-funk-karte-buchstabieren = Buchstabieren
vorsorge-funk-karte-buchstabieren-text = Internationale und deutsche Buchstabiertafeln, dazu ein Werkzeug, das einen Text für dich buchstabiert.
vorsorge-funk-karte-morse = Morsezeichen
vorsorge-funk-karte-morse-text = Tabelle, Umsetzer in beide Richtungen und ein kleiner Trainer.
vorsorge-funk-karte-frequenzen = Frequenzen und Regeln
vorsorge-funk-karte-frequenzen-text = PMR446, CB-Funk, Freenet und mehr in Deutschland – kurz und mit Quelle.
vorsorge-funk-notruf = Funk ersetzt nicht den Notruf 112. Wenn du mit Handy oder Festnetz telefonieren kannst, ruf dort an. Funkgeräte ohne Anmeldung haben nur kurze Reichweite, und es hört nicht zwingend jemand mit.
vorsorge-funk-aenderbar = Regeln und Zuteilungen können sich ändern. Maßgeblich ist immer die Bundesnetzagentur.
vorsorge-funk-quelle = Quelle:
vorsorge-funk-geprueft = Geprüft am 01.12.2026.

### Buchstabieren

vorsorge-buch-titel = Buchstabieren
vorsorge-buch-text = Wenn die Verbindung schlecht ist, hilft es, Namen und Wörter Buchstabe für Buchstabe mit Wörtern durchzugeben. Tippe einen Text ein, dann siehst du ihn in allen drei Tafeln.
vorsorge-buch-feld = Text zum Buchstabieren
vorsorge-buch-knopf = Buchstabieren
vorsorge-buch-ergebnis = Buchstabiert
vorsorge-buch-vorlesen = Zum Vorlesen
vorsorge-buch-wortgrenze = Ein Schrägstrich „/“ steht für eine Pause zwischen zwei Wörtern.
vorsorge-buch-spalte-zeichen = Zeichen
vorsorge-buch-spalte-icao = International (ICAO)
vorsorge-buch-spalte-din = Deutsch, DIN 5009:2022
vorsorge-buch-spalte-post = Deutsch, älter (postalisch)
vorsorge-buch-tafeln = Die Tafeln
vorsorge-buch-tafeln-text = Für Deutsch gibt es zwei Fassungen: die neue Tafel mit Städtenamen (DIN 5009 von 2022, „Deutsche Buchstabiertafel für Wirtschaft und Verwaltung“: Aachen, Berlin, Chemnitz …) und die ältere „postalische“ Tafel (Anton, Berta, Cäsar …, Stand 1950). Welche das Gegenüber kennt, ist unterschiedlich; sag am besten dazu, welche du benutzt.
vorsorge-buch-kein-wort = –
vorsorge-buch-ziffern-text = Die internationale Tafel hat Wörter für die Ziffern (gesprochen auf Englisch). Die deutschen Tafeln führen keine Ziffern auf; sag die Ziffer einfach einzeln an.
vorsorge-buch-umlaute = Die internationale Tafel hat keine Umlaute: Ä, Ö, Ü und ß werden dort als AE, OE, UE und SS buchstabiert. Das Werkzeug buchstabiert Ch, Qu und Sch Buchstabe für Buchstabe.
vorsorge-buch-folgen = Buchstabenfolgen
vorsorge-buch-folgen-text = Nach DIN 5009:2022 sagt man Folgen Buchstabe für Buchstabe an. Die ältere Tafel hat für Ch und Sch eigene Wörter.
vorsorge-buch-unbekannt = Dafür gibt es kein Wort in den Tafeln:
vorsorge-buch-gekuerzt = Der Text war zu lang; nur der Anfang wurde buchstabiert.
vorsorge-buch-leer = Gib oben einen Text ein.
vorsorge-buch-quelle = Wikipedia „Buchstabiertafel“ (DIN 5009:2022-06 und postalische Tafel von 1950) und „ICAO-Alphabet“. Die Normtexte selbst wurden nicht eingesehen.
vorsorge-buch-quelle-url = https://de.wikipedia.org/wiki/Buchstabiertafel und https://de.wikipedia.org/wiki/ICAO-Alphabet

### Morsezeichen

vorsorge-morse-titel = Morsezeichen
vorsorge-morse-text = Morsezeichen gehen mit Licht, Ton oder Klopfen, auch wenn sonst nichts mehr funktioniert. Hier findest du die Tabelle, einen Umsetzer und einen kleinen Trainer.
vorsorge-morse-umsetzer = Umsetzer
vorsorge-morse-feld = Eingabe
vorsorge-morse-richtung = Richtung
vorsorge-morse-zu-morse = Text → Morse
vorsorge-morse-zu-text = Morse → Text
vorsorge-morse-knopf = Umsetzen
vorsorge-morse-hilfe-text = Text → Morse: Umlaute und ß gehen, Groß und Klein ist egal, mehrere Leerzeichen zählen als eine Pause. Ein Betriebszeichen schreibst du in spitzen Klammern, zum Beispiel <SOS>.
vorsorge-morse-hilfe-morse = Morse → Text: Punkt oder Mittelpunkt für kurz, Strich oder Minus für lang. Zeichen trennst du mit Leerzeichen, Wörter mit „/“.
vorsorge-morse-ergebnis = Ergebnis
vorsorge-morse-zum-kopieren = Als Text mit Punkt und Strich („/“ trennt Wörter):
vorsorge-morse-leer =Gib oben etwas ein.
vorsorge-morse-unbekannt-text = Dafür gibt es kein Morsezeichen, es fehlt im Ergebnis:
vorsorge-morse-unbekannt-morse = Das ließ sich nicht lesen und steht als „?“ im Text:
vorsorge-morse-gekuerzt = Die Eingabe war zu lang; nur der Anfang wurde umgesetzt.
vorsorge-morse-tabelle = Tabelle
vorsorge-morse-buchstaben = Buchstaben
vorsorge-morse-ziffern = Ziffern
vorsorge-morse-umlaute = Umlaute und weitere
vorsorge-morse-satz = Satz- und Sonderzeichen
vorsorge-morse-betrieb = Betriebszeichen
vorsorge-morse-zeichen = Zeichen
vorsorge-morse-code = Morsezeichen
vorsorge-morse-bedeutung = Bedeutung
vorsorge-morse-betriebszeichen-hinweis = Betriebszeichen gibt man ohne Pause zwischen den Buchstaben. Ins Umsetzer-Feld schreibst du sie in spitzen Klammern, zum Beispiel <KA>.
vorsorge-morse-sos-titel = SOS
vorsorge-morse-sos-text = SOS sind nicht drei Buchstaben mit Pausen, sondern ein zusammenhängendes Zeichen: dreimal kurz, dreimal lang, dreimal kurz, ohne Pause dazwischen. Man wiederholt es, bis jemand antwortet.
vorsorge-morse-zeiten = Längen und Pausen
vorsorge-morse-zeiten-text = Ein Strich ist so lang wie drei Punkte. Zwischen den Teilen eines Zeichens ist eine Pause von einem Punkt, zwischen Zeichen drei Punkte, zwischen Wörtern sieben Punkte.
vorsorge-morse-kurz = kurz
vorsorge-morse-lang = lang
vorsorge-morse-quelle = ITU-R M.1677-1 „International Morse code“ (10/2009) für Buchstaben, Ziffern, Satz- und Betriebszeichen. Umlaute, ß, Ch und SOS stehen dort nicht; sie stammen aus Wikipedia „Morsecode“.
vorsorge-morse-quelle-url = https://www.itu.int/dms_pubrec/itu-r/rec/m/R-REC-M.1677-1-200910-I!!PDF-E.pdf und https://de.wikipedia.org/wiki/Morsecode
vorsorge-morse-bez-ka = Startzeichen (vor jeder Aussendung)
vorsorge-morse-bez-ar = Ende der Nachricht (gleicher Code wie +)
vorsorge-morse-bez-bt = Pause, Trennzeichen (gleicher Code wie =)
vorsorge-morse-bez-ve = Verstanden
vorsorge-morse-bez-sk = Ende des Verkehrs („Ende der Arbeit“)
vorsorge-morse-bez-hh = Irrung, Fehler (acht Punkte)
vorsorge-morse-bez-sos = Notzeichen (internationaler Seenotruf)
vorsorge-morse-bez-k = Aufforderung zum Senden (gleicher Code wie K)
vorsorge-morse-bez-as = Warten

### Trainer

vorsorge-trainer-titel = Trainer
vorsorge-trainer-text = Übe die Zeichen mit Ton oder Blinklicht. Der Trainer läuft nur mit JavaScript im Browser; ohne ihn bleiben Tabelle und Umsetzer nutzbar.
vorsorge-trainer-uebung = Übung
vorsorge-trainer-hoeren = Hören und Sehen: Zeichen erkennen
vorsorge-trainer-lesen = Lesen: Zeichen zum Muster finden
vorsorge-trainer-morsen = Morsen: Muster zum Zeichen eintippen
vorsorge-trainer-menge = Zeichen
vorsorge-trainer-buchstaben = Buchstaben
vorsorge-trainer-ziffern = Ziffern
vorsorge-trainer-beides = Buchstaben und Ziffern
vorsorge-trainer-tempo = Tempo
vorsorge-trainer-tempo-langsam = langsam
vorsorge-trainer-tempo-mittel = mittel
vorsorge-trainer-tempo-schnell = zügig
vorsorge-trainer-ton = Mit Ton
vorsorge-trainer-kein-ton = Dieser Browser kann keinen Ton ausgeben; es gibt nur das Blinklicht.
vorsorge-trainer-weiter = Nächstes Zeichen
vorsorge-trainer-nochmal = Nochmal
vorsorge-trainer-pruefen = Prüfen
vorsorge-trainer-antwort = Deine Antwort
vorsorge-trainer-start = Drück „Nächstes Zeichen“, um anzufangen.
vorsorge-trainer-aufgabe-hoeren = Welches Zeichen war das? Mit „Nochmal“ kannst du es wiederholen.
vorsorge-trainer-aufgabe-lesen = Welches Zeichen gehört zu diesem Muster?
vorsorge-trainer-aufgabe-morsen = Gib das Muster ein: Punkt für kurz, Strich für lang, zum Beispiel .-
vorsorge-trainer-richtig = Richtig.
vorsorge-trainer-falsch = Nicht ganz. Gesucht war { $z } ({ $muster }).
vorsorge-trainer-leer = Trag erst eine Antwort ein.
vorsorge-trainer-stand = { $richtig } von { $gesamt } richtig

### Frequenzen und Regeln

vorsorge-freq-titel = Frequenzen und Regeln
vorsorge-freq-text = Zum Nachschlagen: Funkgeräte, die man in Deutschland ohne Anmeldung und ohne Prüfung benutzen darf, mit den wichtigsten Angaben. Zu jeder Tabelle steht die Quelle mit dem Tag der Prüfung. Was sich nicht sicher belegen ließ, steht hier nicht.
vorsorge-freq-hinweis-recht = Das ist keine Rechtsberatung. Regeln können sich ändern; maßgeblich sind die Allgemeinzuteilungen der Bundesnetzagentur in der jeweils gültigen Fassung (https://www.bundesnetzagentur.de/allgemeinzuteilungen). Benutze nur zugelassene Geräte (CE-Kennzeichen) und halte dich an die dort genannten Grenzen für Leistung und Betriebsart.
vorsorge-freq-angabe = Angabe
vorsorge-freq-wert = Wert
vorsorge-freq-kanal = Kanal

vorsorge-freq-pmr-titel = PMR446
vorsorge-freq-pmr-intro = Kleine Handfunkgeräte, wie man sie im Elektromarkt findet; gedacht für Gruppen auf kurze Entfernung.
vorsorge-freq-pmr-1 = Frequenzbereich | 446,0 bis 446,2 MHz
vorsorge-freq-pmr-2 = Sendeleistung | höchstens 0,5 W (ERP)
vorsorge-freq-pmr-3 = Geräte | tragbare Handfunkgeräte, die nur mit eingebauter Antenne arbeiten; kein Betrieb als Basisstation oder Repeater, nur direkt von Gerät zu Gerät
vorsorge-freq-pmr-4 = Anmeldung | Allgemeinzuteilung: keine Anmeldung nötig
vorsorge-freq-pmr-5 = Gültigkeit der Zuteilung | bis 31.12.2035
vorsorge-freq-pmr-6 = Störungen | Das Band wird von anderen mitgenutzt; es gibt keinen Schutz vor Störungen
vorsorge-freq-pmr-kanaele = Die 16 Kanäle für analoge Geräte (Mittenfrequenz in MHz, Abstand 12,5 kHz)
vorsorge-freq-pmr-quelle = Bundesnetzagentur, Verfügung 91/2025 (Allgemeinzuteilung für Geräte geringer Reichweite, November 2025): https://www.bundesnetzagentur.de/DE/Fachthemen/Telekommunikation/Frequenzen/Allgemeinzuteilungen/_DL/vfg91_2025.pdf
vorsorge-freq-pmr-quelle-kanaele = Kanalfrequenzen: Wikipedia „PMR446“, https://de.wikipedia.org/wiki/PMR446 (die Verfügung nennt nur Bereich und Leistung).

vorsorge-freq-cb-titel = CB-Funk
vorsorge-freq-cb-intro = Der „Jedermannfunk“ im Bereich um 27 MHz, mit Handgerät, Fahrzeuggerät oder Station zu Hause. Die Reichweite schwankt stark.
vorsorge-freq-cb-1 = Kanäle | 80 Kanäle im Abstand von 10 kHz: Kanal 1 bis 40 von 26,965 bis 27,405 MHz, Kanal 41 bis 80 („nationaler Erweiterungsbereich“) von 26,565 bis 26,955 MHz
vorsorge-freq-cb-2 = Sendeleistung, FM (Kanal 1 bis 80) | höchstens 4 W (ERP)
vorsorge-freq-cb-3 = Sendeleistung, AM (Kanal 1 bis 40) | höchstens 4 W (ERP)
vorsorge-freq-cb-4 = Sendeleistung, SSB (Kanal 1 bis 40) | höchstens 12 W (PEP)
vorsorge-freq-cb-5 = Grenzwerte | Die Leistungsgrenzen gelten als Strahlungsleistung; ein Antennengewinn darf sie nicht überschreiten
vorsorge-freq-cb-6 = Anmeldung | Allgemeinzuteilung: keine Anmeldung nötig; die Geräte müssen den EU-Vorschriften entsprechen oder eine der früheren deutschen Kennzeichnungen tragen
vorsorge-freq-cb-7 = Nicht erlaubt | kommerzielle Nutzung, Dauersendungen, rundfunkähnliche Sendungen, Aussendungen ohne Nachrichteninhalt
vorsorge-freq-cb-8 = Kanal 41 bis 80 | Bei Störungen in Nachbarländern muss der Sendebetrieb dort auf Aufforderung der Bundesnetzagentur eingestellt werden; in bestimmten Grenzregionen sind ortsfeste Funkstellen auf diesen Kanälen nicht gestattet
vorsorge-freq-cb-9 = Gültigkeit der Zuteilung | bis 31.12.2030
vorsorge-freq-cb-10 = Störungen | Der Bereich 26,957 bis 27,283 MHz wird auch von anderen Geräten benutzt; es gibt keine Gewähr für Störungsfreiheit
vorsorge-freq-cb-brauch = Nach Brauch gilt Kanal 9 als Notrufkanal. Das ist keine Vorgabe der Zuteilung, und es ist nicht gesichert, dass jemand mithört.
vorsorge-freq-cb-kanaele = Kanal 1 bis 40 (Mittenfrequenz in MHz)
vorsorge-freq-cb-quelle = Bundesnetzagentur, Verfügung 21/2021 (Allgemeinzuteilung für den CB-Funk): https://www.bundesnetzagentur.de/DE/Fachthemen/Telekommunikation/Frequenzen/Allgemeinzuteilungen/_DL/MobilfunkDectWlanCBFunk/vfg21_2021.pdf
vorsorge-freq-cb-quelle-brauch = Kanal 9: Wikipedia „CB-Funk“, https://de.wikipedia.org/wiki/CB-Funk

vorsorge-freq-freenet-titel = Freenet
vorsorge-freq-freenet-intro = Handsprechfunk im 2-Meter-Band.
vorsorge-freq-freenet-1 = Frequenzbereich | 149,01875 bis 149,11875 MHz
vorsorge-freq-freenet-2 = Kanäle | 6 Kanäle mit 12,5 kHz (analog oder digital) und 12 digitale Kanäle mit 6,25 kHz
vorsorge-freq-freenet-3 = Sendeleistung | höchstens 1 W (ERP); im Grenzstreifen von 10 km zu Belgien und Polen höchstens 0,5 W
vorsorge-freq-freenet-4 = Geräte | nur Handsprechfunkgeräte mit eigener Stromversorgung; fest verbaute oder am Gerät aufgesteckte Antenne, keine externe Antenne; nur von Gerät zu Gerät, kein Repeater, kein Gateway
vorsorge-freq-freenet-5 = Dauer | Sendungen länger als 180 Sekunden gelten als Dauersendung und sind nicht erlaubt
vorsorge-freq-freenet-6 = Anmeldung | Allgemeinzuteilung: keine Anmeldung nötig
vorsorge-freq-freenet-7 = Gültigkeit der Zuteilung | vom 01.10.2025 bis 30.09.2035
vorsorge-freq-freenet-kanaele = Die 6 Kanäle mit 12,5 kHz (Mittenfrequenz in MHz)
vorsorge-freq-freenet-zaehlung = Die Zählung 1 bis 6 ist üblich, steht aber nicht in der Verfügung. Die 12 digitalen Kanäle mit 6,25 kHz stehen dort mit ihren Frequenzen.
vorsorge-freq-freenet-quelle = Bundesnetzagentur, Verfügung 45/2025 (Allgemeinzuteilung 149,01875 bis 149,11875 MHz): https://www.bundesnetzagentur.de/DE/Fachthemen/Telekommunikation/Frequenzen/Allgemeinzuteilungen/_DL/MobilfunkDectWlanCBFunk/vfg45_2025.pdf

vorsorge-freq-lpd-titel = LPD und SRD 433 MHz
vorsorge-freq-lpd-intro = Sehr schwache Funkgeräte im 433-MHz-Bereich. Dort arbeiten viele andere Geräte; als Notfunk sind sie daher nur eingeschränkt brauchbar.
vorsorge-freq-lpd-1 = Frequenzbereich | 433,05 bis 434,79 MHz
vorsorge-freq-lpd-2 = Sendeleistung | 1 mW (ERP); bis 10 mW (ERP), wenn nicht mehr als 10 % der Zeit gesendet wird; im Teilbereich 434,04 bis 434,79 MHz 10 mW (ERP) ohne Zeitgrenze bei höchstens 25 kHz Bandbreite
vorsorge-freq-lpd-3 = Zweck der Zuteilung | „Geräte mit geringer Reichweite für nicht näher spezifizierte Anwendungen“. Ob sich ein bestimmtes Gerät als Sprechfunkgerät betreiben lässt, steht dort nicht; prüfe die Angaben des Geräts und der Bundesnetzagentur
vorsorge-freq-lpd-4 = Störungen | Das Band wird von anderen Funkanwendungen mitgenutzt; es gibt keinen Schutz vor Störungen
vorsorge-freq-lpd-5 = Gültigkeit der Zuteilung | bis 31.12.2035
vorsorge-freq-lpd-quelle = Bundesnetzagentur, Verfügung 91/2025 (Allgemeinzuteilung für Geräte geringer Reichweite, November 2025): https://www.bundesnetzagentur.de/DE/Fachthemen/Telekommunikation/Frequenzen/Allgemeinzuteilungen/_DL/vfg91_2025.pdf

vorsorge-freq-ama-titel = Amateurfunk
vorsorge-freq-ama-text = Senden im Amateurfunk darf nur, wer eine Prüfung bestanden und eine Zulassung mit Rufzeichen hat. Deshalb stehen hier keine Frequenzen. Zum Amateurfunk gehört auch die Hilfe in Not- und Katastrophenfällen (Notfunk); organisiert wird sie von den Funkamateuren selbst. Wer dabei sein möchte, fragt bei einem Amateurfunkverein in der Nähe.
vorsorge-freq-ama-quelle = Wikipedia „Amateurfunk“, https://de.wikipedia.org/wiki/Amateurfunk

vorsorge-freq-radio-titel = Radio im Notfall
vorsorge-freq-radio-text = Ein Radio mit UKW-Empfang, das ohne Steckdose läuft (Batterien, Kurbel oder Akku), ist oft der einfachste Weg, Durchsagen zu hören. Lege Ersatzbatterien dazu. Welche Sender bei dir Durchsagen bringen, erfährst du bei deiner Gemeinde oder beim Katastrophenschutz; schreib sie dir auf. Frequenzen nennt dieses Modul nicht.

## Garten
# Alles in diesem Abschnitt ist ein ENTWURF und fachlich noch nicht geprüft.
# Die Zeiträume stehen in crates/funkloch-vorsorge/daten/garten.toml, jede Phase mit ihren Quellen.

vorsorge-monate = Januar, Februar, März, April, Mai, Juni, Juli, August, September, Oktober, November, Dezember
vorsorge-monate-kurz = Jan, Feb, Mär, Apr, Mai, Jun, Jul, Aug, Sep, Okt, Nov, Dez
vorsorge-garten-titel = Garten
vorsorge-garten-text = Ein Kalender für den Gemüsegarten: Wann man vorzieht, aussät, pflanzt und erntet. Der Kalender zeigt nur an und speichert nichts. Alles hier ist ein Entwurf und noch nicht fachlich geprüft.
vorsorge-garten-richtwert = Richtwerte für mildes bis mittleres Klima in Mitteleuropa; in rauen Lagen und Höhenlagen später, Spätfröste beachten; maßgeblich sind die Angaben auf der Saatguttüte.
vorsorge-garten-nav-label = Garten
vorsorge-garten-nav-monat = Dieser Monat
vorsorge-garten-nav-kalender = Kalender
vorsorge-garten-monat-feld = Monat
vorsorge-garten-anzeigen = Anzeigen
vorsorge-garten-im-monat = Im { $monat } steht an
vorsorge-garten-nichts = In diesem Monat nichts.
vorsorge-garten-bis = bis
vorsorge-garten-ganzjaehrig = das ganze Jahr
vorsorge-garten-legende = Zeichen
vorsorge-garten-kalender-text = Alle Kulturen und Monate auf einen Blick. Jedes Zeichen steht für eine Phase; die Legende erklärt sie. Auf einem schmalen Bildschirm steht stattdessen eine Liste je Kultur, gedruckt wird die Tabelle im Querformat.
vorsorge-garten-spalte-kultur = Kultur
vorsorge-garten-hinweise = Hinweise und Quellen je Kultur
vorsorge-garten-quellen-kurz = Quellen:
vorsorge-garten-quellen = Quellen
vorsorge-garten-quellen-text = Die Zeiträume stammen aus diesen Quellen. Wo sie sich widersprechen, gilt für Vorziehen, Aussaat und Pflanzen der spätere Beginn, für die Ernte jeder Monat, den eine Quelle nennt. Angaben in Halbmonaten oder als Grafik sind auf ganze Monate gerundet.
vorsorge-garten-abruf = Abruf: { $datum }
vorsorge-garten-haltbar = Zum Haltbarmachen (Einkochen, Einmachen, Fermentieren) brauchst du geprüfte Anleitungen: Dabei gibt es echte Gesundheitsrisiken, zum Beispiel Botulismus. Dieses Modul erklärt das nicht.
vorsorge-phase-vorziehen = Vorziehen
vorsorge-phase-aussaat = Aussaat ins Freiland
vorsorge-phase-pflanzen = Pflanzen
vorsorge-phase-ernte = Ernte
vorsorge-phase-kurz-vorziehen = Vorziehen
vorsorge-phase-kurz-aussaat = Aussaat
vorsorge-phase-kurz-pflanzen = Pflanzen
vorsorge-phase-kurz-ernte = Ernte
vorsorge-phase-vorziehen-text = Jungpflanzen vor dem Pflanzen anziehen (Fensterbank, Frühbeet oder Anzuchtbeet)
vorsorge-phase-aussaat-text = Samen direkt ins Beet säen
vorsorge-phase-pflanzen-text = Jungpflanzen, Knollen oder Zehen ins Beet setzen
vorsorge-phase-ernte-text = Ernten

# Suche (GET /api/search): Auszüge der Gartenkulturen
vorsorge-suche-aussaat = Aussaat
vorsorge-suche-ernte = Ernte
vorsorge-suche-monate = Jan Feb Mär Apr Mai Jun Jul Aug Sep Okt Nov Dez
