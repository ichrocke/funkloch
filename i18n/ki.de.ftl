# Funkloch KI – deutsche Oberflächentexte (Fluent-Format, https://projectfluent.org)
#
# Regeln wie in de.ftl: „du“-Form, kurze Sätze, einfache Wörter.
# Neue Sprachen: Datei kopieren (z. B. ki.en.ftl) und alle Texte übersetzen.
# Die Schlüssel (links vom =) dürfen nicht geändert werden.
# Texte mit { $… } werden im Browser ergänzt; die Platzhalter bitte stehen lassen.

## Seite

ki-titel = Funkloch KI
ki-hinweis = Läuft vollständig auf diesem Gerät. Antworten können falsch sein – besonders bei Gesundheit, Recht und Notfällen. Im Zweifel nachschlagen.
ki-modell-wahl = Sprachmodell
ki-stil-wahl = Antworten
stil-knapp = Knapp
stil-normal = Normal
stil-kreativ = Freier formuliert
ki-grafik-wahl = Grafikkarte
grafik-auto = Automatisch
grafik-aus = Aus (nur Prozessor)
ki-grafik-erzwungen = Abgeschaltet mit FUNKLOCH_GRAFIKKARTE=aus
ki-grafik-rueckfall = Die Grafikkarte ließ sich nicht benutzen. Die KI rechnet deshalb auf dem Prozessor, das ist langsamer. Passiert das öfter, stell oben „Grafikkarte“ auf „Aus“.
ki-neu = Neue Unterhaltung
ki-du = Du
ki-ki = Funkloch KI
ki-eingabe-label = Deine Frage
ki-eingabe-platzhalter = Frag etwas …
ki-senden = Senden
ki-abbrechen = Abbrechen
ki-kopieren = Kopieren
ki-kopiert = Kopiert
ki-speichern = Unterhaltung speichern
ki-nicht-gespeichert = Die Unterhaltung wird nicht gespeichert. Sie ist weg, wenn du die Seite schließt oder Funkloch KI beendest.
ki-lizenzen = Lizenzen
ki-leer = Lade zuerst ein Sprachmodell im Katalog.
ki-leer-fern = Der KI-Server unter { $adresse } bietet gerade kein Sprachmodell an.
ki-bereit = Stell eine Frage. Die erste Antwort dauert etwas länger, weil das Sprachmodell erst geladen wird.
ki-wiki = Mit Wikipedia nachschlagen
ki-quellen = Nachgeschlagen in Wikipedia (Funkloch Wiki):
ki-enter-hinweis = Enter sendet, Umschalt+Enter macht eine neue Zeile.
ki-datei-kopf = Unterhaltung mit Funkloch KI
ki-datei-modell = Sprachmodell: { $modell }
ki-datei-hinweis = Antworten können falsch sein. Im Zweifel nachschlagen.

## Zustand

ki-laedt = Sprachmodell wird geladen …
ki-laedt-zeit = { $sekunden } s
ki-laedt-lange = Beim ersten Mal kann das eine Minute dauern, von einem USB-Stick auch länger.
ki-denkt = Denkt nach …
ki-schreibt = Schreibt …
ki-abgebrochen = Abgebrochen.
ki-gekuerzt = Die Antwort wurde hier gekürzt. Stell „Antworten“ auf „Normal“ oder frag nach dem Rest.
ki-belegt = Gerade wird schon eine Antwort geschrieben, vielleicht in einem anderen Fenster. Warte kurz oder brich sie dort ab.
ki-fern = Benutzt den KI-Server unter { $adresse }.

## Arbeitsspeicher (vor dem Laden)

ram-knapp = Gerade sind nur etwa { $frei } Arbeitsspeicher frei. „{ $modell }“ braucht etwa { $bedarf }. Schließe andere Programme, sonst kann dein Rechner sehr langsam werden.
ram-zu-gross = „{ $modell }“ braucht etwa { $bedarf } Arbeitsspeicher, dein Rechner hat { $gesamt }. Das reicht nicht: Der Rechner würde sehr langsam oder das Programm stürzt ab. Nimm besser ein kleineres Sprachmodell.
ram-trotzdem = Trotzdem laden
ram-lieber-nicht = Nicht laden
ram-bedarf = braucht etwa { $bedarf } Arbeitsspeicher

## Hinweise zur Unterhaltung

hinweis-wiki-nichts = In Wikipedia wurde dazu nichts Passendes gefunden. Die Antwort kommt nur aus dem Sprachmodell.
hinweis-verlauf-gekuerzt = Die Unterhaltung ist lang geworden. Der Anfang wird nicht mehr berücksichtigt. Für ein neues Thema: „Neue Unterhaltung“.

## Fehler

