# Funkloch Sprache – deutsche Oberflächentexte

sp-titel = Funkloch Sprache
sp-hinweis = Maschinelle Erkennung kann Fehler enthalten – besonders bei Zahlen, Namen und Fachwörtern. Prüfe den Text, bevor du ihn weitergibst.
sp-diktieren = Diktieren
sp-vorlesen = Vorlesen
sp-sprache = Sprache
sp-modell = Erkennung
sp-automatisch = Automatisch erkennen
sp-modell-auto = Automatisch ({ $stufe })
sp-stufe-klein = Klein (schnell)
sp-stufe-mittel = Mittel
sp-stufe-gross = Groß (genau)
sp-nur-am-rechner = nur am Rechner selbst
sp-aufnehmen = Aufnehmen
sp-aufnahme-stopp = Aufnahme beenden
sp-nimmt-auf = Nimmt auf … Zum Beenden noch einmal drücken.
sp-datei = Audiodatei wählen
sp-datei-aufnahme = Aufnehmen oder Datei wählen
sp-mikro-unsicher = Das Mikrofon lässt sich hier nicht direkt nutzen (Browser erlauben das nur am Rechner selbst oder über HTTPS). Nimm stattdessen mit der Aufnahme-App auf oder wähle eine Audiodatei.
sp-mikro-verweigert = Der Browser hat den Zugriff auf das Mikrofon nicht erlaubt. Erlaube ihn in den Einstellungen der Seite oder wähle eine Audiodatei.
sp-mikro-fehlt = Kein Mikrofon gefunden.
sp-stt-ergebnis = Erkannter Text
sp-stt-platzhalter = Hier erscheint der erkannte Text. Du kannst ihn bearbeiten.
sp-leeren = Leeren
sp-kopieren = Kopieren
sp-kopiert = Kopiert
sp-erkannt-info = { $sekunden } s Audio · { $sprache } · { $stufe } · in { $dauer } s erkannt
sp-stille = In der Aufnahme war nichts zu hören. Sprich näher am Mikrofon oder prüfe die Lautstärke.
sp-stt-leer = Noch kein Erkennungsmodell geladen. Öffne im Funkloch-Programm den Katalog, wähle „Funkloch Sprache“ und lade „Spracherkennung mittel“ (Standard, 181 MB). Auf schwachen Rechnern reicht „klein“ (57 MB), „groß“ (547 MB) ist genauer, braucht aber über 1 GB Arbeitsspeicher. Danach Funkloch Sprache neu starten.
sp-stt-programm-fehlt = Das Programm für die Spracherkennung (whisper-server) fehlt im Modul. Bitte Funkloch Sprache im Katalog neu laden.
sp-tts-label = Text zum Vorlesen
sp-tts-platzhalter = Text eingeben oder einfügen …
sp-zaehler = { $n } von { $max } Zeichen
sp-tempo = Tempo
sp-abspielen = Vorlesen
sp-stopp = Stopp
sp-bereitet-vor = Bereitet vor …
sp-liest = Liest vor …
sp-liest-teil = Liest vor … (Teil { $i } von { $n })
sp-abspielen-fehler = Der Browser konnte den Ton nicht abspielen.
sp-tts-leer = Noch keine Stimme geladen. Öffne im Funkloch-Programm den Katalog, wähle „Funkloch Sprache“ und lade eine Stimme, zum Beispiel „Stimme Deutsch (Kerstin)“. Danach Funkloch Sprache neu starten.
sp-tts-nicht-eingebaut = Vorlesen ist in diesem Bau von Funkloch Sprache nicht enthalten. Diktieren geht trotzdem.
sp-weitere-stimmen = Weitere Sprachen gibt es als Stimmen im Katalog: { $liste }.
sp-tr-keine-stimme = Türkisch kann noch nicht vorgelesen werden: Es gibt bisher keine freie Stimme mit geklärter Herkunft. Diktieren auf Türkisch geht.
sp-zh-noch-nicht = Chinesisch kann noch nicht vorgelesen werden (das Aussprache-Wörterbuch ist noch nicht geklärt). Diktieren auf Chinesisch geht.
sp-stimme-nennung = Stimme { $name }: { $nennung }
sp-unbrauchbar = Einige Paketdateien konnte Funkloch Sprache nicht verwenden. Wurde ein Paket mit einer älteren Funkloch-Version geladen, bitte Funkloch aktualisieren, das Paket entfernen und neu laden.
sp-nicht-gespeichert = Nichts wird gespeichert: Aufnahmen und Texte sind weg, wenn du die Seite schließt.
sp-lizenzen = Lizenzen

## Fortschritt der Erkennung

status-umwandeln = Bereitet die Aufnahme vor …
status-hochladen = Lädt hoch …
status-wartet = Wartet, bis die Erkennung frei ist …
status-erkennt = Erkennt Sprache … (lange Aufnahmen brauchen etwas)

## Fehler

