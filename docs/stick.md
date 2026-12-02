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
und SHA-256-Prüfung wie jede andere Datei. Liegt sie dort in Teilen
(`dateien/<sha256>.000` …, siehe unten „Aufgeteilte Dateien“), setzt er sie
dabei zusammen. Fehlt sie, nimmt er die Adresse aus dem Katalog;
ohne Netz meldet er „Diese Datei ist nicht auf dem Stick“.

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
2. `check_target`: noch nötiger Platz gegen freien Platz; bei FAT/FAT32 werden
   Dateien über 4 GiB in Teilen geschrieben (`TargetCheck::split`, siehe
   „Aufgeteilte Dateien“). Ein vollständiger Satz Teile zählt als vorhanden.
   `too_large` bleibt nur für Dateien, die selbst in 1000 Teilen nicht passen.
   Die Oberfläche sperrt nur, was `stick::target_accepts` ablehnt („passt weder
   ganz noch in Teilen“); `stick::target_holds` („passt als ganze Datei“) dient ihr
   nur für den Hinweis „wird in Teilen gespeichert“. Kommen aufzuteilende Dateien
   aus dem Netz, zeigt sie vor dem Schreiben den nötigen Platz auf dem Rechner
   (größte solche Datei) und warnt bei zu wenig, ohne zu sperren.
3. `write`: Katalog und Signatur (atomar), dann jede Datei als `<name>.part` und
   umbenannt. Liegt eine Datei schon in passender Größe da, wird sie nur gegen die
   SHA-256 geprüft (Wiederaufnahme nach Abbruch). Quellen in dieser Reihenfolge:
   installierte Paketdatei (erneut geprüft; passt sie nicht, Download), Spiegel der
   Quelle (Stick → Stick ohne Netz), Download mit Fortsetzen (`.part` auf dem Stick).
   Ohne Netz geht es mit den übrigen Dateien weiter; der Bericht nennt, was fehlt.
   Abbrechen und Schreibfehler auf dem Ziel brechen ab. Gelöscht wird nur die
   jeweils andere Form derselben Datei (ganz ↔ Teile, siehe unten);
   eine fremde `catalog.json` im Ziel wird nicht überschrieben.
4. `LIESMICH.txt` und `UEBERSICHT.txt` werden aus dem geschrieben, was wirklich da ist
   (ganze Dateien in passender Größe und vollständige Sätze Teile). Liegt etwas in
   Teilen, nennt die Übersicht die Teile und die Anleitung die nötige
   Launcher-Version (`stick::PARTS_SINCE_LAUNCHER`, beim Release prüfen).
   Die Übersicht nennt zu jedem Inhaltspaket Lizenz, Namensnennung und Herkunft
   (Katalogfelder `license`, `attribution`, `source`; Fehlendes entfällt), die
   Anleitung weist auf die eigenen Lizenzen der Inhalte hin. Hat ein Paket eine
   „nicht kommerziell“-Lizenz (`stick::is_non_commercial`: Kürzel `NC`, z. B.
   `CC BY-NC-SA 3.0`), nennt die Anleitung es und bittet, den Stick nicht zu
   verkaufen; der Launcher zeigt denselben Hinweis im Stick-Dialog (nur Hinweis).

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

- **Eigene Daten kommen nicht mit**: Der Stick enthält Katalog, Programme, Inhalte und
  den Launcher, aber nichts aus `moduldaten/` (Notizen, Vorsorge, eigene Orte, Brett).
  Dafür gibt es Einstellungen → „Eigene Daten sichern“ (`docs/sicherung.md`), beim
  Start vom Stick mit dem Knopf „Auf den Stick sichern“.
- **Dateien über 4 GiB auf FAT32** (z. B. „Wikipedia – Alle Artikel“,
  „KI-Sprachmodell mittel/groß“) werden in Teilen geschrieben und beim Installieren
  wieder zusammengesetzt (siehe unten); das braucht Funkloch ab
  `PARTS_SINCE_LAUNCHER`. Mit exFAT ist es nicht nötig. Noch nicht mit einem
  echten FAT32-Stick und echten Dateien über 4 GiB ausprobiert, nur in Tests mit
  kleinen Grenzen.

### Aufgeteilte Dateien (Format; Kern in `funkloch_core::split`)

Der Stick ist nur Transport: Installiert wird immer die ganze Datei auf die
Festplatte, kein Modul liest vom Stick. Deshalb genügt es, große Dateien beim
Schreiben aufzuteilen und beim Installieren wieder zusammenzusetzen.

```text
dateien/<sha256>.000    je 4 GiB − 1 MiB (PART_SIZE), alle Teile gleich groß
dateien/<sha256>.001
dateien/<sha256>.002    der letzte Teil: der Rest
```

- Immer drei Ziffern (`.000` bis `.999`), also sortierbar und auf FAT32 gültig.
  Die Teilgröße steht nirgends; sie ergibt sich aus dem ersten Teil.
- Geprüft wird wie bei ganzen Dateien gegen den signierten Katalog: Gesamtgröße
  und SHA-256 der ganzen Datei. Fehlende, zu kurze oder überzählige Teile werden
  vorher erkannt (`check_parts`). Es gibt keine neue Datei, der vertraut wird.
- Aufteilen (`split`) schreibt erst alle Teile als `<sha256>.NNN.part` und benennt
  sie erst um, wenn die ganze Datei geprüft ist; Abbruch oder Fehler löschen die
  Arbeitsdateien.
