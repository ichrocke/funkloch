# Aufräumen

Launcher → **Einstellungen → Aufräumen**. Kern: `funkloch_core::aufraeumen`,
Oberfläche: `crates/funkloch-launcher/src/app/aufraeumen.rs`.

## Was ohnehin schon von selbst passiert

- **Update eines Programms oder Pakets**: Die neue Version wird fertig an ihren
  Platz gelegt, `state.json` umgestellt und danach der Ordner der alten Version
  gelöscht (`Installer::install_module`/`install_pack`). Liegen bleibt die alte
  Version nur, wenn das Löschen nicht ging (unter Windows z. B. eine gesperrte
  Datei eines laufenden Programms) oder Funkloch genau dazwischen beendet wurde.
- **Entfernen** je Programm und Paket gibt es in der Bibliothek (löscht
  `modules/<id>/` bzw. `packs/<id>/` mit allen Versionen; eigene Daten in
  `moduldaten/` bleiben).
- **Beim Start** räumt der Launcher `downloads/` auf: Arbeitsordner und
  -dateien abgebrochener Installationen sofort, angefangene Downloads
  (`dl-*.part`) nach 30 Tagen ohne Fortsetzen, Zwischendateien für den Stick
  (`stick-*.part`) nach 7 Tagen. Reste früherer Launcher-Updates neben dem
  Programm (`funkloch.exe.old` u. a.) ebenfalls.
- Die **Karte** löscht Zwischenspeicher von Paketen, die nicht mehr geladen sind.

Eine eigene Einstellung „alte Versionen behalten“ gibt es deshalb nicht: Ein
Update entfernt die alte Version schon heute. Was dabei liegen bleibt, findet
„Aufräumen“.

## Was „Aufräumen“ vorschlägt

| Gruppe | Was | Standard |
|---|---|---|
| Alte Versionen | `modules/<id>/<version>`, `packs/<id>/<version>` eines installierten Programms/Pakets mit einer **älteren** Version als in `state.json` | an |
| Reste | alles in `downloads/` und Entpack-Ordner `moduldaten-neu-*` eines abgebrochenen Wiederherstellens – nur, wenn sich darin seit mindestens **einem Tag** nichts geändert hat (jüngste Änderung irgendwo darunter) | an |
| Zwischenspeicher | `moduldaten/funkloch-karte/orte/` (Orts- und Straßenverzeichnis, baut sich neu), `moduldaten/funkloch-uebersetzer/modelle/` (entpackte Sprachmodelle, entstehen beim nächsten Übersetzen neu); Liste `sicherung::AUSGELASSEN` | aus |
| Unbekannte Ordner | Einträge in `modules/`/`packs/`, die `state.json` nicht kennt, und Versionen, die **neuer** als die eingetragene sind (so sieht eine gerade laufende Installation aus) | aus |

Jede Gruppe zeigt ihre Größe, lässt sich an- und abhaken und aufklappen
(Einzelposten mit Grund). „Aufräumen …“ fragt mit Anzahl und Größe nach und
löscht dann im Hintergrund; danach steht da, wie viel frei wurde, und jeder
Eintrag, der nicht (ganz) gelöscht werden konnte. Ab 100 MB frei machbar
(Standardauswahl) weisen die Bibliothek (über der Suche) und der
Bereitschafts-Check (Punkt „Speicher“) darauf hin, mit Sprung zum Abschnitt.

## Was nie angefasst wird

- die in `state.json` eingetragenen (aktiven) Versionen;
- alles von Programmen, die **gerade laufen**, samt der Pakete, die zu ihnen gehören;
- `moduldaten/` (außer den genannten Zwischenspeichern);
- `moduldaten-alt-*`: Nach einem Absturz mitten im Wiederherstellen kann dort die
  einzige Kopie eigener Daten liegen;
- `sicherungen/` (nur die Größe wird erwähnt), `state.json`, `catalog/`,
  `funkloch.lock`;
- alles außerhalb des Datenordners.

## Schutzmaßnahmen

- Der Plan liest `state.json` frisch; ist sie nicht lesbar, gibt es keinen Plan
  (sonst sähe alles „unbekannt“ aus).
- **Symbolische Links** werden nie verfolgt. Ein Link wird höchstens selbst
  entfernt, nie sein Ziel. Liegt ein Bereich hinter einem Link (`modules/`,
  `downloads/`, ein eingetragener `modules/<id>/` …), wird dort nichts
  vorgeschlagen.
- Beim Ausführen wird der Plan neu berechnet. Gelöscht wird nur, was darin
  unverändert steht (gleiche Gruppe, gleicher Grund, gleiche Größe, gleiche
  letzte Änderung, Link oder nicht) – alles andere wird übersprungen
  (inzwischen aktiv, gerade gestartet, verändert, schon weg). Zusätzlich muss
  der Pfad unter dem Datenordner liegen, ohne `..`, und kein Ordner auf dem Weg
  dorthin darf ein Link sein.
- Fehler (unter Windows z. B. eine gesperrte Datei) gelten nur für ihren
  Eintrag; die übrigen laufen weiter. Bei teilweisem Löschen wird nachgezählt,
  wie viel frei wurde.
- Der Knopf ist gesperrt, solange ein Download, das Schreiben auf einen Stick,
  Sichern oder Wiederherstellen läuft.

## Bildschirmfotos

`--ansicht einstellungen --zustand aufraeumen` (scrollt zum Abschnitt),
`aufraeumen-offen` (alle Gruppen aufgeklappt), `aufraeumen-fragen` (Rückfrage),
`aufraeumen-fertig` (vorgeführtes Ergebnis mit einem Fehler).
