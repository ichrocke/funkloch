# Eigene Daten sichern und wiederherstellen

Launcher → **Einstellungen → Eigene Daten**: „Eigene Daten sichern …“ und
„Wiederherstellen …“. Kern: `funkloch_core::sicherung`, Oberfläche:
`crates/funkloch-launcher/src/app/sicherung.rs`.

## Was gesichert wird – und was nicht

| Gesichert | Wo |
|---|---|
| Alles, was Programme selbst speichern: Notizen, Vorsorge-Checklisten und Vorräte, eigene Orte der Karte, Aushänge des Bretts, ein künftiger Tresor (er ist selbst verschlüsselt und wird einfach mitkopiert) | `<datenverzeichnis>/moduldaten/<modul-id>/…` |
| Unkritische Einstellungen: Updates beim Start, Standardquelle, Aussehen, Grafikkarte für die KI, Port der Freigabe, „Für die Suche Programme im Hintergrund starten“ | aus `state.json`, im Kopf der Sicherung |

Bewusst **nicht** gesichert:

- **Programme und Inhalte** (Wikipedia, Karten, Sprachmodelle): groß und jederzeit
  neu ladbar (Katalog oder USB-Stick).
- **Der Zugangscode der Freigabe**: ein Geheimnis. Die Sicherung ist unverschlüsselt
  und landet oft auf einem Stick; wer sie findet, soll damit nicht ins Heimnetz-Angebot
  kommen. Beim Wiederherstellen bleibt der Code dieses Geräts, wie er ist.
- **Der zusätzlich freigegebene Ordner und die Katalogquellen**: Pfade dieses
  Rechners (oft eines Sticks), auf einem anderen Gerät meist sinnlos.
- **Die Bestätigung der Freigabe-Erklärung**: soll auf jedem Gerät einmal gelesen werden.
- **Zwischenspeicher**, die ein Modul selbst neu baut: `moduldaten/funkloch-karte/orte/`
  (Orts- und Straßenverzeichnis aus dem Kartenpaket).
- Verknüpfungen (Symlinks), Sonderdateien, Dateien direkt in `moduldaten/` und Ordner,
  deren Name keine gültige Modul-ID ist; die Meldung nach dem Sichern nennt sie.

**Der USB-Stick nimmt eigene Daten nicht mit.** „Auf USB-Stick weitergeben“
(`funkloch_core::stick`) schreibt nur den signierten Katalog, Programme, Inhalte und
den Launcher – nichts aus `moduldaten/`. Wer seine Daten auf dem Stick haben will,
sichert sie zusätzlich (startet Funkloch vom Stick, gibt es dafür den Knopf „Auf den
Stick sichern“).

## Format

Eine ZIP-Datei `funkloch-sicherung-JJJJ-MM-TT-HHMM.zip` (Ortszeit; gibt es den Namen
schon, mit `-2`, `-3` …), **unverschlüsselt** – das steht auch in der Oberfläche.

```text
funkloch-sicherung.toml        Kopf
moduldaten/<modul-id>/…        Dateien und Ordner (auch leere)
```

```toml
format = 1                          # höhere Versionen lehnt der Launcher ab
erstellt = 1796220000               # Sekunden seit 1970, UTC
erstellt_ortszeit = "2026-12-02 15:00"
launcher = "0.3.6"

[[modul]]
id = "funkloch-notizen"
dateien = 23
bytes = 61800

[einstellungen]
auto_update_check = true
default_source = true
theme = "dark"
gpu = "auto"
freigabe_port = 8080
suche_starten = false
```

Geschrieben wird erst `<name>.zip.part`, dann umbenannt. Ein Programm, das während des
Sicherns schreibt, kann eine halb geschriebene Datei hinterlassen; Sichern ist darum
jederzeit möglich, am saubersten aber bei beendeten Programmen.

## Wiederherstellen

1. ZIP wählen (Dateidialog) oder ins Fenster ziehen.
2. Im Hintergrund wird das **ganze** Archiv geprüft, ohne etwas zu verändern.
3. Rückfrage: von wann, welcher Launcher, welche Programme mit wie vielen Dateien,
   dass ihre Daten ersetzt werden und andere Programme unberührt bleiben, ob
   Einstellungen übernommen werden, und dass vorher eine Kopie entsteht.
