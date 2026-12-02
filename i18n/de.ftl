# Funkloch – deutsche Oberflächentexte (Fluent-Format, https://projectfluent.org)
#
# Regeln für Texte: „Du“-Form, kurze Sätze, einfache Wörter.
# Neue Sprachen: Datei kopieren (z. B. en.ftl) und alle Texte übersetzen.
# Die Schlüssel (links vom =) dürfen nicht geändert werden.

## Allgemein

app-title = Funkloch – Wissen ohne Internet
app-name = Funkloch
decimal-separator = ,

## Größenangaben

size-bytes = { $value } Byte
size-kb = { $value } KB
size-mb = { $value } MB
size-gb = { $value } GB
size-tb = { $value } TB

## Navigation und Status

nav-library = Bibliothek
nav-catalog = Katalog
nav-sources = Quellen
nav-settings = Einstellungen
nav-stick = USB-Stick
nav-bereit = Bereitschaft
nav-version = Launcher { $version }
status-offline-local = Nur lokale Quellen
status-offline-local-hint = Funkloch nutzt gerade nur Ordner auf deinem Gerät oder USB-Stick und geht nicht ins Internet.
status-unknown = Noch nicht geprüft
status-unknown-hint = Funkloch hat noch nicht im Internet nachgesehen. Unter „Einstellungen“ kannst du nach Updates suchen.
status-checking = Verbinde …
status-checking-hint = Funkloch lädt gerade den Katalog aus dem Internet.
status-online = Online
status-online-hint = Der letzte Abruf aus dem Internet hat geklappt.
status-offline = Offline
status-offline-hint = Gerade gibt es keine Verbindung zum Internet. Alles, was du installiert hast, funktioniert trotzdem.

## Bibliothek

library-title = Deine Bibliothek
library-section-packs = Inhalte
browse-section-programs = Programme
catalog-title = Katalog
catalog-subtitle = Inhalte und Programme zum Nachladen. Jeder Download wird geprüft.
library-storage = Belegt: { $used }
library-free = Noch frei: { $free }
library-empty = Noch nichts installiert. Schau in den Katalog.
library-go-catalog = Zum Katalog

## Katalog

catalog-empty = Es ist noch kein Katalog da. Füge zuerst eine Quelle hinzu, zum Beispiel einen USB-Stick.
catalog-go-sources = Quelle hinzufügen
catalog-loading = Katalog wird aus dem Internet geladen …
catalog-search-hint = Im Katalog suchen …
catalog-search-clear = Leeren
catalog-search-none = Nichts gefunden für „{ $query }“.
catalog-needs-module = Zum Öffnen brauchst du „{ $name }“. Das ist noch nicht installiert.
row-unavailable = Nicht für dein System
row-update = Update verfügbar
row-needs-pack = Braucht Inhalte
row-module-missing = Programm fehlt
row-newer-installed = Neuere Version installiert
row-on-stick = Auf dem Stick
row-not-on-stick = Nur mit Internet
kind-pack = Inhalt

## Zwei Spalten (Katalog und Bibliothek)

library-search-hint = Programme und Pakete suchen …
library-group = { $name } · { $count } von { $total } installiert · { $size }
browse-all = Alle Treffer
browse-other = Weitere
browse-group = { $name } · { $count } · { $size }
browse-group-filtered = { $name } · { $shown } von { $total } · { $size }
browse-group-other = Weitere
browse-more-in-catalog = Mehr im Katalog
browse-mark-installed = Installiert
browse-mark-running = Läuft gerade
browse-mark-update = Update verfügbar
browse-no-packs = { $name } braucht keine Inhalte. Nach dem Installieren kannst du gleich loslegen.
browse-no-packs-library = { $name } braucht keine Inhalte.
browse-packs-in-catalog = Für { $name } ist noch kein Paket installiert. Im Katalog { $count ->
    [one] liegt ein Paket
   *[other] liegen { $count } Pakete
}.
browse-none-installed = Für { $name } ist noch kein Inhalt installiert.
browse-show-in-catalog = Inhalte im Katalog ansehen
browse-no-hits = Keine Treffer bei { $name }.
browse-program-hit = Das Programm passt zu deiner Suche. Klick auf den Namen, um es anzusehen.
browse-origin = Quelle: { $source }
browse-cached = Zuletzt geprüfter Stand von { $source } – { $reason }
browse-share-off = Schalte die Freigabe ein. Dann stehen hier die Adresse und ein QR-Code für Handy und Tablet.

## Inhalte, die in größeren enthalten sind

within-also = auch in „{ $name }“ enthalten
within-covered = Schon enthalten in „{ $name }“
within-covered-short = Schon enthalten
within-install-anyway = Trotzdem installieren
within-contains = Enthält: { $names }.
within-superfluous = Überflüssig, steckt in „{ $name }“ ({ $size })
within-superfluous-notice = „{ $small }“ ist jetzt überflüssig – entfernen spart { $size }. Das geht in der Bibliothek.
within-tip = Tipp: „{ $name }“ ({ $size }) enthält dieses Paket bereits.

## Beschriftungen

label-version = Version { $version }
label-disk-usage = Belegt { $size }
label-download-size = Größe: { $size }
label-language = Sprache: { $language }
label-installed-version = Installiert: Version { $version }
label-needs-module = Zum Anzeigen brauchst du das Programm „{ $module }“.
label-id = Kennung: { $id }
label-location = Speicherort: { $path }
label-platform = System: { $platform }
label-license = Lizenz: { $license }
label-attribution = Namensnennung: { $attribution }
label-source = Herkunft: { $source }

## Schaltflächen

action-install = Installieren
action-update = Aktualisieren
action-installed = Installiert
action-info = Info
action-info-hint = Weitere Angaben ein- oder ausblenden
action-unavailable = Nicht verfügbar
action-busy = Bitte warten …
action-start = Starten
action-starting = Startet …
action-stopping = Wird beendet …
action-open-browser = Im Browser öffnen
action-stop = Beenden
action-remove = Entfernen
action-remove-source = Quelle entfernen
action-reload = Neu laden

## Gestartete Programme

