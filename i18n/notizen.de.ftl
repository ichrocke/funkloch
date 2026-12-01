# Funkloch Notizen – deutsche Oberflächentexte (Fluent-Format, https://projectfluent.org)
#
# Regeln wie in de.ftl: „du“-Form, kurze Sätze, einfache Wörter.
# Neue Sprachen: Datei kopieren (z. B. notizen.en.ftl) und alle Texte übersetzen.
# Die Schlüssel (links vom =) dürfen nicht geändert werden.
# Schlüssel mit js- braucht das Skript im Browser; { $… } dort bitte stehen lassen.

## Allgemein

notizen-name = Funkloch Notizen
notizen-seitentitel = { $titel } – Funkloch Notizen
notizen-fuss = Funkloch Notizen { $version } · Alles bleibt auf diesem Gerät.
notizen-schriften = Schriften: Barlow, Barlow Condensed und JetBrains Mono (SIL Open Font License 1.1). Lizenztexte:
notizen-zeit-utc = { $zeit } UTC

## Liste

notizen-liste-titel = Notizen
notizen-neu = Neue Notiz
notizen-vorlagen-titel = Mit einer Vorlage beginnen
notizen-vorlage-leer-titel = Leere Notiz
notizen-vorlage-leer-beschreibung = Ohne Vorlage von vorn beginnen.
notizen-vorlage-notfallkontakte-titel = Notfallkontakte
notizen-vorlage-notfallkontakte-beschreibung = Wen du im Ernstfall erreichen willst: Familie, Nachbarn, Ärzte, Arbeit.
notizen-vorlage-kommunikationsplan-titel = Kommunikationsplan
notizen-vorlage-kommunikationsplan-beschreibung = Treffpunkte, feste Meldezeiten und was gilt, wenn niemand erreichbar ist.
notizen-vorlage-lagebuch-titel = Lagebuch { $datum }
notizen-vorlage-lagebuch-beschreibung = Ein Protokoll mit Zeitpunkt, Beobachtung und Entscheidung.
notizen-vorlage-gesundheit-titel = Gesundheit im Haushalt
notizen-vorlage-gesundheit-beschreibung = Merkliste zum Selbstausfüllen: Medikamente, Vorrat, Allergien, Hausarzt.
notizen-vorlage-dokumente-titel = Wichtige Dokumente
notizen-vorlage-dokumente-beschreibung = Wo Ausweise, Versicherungen, Verträge und Schlüssel liegen.
notizen-suche-label = Notizen durchsuchen
notizen-suche-platzhalter = Suchen in Titel und Text
notizen-suche-knopf = Suchen
notizen-suche-zuruecksetzen = Alle Notizen zeigen
notizen-anzahl = { $anzahl ->
        [0] keine Notizen
        [one] eine Notiz
       *[other] { $anzahl } Notizen
    }
notizen-treffer = { $anzahl ->
        [0] nichts gefunden für „{ $suche }“
        [one] eine Notiz passt zu „{ $suche }“
       *[other] { $anzahl } Notizen passen zu „{ $suche }“
    }
notizen-nichts-gefunden = Keine Notiz passt zu deiner Suche.
notizen-leer = Hier ist noch nichts.
notizen-leer-hinweis = Leg mit „Neue Notiz“ deine erste Notiz an. Sie wird als Textdatei auf diesem Gerät gespeichert.
notizen-leer-nur-lesen = Es gibt noch keine Notizen.
notizen-papierkorb-link = Papierkorb ({ $anzahl })
notizen-ordner = Deine Notizen liegen als Textdateien in
notizen-ordner-hinweis = Du kannst sie auch mit jedem Texteditor öffnen. Änderungen siehst du hier beim nächsten Laden.
notizen-nur-lesen-hinweis = Nur lesen: Hier kannst du Notizen ansehen, aber nicht ändern.

## Eine Notiz

notizen-zurueck = Alle Notizen
notizen-zurueck-zur-notiz = Zurück zur Notiz
notizen-geaendert = Geändert
notizen-bearbeiten = Bearbeiten
notizen-umbenennen = Umbenennen
notizen-herunterladen = Herunterladen
notizen-loeschen = Löschen
notizen-leerer-text = Diese Notiz ist noch leer.
notizen-datei = Datei:
notizen-kein-utf8 = Diese Datei ist nicht als UTF-8 gespeichert. Du kannst sie hier lesen, ändern aber nur in einem Texteditor.
notizen-gespeichert = Gespeichert.

## Bearbeiten

