# Funkloch Tresor – Entwurf

Modul `funkloch-tresor`: ein verschlüsselter Ordner für Scans wichtiger
Dokumente (Ausweise, Versicherungen, Krankenunterlagen), den man im Notfall
dabeihat – auch auf einem USB-Stick –, ohne dass ein Finder des Sticks oder
ein Mitnutzer des Rechners ihn lesen kann.

**Stand (2026-12-01):** Entwurf und getesteter Kern als Bibliothek
(`crates/funkloch-tresor`). Es gibt **noch keinen Server und keine
Oberfläche**; für Endnutzer ist nichts benutzbar. Abschnitte 1–4 sind im Kern
umgesetzt und getestet, 5–7 sind Vorgaben für die nächsten Stufen.

## 1. Wovor der Tresor schützt – und wovor nicht

**Er schützt**, solange er gesperrt ist und das Passwort gut ist:

- vor dem Finder oder Dieb eines Sticks oder ausgeschalteten Rechners,
- vor neugierigen Mitnutzern desselben Rechners (anderes Benutzerkonto,
  Blick in den Datenordner, Sicherungskopien, Cloud-Abgleich des Ordners),
- vor Zugriff aus dem Heimnetz: Der Tresor ist über die Freigabe nie
  erreichbar (Abschnitt 6),
- vor unbemerkter Veränderung: Beschädigte, abgeschnittene, vertauschte oder
  untergeschobene Dateien werden erkannt und nicht ausgegeben.

**Er schützt nicht:**

- vor Schadsoftware auf dem laufenden Rechner und vor Tastaturmitschnitt –
  wer das Passwort abgreift, hat alles;
- vor jemandem, der am Rechner sitzt, während der Tresor entsperrt ist;
- vor einem schwachen oder mehrfach verwendeten Passwort (Abschnitt 4);
- vor Spuren außerhalb des Tresors: Ein angezeigtes oder heruntergeladenes
  Dokument liegt entschlüsselt im Arbeitsspeicher, möglicherweise in der
  Auslagerungsdatei, im Download-Ordner, in „Zuletzt geöffnet“, in
  Vorschaubildern des Betriebssystems und in temporären Dateien des
  PDF-Betrachters. Auch die Originaldatei, die man hineinlegt, bleibt dort
  liegen, wo sie war (und Scanner, Kamera und Papierkorb haben oft Kopien);
- vor Verlust: Der Tresor ersetzt keine Sicherung. Ist der Stick kaputt oder
  das Passwort vergessen, sind die Dokumente weg;
- davor, dass jemand den ganzen Ordner auf einen älteren Stand zurücksetzt
  oder löscht.

**Sichtbar bleibt** auch im gesperrten Zustand: dass es ein Funkloch-Tresor
ist, wie viele Dokumente er enthält, ihre ungefähre Größe und die
Änderungszeiten der Dateien. Namen, Notizen und Inhalte sind verschlüsselt.

## 2. Verfahren: das Format „age“

