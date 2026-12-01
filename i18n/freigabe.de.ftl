# Funkloch Freigabe – deutsche Oberflächentexte (Fluent-Format, https://projectfluent.org)
#
# Regeln wie in de.ftl: „du“-Form, kurze Sätze, einfache Wörter.
# Neue Sprachen: Datei kopieren (z. B. freigabe.en.ftl) und alle Texte übersetzen.
# Die Schlüssel (links vom =) dürfen nicht geändert werden.

## Allgemein

freigabe-marke = Funkloch
freigabe-titel = Funkloch im Netz
zur-uebersicht = Zur Übersicht
abmelden = Abmelden

size-bytes = { $value } Byte
size-kb = { $value } KB
size-mb = { $value } MB
size-gb = { $value } GB
size-tb = { $value } TB

## Startseite

start-intro = Das bietet dieses Gerät gerade im Heimnetz an. Tippe auf einen Eintrag.
start-leer = Gerade ist nichts freigegeben.
start-leer-hinweis = Starte auf dem Gerät mit Funkloch ein Programm, zum Beispiel Funkloch Wiki. Dann erscheint es hier.
start-nur-lesen = nur ansehen, Ändern braucht einen Zugangscode
start-dateien = Dateien
start-dateien-hinweis = nur ansehen und herunterladen
start-geraet-titel = Dieses Gerät
start-geraet = Die Seiten kommen von „{ $name }“.
start-geraet-ohne-name = Die Seiten kommen von dem Gerät, auf dem Funkloch läuft.
start-adressen = Andere Geräte im selben Netz öffnen:
start-adressen-ip = Falls der Name nicht geht, nimm die Zahlen-Adresse:
start-schriften = Schriften unter der SIL Open Font License 1.1:
start-hinweis-netz = Nur für dein Heimnetz gedacht. Die Verbindung ist nicht verschlüsselt.

## Anmeldung

anmelden-titel = Zugangscode
anmelden-text = Diese Seiten sind mit einem Code geschützt. Du findest ihn im Funkloch-Launcher auf dem Gerät, das sie anbietet.
anmelden-feld = Code
anmelden-knopf = Weiter
anmelden-falsch = Der Code stimmt nicht. Versuch es noch einmal.
anmelden-gesperrt = Zu viele falsche Versuche. Warte { $sekunden } Sekunden und versuch es dann noch einmal.

## Dateien

dateien-titel = Dateien
dateien-leer = Dieser Ordner ist leer.
dateien-name = Name
dateien-groesse = Größe
dateien-datum = Datum
dateien-hoch = Eine Ebene höher
dateien-ordner = Ordner

## Fehlerseiten

fehler-dienst-titel = { $name } antwortet nicht
fehler-dienst-text = Vielleicht wurde es auf dem Gerät beendet. Starte es dort im Funkloch-Launcher neu und lade diese Seite dann noch einmal.
fehler-zeit-titel = { $name } braucht zu lange
fehler-zeit-text = Versuch es gleich noch einmal.
fehler-nicht-gefunden-titel = Nicht gefunden
fehler-nicht-gefunden = Diese Seite gibt es hier nicht.
fehler-abgelehnt-titel = Zugriff abgelehnt
fehler-quelle = Funkloch antwortet nur Geräten aus dem Heimnetz.
fehler-host = Öffne diese Seite über die Zahlen-Adresse des Geräts, zum Beispiel { $beispiel }
fehler-methode = Das geht hier nicht. Dateien kannst du nur ansehen und herunterladen.
fehler-nur-lesen-titel = { $name } ist nur zum Ansehen freigegeben
fehler-nur-lesen = Ändern geht von diesem Gerät aus nicht, weil beim Freigeben kein Zugangscode gesetzt ist. Setze im Funkloch-Launcher auf dem anbietenden Gerät einen Zugangscode, dann kannst du hier auch ändern.
fehler-zu-gross = Die Anfrage ist zu groß.
fehler-ausgelastet = Gerade sind zu viele Anfragen offen. Versuch es gleich noch einmal.
fehler-anfrage = Diese Adresse ist ungültig.
