# Funkloch auf einem USB-Stick weitergeben

Funkloch kann sich selbst, ausgewählte Programme und Inhalte auf einen USB-Stick
(oder in einen beliebigen Ordner) schreiben. Andere installieren davon **ohne
Internet**. Im Launcher: **Bibliothek → „Auf USB-Stick weitergeben …“**; auf der
Kommandozeile: `funkloch-pack stick`.

## Entwurf: ein Spiegel, kein neuer Katalog

Der Launcher vertraut nur Katalogen, die mit dem Release-Schlüssel signiert sind,
und kann selbst nichts signieren. Die veröffentlichten Kataloge enthalten absolute
Adressen (GitHub-Release, Kiwix, eigener Webspace). Der Stick enthält deshalb den
**unveränderten, signierten Katalog** und daneben die Dateien, benannt nach ihrer
SHA-256:

```text
<stick>/
├── catalog.json, catalog.json.sig   unverändert, so wie zuletzt geprüft
├── dateien/<sha256>                 Programme (alle Plattformen) und Inhalte
├── dateien/UEBERSICHT.txt           nur für Menschen; wird nie ausgewertet
└── Funkloch installieren/
    ├── LIESMICH.txt                 welches Archiv für welches System, Schritte
    └── funkloch-<plattform>.zip|tar.gz   Launcher-Archive mit Originalnamen
```

Installiert der Launcher aus einer **lokalen** Quelle, sucht er jede Datei zuerst
im Spiegel (`dateien/<sha256>` aus dem signierten Katalog, für Launcher-Archive
auch `Funkloch installieren/<Dateiname>`) und kopiert sie mit derselben Größen-
und SHA-256-Prüfung wie jede andere Datei. Fehlt sie, nimmt er die Adresse aus
dem Katalog; ohne Netz meldet er „Diese Datei ist nicht auf dem Stick“.

Die Vertrauenskette bleibt unverändert: ein veränderter Katalog fällt an der
Signatur auf, eine veränderte Datei an der Prüfsumme (sie wird nicht installiert,
auch nicht „ersatzweise“ aus dem Netz). Es gibt keine neue Datei, der vertraut
wird – `UEBERSICHT.txt` und `LIESMICH.txt` liest Funkloch nie.

Im Katalog zeigt der Launcher bei Einträgen einer Stick-Quelle „Auf dem Stick“
bzw. „Nur mit Internet“ (nur Name und Größe werden verglichen; ob der Inhalt
stimmt, zeigt die Prüfung beim Installieren).

### Kein Zurückstufen

Ein Stick-Katalog ist naturgemäß älter als der zuletzt gesehene. Er darf Inhalte
liefern, aber kein Programm zurückstufen: `Installer::install_module` lehnt eine
ältere Version als die installierte ab (`NotNewer`), die Selbstaktualisierung nimmt
ohnehin nur neuere Versionen. Die Prüfung hängt an der installierten Version, nicht
am Alter des Katalogs – sie greift also für jede Quelle. Im Katalog steht dann
„Neuere Version installiert“.

## Schreiben (`funkloch_core::stick`)

1. `plan` stellt die Dateien zusammen: Launcher-Archive aller Plattformen,
   Programme für **alle** Plattformen, die der Katalog nennt, und die Inhalte.
   Gleiche Dateien nur einmal.
2. `check_target`: noch nötiger Platz gegen freien Platz; bei FAT/FAT32 sind
   Dateien über 4 GiB nicht möglich (`paths::filesystem_holds_file`) – die
   Oberfläche macht solche Inhalte nicht auswählbar.
3. `write`: Katalog und Signatur (atomar), dann jede Datei als `<name>.part` und
   umbenannt. Liegt eine Datei schon in passender Größe da, wird sie nur gegen die
   SHA-256 geprüft (Wiederaufnahme nach Abbruch). Quellen in dieser Reihenfolge:
   installierte Paketdatei (erneut geprüft; passt sie nicht, Download), Spiegel der
   Quelle (Stick → Stick ohne Netz), Download mit Fortsetzen (`.part` auf dem Stick).
   Ohne Netz geht es mit den übrigen Dateien weiter; der Bericht nennt, was fehlt.
   Abbrechen und Schreibfehler auf dem Ziel brechen ab. Gelöscht wird nichts;
   eine fremde `catalog.json` im Ziel wird nicht überschrieben.
4. `LIESMICH.txt` und `UEBERSICHT.txt` werden aus dem geschrieben, was wirklich da ist.

Programme muss Funkloch dafür aus dem Internet laden – auch die der eigenen
Plattform, denn das Archiv wird nach der Installation nicht aufbewahrt. Installierte
Inhalte werden kopiert.

### Kommandozeile

```
funkloch-pack stick --katalog https://github.com/ichrocke/funkloch/releases/latest/download/catalog.json \
    --ziel /Volumes/STICK --alle-programme --inhalte wikipedia-de-probe,karte-bremen \
    [--daten <datenverzeichnis>] [--ohne-launcher] [--public <schlüssel>]
```

`--katalog` nimmt auch einen Ordner (oder dessen `catalog.json`), etwa einen
anderen Stick. `--daten` verwendet installierte Inhalte statt eines Downloads.

## Empfangen

`LIESMICH.txt` erklärt: Archiv für das eigene System entpacken, Funkloch starten,
unter „Quellen“ den Stick-Ordner wählen. Startet Funkloch direkt vom Stick
(entpackt in `Funkloch installieren/…`), findet es den Spiegel in seinem Ordner oder
bis zu drei Ebenen darüber (`mirror::find_near`) und bietet ihn mit „Stick als
Quelle hinzufügen“ an. Das automatische Erkennen ist nur eine Bequemlichkeit – der
Weg über „Quellen“ klappt immer.

## Grenzen und nächste Schritte

- **Dateien über 4 GiB auf FAT32:** nicht möglich (z. B. „Wikipedia – Alle
  Artikel“). Nächster Schritt: große Dateien in Teile unter 4 GiB aufteilen
  (`dateien/<sha256>.000`, `.001`, …) und beim Kopieren in der richtigen
  Reihenfolge zusammensetzen – die SHA-256 der ganzen Datei bleibt die Prüfung.
  Bis dahin: Stick mit exFAT formatieren.
- **Ein Katalog je Stick:** Der Stick entsteht aus einer Quelle (der offiziellen,
  sonst einer mit Launcher). Einträge anderer Quellen lassen sich nicht dazulegen.
- **Internet für Programme:** Programm- und Launcher-Archive werden geladen.
- **Nur die Stick-Quelle nutzt den Spiegel:** Installiert man denselben Eintrag
  über die Quelle im Netz, lädt Funkloch aus dem Netz.
- **Laufwerksbuchstaben (Windows):** Bekommt der Stick einen anderen Buchstaben,
  zeigt die Quelle nur die zwischengespeicherte Kopie; Stick dann neu hinzufügen.