4. Der jetzige Stand von `moduldaten/` kommt als
   `<datenverzeichnis>/sicherungen/vor-wiederherstellung-JJJJ-MM-TT-HHMMSS.zip` in den
   Datenordner (nur, wenn es eigene Daten gibt). Von diesen Kopien bleiben die **drei**
   neuesten; andere Dateien im Ordner `sicherungen/` werden nie angefasst.
5. Entpacken in `moduldaten-neu-<zeit>/` neben `moduldaten/` (gleiches Laufwerk), dann
   je Modul der Sicherung: alter Ordner nach `moduldaten-alt-<zeit>/<id>`, neuer per
   Umbenennen an seine Stelle. Misslingt ein Schritt, wird das schon Getauschte
   zurückgetauscht. Danach werden beide Zwischenordner gelöscht. Module, die nicht in
   der Sicherung stehen, bleiben, wie sie sind.
6. Die Einstellungen aus dem Kopf werden in `state.json` übernommen (Aussehen sofort).

**Laufende Programme:** Solange ein Programm läuft (oder startet), das einen Datenordner
hat oder in der Sicherung steht, ist „Ja, wiederherstellen“ gesperrt und die Rückfrage
nennt es; vor dem Start wird noch einmal geprüft. Man beendet es in der Bibliothek.
Das ist einfacher und sicherer als automatisches Beenden: ein Programm könnte gerade
speichern, und der Nutzer sieht, was passiert. Programme, die außerhalb des Launchers
gestartet wurden, kennt der Launcher nicht.

### Schutz beim Entpacken

- Nur `funkloch-sicherung.toml` und Einträge unter `moduldaten/<modul-id>/` sind
  erlaubt; die Modul-ID muss gültig sein (`a-z0-9-`), Dateien direkt in `moduldaten/`
  gibt es nicht. Alles andere – auch `state.json` – lehnt die Prüfung ab.
- Kein Namensteil darf leer, `.` oder `..` sein; keine absoluten Pfade, kein `\`, kein
  `:` (Laufwerksbuchstaben, alternative Datenströme unter Windows), keine Steuerzeichen.
- Keine symbolischen Links, keine verschlüsselten Einträge.
- Grenzen gegen ZIP-Bomben: höchstens **100 000 Einträge** (eigene Daten sind
  Hunderte bis wenige Tausend Dateien) und **16 GiB** entpackt (Luft für einen Tresor
  mit Scans). Außerdem muss die angegebene Größe frei sein, und beim Entpacken wird
  nachgezählt: liefert ein Eintrag mehr als angegeben, bricht es ab. Die Prüfsumme
  (CRC) prüft die ZIP-Bibliothek.
- Doppelte Namen (auch nur in Groß-/Kleinschreibung auf solchen Dateisystemen)
  überschreiben nichts, sondern sind ein Fehler.
- Fremde oder kaputte Datei, neuere Formatversion, zu groß: deutsche Fehlermeldung
  („Es wurde nichts verändert.“); Zwischenordner werden entfernt.

ZIP-Bibliothek: `zip` (MIT), schon für die Windows-Archive der Module im Kern.

## Grenzen

- Nicht auf Windows und Linux ausprobiert (nur macOS und Tests). Unter Windows kann
  das Umbenennen scheitern, wenn ein Programm außerhalb des Launchers noch Dateien
  offen hat; dann wird zurückgetauscht und die Meldung sagt, dass nichts verändert ist.
- Ohne Auswahlfenster (Linux ohne Desktop-Portal/zenity) landet „Sichern“ in
  `<datenverzeichnis>/sicherungen/`; Wiederherstellen geht dann per Ziehen ins Fenster.
- Ein Abbruch (Stromausfall) genau zwischen den beiden Umbenennungen eines Moduls
  kann dessen alten Ordner in `moduldaten-alt-<zeit>/` liegen lassen; die Kopie in
  `sicherungen/` hat den Stand davor ohnehin.