Entschieden: Alle Dateien des Tresors haben das offene, genau beschriebene
Format [age](https://age-encryption.org/v1) (Crate `age` 0.13). Eigene
Kryptografie gibt es nicht.

| | age-Format | eigenes Format (Argon2id + XChaCha20-Poly1305 aus RustCrypto) |
|---|---|---|
| Sicherheit | scrypt + ChaCha20-Poly1305, strömend in 64-KiB-Blöcken, Abschneiden wird erkannt; seit Jahren öffentlich untersucht | Bausteine genauso gut, aber Blockbildung, Kopf, Schlüssel-Umschlag und Abschneide-Schutz müssten wir selbst entwerfen – genau die Stelle, an der eigene Formate Fehler machen |
| Prüfbarkeit | Spezifikation und mehrere unabhängige Programme; unsere Dateien lassen sich mit fremden Werkzeugen gegenprüfen | nur unser Code kann unsere Dateien lesen |
| Unabhängigkeit | Dokumente sind mit `age`/`rage` **ohne Funkloch** entschlüsselbar | Nutzer wären auf Funkloch angewiesen |
| Abhängigkeiten | schwer: 75 neue Einträge in `Cargo.lock`, darunter Teile, die wir nicht benutzen (Übersetzungen, Post-Quanten-Verfahren, NIST-Kurven) | leicht: rund 15 neue Einträge |
| Lizenzen | alle MIT/Apache-2.0/BSD-3-Clause; `cargo deny check` grün | alle MIT/Apache-2.0 |
| Schlüsselableitung | scrypt (speicherhart, älter) | Argon2id (moderner, gleiche Zielrichtung) |

Die Entschlüsselbarkeit ohne Funkloch und der Wegfall eines selbst
entworfenen Formats wiegen schwerer als der große Abhängigkeitsbaum und
scrypt statt Argon2id. Der Preis ist ehrlich zu nennen: mehr fremder Code im
heikelsten Modul.

**Schlüssel-Umschlag statt „alles mit dem Passwort“.** Würde jede Datei
direkt mit dem Passwort verschlüsselt, kostete jedes Öffnen und jede Änderung
am Verzeichnis eine volle Schlüsselableitung, das Passwort müsste im
Arbeitsspeicher bleiben und ein Passwortwechsel alles neu schreiben. Deshalb,
wie bei age üblich: `schluessel.age` ist mit dem Passwort verschlüsselt und
enthält einen zufälligen age-Schlüssel (X25519); Verzeichnis und Dokumente
sind an diesen Schlüssel verschlüsselt.

**Parameter.** scrypt mit N = 2^18 (r = 8, p = 1 legt age fest): 256 MiB
Arbeitsspeicher je Rateversuch. Gemessen auf dem Entwicklungsrechner (Apple
Silicon, Release-Build): Entsperren **rund 0,62 s**, mit falschem Passwort
genauso lange (2^17: 0,31 s; 2^19: 1,2 s bei 512 MiB; 2^20: 2,4 s bei 1 GiB).
Ältere Rechner brauchen ein Mehrfaches. 2^18 ist die Vorgabe des Programms
`age`; mehr wäre auf Geräten mit 2–4 GB Arbeitsspeicher riskant. Salz und
Faktor stehen im Kopf der Schlüsseldatei; bei jedem Passwortwechsel wird sie
mit dem dann gültigen Faktor neu geschrieben. Größenordnung: Bei einer
Million möglicher Passwörter (ein Wort plus Zahl) braucht ein einzelner
Rechnerkern etwa eine Woche; bei vier zufälligen Wörtern (2^44) sind es
Hunderttausende Kern-Jahre.

**Klassischer Schlüssel oder Post-Quanten-Schlüssel?** age 0.13 kennt neue
Schlüssel, die auch künftigen Quantenrechnern standhalten sollen, und nennt
die klassischen (X25519) „legacy“. Format 1 nimmt trotzdem die klassischen:
Jede age-Fassung der letzten Jahre kann sie lesen, die neuen nur ganz aktuelle
Programme, und ihr Code ist jung. Mildernd: Der öffentliche Schlüssel steht
nirgends im Klartext, und das Passwort-Verfahren selbst ist nicht betroffen.
Das ist eine offene Frage (Abschnitt 8); ein Wechsel wäre Format 2.

## 3. Aufbau auf der Platte

```
<datenordner>/
  LIESMICH.txt         Klartext: Anleitung zum Entschlüsseln ohne Funkloch
  schluessel.age       age mit Passwort: Tresorschlüssel + Prüfschlüssel
  verzeichnis.age      age an den Tresorschlüssel: Namen, Größen, Daten,
                       Notizen, Prüfsummen (JSON, erste Zeile HMAC)
  dokumente/<id>.age   je Dokument eine Datei; <id> sind 32 zufällige Hex-Zeichen
```

- **Dateinamen verraten nichts:** Namen und Notizen stehen nur im
  verschlüsselten Verzeichnis. Die Dateigröße bleibt sichtbar (Geheimtext =
  Dokument + rund 0,03 % + Kopf).
- **Integrität:** age prüft jeden Block und erkennt Abschneiden. Zusätzlich
  steht im Verzeichnis zu jedem Dokument die SHA-256 seiner verschlüsselten
  Datei; vor dem Entschlüsseln wird sie geprüft. So fallen auch vertauschte
  oder durch andere gültige age-Dateien ersetzte Dokumente auf, und bei einem
  Fehler wird **kein einziges Byte** ausgegeben. Das Verzeichnis selbst trägt
  eine Prüfsumme (HMAC-SHA-256) mit einem zweiten zufälligen Schlüssel aus der
  Schlüsseldatei – nötig, weil an einen age-Schlüssel jeder verschlüsseln
  könnte, der dessen öffentlichen Teil kennt. Das ist die einzige Zutat über
  age hinaus.
- **Zurücksetzen:** Ein Zähler im Verzeichnis lässt einen älteren Stand
  innerhalb einer Sitzung auffallen. Nach einem Neustart ist ein
  zurückgesetztes Verzeichnis oder ein ganz zurückgesetzter Ordner **nicht**
  erkennbar – dafür bräuchte es ein Gedächtnis außerhalb des Tresors.
- **Atomar:** Jede Datei wird als `….teil` geschrieben, festgeschrieben
  (`fsync`) und erst dann umbenannt. Hinzufügen: erst das Dokument, dann das
  Verzeichnis; Entfernen umgekehrt. Nach Abbruch oder Stromausfall bleibt
  schlimmstenfalls eine `.teil`-Datei oder eine Dokumentdatei ohne Eintrag
  („verwaist“) zurück, nie ein halbes Dokument unter gültigem Namen. Eine
  Prüfung meldet solche Reste; gelöscht wird nur auf Wunsch. Fremde Dateien
  im Ordner werden nie angefasst.
- **Sichern und Wiederherstellen:** den ganzen Ordner kopieren genügt (bei
  gesperrtem Tresor oder beendetem Modul). Einzelne Dateien zu kopieren
  genügt nicht – ohne `schluessel.age` ist alles verloren.
- **Notfälle:** Fehlt das Verzeichnis oder ist es beschädigt, lassen sich die
  Dokumente wieder aufnehmen (Inhalt bleibt, Namen und Notizen sind weg).
  Eine beschädigte Schlüsseldatei ist nicht zu retten – deshalb wird sie nur
  beim Anlegen und beim Passwortwechsel geschrieben und vor dem Ersetzen zur
  Probe wieder geöffnet.
- **Passwort ändern:** Nur `schluessel.age` wird neu geschrieben. Grenze: Wer
  eine *alte Kopie* dieser Datei und das alte Passwort hat, kann weiterhin
  alles lesen. War das alte Passwort bekannt geworden, hilft nur „alles neu
  verschlüsseln“ (neuer Tresorschlüssel; fehlt im ersten Wurf).
- **Versionierung:** `format: 1` steht in Schlüsseldatei und Verzeichnis.
  Neuere Formate werden mit klarer Meldung abgelehnt, nie geraten.

## 4. Passwort

- **Mindestens 12 Zeichen.** Abgelehnt werden außerdem offensichtlich
  schwache (gängige Wörter wie „passwort“, Tastaturfolgen, Wiederholungen,
  ein einzelnes Wort mit Jahreszahl). Die Einschätzung ist eine Faustregel
  ohne Wörterbuch und wird auch so benannt („grobe Schätzung“); sie kann
  schwache Passwörter durchlassen. Empfohlen werden vier oder mehr zufällig
  gewählte Wörter.
- **Kein Zurücksetzen.** Die Oberfläche sagt das beim Anlegen in einem
  eigenen Schritt, nicht im Kleingedruckten: „Wenn du dieses Passwort
  vergisst, kann niemand – auch wir nicht – deine Dokumente wiederherstellen.“
  Der Knopf „Tresor anlegen“ wird erst nach einem Haken daran aktiv, und das
  Passwort wird zweimal abgefragt.
- **Auf Papier verwahren:** Empfehlung, das Passwort aufzuschreiben und
  getrennt vom Stick sicher zu verwahren (bei den Papieren, bei einer
  Vertrauensperson).
- **Wiederherstellungsschlüssel: vorerst nein.** Technisch wäre er einfach
  (der Tresorschlüssel als Zeichenkette zum Ausdrucken). Aber er ist ein
  zweiter Generalschlüssel, der nicht mit dem Passwort wechselt, und er
  schützt vor demselben Missgeschick wie das aufgeschriebene Passwort. Ein
  Zettel statt zwei ist leichter zu verstehen. Offene Frage (Abschnitt 8).

## 5. Laufzeit und Browser-Sitzung (Vorgabe für die nächsten Stufen)

- Entsperren hält nur den Tresorschlüssel im Arbeitsspeicher des Moduls,
  nicht das Passwort. Sperren überschreibt ihn (`zeroize`), ebenso die
  Lesepuffer. Grenze: Kopien in Puffern des Betriebssystems, des Browsers und
  der HTTP-Schicht lassen sich nicht nullen; Auslagern auf die Platte wird
  nicht verhindert (kein `mlock`, der Kern ist frei von `unsafe`).
- **Automatische Sperre** nach 10 Minuten ohne Anfrage (einstellbar, nicht
  abschaltbar), beim Beenden des Moduls und über einen stets sichtbaren Knopf
  „Sperren“.
- **Keine Klartext-Zwischendateien:** Hochladen wird strömend verschlüsselt,
  Anzeigen und Herunterladen strömend entschlüsselt (der Kern arbeitet nur
  mit `Read`/`Write`). Alle Antworten tragen `Cache-Control: no-store`;
  Vorschaubilder gibt es im ersten Wurf nicht.
- **Sitzung:** Nach dem Entsperren ein zufälliges Sitzungs-Cookie
  (`HttpOnly`, `SameSite=Strict`, `Path=/`, ohne Ablaufdatum), das nur im
  Arbeitsspeicher des Moduls gilt. Alle Tabs desselben Browsers teilen die
  Sitzung; „Sperren“ in einem Tab sperrt alle, ebenso die automatische Sperre.
  Ein anderer Browser oder ein anderes Benutzerkonto muss das Passwort kennen.
- **Schutz vor anderen Webseiten** wie bei den Notizen: `Host` nur
  `127.0.0.1`/`localhost`/`[::1]` mit eigenem Port (DNS-Rebinding), bei jeder
  ändernden Anfrage `Origin`/`Sec-Fetch-Site` **und** ein Formular-Token;
  beim Tresor zusätzlich auch bei lesenden Anfragen auf Dokumente
  `Sec-Fetch-Site` prüfen. Die Sicherheitsköpfe aus FUNKLOCH.md gelten.
- **Entsperrversuche** werden gebremst (ein Versuch zur Zeit, wachsende
  Pause); die eigentliche Bremse bleibt die Schlüsselableitung.

## 6. Freigabe im Heimnetz: ausgeschlossen

Die Freigabe ist unverschlüsselt und für fremde Geräte gedacht. Der Tresor
darf darüber nie erreichbar sein. Drei Riegel:

1. **Kein `[freigabe]`-Abschnitt** in `module.toml`/`Cargo.toml`. Der
   Launcher gibt nur Module mit diesem Abschnitt oder mit eingebauter Vorgabe
   frei; eingebaute Vorgaben gibt es nur für Wiki und Karte
   (`funkloch-core/src/share.rs`).
2. **Nur Loopback:** Das Modul lehnt jedes `--bind` außer `127.0.0.1`/`::1`
   ab und prüft die Absenderadresse jeder Verbindung.
3. **Weitergeleitete Anfragen ablehnen** – falls jemand die Freigabe von Hand
   auf den Tresor zeigen lässt. Am Code geprüft
   (`funkloch-freigabe/src/proxy.rs`, `anfragen`): Die Freigabe setzt bei
   jeder Anfrage `X-Forwarded-Proto: http`, fast immer `X-Forwarded-Host` und
   gegebenenfalls `X-Funkloch-Nur-Lesen`; gleichnamige Köpfe des Browsers
   verwirft sie vorher. Der Tresor lehnt deshalb jede Anfrage mit
   `X-Forwarded-*`, `Forwarded`, `Via`, `X-Real-IP` oder
   `X-Funkloch-Nur-Lesen` ab (`herkunft.rs`, getestet). Ein fremder Proxy,
   der solche Köpfe nicht setzt, scheitert an Riegel 2 nur, wenn er auf einem
   anderen Rechner läuft – gegen einen Tunnel, den der Nutzer selbst auf dem
   eigenen Rechner einrichtet, bleibt allein das Passwort.

## 7. Was im ersten Wurf fehlt

Vorschaubilder; Texte/Notizen direkt im Tresor; Ordner oder Schlagworte;
Suche; „alles neu verschlüsseln“; Wiederherstellungsschlüssel; mehrere
Tresore; Schutz gegen gleichzeitige Nutzung desselben Ordners durch zwei
laufende Programme (Dateisperre); sicheres Löschen (auf Sticks und SSDs nicht
zusicherbar); Verbergen von Anzahl und Größe der Dokumente.

## 8. Offene Fragen an den Nutzer

1. **Klassische oder Post-Quanten-Schlüssel** (Abschnitt 2)? Klassisch: mit
   jedem age lesbar. Neu: zukunftsfester, aber nur mit aktuellen Programmen
   außerhalb von Funkloch lesbar.
2. **Wiederherstellungsschlüssel** zum Ausdrucken – ja oder nein?
3. **Arbeitsfaktor:** 2^18 (0,6 s hier, 256 MiB) oder 2^19 (1,2 s, 512 MiB)?
   Wie schwach sind die schwächsten Zielgeräte?
4. **Höchstgröße je Dokument** (Vorschlag: 200 MB) und Hinweis auf FAT32
   (4-GB-Grenze)?
5. **Texte im Tresor** (z. B. PINs, Vertragsnummern als Notiz ohne Datei)?
6. **Liegt der Tresor im Datenordner** (`moduldaten/funkloch-tresor`) oder
   soll der Nutzer einen eigenen Ort (Stick) wählen können? Soll „Auf
   USB-Stick weitergeben“ ihn mitnehmen dürfen?
7. **Automatische Sperre:** 10 Minuten als Vorgabe recht?
