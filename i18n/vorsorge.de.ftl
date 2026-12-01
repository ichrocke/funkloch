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
vorsorge-start-text = Vier einfache Werkzeuge, um in Ruhe vorzubereiten, was man im Ernstfall braucht. Papier hilft, wenn der Akku leer ist: Listen lassen sich drucken.
vorsorge-start-daten = Deine Daten liegen als einfache Textdateien im Datenordner. Du kannst sie mit jedem Editor lesen, ändern und sichern.
vorsorge-folgt = Kommt noch.
vorsorge-bereich-checklisten = Checklisten
vorsorge-bereich-checklisten-text = Listen zum Abhaken – aus Vorlagen oder ganz eigene.
vorsorge-bereich-vorrat = Vorräte
vorsorge-bereich-vorrat-text = Was ist da, wo liegt es, und wie lange ist es haltbar?
vorsorge-bereich-wasser = Wasser-Rechner
vorsorge-bereich-wasser-text = Wie viel Wasser brauchen wir für einige Tage?
vorsorge-bereich-energie = Energie-Rechner
vorsorge-bereich-energie-text = Wie lange reichen Akku, Powerbank oder Stromerzeuger?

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
vorsorge-vorlagen-text = Kurze Listen zum Übernehmen. Sie sind ein Entwurf und noch nicht fachlich geprüft.
vorsorge-vorlage-hinweis = Diese Vorlage ist ein Entwurf und noch nicht fachlich geprüft. Sie ist ein Anfang, keine vollständige Liste: Passe sie an deinen Haushalt an.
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
vorsorge-vorrat-unlesbar = Die Datei mit den Vorräten lässt sich nicht lesen:
vorsorge-vorrat-unlesbar-text = An der Datei wird nichts überschrieben. Öffne sie mit einem Texteditor und behebe die genannte Stelle; danach die Seite neu laden.

## Rechner (gemeinsam)

vorsorge-rechnen = Rechnen
vorsorge-rechnung = So wurde gerechnet
vorsorge-rechner-unvollstaendig = Bitte alle Felder ausfüllen.
vorsorge-tage = { $tage } Tage
vorsorge-stunden = { $stunden } Stunden
vorsorge-stunden-je-tag = { $stunden } Stunden je Tag
vorsorge-wh-je-tag = { $wh } Wh je Tag

## Wasser-Rechner

vorsorge-wasser-text = Wie viel Wasser braucht dein Haushalt für einige Tage? Trinken und Kochen sind getrennt von der Hygiene gerechnet.
vorsorge-rechner-personen = Personen
vorsorge-rechner-tage = Tage
vorsorge-rechner-trinken = Trinken und Kochen (Liter je Person und Tag)
vorsorge-rechner-hygiene = Hygiene (Liter je Person und Tag)
vorsorge-wasser-bedarf = Bedarf
vorsorge-wasser-bedarf-text = für { $personen } Personen und { $tage } Tage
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
vorsorge-wasser-richtwert-text = Die Liter je Person und Tag sind Richtwerte, keine amtliche Vorgabe und keine medizinische Empfehlung. Der Bedarf hängt von Wetter, Alter, Gesundheit und Tätigkeit ab. Stell die Werte so ein, wie es für deinen Haushalt passt.
vorsorge-wasser-abkochen = Wasser, bei dem du nicht sicher bist, vor dem Trinken abkochen. Mehr dazu steht im Notfall-Paket (Funkloch Wiki).

## Energie-Rechner

vorsorge-energie-text = Wie viel Strom brauchen deine wichtigsten Geräte am Tag, und wie lange reichen Akku, Powerbank oder Stromerzeuger?
vorsorge-energie-geraete = Geräte
vorsorge-energie-geraete-leer = Noch kein Gerät eingetragen.
vorsorge-energie-geraet = Gerät
vorsorge-energie-watt = Watt
vorsorge-energie-stunden = Stunden je Tag
vorsorge-energie-wh = Wattstunden je Tag
vorsorge-energie-geraet-neu = Gerät eintragen
vorsorge-energie-watt-hilfe = Die Watt-Angabe steht auf dem Typenschild oder Netzteil des Geräts.
vorsorge-energie-bedarf-text = brauchen alle Geräte zusammen je Tag (Watt × Stunden je Tag)
vorsorge-energie-unlesbar = Die Datei mit den Geräten lässt sich nicht lesen:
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
vorsorge-energie-verluste = Das ist eine Abschätzung. In der Praxis sind die Verluste oft höher als der Abschlag: beim Wandeln und Laden, bei Kälte und bei älteren Akkus. Plane lieber mit Reserve.
vorsorge-energie-erzeuger-hinweis = Der Verbrauch eines Stromerzeugers hängt von der Last ab; die Angabe des Herstellers gilt für eine bestimmte Auslastung. Stromerzeuger mit Verbrennungsmotor nur im Freien betreiben.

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
vorsorge-fehler-unlesbar =Die Datei lässt sich nicht lesen: { $grund }
vorsorge-fehler-datei = Fehler beim Lesen oder Schreiben: { $grund }