fehler-host = Zugriff abgelehnt (unbekannter Rechnername).
fehler-nicht-gefunden = Nicht gefunden.
fehler-anfrage = Die Anfrage war ungültig.
fehler-zu-lang = Der Text ist zu lang (höchstens { $max } Zeichen auf einmal).
fehler-keine-stimme = Für diese Sprache ist keine Stimme geladen.
fehler-nicht-eingebaut = Vorlesen ist in diesem Bau von Funkloch Sprache nicht enthalten.
fehler-espeak-fehlt = Die Aussprache-Hilfe (eSpeak NG) fehlt im Modul; ohne sie kann nicht vorgelesen werden. Bitte Funkloch Sprache im Katalog neu laden.
fehler-espeak = Die Aussprache-Hilfe (eSpeak NG) meldet einen Fehler.
fehler-vorlesen = Vorlesen ist fehlgeschlagen.
fehler-nichts-zu-lesen = In diesem Text gibt es nichts vorzulesen.
fehler-belegt = Funkloch Sprache ist gerade beschäftigt. Bitte gleich noch einmal versuchen.
fehler-audio-leer = Die Aufnahme ist leer.
fehler-audio-gross = Die Aufnahme ist zu groß (höchstens { $max } MB).
fehler-audio-lang = Die Aufnahme ist zu lang (höchstens { $min } Minuten auf einmal).
fehler-audio-opus = Dieses Audioformat (Opus/WebM) kann nur der Browser umwandeln, und das hat hier nicht geklappt. Nimm als M4A, MP3 oder WAV auf.
fehler-audio-format = Dieses Audioformat wird nicht unterstützt. Möglich sind WAV, MP3, M4A/AAC, FLAC und Ogg Vorbis.
fehler-kein-modell = Noch kein Erkennungsmodell geladen.
fehler-modell-fehlt = Dieses Erkennungsmodell ist nicht geladen.
fehler-gross-nur-hier = Das große Erkennungsmodell lässt sich nur am Rechner selbst wählen.
fehler-whisper-fehlt = Das Programm für die Spracherkennung (whisper-server) fehlt im Modul.
fehler-start = Die Spracherkennung ließ sich nicht starten.
fehler-laden = Das Erkennungsmodell ließ sich nicht laden. Vielleicht ist die Datei beschädigt oder der Arbeitsspeicher zu knapp.
fehler-absturz = Die Spracherkennung ist abgestürzt. Sie startet beim nächsten Versuch neu.
fehler-zeitlimit = Die Erkennung hat zu lange gedauert und wurde abgebrochen. Eine kürzere Aufnahme oder das kleine Modell hilft.
fehler-whisper = Die Spracherkennung meldet einen Fehler.
fehler-intern = Interner Fehler.
fehler-netz = Keine Verbindung zu Funkloch Sprache. Läuft es noch?
fehler-details = Einzelheiten

## Lizenzseite

lizenzen-titel = Lizenzen – Funkloch Sprache
lizenzen-ueberschrift = Lizenzen
lizenzen-zurueck = Zurück zu Funkloch Sprache
lizenzen-pakete = Modelle und Stimmen
lizenzen-pakete-text = Erkennungsmodelle und Stimmen sind eigene Pakete aus dem Katalog. Die Whisper-Modelle stammen von OpenAI (MIT-Lizenz), umgewandelt von whisper.cpp; die Stimmen aus dem Piper-Projekt (rhasspy/piper-voices) mit der Nennung, die ihre Lizenz verlangt.
lizenzen-keine-pakete = Kein Modell und keine Stimme geladen.
lizenzen-whisper-modell = Whisper (OpenAI), MIT-Lizenz; Datei von ggerganov/whisper.cpp
lizenzen-programm = Programm
lizenzen-mit-sherpa = {" "}· enthält sherpa-onnx (Apache-2.0) und ONNX Runtime (MIT), siehe unten
lizenzen-schriften = Schriften: Barlow, Barlow Condensed und JetBrains Mono (SIL Open Font License 1.1).
lizenzen-espeak = Aussprache-Hilfe eSpeak NG
lizenzen-espeak-text = Die Aussprache-Hilfe eSpeak NG steht unter der GNU General Public License 3.0 (oder später). Sie ist ein eigenes Programm, das Funkloch Sprache nur aufruft (Text hinein, Lautschrift heraus); den Quelltext gibt es wie unten beschrieben.
lizenzen-espeak-fehlt = eSpeak NG ist in diesem Modul nicht enthalten.
lizenzen-fremd = Enthaltene Software
lizenzen-fremd-fehlt = Die Lizenzdatei der enthaltenen Software (LIZENZEN.txt) wurde nicht gefunden.

## Sprachen

sprache-de = Deutsch
sprache-en = Englisch
sprache-fr = Französisch
sprache-es = Spanisch
sprache-it = Italienisch
sprache-pl = Polnisch
sprache-tr = Türkisch
sprache-uk = Ukrainisch
sprache-ru = Russisch
sprache-ar = Arabisch
sprache-zh-Hans = Chinesisch
