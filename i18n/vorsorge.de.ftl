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
vorsorge-fehler-unlesbar = Die Datei lässt sich nicht lesen: { $grund }
vorsorge-fehler-datei = Fehler beim Lesen oder Schreiben: { $grund }