notizen-bearbeiten-titel = „{ $titel }“ bearbeiten
notizen-titel-label = Titel
notizen-text-label = Text
notizen-text-hilfe = Tipps: # Überschrift · - Liste · - [ ] Aufgabe · **fett** · *kursiv* · [Name](Andere Notiz.md) verweist auf eine Notiz.
notizen-anlegen = Anlegen
notizen-speichern = Speichern
notizen-trotzdem-speichern = Trotzdem speichern (ersetzt die andere Fassung)
notizen-abbrechen = Abbrechen
notizen-konflikt = Diese Notiz wurde inzwischen geändert – in einem anderen Fenster oder mit einem anderen Programm. Deine Fassung ist deshalb noch nicht gespeichert.
notizen-konflikt-was-tun = Deine Fassung steht unten. Sichere sie als neue Notiz oder sieh dir zuerst die aktuelle Fassung an.
notizen-als-neue = Meine Fassung als neue Notiz sichern
notizen-aktuelle-oeffnen = Aktuelle Fassung ansehen
notizen-meine-fassung = { $titel } (meine Fassung)

## Umbenennen und Löschen

notizen-umbenennen-titel = Notiz umbenennen
notizen-umbenennen-hinweis = Der Dateiname ändert sich mit. Bisher:
notizen-loeschen-frage = „{ $titel }“ in den Papierkorb legen?
notizen-loeschen-hinweis = Du kannst sie später aus dem Papierkorb zurückholen.
notizen-in-papierkorb = In den Papierkorb
notizen-geloescht = „{ $titel }“ liegt jetzt im Papierkorb.
notizen-rueckgaengig = Rückgängig

## Papierkorb

notizen-papierkorb = Papierkorb
notizen-papierkorb-hinweis = Gelöschte Notizen bleiben hier, bis du den Papierkorb leerst.
notizen-papierkorb-leer = Der Papierkorb ist leer.
notizen-zurueck-papierkorb = Zum Papierkorb
notizen-im-papierkorb = Liegt im Papierkorb.
notizen-wiederherstellen = Zurückholen
notizen-wiederhergestellt = „{ $titel }“ ist wieder da.
notizen-leeren = Papierkorb leeren …
notizen-leeren-frage = { $anzahl ->
        [one] Eine Notiz endgültig löschen?
       *[other] { $anzahl } Notizen endgültig löschen?
    }
notizen-leeren-hinweis = Das lässt sich nicht rückgängig machen.
notizen-endgueltig = Endgültig löschen
notizen-geleert = Der Papierkorb ist jetzt leer.

## Fehler

notizen-fehler-titel = Das hat nicht geklappt
notizen-fehler-nicht-gefunden = Diese Notiz gibt es nicht (mehr). Vielleicht wurde sie gelöscht oder umbenannt.
notizen-fehler-weg = Diese Notiz gibt es nicht mehr. Dein Text ist nicht verloren: Lege ihn hier als neue Notiz an.
notizen-fehler-nur-lesen = Hier kannst du Notizen nur lesen.
notizen-fehler-sicherheit = Die Anfrage kam nicht von dieser Seite und wurde deshalb abgelehnt. Lade die Seite neu und versuch es noch einmal.
notizen-fehler-veraltet = Diese Seite war veraltet (Funkloch Notizen wurde inzwischen neu gestartet). Gespeichert ist noch nichts. Dein Text steht unten – drück einfach noch einmal auf den Knopf.
notizen-fehler-zu-gross = Die Notiz ist zu groß (höchstens 2 MB).
notizen-fehler-speichern = Speichern ging nicht: { $grund }
notizen-fehler-lesen = Lesen ging nicht: { $grund }
notizen-fehler-seite = Diese Seite gibt es nicht.
notizen-fehler-anfrage = Die Anfrage war ungültig.

## Skript im Browser

js-gespeichert = Gespeichert
js-ungespeichert = Nicht gespeichert
js-speichert = Speichert …
js-zeitstempel = Eintrag mit Zeitstempel anfügen
js-fehler = Speichern ging nicht. Neuer Versuch beim nächsten Tippen.
js-konflikt = Inzwischen woanders geändert. Drück „Speichern“, um zu entscheiden.
js-weg = Die Notiz gibt es nicht mehr. Drück „Speichern“, um deinen Text zu sichern.
js-veraltet = Seite veraltet. Drück „Speichern“, dein Text bleibt erhalten.
js-heute = heute { $zeit }
js-gestern = gestern { $zeit }
js-filter = { $anzahl } von { $gesamt }