- Liegt die Datei ganz da, hat sie Vorrang vor Teilen daneben (`layout`).
- **Lesen (angebunden):** `Mirror::find` liefert `Found::Whole`, `Found::Parts`
  (nur bei vollständigem Satz für die Größe aus dem Katalog) oder
  `Found::Missing` mit dem Grund; beim Installieren setzt `split::assemble` die
  Teile in die Arbeitsdatei zusammen – gleiche Prüfung, gleicher Fortschritt,
  Abbruch und Fehler löschen die Arbeitsdatei. `Mirror::scan` zählt für „Auf dem
  Stick“ nur vollständige Sätze (Teilgrößen, keine Lücke, kein überzähliger
  Teil). Arbeitsdateien (`.part`), andere Ziffernzahlen und fremde Endungen
  zählen nicht.
- **Unvollständige Teile** gelten wie eine fehlende Datei: Mit Internet lädt der
  Launcher sie aus dem Netz; ohne Internet meldet er den fehlenden oder
  überzähligen Teil („Es fehlt der Teil „datei.001“. Schreib den Stick neu oder
  verbinde dich mit dem Internet.“, Fehler `NotOnStick` mit `StickProblem`) bzw.
  die falsche Teilgröße. Ein
  veränderter Teil gleicher Größe fällt an der SHA-256 auf und wird – wie eine
  veränderte ganze Datei – nicht ersatzweise geladen.
- **Schreiben (Kern und Oberfläche):** `stick::write` schreibt
  Dateien, die `check_target` als „wird aufgeteilt“ führt, mit `split::split`
  in Teile (erst `.NNN.part`, umbenannt nach geprüfter SHA-256):
  - aus der installierten Kopie oder einem Spiegel mit ganzer Datei direkt;
  - aus einem Spiegel mit Teilen (Stick → Stick) mit `split::split_parts`, ohne
    Umweg über eine ganze Datei;
  - aus dem Netz über eine **Zwischendatei auf der Festplatte**
    (`downloads/dl-<sha>.part` im Datenverzeichnis, `Plan::downloads`; Fortsetzen
    wie beim Installieren), danach aufgeteilt und die Zwischendatei gelöscht. Die
    Zwischendatei heißt `stick-<sha>.part` (nicht `dl-…`, damit sie sich von
    angefangenen Installations-Downloads unterscheidet).
    Vorher wird der freie Platz dort geprüft; reicht er nicht, fehlt nur diese
    Datei (`NoSpaceForSplit`, „nicht genug Platz auf diesem Rechner“), die übrigen
    werden geschrieben. Schlägt das Aufteilen fehl oder wird abgebrochen, bleibt
    die geprüfte Zwischendatei für das nächste Mal liegen (ein baldiger neuer
    Versuch lädt nicht neu). Damit sie nicht unbemerkt Platz belegt, löscht
    `Installer::clean_downloads` (beim Start des Launchers) `stick-*.part` 7 Tage
    nach der letzten Änderung (`SPLIT_TEMP_MAX_AGE`); nach dem Schreiben zeigt der
    Stick-Dialog, wenn noch eine liegt, wie groß sie ist und dass sie so lange bleibt.
    Angefangene Installations-Downloads (`dl-*.part`) löscht `clean_downloads`
    nach 30 Tagen (`DOWNLOAD_PART_MAX_AGE`); die Einstellungen zeigen ihre Größe.
  - Wiederaufnahme: Ein vollständiger Satz Teile wird über alle Teile gegen die
    SHA-256 geprüft (`split::verify_parts`); ein veränderter Teil führt zu neuem
    Aufteilen.
  - **Formwechsel:** Was ein Ziel braucht, entscheidet allein sein Dateisystem.
    Nach erfolgreichem Schreiben einer ganzen Datei werden Teile daneben gelöscht
    (`split::remove_parts`); nach erfolgreichem Schreiben in Teilen eine ganze Datei
    und eine `.part`-Datei gleichen Namens. Teile auf einem Stick, der jetzt exFAT
    nutzt, werden also durch die ganze Datei ersetzt (aus den üblichen Quellen,
    nicht aus den Teilen selbst) – es bleibt nie beides liegen.
  - Ein Stick → Stick mit Teilen auf der Quelle ergibt auf einem Ziel ohne FAT die
    ganze Datei.
  - Für Tests lassen sich FAT-Grenze, Teilgröße und freier Platz über
    `Plan::test_fat` vorgeben (versteckt, nur für Tests).
- Aufgeteilt wird nur bei erkanntem FAT/FAT32 und mehr als 4 GiB − 1 Byte
  (`needs_split`, Erkennung über `paths::filesystem_name` für macOS, Linux und
  Windows). Unbekanntes Dateisystem → nicht aufteilen.
- Ältere Launcher kennen die Teile nicht: Sie sehen die Datei als „Nur mit
  Internet“ und laden sie bei Bedarf aus dem Netz.
- **Ein Katalog je Stick:** Der Stick entsteht aus einer Quelle (der offiziellen,
  sonst einer mit Launcher). Einträge anderer Quellen lassen sich nicht dazulegen.
- **Internet für Programme:** Programm- und Launcher-Archive werden geladen.
- **Nur die Stick-Quelle nutzt den Spiegel:** Installiert man denselben Eintrag
  über die Quelle im Netz, lädt Funkloch aus dem Netz.
- **Laufwerksbuchstaben (Windows):** Bekommt der Stick einen anderen Buchstaben,
  zeigt die Quelle nur die zwischengespeicherte Kopie; Stick dann neu hinzufügen.