module-running = Läuft: { $url }
module-needs-pack = Lade zuerst ein Inhaltspaket im Katalog.
module-data-kept = Deine eigenen Daten bleiben beim Aktualisieren und Entfernen erhalten. Sie liegen hier: { $path }
module-started = „{ $name }“ läuft.
module-stopped = „{ $name }“ wurde beendet.
module-exited = „{ $name }“ hat sich beendet.
module-browser-failed = Der Browser ließ sich nicht öffnen. Öffne diese Adresse selbst: { $url }
module-failed = { $reason } Letzte Meldung: { $log }
helper-using = nutzt { $helper }
helper-missing = Starte { $helper }, damit { $name } es nutzen kann
helper-restart = Neu starten, um { $helper } zu nutzen
helper-restart-note = { $helper } läuft jetzt. { $name } nutzt es erst nach einem Neustart.
helper-wiki-using = schlägt in Wikipedia nach
helper-wiki-missing = Starte Funkloch Wiki, damit die KI nachschlagen kann
helper-wiki-restart = Neu starten, um Wikipedia zu nutzen
helper-wiki-restart-note = Funkloch Wiki läuft jetzt. Die KI schlägt erst nach einem Neustart in Wikipedia nach; das Sprachmodell wird dabei neu geladen.
pack-in-use = Beende zuerst das Programm, das diesen Inhalt anzeigt.

## Freigabe im Heimnetz (Modul funkloch-freigabe)

share-action-on = Im Heimnetz freigeben
share-action-off = Freigabe beenden
share-row-off = Wiki und Karte auf Handy und Tablet öffnen
share-row-on = Im Heimnetz freigegeben
share-row-restarting = Wird aktualisiert …
share-title = Im Heimnetz erreichbar unter
share-fallback = Falls das nicht geht: { $url }
share-copy = Adresse kopieren
share-copied = Adresse kopiert: { $url }
share-scan = Mit dem Handy scannen oder die Adresse im Browser eingeben. Das Gerät muss im selben WLAN sein.
share-more-addresses = Weitere Adressen dieses Rechners:
share-open-here = Hier öffnen
share-services = Freigegeben: { $names }
share-no-services = Gerade ist nur die Startseite freigegeben. Starte ein Programm, damit es im Netz erscheint.
share-folder-on = Außerdem dieser Ordner, nur zum Lesen (unter /dateien/):
share-code-on = Wer die Seiten öffnet, muss zuerst den Zugangscode eingeben.
share-code-off = Ohne Zugangscode: Jedes Gerät im Heimnetz kann die Seiten öffnen.
share-held-writes = „{ $name }“ ist nicht freigegeben, weil es Daten ändern kann. Lege in den Einstellungen einen Zugangscode fest, dann erscheint es.
share-read-only = „{ $name }“ ist für andere Geräte nur zum Ansehen freigegeben. Zum Ändern lege in den Einstellungen einen Zugangscode fest.
share-held-duplicate = „{ $name }“ ist nicht freigegeben: Ein anderes Programm benutzt schon die Adresse /{ $path }/.
share-held-old = „{ $name }“ ist nicht freigegeben. Aktualisiere das Programm oder starte es neu.
share-firewall-windows = Windows fragt beim ersten Mal, ob Funkloch Freigabe im Netzwerk erreichbar sein darf. Erlaube das für private Netzwerke.
share-started = Die Freigabe läuft. Die Adresse steht in der Bibliothek.
share-stopped = Die Freigabe wurde beendet.
share-exited = Die Freigabe hat sich beendet.
share-port-busy = Port { $port } wird schon von einem anderen Programm benutzt. Beende es oder nimm einen freien Port.
share-port-take-free = Freien Port nehmen
share-confirm-title = Im Heimnetz freigeben?
share-confirm-who = Alle Geräte im selben WLAN können dann deine laufenden Programme öffnen, etwa Wiki und Karte – ohne Anmeldung, solange du keinen Zugangscode festlegst.
share-confirm-plain = Die Verbindung ist nicht verschlüsselt. Nutze die Freigabe nur in deinem eigenen Heimnetz, nicht im Café, Hotel oder Zug.
share-confirm-end = Du kannst sie jederzeit beenden. Wenn du Funkloch schließt, endet sie auch.
share-confirm-yes = Ja, freigeben

settings-share-title = Freigabe im Heimnetz
settings-share-port = Port
settings-share-port-hint = Standard 8080. Bleibt gleich, damit die Adresse auf dem Handy stimmt.
settings-share-port-invalid = Gib eine Zahl von 1024 bis 65535 ein.
settings-share-code = Zugangscode
settings-share-code-placeholder = leer = ohne Code
settings-share-code-hint = Leer lassen heißt: Jedes Gerät im Heimnetz kann ohne Code zugreifen. Der Code steht unverschlüsselt in den Einstellungen dieses Rechners und wird im WLAN unverschlüsselt übertragen. Nimm mehr als 6 Zeichen und keinen Code, den du anderswo benutzt.
settings-share-apply = Übernehmen
settings-share-folder = Ordner mit Dateien
settings-share-folder-none = Kein Ordner freigegeben.
settings-share-folder-path = Freigegeben: { $path }
settings-share-folder-hint = Nur lesen: Andere Geräte können die Dateien ansehen und herunterladen, aber nichts ändern oder löschen. Versteckte Dateien bleiben verborgen.
settings-share-folder-pick = Ordner wählen …
settings-share-folder-remove = Ordner nicht mehr freigeben
settings-share-restart-note = Läuft die Freigabe, startet sie mit den neuen Einstellungen neu. Angemeldete Geräte müssen den Code dann neu eingeben.

## Auf USB-Stick weitergeben

