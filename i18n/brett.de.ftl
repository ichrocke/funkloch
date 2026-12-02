# Funkloch Brett – deutsche Oberflächentexte (Fluent-Format, https://projectfluent.org)
#
# Regeln wie in de.ftl: „du“-Form, kurze Sätze, einfache Wörter.
# Neue Sprachen: Datei kopieren (z. B. brett.en.ftl) und alle Texte übersetzen.
# Die Schlüssel (links vom =) dürfen nicht geändert werden.

## Allgemein

brett-name = Funkloch Brett
brett-seitentitel = { $titel } – Funkloch Brett
brett-fuss = Funkloch Brett { $version } · Gespeichert auf dem Rechner mit Funkloch.
brett-schriften = Schriften: Barlow, Barlow Condensed und JetBrains Mono (SIL Open Font License 1.1). Lizenztexte:
brett-zeit-utc = { $zeit } UTC
brett-nav-brett = Brett
brett-nav-ablage = Dateien
brett-zurueck = Zurück zum Brett
brett-hinweis-offen = Alle im Netz können hier mitlesen, und die Verbindung ist nicht verschlüsselt. Bitte nichts Privates aushängen oder ablegen.
brett-nur-lesen-hinweis = Auf diesem Gerät kannst du nur lesen. Schreiben geht, wenn am Rechner mit Funkloch ein Zugangscode für die Freigabe gesetzt ist und du ihn eingibst.
brett-nur-lesen-modus = Das Brett läuft im Nur-Lesen-Modus: Aushängen, Hochladen und Entfernen sind gesperrt.

## Schwarzes Brett

brett-titel = Schwarzes Brett
brett-anzahl = { $anzahl ->
        [0] keine Aushänge
        [one] ein Aushang
       *[other] { $anzahl } Aushänge
    }
brett-feld-text = Aushang schreiben
brett-hilfe-text = Nur Text, höchstens { $zeichen } Zeichen.
brett-feld-von = Name (freiwillig)
brett-aushaengen = Aushängen
brett-ohne-namen = ohne Namen
brett-leer = Noch hängt nichts am Brett.
brett-leer-hinweis = Schreib oben den ersten Aushang, zum Beispiel wo es Wasser gibt oder wer Hilfe braucht.
brett-leer-nur-lesen = Sobald jemand etwas aushängt, steht es hier.
brett-ausgehaengt = Dein Aushang hängt am Brett.
brett-entfernt = Entfernt.
brett-entfernen = Entfernen
brett-altern = Aushänge, die älter als { $tage } Tage sind, werden ausgeblendet.
brett-entfernen-hinweis = Entferntes liegt im Datenordner unter „entfernt“ und kann dort von Hand zurückgeholt oder gelöscht werden.
brett-entfernen-nur-lokal = Entfernen geht nur am Rechner mit Funkloch.

## Dateiablage

brett-ablage-titel = Dateiablage
brett-ablage-anzahl = { $anzahl ->
        [0] keine Dateien
        [one] eine Datei, { $belegt } von { $max }
       *[other] { $anzahl } Dateien, { $belegt } von { $max }
    }
brett-feld-datei = Datei ablegen
brett-hochladen = Hochladen
brett-hilfe-datei = Höchstens { $groesse } je Datei.
brett-hochgeladen = Abgelegt als „{ $name }“.
brett-ablage-leer = Noch liegen hier keine Dateien.
brett-ablage-leer-hinweis = Abgelegte Dateien kann jeder im Netz herunterladen, zum Beispiel Fotos, Listen oder Pläne.
brett-ablage-nur-herunterladen = Dateien werden nur zum Herunterladen angeboten und nie im Browser geöffnet.

## Fehler

brett-fehler-titel = Das hat nicht geklappt
brett-fehler-anfrage = Diese Anfrage ist ungültig.
brett-fehler-seite = Diese Seite gibt es nicht.
brett-fehler-nicht-gefunden = Das gibt es nicht (mehr).
brett-fehler-nur-lesen = Hier kannst du nur lesen.
brett-fehler-nur-lokal = Entfernen geht nur direkt am Rechner mit Funkloch.
brett-fehler-sicherheit = Abgelehnt: Die Anfrage kam nicht von dieser Seite. Lade die Seite neu und versuch es noch einmal.
brett-fehler-leer = Der Aushang ist leer.
brett-fehler-zu-lang = Der Aushang ist zu lang (höchstens { $zeichen } Zeichen).
brett-fehler-voll = Das Brett ist voll. Am Rechner mit Funkloch können alte Aushänge entfernt werden.
brett-fehler-kein-platz = Auf dem Datenträger ist kein Platz mehr.
brett-fehler-speichern = Speichern ging nicht: { $grund }
brett-fehler-keine-datei = Bitte wähle zuerst eine Datei aus.
brett-fehler-datei-zu-gross = Die Datei ist zu groß (höchstens { $groesse }).
brett-fehler-ablage-voll = Die Ablage ist voll (höchstens { $groesse } zusammen). Am Rechner mit Funkloch können Dateien entfernt werden.
brett-fehler-abgebrochen = Das Hochladen wurde abgebrochen. Bitte versuch es noch einmal.

# Suche (GET /api/search, Titel der Treffer)
brett-suche-aushang = Aushang
brett-suche-aushang-von = Aushang von { $name }
