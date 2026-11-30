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
status-offline-local = ● Offline – lokale Quellen
status-offline-local-hint = Funkloch nutzt gerade nur Ordner auf deinem Gerät oder USB-Stick. Downloads aus dem Internet kommen in einer späteren Version.

## Bibliothek

library-title = Deine Bibliothek
library-storage = Belegt: { $used } · Speicherort: { $path }
library-free = Noch frei auf dem Laufwerk: { $free }
library-empty = Hier ist noch nichts. Im Katalog findest du Programme und Inhalte zum Installieren.
library-go-catalog = Zum Katalog
library-modules = Programme
library-no-modules = Noch keine Programme installiert.
library-packs = Inhalte
library-no-packs = Noch keine Inhalte installiert.

## Katalog

catalog-title = Katalog
catalog-empty = Es ist noch kein Katalog da. Füge zuerst eine Quelle hinzu, zum Beispiel einen USB-Stick.
catalog-go-sources = Quelle hinzufügen
catalog-cached = Diese Quelle ist gerade nicht erreichbar. Du siehst den zuletzt geprüften Stand. Grund: { $reason }
kind-module = Programm
kind-pack = Inhalt

## Beschriftungen

label-version = Version { $version }
label-disk-usage = Belegt { $size }
label-download-size = Größe: { $size }
label-language = Sprache: { $language }
label-installed-version = Installiert: Version { $version }
label-needs-module = Zum Anzeigen brauchst du das Programm „{ $module }“.
label-license = Lizenz: { $license }
label-attribution = Namensnennung: { $attribution }
label-source = Herkunft: { $source }

## Schaltflächen

action-install = Installieren
action-update = Aktualisieren
action-installed = Installiert ✔
action-busy = Bitte warten …
action-start = Starten
action-start-later = Das Starten kommt in der nächsten Version.
action-remove = Entfernen
action-remove-source = Quelle entfernen
action-reload = Neu laden

## Quellen

sources-title = Quellen
sources-intro = Eine Quelle ist ein Ordner mit einem Funkloch-Katalog, zum Beispiel auf einem USB-Stick. Darin liegen die Dateien „catalog.json“ und „catalog.json.sig“.
sources-add-title = Ordner hinzufügen
sources-add-hint = Ziehe den Ordner einfach in dieses Fenster. Oder gib den Pfad hier ein:
sources-path-placeholder = z. B. /Volumes/USB-STICK/funkloch oder E:\funkloch
sources-add-button = Hinzufügen
sources-list-title = Deine Quellen
sources-none = Du hast noch keine Quelle hinzugefügt.
sources-status-ok = ✔ „{ $name }“ – { $modules ->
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
sources-url-later = Quellen aus dem Internet kommen in einer späteren Version.

## Bestätigen

confirm-install-title = „{ $name }“ installieren?
confirm-size = Größe: { $size }
confirm-free = Freier Speicher: { $free }
confirm-free-unknown = Der freie Speicher ist nicht bekannt.
confirm-not-enough-space = Es ist nicht genug Platz frei. Lösche zuerst etwas oder wähle einen anderen Speicherort.
confirm-install-yes = Ja, installieren
confirm-remove-title = „{ $name }“ entfernen?
confirm-remove-text = Die Dateien werden von diesem Gerät gelöscht. Du kannst sie später wieder installieren.
confirm-remove-yes = Ja, entfernen
confirm-cancel = Abbrechen

## Aufträge und Meldungen

job-running = Arbeite an: { $name }
job-progress = { $done } von { $total }
job-queued = { $count ->
        [one] Danach wartet noch ein Auftrag.
       *[other] Danach warten noch { $count } Aufträge.
    }
job-cancel = Abbrechen
job-installed = „{ $name }“ ist jetzt installiert.
job-removed = „{ $name }“ wurde entfernt.
job-cancelled = „{ $name }“ wurde abgebrochen. Es wurde nichts verändert.
job-failed = „{ $name }“ hat nicht geklappt. { $reason }
notice-dismiss = ✕
notice-detail = Technische Einzelheiten: { $detail }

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
error-remote-not-supported = Downloads aus dem Internet kommen in einer späteren Version.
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

## funkloch-pack (Werkzeug für Katalog-Pflegende)

pack-keygen-done = Schlüssel erzeugt. Geheimer Schlüssel: { $secret } – gib ihn niemals weiter und lege ihn nie ins Repository. Öffentlicher Schlüssel: { $public }
pack-sign-done = Signatur geschrieben: { $path }
pack-sign-not-builtin = Hinweis: Dieser Schlüssel ist nicht im Launcher eingebaut. Der Launcher wird den Katalog ablehnen.
pack-verify-ok = Die Signatur ist gültig und der Katalog ist in Ordnung.