stick-open = Auf USB-Stick weitergeben …
stick-open-hint = Funkloch mit Programmen und Inhalten auf einen USB-Stick schreiben, damit andere es ohne Internet installieren können.
stick-title = Auf USB-Stick weitergeben
stick-intro = Schreib Funkloch mit Programmen und Inhalten auf einen USB-Stick. Andere installieren es davon ohne Internet – auf Windows, macOS und Linux.
stick-back = Zurück zur Bibliothek
stick-target-title = 1. Ordner auf dem Stick
stick-target-none = Noch kein Ordner gewählt. Steck den Stick ein und wähle ihn (oder einen Ordner darauf).
stick-target-pick = Ordner wählen …
stick-target-pick-busy = Auswahl ist offen …
stick-target-pick-title = Ordner auf dem USB-Stick wählen
stick-select-title = 2. Was soll auf den Stick?
stick-catalog = Aus dem Katalog „{ $name }“ · { $source }
stick-no-catalog = Es ist noch kein Katalog da. Lade zuerst unter „Quellen“ einen Katalog.
stick-list-and = { $list } und { $last }
stick-launcher = Funkloch selbst
stick-launcher-sub = Zum Installieren für { $systems }
stick-module-sub = Programm für { $systems }
stick-installed = installiert
stick-large-sub = über 4 GB
stick-too-large-sub = so groß, dass es auch in Teilen nicht auf diesen Stick (FAT32) passt
stick-split-sub = über 4 GB – wird in Teilen gespeichert (FAT32)
stick-packs-for = Inhalte für { $name } · { $chosen } von { $count } gewählt · { $size }
stick-packs-other = Weitere Inhalte · { $chosen } von { $count } gewählt · { $size }
stick-need = Benötigt { $needed } von { $free } frei
stick-need-unknown-free = Benötigt { $needed } (freier Platz unbekannt)
stick-need-no-target = Zusammen { $size }. Wähle oben einen Ordner, dann prüft Funkloch den Platz.
stick-present = Schon auf dem Stick: { $present } (wird nur geprüft, nicht neu geschrieben)
stick-not-enough = Auf dem Stick ist nicht genug Platz. Wähle weniger aus oder nimm einen größeren Stick.
stick-hint-fat = Dieser Stick nutzt FAT32: Dateien über 4 GB speichert Funkloch dort in Teilen. Sie lassen sich nur mit Funkloch ab Version { $version } installieren (ältere laden sie aus dem Internet). Mit exFAT formatiert ist das nicht nötig.
stick-hint-temp = Zum Aufteilen lädt Funkloch große Inhalte erst auf diesen Rechner. Dafür müssen dort vorübergehend { $size } frei sein.
stick-hint-temp-low = Auf diesem Rechner ist dafür vermutlich zu wenig Platz frei. Mach Platz frei, sonst fehlen die großen Inhalte auf dem Stick.
stick-hint-noncommercial = Dieser Stick enthält Inhalte, die nur nicht kommerziell weitergegeben werden dürfen: { $names }. Verkaufe ihn nicht.
stick-hint-internet = Programme und Funkloch selbst lädt Funkloch für alle Systeme aus dem Internet (bis zu { $size }). Installierte Inhalte kopiert es direkt von deinem Rechner.
stick-hint-offline = Gerade bist du offline. Ohne Internet kommen nur deine installierten Inhalte auf den Stick.
stick-hint-time = Das kann je nach Stick eine Weile dauern. Du kannst jederzeit abbrechen; beim nächsten Mal geht es dort weiter.
stick-write = Auf den Stick schreiben
stick-running-title = Funkloch schreibt auf den Stick …
stick-running-file = Datei { $index } von { $count }: { $name }
stick-cancel = Abbrechen
stick-cancelling = Wird abgebrochen …
stick-done-title = Fertig.
stick-done-partial-title = Fast fertig – ein Teil fehlt noch.
stick-done-on-stick = Auf dem Stick sind:
stick-done-launcher = Funkloch für { $systems }
stick-done-modules = Programme: { $names }
stick-done-packs = Inhalte: { $names }
stick-done-missing = Fehlt: { $name } – { $reason }
stick-done-missing-hint = Schreib den Stick noch einmal, wenn du wieder Internet hast. Was schon da ist, bleibt und wird nicht neu geschrieben.
stick-done-how = So installiert jemand anderes Funkloch davon:
stick-done-step1 = Im Ordner „Funkloch installieren“ das Archiv für das eigene System entpacken und Funkloch starten. Welches Archiv passt, steht dort in „LIESMICH.txt“.
stick-done-step2 = In Funkloch unter „Quellen“ auf „Ordner wählen …“ klicken und den Stick wählen (den Ordner mit „catalog.json“). Startet Funkloch direkt vom Stick, schlägt es ihn selbst vor.
stick-done-step3 = Im Katalog steht bei allem vom Stick „Auf dem Stick“. Installieren geht dann ohne Internet.
stick-done-again = Zurück zur Auswahl
stick-cancelled = Abgebrochen. Was fertig ist, bleibt auf dem Stick. Beim nächsten Mal geht es dort weiter.
stick-failed = Das Schreiben auf den Stick hat nicht geklappt.
stick-leftover = Auf diesem Rechner liegt noch eine fertig geladene Datei ({ $size }), die für den Stick aufgeteilt werden sollte. Schreibst du den Stick bald noch einmal, muss Funkloch sie nicht neu laden. Sonst löscht Funkloch sie nach 7 Tagen von selbst.
stick-found-title = Funkloch-Stick gefunden
stick-found = Auf diesem USB-Stick liegen Programme und Inhalte für Funkloch.
stick-found-add = Stick als Quelle hinzufügen
stick-found-dismiss = Nicht jetzt

## Bereitschaft (Käme man offline zurecht?)