fehler-programm-fehlt = Ein Teil von Funkloch KI fehlt (das Programm „llama-server“). Installiere Funkloch KI im Launcher neu.
fehler-start = Das Sprachmodell konnte nicht gestartet werden.
fehler-modell = Diese Modelldatei kann Funkloch KI nicht lesen. Sie ist beschädigt oder zu neu. Installiere das Paket im Launcher neu oder nimm ein anderes Sprachmodell.
fehler-speicher = Der Arbeitsspeicher hat nicht gereicht. Schließe andere Programme oder nimm ein kleineres Sprachmodell.
fehler-abgestuerzt = Das Sprachmodell ist abgestürzt. Schick deine Frage noch einmal, dann wird es neu geladen.
fehler-laden-dauert = Das Laden hat zu lange gedauert und wurde abgebrochen. Liegt das Sprachmodell auf einem langsamen USB-Stick? Probier es noch einmal.
fehler-windows-laufzeit = Unter Windows fehlt ein Bestandteil: „Microsoft Visual C++ Redistributable“ (x64). Installiere ihn von Microsoft und starte Funkloch KI neu.
fehler-bibliothek = Auf diesem Linux-System fehlt eine Bibliothek (meist „libgomp1“ oder OpenSSL 3). Installiere sie mit der Paketverwaltung und starte Funkloch KI neu.
fehler-verbindung = Die Verbindung zum Sprachmodell ist abgerissen.
fehler-fern = Der KI-Server unter { $adresse } antwortet nicht. Läuft er?
fehler-antwort = Das Sprachmodell hat einen Fehler gemeldet.
fehler-nicht-geladen = Das Sprachmodell ist noch nicht geladen.
fehler-anfrage = Die Anfrage war ungültig. Lade die Seite neu.
fehler-netz = Keine Verbindung zu Funkloch KI. Läuft das Programm noch?
fehler-details = Einzelheiten

## Seite „Lizenzen“

lizenzen-titel = Lizenzen und Quellen
lizenzen-zurueck = Zurück zum Chat
lizenzen-modelle-titel = Sprachmodelle
lizenzen-modelle-text = Die Sprachmodelle sind eigene Pakete aus dem Katalog. Ihre Lizenz steht dort und in der Modelldatei.
lizenzen-keine-modelle = Es ist kein Sprachmodell geladen.
lizenzen-modell-lizenz = Lizenz laut Modelldatei: { $lizenz }
lizenzen-modell-ohne = Die Modelldatei nennt keine Lizenz. Sieh im Katalog nach.
lizenzen-teile-titel = Mitgelieferte Programmteile
lizenzen-teile-text = Diese Bausteine stecken in Funkloch KI. Alle sind frei weitergebbar. Die vollständigen Lizenztexte stehen darunter.
lizenzen-volltexte = Lizenztexte
lizenzen-schriften = Schriften: Barlow, Barlow Condensed (© The Barlow Project Authors) und JetBrains Mono (© The JetBrains Mono Project Authors), beide unter der SIL Open Font License 1.1. Lizenztexte:
lizenzen-llama-fehlt = Die Lizenztexte von llama.cpp liegen nicht neben dem Programm (Entwicklungsversion).
lizenzen-datenschutz-titel = Datenschutz
lizenzen-datenschutz-text = Funkloch KI schickt nichts ins Internet. Deine Fragen und die Antworten bleiben auf diesem Gerät und werden nicht gespeichert.

## Fehlerseiten

fehler-nicht-gefunden = Diese Seite gibt es nicht.
fehler-host = Zugriff abgelehnt: Funkloch KI beantwortet nur Anfragen an diesen Rechner.

## Seite „Übersetzen“

ki-reiter-chat = Chat
ki-reiter-uebersetzen = Übersetzen
ue-titel = Übersetzen – Funkloch KI
ue-hinweis = Maschinelle Übersetzung: Sie kann Fehler enthalten. Verlass dich bei Wichtigem (Gesundheit, Recht, Behörden) nicht blind darauf.
ue-von = Von
ue-nach = Nach
ue-auto = Sprache erkennen
ue-gruppe-karte = Von der Modellkarte genannt
ue-gruppe-weitere = Weitere Sprachen
ue-weitere-hinweis = Diese Sprache nennt die Modellkarte nicht ausdrücklich. Das Ergebnis ist hier eher fehleranfällig, besonders mit dem kleinen Sprachmodell.
ue-tauschen = Sprachen tauschen
ue-quelle-label = Text zum Übersetzen
ue-quelle-platzhalter = Text eingeben oder einfügen …
ue-ziel-label = Übersetzung
ue-ziel-leer = Hier erscheint die Übersetzung.
ue-uebersetzen = Übersetzen
ue-leeren = Leeren
ue-zaehler = { $n } von { $max } Zeichen
ue-zu-lang = Der Text ist zu lang. Mehr als { $max } Zeichen gehen nicht auf einmal. Übersetze ihn in Teilen.
ue-hinweis-teile = Lange Texte werden Stück für Stück übersetzt. Der Zusammenhang zwischen den Stücken geht dabei verloren.
ue-nicht-gespeichert = Text und Übersetzung werden nicht gespeichert. Sie sind weg, wenn du die Seite schließt oder Funkloch KI beendest.
ue-fertig = Fertig.
ue-schreibt = Übersetzt …
ue-gekuerzt = Die Übersetzung wurde hier gekürzt. Übersetze den Rest als eigenen Text.
uebersetzen-zu-lang = Der Text ist zu lang. Mehr als { $max } Zeichen gehen nicht auf einmal.

## Sprachen

sprache-de = Deutsch
sprache-en = Englisch
sprache-fr = Französisch
sprache-es = Spanisch
sprache-it = Italienisch
sprache-pt = Portugiesisch
sprache-nl = Niederländisch
sprache-ar = Arabisch
sprache-zh = Chinesisch
sprache-ja = Japanisch
sprache-ko = Koreanisch
sprache-pl = Polnisch
sprache-cs = Tschechisch
sprache-tr = Türkisch
sprache-uk = Ukrainisch
sprache-ru = Russisch
sprache-el = Griechisch
sprache-ro = Rumänisch
sprache-bg = Bulgarisch
sprache-hr = Kroatisch
sprache-hu = Ungarisch
sprache-sv = Schwedisch
sprache-da = Dänisch