bereit-title = Bereitschaft
bereit-subtitle = Kämst du ohne Internet zurecht? Geprüft wird, was auf diesem Gerät liegt – ohne etwas aus dem Netz zu laden.
bereit-gesamt-title = Auf einen Blick
bereit-gesamt-kann = Du kannst offline { $liste }.
bereit-gesamt-nichts = Ohne Internet steht noch nichts bereit.
bereit-gesamt-fehlt = Es fehlt: { $liste }.
bereit-gesamt-hinweise = Nichts Wichtiges fehlt; unten stehen ein paar Hinweise.
bereit-gesamt-gut = Nichts fehlt.
bereit-und = { $vorne } und { $letztes }
bereit-kann-nachschlagen = nachschlagen
bereit-kann-karten = Karten ansehen
bereit-kann-notfall = im Notfall-Paket lesen
bereit-kann-ki = die KI fragen
bereit-kann-notizen = Notizen schreiben
bereit-kann-vorsorge = Vorräte und Checklisten führen
bereit-kann-uebersetzer = Texte übersetzen
bereit-kann-sprache = per Sprache arbeiten
bereit-kann-weitergeben = Inhalte im Heimnetz teilen
bereit-fehlt-nachschlagen = etwas zum Nachschlagen
bereit-fehlt-karten = Karten
bereit-fehlt-notfall = das Notfall-Paket
bereit-fehlt-ohne-internet = vollständige Dateien
bereit-gruppe-grund = Das Wichtigste
bereit-gruppe-zusatz = Zusätzlich
bereit-gruppe-geraet = Gerät und Stand
bereit-zustand-ok = In Ordnung
bereit-zustand-hinweis = Hinweis
bereit-zustand-fehlt = Fehlt
bereit-zustand-zusaetzlich = Zusätzlich
bereit-punkt-nachschlagen = Nachschlagen
bereit-punkt-karten = Karten
bereit-punkt-notfall = Notfall-Wissen
bereit-punkt-ki = KI
bereit-punkt-notizen = Notizen
bereit-punkt-brett = Schwarzes Brett
bereit-punkt-vorsorge = Vorsorge
bereit-punkt-uebersetzer = Übersetzen
bereit-punkt-sprache = Vorlesen und Spracheingabe
bereit-punkt-weitergeben = Weitergeben
bereit-punkt-speicher = Speicher
bereit-punkt-aktualitaet = Aktualität
bereit-punkt-ohne-internet = Ohne Internet startbar
bereit-ziel-katalog = Im Katalog zeigen
bereit-ziel-bibliothek = Zur Bibliothek
bereit-ziel-einstellungen = Zu den Einstellungen
bereit-ziel-aufraeumen = Aufräumen
bereit-wiki-fehlt = Funkloch Wiki ist nicht installiert. Installiere es und dazu ein Wikipedia-Paket.
bereit-wiki-ohne-paket = Funkloch Wiki ist da, aber noch kein Inhalt zum Nachschlagen. Installiere ein Wikipedia-Paket.
bereit-wiki-nur-probe = Nur die Probe „{ $name }“ ist da. Sie reicht zum Ausprobieren, nicht für den Ernstfall – installiere ein größeres Paket.
bereit-wiki-ok = { $weitere ->
    [0] Zum Nachschlagen ist „{ $name }“ da.
    [one] Zum Nachschlagen ist „{ $name }“ da, dazu ein weiteres Paket.
   *[other] Zum Nachschlagen ist „{ $name }“ da, dazu { $weitere } weitere Pakete.
}
bereit-wiki-stand = Stand: { $stand }.
bereit-wiki-alt = Stand { $stand } – älter als ein Jahr ({ $monate } Monate). Schau im Katalog nach einer neueren Fassung.
bereit-karte-fehlt = Funkloch Karte ist nicht installiert. Installiere es und die Karte deiner Gegend.
bereit-karte-ohne-paket = Funkloch Karte ist da, aber noch keine Karte. Installiere die Karte deiner Gegend.
bereit-karte-nur-welt = Nur die Weltübersicht ist da: Länder und große Städte, keine Straßen. Installiere die Karte deiner Gegend.
bereit-karte-nur-probe = Da: { $gebiete }. Das sind nur Übersicht und Probe – installiere die Karte deiner Gegend.
bereit-karte-ok = Karten: { $gebiete }.
bereit-notfall-ok = „{ $name }“ ist da. Es ist ein Entwurf und fachlich noch nicht geprüft. Im Notfall: 112.
bereit-notfall-ohne-wiki = Zum Lesen brauchst du Funkloch Wiki.
bereit-notfall-fehlt = Das Notfall-Paket (Erste Hilfe, Vorsorge, Checklisten) ist nicht installiert. Es ist ein Entwurf und fachlich noch nicht geprüft.
bereit-notfall-nicht-da = Das Notfall-Paket (Erste Hilfe, Vorsorge, Checklisten) steht noch nicht im Katalog; es ist ein Entwurf und fachlich noch nicht geprüft. Bis dahin findest du Erste Hilfe auch in der Wikipedia.
bereit-ki-fehlt = Nicht installiert. Die KI ist eine Zugabe: Sie hilft beim Formulieren, macht aber Fehler.
bereit-ki-ohne-modell = Funkloch KI ist da, aber kein Sprachmodell. Ohne Modell kann sie nicht antworten.
bereit-ki-ok = Sprachmodell: „{ $name }“. Bei Gesundheit und Notfällen nicht darauf verlassen.
bereit-notizen-ok = Funkloch Notizen ist da. Deine Notizen bleiben auf diesem Gerät.
bereit-notizen-fehlt = Nicht installiert. Damit schreibst du Notizen und Listen ohne Internet.
bereit-brett-ok = Funkloch Brett ist da: ein schwarzes Brett und eine Dateiablage für das Heimnetz.
bereit-brett-fehlt = Nicht installiert. Damit hängst du Zettel und Dateien für alle im Heimnetz auf.
bereit-brett-ohne-freigabe = Für andere Geräte brauchst du Funkloch Freigabe und einen Zugangscode; ohne beides ist das Brett nur auf diesem Gerät zu sehen.
bereit-brett-ohne-code = Für andere Geräte fehlt noch ein Zugangscode. Den setzt du in den Einstellungen; erst dann ist das Brett im Heimnetz für andere nutzbar.
bereit-vorsorge-ok = Funkloch Vorsorge ist da: Checklisten, Vorräte, Wasser- und Energie-Rechner und Funk-Tafeln, alles ohne Internet.
bereit-vorsorge-fehlt = Nicht installiert. Damit führst du Vorräte und Checklisten und rechnest Wasser und Energie aus.
bereit-uebersetzer-ok = Funkloch Übersetzer ist da{ $anzahl ->
    [one] , mit einem Sprachpaket.
   *[other] , mit { $anzahl } Sprachpaketen.
} Maschinenübersetzung – bei Gesundheit und Notfällen nicht darauf verlassen.
bereit-uebersetzer-ohne-paket = Funkloch Übersetzer ist da, aber noch ohne Sprachpaket. Lade zuerst „Deutsch ⇄ Englisch“ aus dem Katalog.
bereit-uebersetzer-fehlt = Nicht installiert. Damit übersetzt du Texte ohne Internet, zum Beispiel Aushänge oder Nachrichten in fremder Sprache.
bereit-sprache-ok = Funkloch Sprache ist da: Spracheingabe und Vorlesen laufen ohne Internet.
bereit-sprache-ohne-stimme = Funkloch Sprache ist da, die Spracheingabe geht. Zum Vorlesen fehlt noch eine Stimme; such dir im Katalog eine für deine Sprache aus.
bereit-sprache-ohne-erkennung = Funkloch Sprache ist da, das Vorlesen geht. Für die Spracheingabe fehlt noch ein Erkennungsmodell; „mittel“ ist empfohlen.
bereit-sprache-ohne-paket = Funkloch Sprache ist da, aber noch ohne Inhalte. Lade ein Erkennungsmodell („mittel“ empfohlen) für die Spracheingabe und eine Stimme für Deutsch zum Vorlesen aus dem Katalog.
bereit-sprache-fehlt = Nicht installiert. Damit sprichst du mit dem Rechner und lässt dir Texte vorlesen, ohne Internet.
bereit-freigabe-fehlt = Funkloch Freigabe ist nicht installiert. Damit öffnen Handys im Heimnetz Wiki und Karte. Weitergeben geht auch ohne: per USB-Stick.
bereit-freigabe-ohne-code = Funkloch Freigabe ist da, aber ohne Zugangscode: Jedes Gerät im Heimnetz kann mitlesen. In den Einstellungen kannst du einen Code setzen.
bereit-freigabe-ok = Funkloch Freigabe ist da, mit Zugangscode.
bereit-speicher-ok = Noch frei: { $frei }.
bereit-speicher-wenig = Nur noch { $frei } frei. Für große Pakete reicht das nicht – entferne in der Bibliothek, was du nicht brauchst.
bereit-speicher-unbekannt = Wie viel Platz frei ist, ließ sich nicht ermitteln.
bereit-speicher-reste = Angefangene Downloads und Zwischendateien belegen { $groesse }. Ein neuer Versuch macht dort weiter; sonst räumt Funkloch sie nach einiger Zeit selbst weg.
bereit-speicher-aufraeumen = Alte Versionen und Reste belegen { $groesse }, die du frei machen kannst (Einstellungen → Aufräumen).
bereit-katalog-fehlt = Es ist kein Katalog geladen – ob es Neues gibt, ist unbekannt. Mit Internet: in den Einstellungen nach Updates suchen.
bereit-katalog-da = Der Katalog ist geladen.
bereit-katalog-stand = { $tage ->
    [0] Katalog heute geladen.
    [one] Katalog gestern geladen.
   *[other] Katalog vor { $tage } Tagen geladen.
}
bereit-katalog-alt = Der Katalog wurde zuletzt vor { $tage } Tagen geladen. Mit Internet: in den Einstellungen nach Updates suchen.
bereit-updates = { $anzahl ->
    [one] Für ein installiertes Programm oder Paket gibt es eine neuere Version.
   *[other] Für { $anzahl } installierte Programme und Pakete gibt es neuere Versionen.
}
bereit-updates-keine = Alles Installierte ist auf dem Stand des Katalogs.
bereit-launcher-update = Launcher { $version } ist erschienen – oben kannst du aktualisieren.
bereit-launcher-aktuell = Im Katalog ist keine neuere Version des Launchers.
bereit-start-leer = Noch nichts installiert. Alles, was du installierst, läuft danach ohne Internet.
bereit-start-ok = Alles Installierte läuft ohne Internet, die Dateien sind da ({ $programme ->
    [one] ein Programm
   *[other] { $programme } Programme
}, { $inhalte ->
    [one] ein Inhalt
   *[other] { $inhalte } Inhalte
}). Geprüft wird, ob die Dateien vorhanden sind, nicht ihr Inhalt.
bereit-start-unvollstaendig = Hier fehlen Dateien: { $namen }. Entferne den Eintrag in der Bibliothek und installiere ihn neu.

## Quellen

sources-title = Quellen
sources-intro = Eine Quelle ist ein Ort mit einem Funkloch-Katalog: im Internet oder ein Ordner, zum Beispiel auf einem USB-Stick. Dort liegen die Dateien „catalog.json“ und „catalog.json.sig“.
sources-add-title = Quelle hinzufügen
sources-add-hint = Wähle einen Ordner, ziehe ihn in dieses Fenster oder gib einen Pfad oder eine Internet-Adresse (https://…) ein:
sources-path-placeholder = z. B. /Volumes/USB-STICK/funkloch, E:\funkloch oder https://…/catalog.json
sources-add-button = Hinzufügen
sources-pick-folder = Ordner wählen …
sources-pick-busy = Auswahl ist offen …
sources-pick-title = Ordner mit Funkloch-Katalog wählen
sources-pick-unavailable = Das Auswahlfenster ist hier nicht verfügbar. Gib den Pfad bitte oben ein oder zieh den Ordner ins Fenster.
sources-list-title = Deine Quellen
sources-none = Du hast noch keine Quelle hinzugefügt.
sources-status-ok = „{ $name }“ – { $modules ->
        [one] ein Programm
       *[other] { $modules } Programme
    }, { $packs ->
        [one] ein Inhalt
       *[other] { $packs } Inhalte
    }
sources-status-cached = Du siehst den zuletzt geprüften Stand dieser Quelle.
sources-not-a-folder = „{ $path }“ ist kein Ordner. Bitte prüfe den Pfad.
sources-already-added = Diese Quelle ist schon in der Liste.
sources-added = Die Quelle wurde hinzugefügt.
sources-builtin-name = Funkloch (offizielle Quelle)
sources-builtin-off = Diese Quelle ist ausgeschaltet. Funkloch sucht dann auch nicht nach neuen Versionen von sich selbst.
sources-builtin-enable = Einschalten
sources-builtin-disable = Ausschalten
sources-status-loading = Wird geladen …
sources-not-fetched = Noch nicht aus dem Internet geladen.

## Bestätigen

confirm-install-title = „{ $name }“ installieren?
confirm-size = Größe: { $size }
confirm-free = Freier Speicher: { $free }
confirm-free-unknown = Der freie Speicher ist nicht bekannt.
confirm-not-enough-space = Es ist nicht genug Platz frei. Lösche zuerst etwas oder wähle einen anderen Speicherort.
confirm-fat-limit = Dieses Laufwerk kann keine Dateien über 4 GB speichern (FAT32). Wähle ein anderes Laufwerk: Starte Funkloch mit „--data-dir <Ordner>“ auf einem Laufwerk mit exFAT oder NTFS.
confirm-install-yes = Ja, installieren
confirm-remove-title = „{ $name }“ entfernen?
confirm-remove-text = Die Dateien werden von diesem Gerät gelöscht. Du kannst sie später wieder installieren.
confirm-remove-yes = Ja, entfernen
confirm-cancel = Abbrechen

## Aufträge und Meldungen

job-running = Arbeite an: { $name }
job-progress = { $done } von { $total }
job-queued = { $count ->
        [one] 1 weiterer wartet
       *[other] { $count } weitere warten
    }
job-cancel = Abbrechen
job-installed = „{ $name }“ ist jetzt installiert.
job-removed = „{ $name }“ wurde entfernt.
job-cancelled = „{ $name }“ wurde abgebrochen. Es wurde nichts verändert.
job-failed = „{ $name }“ hat nicht geklappt. { $reason }
notice-dismiss = Schließen
notice-more = und { $count } weitere
notice-detail = Technische Einzelheiten: { $detail }

## Einstellungen

settings-title = Einstellungen
settings-updates-title = Updates
settings-version = Du hast Funkloch { $version }.
settings-auto-check = Beim Start automatisch im Internet nach Updates und neuen Inhalten schauen
settings-privacy = Funkloch lädt dabei nur den Katalog. Es werden keine Daten über dich gesendet.
settings-storage-title = Speicherort
settings-storage-path = Deine Daten liegen hier: { $path }
settings-storage-parts = Angefangene Downloads: { $size } – werden nach 30 Tagen ohne Fortsetzen gelöscht.
aufraeumen-title = Aufräumen
aufraeumen-text = Nach Updates und abgebrochenen Downloads bleibt manchmal etwas liegen. Hier siehst du, was gefahrlos weg kann. Was gerade benutzt wird, deine eigenen Daten und deine Sicherungen bleiben immer.
aufraeumen-leer = Nichts aufzuräumen.
aufraeumen-gruppe-alte-versionen = Alte Versionen
aufraeumen-gruppe-alte-versionen-text = Ältere Versionen von Programmen und Inhalten, die schon durch eine neuere ersetzt sind.
aufraeumen-gruppe-reste = Reste
aufraeumen-gruppe-reste-text = Angefangene Downloads und Zwischendateien, die seit mindestens einem Tag liegen.
aufraeumen-gruppe-zwischenspeicher = Zwischenspeicher
aufraeumen-gruppe-zwischenspeicher-text = Baut sich beim nächsten Start von selbst neu auf (das dauert dann etwas länger).
aufraeumen-gruppe-unbekannt = Unbekannte Ordner
aufraeumen-gruppe-unbekannt-text = Gehören zu nichts Installiertem – vielleicht von Hand abgelegt. Erst nachsehen.
aufraeumen-posten = { $count ->
    [one] Einen Eintrag zeigen
   *[other] { $count } Einträge zeigen
}
aufraeumen-version = { $name } { $version }
aufraeumen-cache = Zwischenspeicher von { $name }
aufraeumen-grund-alt = Installiert ist Version { $version }.
aufraeumen-grund-download = Angefangener Download; danach lädt ein neuer Versuch von vorn.
aufraeumen-grund-stick = Zwischendatei vom Schreiben auf einen Stick.
aufraeumen-grund-installation = Rest einer abgebrochenen Installation.
aufraeumen-grund-wiederherstellen = Rest eines abgebrochenen Wiederherstellens (Kopie aus der Sicherung).
aufraeumen-grund-cache = Baut das Programm bei Bedarf selbst neu (Ortsverzeichnis der Karte, entpackte Sprachmodelle des Übersetzers).
aufraeumen-grund-unbekannt = Gehört zu keinem installierten Programm oder Inhalt.
aufraeumen-grund-unbekannt-version = Keine installierte Version (vielleicht von Hand abgelegt).
aufraeumen-grund-link = Verknüpfung – nur sie wird entfernt, nicht ihr Ziel.
aufraeumen-summe = Gewählt: { $size } werden frei.
aufraeumen-los = Aufräumen …
aufraeumen-laeuft = Wird aufgeräumt …
aufraeumen-gesperrt = Gerade läuft ein Download, eine Sicherung oder das Schreiben auf einen Stick. Danach kannst du aufräumen.
aufraeumen-sicherungen = Ältere Sicherungen im Datenordner (Ordner „sicherungen“) belegen { $size }. Sie werden hier nicht gelöscht.
aufraeumen-fertig = { $size } frei gemacht.
aufraeumen-uebersprungen = { $count ->
    [one] Ein Eintrag hatte sich inzwischen geändert und wurde nicht angefasst.
   *[other] { $count } Einträge hatten sich inzwischen geändert und wurden nicht angefasst.
}
aufraeumen-fehler = Ließ sich nicht (ganz) löschen: { $name }. Vielleicht ist es gerade in Benutzung – später noch einmal versuchen.
aufraeumen-confirm-title = Jetzt aufräumen?
aufraeumen-confirm-text = { $count ->
    [one] Ein Eintrag mit { $size } wird von diesem Gerät gelöscht.
   *[other] { $count } Einträge mit zusammen { $size } werden von diesem Gerät gelöscht.
} Das lässt sich nicht rückgängig machen.
aufraeumen-confirm-yes = Ja, aufräumen
aufraeumen-hinweis = { $size } lassen sich frei machen (alte Versionen und Reste).
aufraeumen-hinweis-los = Aufräumen
backup-title = Eigene Daten
backup-text = Sichert, was du selbst angelegt hast – Notizen, Vorsorge-Listen, eigene Orte der Karte, Aushänge am Brett – und deine Einstellungen in eine ZIP-Datei. Programme und Inhalte (Wikipedia, Karten, Sprachmodelle) gehören nicht dazu, die lädst du einfach neu.
backup-plain = Die Sicherung ist nicht verschlüsselt: Wer die Datei hat, kann alles darin lesen. Der Zugangscode der Freigabe kommt nicht hinein.
backup-save = Eigene Daten sichern …
backup-save-stick = Auf den Stick sichern
backup-restore = Wiederherstellen …
backup-pick-busy = Auswahl ist offen …
backup-pick-folder-title = Ordner für die Sicherung wählen
backup-pick-file-title = Funkloch-Sicherung wählen
backup-pick-file-filter = Funkloch-Sicherung (ZIP)
backup-pick-unavailable = Das Auswahlfenster ist hier nicht verfügbar. Zum Wiederherstellen kannst du die ZIP-Datei ins Fenster ziehen.
backup-saved-here = Das Auswahlfenster ist hier nicht verfügbar – die Sicherung liegt deshalb im Datenordner.
backup-running-save = Sichere eigene Daten …
backup-running-check = Prüfe die Sicherung …
backup-running-restore = Stelle eigene Daten wieder her …
backup-last = Zuletzt gesichert: { $path }
backup-done = Eigene Daten gesichert ({ $count ->
    [one] eine Datei
   *[other] { $count } Dateien
}): { $path }
backup-skipped = Nicht gesichert (Verknüpfungen oder ungewöhnliche Namen): { $names }
backup-failed = Sichern hat nicht geklappt: { $reason }
backup-check-failed = Wiederherstellen nicht möglich: { $reason }
backup-restored = Eigene Daten wiederhergestellt. Der vorherige Stand liegt hier: { $path }
backup-restored-empty = Eigene Daten wiederhergestellt.
backup-restore-failed = Wiederherstellen hat nicht geklappt: { $reason } Deine bisherigen Daten sind unverändert.
backup-confirm-title = Eigene Daten wiederherstellen?
backup-confirm-from = Sicherung vom { $date } (Funkloch { $version })
backup-confirm-from-unknown = Sicherung vom { $date }
backup-confirm-module = { $name }: { $count ->
    [one] eine Datei
   *[other] { $count } Dateien
}
backup-confirm-total = Zusammen { $count ->
    [one] eine Datei
   *[other] { $count } Dateien
}, { $size }.
backup-confirm-empty = Die Sicherung enthält keine eigenen Daten von Programmen.
backup-confirm-replace = Die Daten dieser Programme auf diesem Gerät werden durch die Sicherung ersetzt. Andere Programme bleiben, wie sie sind.
backup-confirm-settings = Auch die Einstellungen (Aussehen, Updates, Grafikkarte, Port der Freigabe) werden übernommen. Der Zugangscode der Freigabe bleibt, wie er ist.
backup-confirm-copy = Der jetzige Stand wird vorher als Sicherung im Datenordner abgelegt (Ordner „sicherungen“; die letzten drei bleiben).
backup-confirm-running = Beende erst diese Programme in der Bibliothek: { $names }
backup-confirm-yes = Ja, wiederherstellen
backup-busy-running = Wiederherstellen geht nicht, solange diese Programme laufen: { $names }. Beende sie erst in der Bibliothek.

settings-fonts-title = Schriften
settings-fonts-hint = Funkloch nutzt die Schriften Barlow, Barlow Condensed und JetBrains Mono. Sie stehen unter der SIL Open Font License 1.1.
settings-fonts-show = Lizenztexte der Schriften

settings-gpu-title = Grafikkarte für die KI
settings-gpu-auto = Automatisch
settings-gpu-off = Aus (nur Prozessor)
settings-gpu-hint = Bei „Automatisch“ lädt Funkloch die Variante von Funkloch KI für Grafikkarten, wenn dein Rechner Vulkan hat. „Aus“ hilft, wenn die KI damit nicht startet oder langsamer ist: Sie rechnet dann gleich wieder nur mit dem Prozessor (nach dem nächsten Start der KI). Eine schon geladene Grafikkarten-Variante bleibt bis zum nächsten Update der KI liegen; erst dann wird die kleinere Variante geladen.
settings-gpu-env = Festgelegt durch die Umgebungsvariable FUNKLOCH_GRAFIKKARTE; sie geht der Einstellung vor.
settings-look-title = Aussehen
settings-look-system = Wie das System
settings-look-light = Hell
settings-look-dark = Dunkel
settings-suche-title = Suche
settings-suche-starten = Für die Suche Programme im Hintergrund starten
settings-suche-hint = Aus: Die Suche oben fragt nur Programme, die gerade laufen. Für die anderen steht in der Trefferliste „starten und durchsuchen“. An: Die Suche startet fehlende Programme selbst, ohne Browserfenster. Das braucht mehr Arbeitsspeicher (Wiki und Karte je bis zu 150 MB); die Programme laufen weiter, bis du sie beendest oder Funkloch schließt.

## Suche über alles (Suchfeld oben im Hauptfenster)

suche-hint = Alles durchsuchen … ({ $taste }+K)
suche-leeren = Leeren
suche-leer-hinweis = Durchsucht { $programme }. Pfeiltasten wählen, Enter öffnet, Esc schließt.
suche-leer-keine = Noch kein Programm mit durchsuchbaren Inhalten installiert – zum Beispiel Notizen, Vorsorge oder Wiki.
suche-titel = Suche nach „{ $query }“
suche-sucht = Sucht …
suche-treffer-zahl = { $count ->
    [one] 1 Treffer
   *[other] { $count } Treffer
}
suche-mehr = Alle { $count } anzeigen
suche-weniger = Weniger anzeigen
suche-keine = Nichts gefunden für „{ $query }“.
suche-keine-in = Keine Treffer in { $programme }.
suche-nicht-gestartet = { $name } ist nicht gestartet –
suche-starten = starten und durchsuchen
suche-startet = { $name } wird gestartet …
suche-nicht-bereit = { $name } bereitet die Suche noch vor …
suche-fehler = { $name } antwortet nicht ({ $grund }).
suche-grund-zeitlimit = keine Antwort in 2,5 Sekunden
suche-grund-verbindung = keine Verbindung
suche-grund-antwort = unverständliche Antwort
suche-grund-zu-gross = Antwort zu groß
suche-grund-adresse = Adresse nicht auf diesem Rechner
suche-grund-status = Fehler { $status }
suche-art-artikel = Artikel
suche-art-ort = Ort
suche-art-strasse = Straße
suche-art-eigener-ort = Eigener Ort
suche-art-notiz = Notiz
suche-art-checkliste = Checkliste
suche-art-vorrat = Vorrat
suche-art-geraet = Gerät
suche-art-funk = Funk
suche-art-garten = Garten
suche-art-aushang = Aushang
suche-art-datei = Datei

## Selbstaktualisierung

update-available = Neue Version { $version } ist da
update-hint = Du hast Version { $current }. Ein Klick genügt, danach startet Funkloch neu.
update-now = Jetzt aktualisieren
update-busy = Wird aktualisiert …
update-check = Nach Updates suchen
update-checking = Suche läuft …
update-up-to-date = Du hast die neueste Version ({ $version }).
update-check-offline = Du bist offline. Funkloch sucht beim nächsten Mal wieder.
update-check-no-source = Es gibt keine Quelle im Internet. Schalte die offizielle Quelle unter „Quellen“ ein.
update-job-label = Funkloch { $version }
update-installed = „{ $name }“ ist installiert. Funkloch startet gleich neu.
update-restart-manually = Das Update ist installiert. Bitte schließe Funkloch und starte es neu.
update-debug-done = Funkloch wurde auf Version { $version } aktualisiert.

## Schwere Fehler

fatal-crash = Funkloch ist abgestürzt. Das tut uns leid! Deine installierten Programme und Inhalte sind sicher.
fatal-already-running = Funkloch läuft schon.
fatal-start-failed = Funkloch konnte nicht starten. Vielleicht fehlt eine Grafik-Unterstützung (OpenGL).

## Start-Fehler

startup-error-title = Funkloch kann nicht starten
startup-error-path = Speicherort: { $path }
startup-error-hint = Tipp: Du kannst einen anderen Speicherort wählen. Starte Funkloch dazu mit „--data-dir <Ordner>“ oder setze die Umgebungsvariable FUNKLOCH_DATA_DIR.

## Fehler (Schlüssel kommen aus funkloch-core)

error-io = Beim Lesen oder Schreiben von „{ $path }“ ist ein Fehler passiert.
error-file-not-found = Die Datei „{ $path }“ wurde nicht gefunden. Ist der USB-Stick eingesteckt?
error-permission-denied = Funkloch darf „{ $path }“ nicht lesen oder schreiben.
error-disk-full = Der Speicher ist voll. Lösche etwas und versuche es noch einmal.
error-data-dir-unavailable = Funkloch findet keinen Ordner für seine Daten.
error-catalog-invalid = Der Katalog ist fehlerhaft und kann nicht benutzt werden.
error-catalog-schema-unsupported = Dieser Katalog ist zu neu für diese Funkloch-Version. Bitte aktualisiere Funkloch.
error-signature-missing = Dem Katalog fehlt die Echtheits-Prüfung (Datei „catalog.json.sig“).
error-signature-malformed = Die Echtheits-Prüfung des Katalogs ist beschädigt.
error-signature-invalid = Der Katalog ist nicht echt oder wurde verändert. Funkloch benutzt ihn deshalb nicht.
error-key-invalid = Der Schlüssel ist ungültig.
error-url-invalid = Die Adresse „{ $url }“ ist ungültig.
error-url-unsupported = Die Adresse „{ $url }“ kann Funkloch nicht öffnen.
error-remote-not-supported = Diese Datei kann Funkloch nicht aus dem Internet laden.
error-no-build-for-platform = „{ $module }“ gibt es noch nicht für dein System ({ $platform }).
error-launcher-too-old = Für „{ $module }“ brauchst du Funkloch { $required } oder neuer.
error-size-mismatch = Die Datei „{ $file }“ ist unvollständig oder hat die falsche Größe.
error-hash-mismatch = Die Datei „{ $file }“ ist beschädigt oder wurde verändert. Sie wurde nicht installiert.
error-archive-unsupported = Das Dateiformat von „{ $file }“ wird nicht unterstützt.
error-archive-invalid = Das Programmpaket ist beschädigt.
error-manifest-missing = Im Programmpaket fehlt die Beschreibung („module.toml“).
error-manifest-invalid = Die Beschreibung des Programms („module.toml“) ist fehlerhaft.
error-manifest-mismatch = Das Programmpaket passt nicht zum Katalog ({ $field }: erwartet „{ $expected }“, gefunden „{ $found }“).
error-executable-missing = Im Programmpaket fehlt das Programm „{ $name }“.
error-invalid-name = Der Name „{ $value }“ ist nicht erlaubt.
error-state-invalid = Die Liste der installierten Dinge („state.json“) ist beschädigt.
error-not-installed = „{ $id }“ ist nicht installiert.
error-cancelled = Abgebrochen.
error-offline = Keine Verbindung zum Internet. Versuch es später noch einmal.
error-network = Die Verbindung zu „{ $url }“ hat nicht geklappt.
error-http-status = Der Server hat mit einem Fehler geantwortet (Code { $status }).
error-http-not-found = Die Datei gibt es auf dem Server nicht (mehr). Lade den Katalog neu.
error-url-insecure = Die Adresse „{ $url }“ ist nicht verschlüsselt. Funkloch lädt nur über „https://“.
error-too-large = Die Datei von „{ $url }“ ist größer als erlaubt. Funkloch hat den Download abgebrochen.
error-not-newer = Version { $offered } ist nicht neuer als deine Version { $current }.
error-program-dir-not-writable = Funkloch darf sich im Ordner „{ $path }“ nicht selbst aktualisieren. Lade die neue Version von der Projektseite oder verschiebe Funkloch in einen Ordner, in den du schreiben darfst.
error-app-translocated = macOS hat Funkloch an einen geschützten Ort kopiert. Zieh Funkloch in den Ordner „Programme“ und starte es von dort. Dann klappt das Update.
error-update-test-failed = Die neue Version ließ sich nicht starten. Deine bisherige Version bleibt.
error-module-start-failed = „{ $module }“ ließ sich nicht starten. Installiere das Programm im Katalog noch einmal.
error-module-not-ready = „{ $module }“ hat sich nach { $seconds } Sekunden noch nicht gemeldet und wurde beendet.
error-module-exited = „{ $module }“ hat sich gleich nach dem Start beendet.
error-not-on-stick = Diese Datei ist nicht auf dem Stick: „{ $file }“. Ohne Internet kann Funkloch sie nicht laden.
error-not-on-stick-missing-part = Diese Datei ist nicht vollständig auf dem Stick: „{ $file }“. Es fehlt der Teil „{ $part }“. Schreib den Stick neu oder verbinde dich mit dem Internet.
error-not-on-stick-extra-part = Diese Datei ist nicht sauber auf dem Stick: „{ $file }“. Dort liegt ein überzähliger Teil („{ $part }“). Schreib den Stick neu oder verbinde dich mit dem Internet.
error-not-enough-space = Auf dem Ziel ist nicht genug Platz frei.
error-too-large-for-fat = „{ $file }“ ist größer als 4 GB und passt nicht auf ein Laufwerk mit FAT32.
error-no-space-for-split = Für „{ $file }“ ist auf diesem Rechner nicht genug Platz frei. Die Datei ist größer als 4 GB: Funkloch lädt sie erst ganz hierher und schreibt sie dann in Teilen auf den Stick (FAT32). Mach Platz frei oder formatiere den Stick mit exFAT.
error-stick-target-foreign = Im Ordner „{ $path }“ liegt schon eine andere „catalog.json“. Wähle einen leeren Ordner.
error-not-in-catalog = „{ $id }“ steht nicht im Katalog.
error-backup-invalid = Diese Datei ist keine gültige Funkloch-Sicherung oder sie ist beschädigt. Es wurde nichts verändert.
error-backup-too-new = Diese Sicherung stammt von einer neueren Funkloch-Version (Format { $found }). Aktualisiere Funkloch und versuche es dann noch einmal. Es wurde nichts verändert.
error-backup-too-large = Diese Sicherung ist zu groß (mehr als { $files } Dateien oder { $gib } GB). Es wurde nichts verändert.

## funkloch-pack (Werkzeug für Katalog-Pflegende)

pack-keygen-done = Schlüssel erzeugt. Geheimer Schlüssel: { $secret } – gib ihn niemals weiter und lege ihn nie ins Repository. Öffentlicher Schlüssel: { $public }
pack-sign-done = Signatur geschrieben: { $path }
pack-sign-not-builtin = Hinweis: Dieser Schlüssel ist nicht im Launcher eingebaut. Der Launcher wird den Katalog ablehnen.
pack-verify-ok = Die Signatur ist gültig und der Katalog ist in Ordnung.
pack-launcher-done = Katalog geschrieben: { $path } – Launcher { $version } für { $platforms }
pack-module-done = Katalog geschrieben: { $path } – { $module } { $version } für { $platforms }
pack-packs-done = Katalog geschrieben: { $path } – { $count } Pakete aus der Vorlage übernommen
pack-stick-plan = { $count } Dateien. Noch zu schreiben: { $needed } MB, frei: { $free } MB.
pack-stick-done = Stick-Ordner geschrieben: { $path } – { $ok } von { $total } Dateien sind da.
pack-stick-missing = Fehlt: { $file } – { $reason }
pack-theme-invalid = Die Design-Datei „{ $path }“ ist fehlerhaft: { $detail }
