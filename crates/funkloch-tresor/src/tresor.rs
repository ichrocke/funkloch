//! Der Tresor: anlegen, entsperren, Dokumente hinzufügen, auflisten, lesen,
//! umbenennen, entfernen, Passwort ändern, sperren. Aufbau und Begründungen
//! stehen in `docs/tresor.md`.
//!
//! Auf der Platte (alles außer `LIESMICH.txt` sind age-Dateien):
//!
//! ```text
//! <tresor>/
//!   LIESMICH.txt          Klartext: wie man ohne Funkloch an die Dokumente kommt
//!   schluessel.age        age mit Passwort (scrypt): der Tresorschlüssel
//!   verzeichnis.age       age an den Tresorschlüssel: Namen, Notizen, Prüfsummen
//!   dokumente/<id>.age    age an den Tresorschlüssel: je Dokument eine Datei
//! ```

use std::cell::Cell;
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Write};
use std::iter;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use age::secrecy::{ExposeSecret, SecretString};
use age::{scrypt, x25519, DecryptError, Decryptor, Encryptor};
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use zeroize::{Zeroize, Zeroizing};

use crate::ablage::{self, PruefSchreiber, TEIL};
use crate::fehler::{Ergebnis, Fehler};
use crate::passwort;

/// Version des Aufbaus auf der Platte.
pub const FORMAT: u32 = 1;

/// Arbeitsfaktor der Schlüsselableitung (scrypt, N = 2^18, r = 8, p = 1 –
/// r und p legt age fest). Das sind 256 MiB Arbeitsspeicher je Versuch.
///
/// Begründung: Der Wert ist derselbe, den das Programm `age` für Passwörter
/// fest verwendet; jede age-Fassung öffnet ihn ohne Rückfrage. Gemessen auf
/// dem Entwicklungsrechner (Apple Silicon, Release-Build, 2026-12-01): siehe
/// `docs/tresor.md`, Abschnitt 2. Der Wert steht in der Schlüsseldatei selbst;
/// beim Ändern des Passworts wird sie mit dem dann gültigen Wert neu
/// geschrieben, er lässt sich also später anheben.
pub const ARBEITSFAKTOR: u8 = 18;

/// Mehr Rechenarbeit als 2^22 (4 GiB) verlangt keine echte Schlüsseldatei;
/// eine manipulierte soll den Rechner nicht lahmlegen können.
pub const MAX_ARBEITSFAKTOR: u8 = 22;

/// Höchstlänge von Dokumentnamen in Zeichen.
pub const MAX_NAME: usize = 200;
/// Höchstlänge von Notizen in Zeichen.
pub const MAX_NOTIZ: usize = 2000;

const SCHLUESSELDATEI: &str = "schluessel.age";
const VERZEICHNISDATEI: &str = "verzeichnis.age";
const DOKUMENTE: &str = "dokumente";
const LIESMICH: &str = "LIESMICH.txt";
const ENDUNG: &str = ".age";
/// Obergrenze für Schlüsseldatei und Verzeichnis beim Einlesen.
const MAX_KLEINDATEI: u64 = 32 * 1024 * 1024;
const PUFFER: usize = 64 * 1024;

const KOPF_FORMAT: &str = "# funkloch-tresor-format: ";
const KOPF_PRUEF: &str = "# funkloch-tresor-pruefschluessel: ";
const MAC_VORSPANN: &[u8] = b"funkloch-tresor verzeichnis 1\n";

const LIESMICH_TEXT: &str = "\
Funkloch Tresor
===============

Dieser Ordner ist ein verschlüsselter Dokumententresor von Funkloch
(https://funkloch.chaosinstitut.de). Ohne das Passwort ist der Inhalt nicht
lesbar. Es gibt KEINE Möglichkeit, das Passwort zurückzusetzen.

Sichern: den ganzen Ordner kopieren (nicht einzelne Dateien).

Ohne Funkloch an die Dokumente kommen
-------------------------------------
Alle Dateien haben das offene Format \"age\" (https://age-encryption.org).
Mit dem freien Programm \"age\" (oder \"rage\") und dem Passwort:

  Verzeichnis (Namen der Dokumente) ansehen:
    age -d -i schluessel.age verzeichnis.age

  Ein Dokument entschlüsseln (Kennung und Name stehen im Verzeichnis):
    age -d -i schluessel.age -o ausweis.pdf dokumente/<kennung>.age

age fragt dabei nach dem Passwort des Tresors.
";

/// Ein Dokument, wie es im (verschlüsselten) Verzeichnis steht.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Eintrag {
    /// Zufällige Kennung (32 Hex-Zeichen); die Datei heißt `dokumente/<id>.age`.
    pub id: String,
    /// Name, wie der Nutzer ihn sieht (z. B. „Personalausweis.pdf“).
    pub name: String,
    /// Größe des Dokuments in Bytes (unverschlüsselt).
    pub groesse: u64,
    /// Hinzugefügt (Sekunden seit 1970-01-01 UTC).
    pub hinzugefuegt: u64,
    /// Freie Notiz.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notiz: Option<String>,
    /// SHA-256 der verschlüsselten Datei: bindet die Datei an diesen Eintrag.
    pub sha256: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Verzeichnis {
    format: u32,
    /// Wird bei jedem Schreiben erhöht.
    zaehler: u64,
    dokumente: Vec<Eintrag>,
}

#[derive(Deserialize)]
struct NurFormat {
    format: u32,
}

/// Ergebnis von [`Tresor::pruefen`].
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Befund {
    /// Kennungen, deren Datei fehlt.
    pub fehlend: Vec<String>,
    /// Kennungen, deren Datei nicht zur Prüfsumme im Verzeichnis passt.
    pub beschaedigt: Vec<String>,
    /// Dokumentdateien ohne Eintrag im Verzeichnis (z. B. nach einem Abbruch).
    pub verwaist: Vec<String>,
    /// Halb geschriebene Dateien (`….teil`), relativ zum Tresorordner.
    pub unfertig: Vec<String>,
    /// Dateien, die nicht zum Tresor gehören. Sie werden nie angefasst.
    pub fremd: Vec<String>,
}

impl Befund {
    /// Ist alles in Ordnung (fremde Dateien stören nicht)?
    pub fn in_ordnung(&self) -> bool {
        self.fehlend.is_empty()
            && self.beschaedigt.is_empty()
            && self.verwaist.is_empty()
            && self.unfertig.is_empty()
    }
}

/// Das Schlüsselmaterial eines entsperrten Tresors. Liegt nur im
/// Arbeitsspeicher und wird beim Sperren überschrieben.
struct Offen {
    /// age-Schlüssel (X25519); nullt sich beim Verwerfen selbst.
    identitaet: x25519::Identity,
    /// Schlüssel für die Prüfsumme (HMAC-SHA-256) des Verzeichnisses.
    pruef: Zeroizing<[u8; 32]>,
    /// Höchster in dieser Sitzung gesehener Zähler des Verzeichnisses.
    gesehen: Cell<u64>,
}

/// Ein Tresorordner, gesperrt oder entsperrt.
pub struct Tresor {
    ordner: PathBuf,
    offen: Option<Offen>,
    arbeitsfaktor: u8,
}

impl Tresor {
    /// Liegt in diesem Ordner ein Tresor?
    pub fn vorhanden(ordner: &Path) -> bool {
        ordner.join(SCHLUESSELDATEI).is_file()
    }

    /// Legt einen neuen Tresor an und gibt ihn entsperrt zurück. Überschreibt
    /// nie einen vorhandenen Tresor.
    pub fn anlegen(ordner: impl Into<PathBuf>, passwort: &str) -> Ergebnis<Self> {
        Self::anlegen_mit(ordner, passwort, ARBEITSFAKTOR)
    }

    /// Wie [`Self::anlegen`], mit wählbarem Arbeitsfaktor (Tests: klein und schnell).
    pub(crate) fn anlegen_mit(
        ordner: impl Into<PathBuf>,
        passwort: &str,
        arbeitsfaktor: u8,
    ) -> Ergebnis<Self> {
        let ordner = ordner.into();
        passwort_pruefen(passwort)?;
        let dokumente = ordner.join(DOKUMENTE);
        let belegt = ordner.join(SCHLUESSELDATEI).exists()
            || fs::read_dir(&dokumente).is_ok_and(|mut d| d.next().is_some());
        if belegt {
            return Err(Fehler::SchonVorhanden);
        }
        ablage::ordner_anlegen(&ordner)?;
        ablage::ordner_anlegen(&dokumente)?;

        let mut pruef = Zeroizing::new([0u8; 32]);
        getrandom::fill(pruef.as_mut_slice()).map_err(io::Error::other)?;
        // Klassischer age-Schlüssel (X25519): von jeder age-Fassung lesbar.
        // Zur Abwägung gegen die neuen Post-Quanten-Schlüssel: docs/tresor.md.
        #[allow(deprecated)]
        let identitaet = x25519::Identity::generate();
        let offen = Offen {
            identitaet,
            pruef,
            gesehen: Cell::new(0),
        };
        let tresor = Tresor {
            ordner,
            offen: Some(offen),
            arbeitsfaktor,
        };
        ablage::atomar_schreiben(&tresor.ordner.join(LIESMICH), LIESMICH_TEXT.as_bytes())?;
        // Reihenfolge: Die Schlüsseldatei kommt zuletzt. Erst mit ihr „gibt“ es
        // den Tresor; ein Abbruch davor hinterlässt nichts Verwendbares.
        tresor.verzeichnis_schreiben(&mut Verzeichnis {
            format: FORMAT,
            ..Verzeichnis::default()
        })?;
        schluessel_schreiben(
            &tresor.ordner,
            passwort,
            tresor.offen()?,
            tresor.arbeitsfaktor,
        )?;
        Ok(tresor)
    }

    /// Öffnet einen vorhandenen Tresor im gesperrten Zustand.
    pub fn oeffnen(ordner: impl Into<PathBuf>) -> Ergebnis<Self> {
        let ordner = ordner.into();
        if !Self::vorhanden(&ordner) {
            return Err(Fehler::KeinTresor);
        }
        Ok(Tresor {
            ordner,
            offen: None,
            arbeitsfaktor: ARBEITSFAKTOR,
        })
    }

    #[cfg(test)]
    pub(crate) fn arbeitsfaktor_setzen(&mut self, log_n: u8) {
        self.arbeitsfaktor = log_n;
    }

    /// Der Tresorordner.
    pub fn ordner(&self) -> &Path {
        &self.ordner
    }

    /// Ist der Tresor entsperrt?
    pub fn ist_offen(&self) -> bool {
        self.offen.is_some()
    }

    /// Entsperrt den Tresor. Ein falsches Passwort kostet dieselbe
    /// Rechenarbeit wie ein richtiges und ergibt [`Fehler::FalschesPasswort`].
    pub fn entsperren(&mut self, passwort: &str) -> Ergebnis<()> {
        let offen = schluessel_lesen(&self.ordner.join(SCHLUESSELDATEI), passwort)?;
        self.offen = Some(offen);
        Ok(())
    }

    /// Sperrt den Tresor: Das Schlüsselmaterial wird überschrieben und verworfen.
    pub fn sperren(&mut self) {
        // `Offen` nullt beim Verwerfen: x25519::Identity (StaticSecret mit
        // zeroize) und der Prüfschlüssel (Zeroizing).
        self.offen = None;
    }

    /// Ändert das Passwort. Nur die Schlüsseldatei wird neu geschrieben (mit
    /// neuem Salz und dem aktuellen Arbeitsfaktor); die Dokumente bleiben,
    /// wie sie sind. Wer eine **alte Kopie** der Schlüsseldatei und das alte
    /// Passwort hat, kann den Tresor weiterhin lesen – siehe `docs/tresor.md`.
    pub fn passwort_aendern(&mut self, altes: &str, neues: &str) -> Ergebnis<()> {
        let pfad = self.ordner.join(SCHLUESSELDATEI);
        let offen = schluessel_lesen(&pfad, altes)?;
        passwort_pruefen(neues)?;
        schluessel_schreiben(&self.ordner, neues, &offen, self.arbeitsfaktor)
    }

    /// Listet die Dokumente (aus dem verschlüsselten Verzeichnis), neueste zuerst.
    pub fn auflisten(&self) -> Ergebnis<Vec<Eintrag>> {
        let mut d = self.verzeichnis_laden()?.dokumente;
        d.sort_by(|a, b| {
            b.hinzugefuegt
                .cmp(&a.hinzugefuegt)
                .then_with(|| a.name.cmp(&b.name))
        });
        Ok(d)
    }

    /// Fügt ein Dokument hinzu. Der Inhalt wird strömend gelesen und
    /// verschlüsselt geschrieben; unverschlüsselt berührt er die Platte nie.
    /// Schlägt etwas fehl, bleibt der Tresor, wie er war.
    pub fn hinzufuegen(
        &mut self,
        name: &str,
        notiz: Option<&str>,
        quelle: &mut dyn Read,
    ) -> Ergebnis<Eintrag> {
        let name = name_pruefen(name)?;
        let notiz = notiz_pruefen(notiz)?;
        // Zuerst das Verzeichnis: Ist es kaputt, wird gar nichts geschrieben.
        let mut verzeichnis = self.verzeichnis_laden()?;
        let empfaenger = self.offen()?.identitaet.to_public();

        let id = neue_id()?;
        let ziel = self.dokument_pfad(&id);
        let teil = ablage::teil_pfad(&ziel);
        let geschrieben = (|| -> Ergebnis<(String, u64)> {
            let datei = ablage::neu_anlegen(&teil)?;
            let mut strom = verschluesseln(&empfaenger, PruefSchreiber::new(datei))?;
            let mut puffer = Zeroizing::new(vec![0u8; PUFFER]);
            let mut groesse = 0u64;
            loop {
                let n = match quelle.read(&mut puffer) {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => return Err(e.into()),
                };
                strom.write_all(&puffer[..n])?;
                groesse += n as u64;
            }
            let (datei, sha256, _) = strom.finish()?.fertig();
            datei.sync_all()?;
            drop(datei);
            ablage::fertigstellen(&teil, &ziel)?;
            Ok((sha256, groesse))
        })();
        let (sha256, groesse) = match geschrieben {
            Ok(x) => x,
            Err(e) => {
                let _ = fs::remove_file(&teil);
                return Err(e);
            }
        };

        let eintrag = Eintrag {
            id,
            name,
            groesse,
            hinzugefuegt: jetzt(),
            notiz,
            sha256,
        };
        verzeichnis.dokumente.push(eintrag.clone());
        if let Err(e) = self.verzeichnis_schreiben(&mut verzeichnis) {
            // Ohne Eintrag wäre die Datei nur ein namenloser Rest.
            let _ = fs::remove_file(&ziel);
            return Err(e);
        }
        Ok(eintrag)
    }

    /// Entschlüsselt ein Dokument strömend nach `ziel` und gibt die Zahl der
    /// Bytes zurück. Vorher wird die Datei gegen die Prüfsumme im Verzeichnis
    /// geprüft: Bei beschädigten, abgeschnittenen oder vertauschten Dateien
    /// wird **nichts** ausgegeben.
    pub fn lesen(&self, id: &str, ziel: &mut dyn Write) -> Ergebnis<u64> {
        let verzeichnis = self.verzeichnis_laden()?;
        let eintrag = verzeichnis
            .dokumente
            .iter()
            .find(|e| e.id == id)
            .ok_or(Fehler::UnbekanntesDokument)?;
        let pfad = self.dokument_pfad(&eintrag.id);
        let (sha256, _) = match ablage::datei_pruefsumme(&pfad) {
            Ok(x) => x,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(Fehler::DokumentFehlt(eintrag.id.clone()))
            }
            Err(e) => return Err(e.into()),
        };
        if sha256 != eintrag.sha256 {
            return Err(Fehler::DokumentBeschaedigt(eintrag.id.clone()));
        }
        let n = entschluesseln_nach(&pfad, &self.offen()?.identitaet, ziel)
            .map_err(|e| e.fuer_dokument(&eintrag.id))?;
        if n != eintrag.groesse {
            return Err(Fehler::DokumentBeschaedigt(eintrag.id.clone()));
        }
        Ok(n)
    }

    /// Gibt einem Dokument einen neuen Namen (nur im Verzeichnis; die Datei
    /// auf der Platte heißt weiter nach ihrer Kennung).
    pub fn umbenennen(&mut self, id: &str, neuer_name: &str) -> Ergebnis<Eintrag> {
        let name = name_pruefen(neuer_name)?;
        self.eintrag_aendern(id, |e| e.name = name)
    }

    /// Setzt oder löscht die Notiz eines Dokuments.
    pub fn notiz_setzen(&mut self, id: &str, notiz: Option<&str>) -> Ergebnis<Eintrag> {
        let notiz = notiz_pruefen(notiz)?;
        self.eintrag_aendern(id, |e| e.notiz = notiz)
    }

    fn eintrag_aendern(
        &mut self,
        id: &str,
        aendern: impl FnOnce(&mut Eintrag),
    ) -> Ergebnis<Eintrag> {
        let mut verzeichnis = self.verzeichnis_laden()?;
        let eintrag = verzeichnis
            .dokumente
            .iter_mut()
            .find(|e| e.id == id)
            .ok_or(Fehler::UnbekanntesDokument)?;
        aendern(eintrag);
        let kopie = eintrag.clone();
        self.verzeichnis_schreiben(&mut verzeichnis)?;
        Ok(kopie)
    }

    /// Entfernt ein Dokument: erst aus dem Verzeichnis, dann die Datei. Das
    /// Löschen überschreibt die (verschlüsselten) Daten nicht; auf Sticks und
    /// SSDs ließe sich das ohnehin nicht zusichern.
    pub fn entfernen(&mut self, id: &str) -> Ergebnis<()> {
        let mut verzeichnis = self.verzeichnis_laden()?;
        let vorher = verzeichnis.dokumente.len();
        verzeichnis.dokumente.retain(|e| e.id != id);
        if verzeichnis.dokumente.len() == vorher {
            return Err(Fehler::UnbekanntesDokument);
        }
        self.verzeichnis_schreiben(&mut verzeichnis)?;
        match fs::remove_file(self.dokument_pfad(id)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            // Der Eintrag ist weg; die Datei bleibt als „verwaist“ sichtbar.
            Err(e) => Err(e.into()),
        }
    }

    /// Prüft den ganzen Tresor: fehlende, beschädigte und vertauschte Dateien,
    /// Reste nach einem Abbruch, fremde Dateien. Ändert nichts.
    pub fn pruefen(&self) -> Ergebnis<Befund> {
        let verzeichnis = self.verzeichnis_laden()?;
        let mut befund = self.ordner_sichten(&verzeichnis)?;
        for e in &verzeichnis.dokumente {
            match ablage::datei_pruefsumme(&self.dokument_pfad(&e.id)) {
                Ok((sha256, _)) if sha256 == e.sha256 => {}
                Ok(_) => befund.beschaedigt.push(e.id.clone()),
                Err(err) if err.kind() == io::ErrorKind::NotFound => {
                    befund.fehlend.push(e.id.clone())
                }
                Err(err) => return Err(err.into()),
            }
        }
        Ok(befund)
    }

    /// Löscht halb geschriebene Dateien (`….teil`) nach einem Abbruch. Sie
    /// enthalten nur verschlüsselte Bruchstücke. Gibt die Anzahl zurück.
    pub fn aufraeumen(&mut self) -> Ergebnis<usize> {
        self.offen()?;
        let befund = self.ordner_sichten(&Verzeichnis::default())?;
        for name in &befund.unfertig {
            fs::remove_file(self.ordner.join(name))?;
        }
        Ok(befund.unfertig.len())
    }

    /// Notfallhilfe: Nimmt Dokumentdateien ohne Eintrag wieder ins Verzeichnis
    /// auf, wenn sie sich mit dem Tresorschlüssel vollständig entschlüsseln
    /// lassen. Fehlt das Verzeichnis oder ist es beschädigt, wird ein neues
    /// angelegt (das beschädigte bleibt unter anderem Namen liegen). Namen,
    /// Notizen und Daten der Dokumente sind dann verloren, die Inhalte nicht.
    /// Wird nie von selbst aufgerufen.
    pub fn wiederherstellen(&mut self) -> Ergebnis<Vec<Eintrag>> {
        let gesehen = self.offen()?.gesehen.get();
        let mut neu_angelegt = false;
        let mut verzeichnis = match self.verzeichnis_laden() {
            Ok(v) => v,
            Err(Fehler::VerzeichnisFehlt) => {
                neu_angelegt = true;
                Verzeichnis::default()
            }
            Err(Fehler::VerzeichnisBeschaedigt) => {
                let alt = self.ordner.join(VERZEICHNISDATEI);
                let beiseite = self
                    .ordner
                    .join(format!("{VERZEICHNISDATEI}.beschaedigt-{}", jetzt()));
                fs::rename(&alt, &beiseite)?;
                neu_angelegt = true;
                Verzeichnis::default()
            }
            Err(e) => return Err(e),
        };
        verzeichnis.format = FORMAT;
        verzeichnis.zaehler = verzeichnis.zaehler.max(gesehen);

        let befund = self.ordner_sichten(&verzeichnis)?;
        let mut gerettet = Vec::new();
        for id in &befund.verwaist {
            let pfad = self.dokument_pfad(id);
            let Ok(groesse) =
                entschluesseln_nach(&pfad, &self.offen()?.identitaet, &mut io::sink())
            else {
                continue; // nicht mit diesem Schlüssel lesbar: bleibt liegen
            };
            let (sha256, _) = ablage::datei_pruefsumme(&pfad)?;
            let eintrag = Eintrag {
                id: id.clone(),
                name: format!("Wiederhergestellt {}", &id[..8]),
                groesse,
                hinzugefuegt: jetzt(),
                notiz: Some(
                    "Aus dem Ordner wiederhergestellt; Name und Datum sind verloren.".to_string(),
                ),
                sha256,
            };
            verzeichnis.dokumente.push(eintrag.clone());
            gerettet.push(eintrag);
        }
        if neu_angelegt || !gerettet.is_empty() {
            self.verzeichnis_schreiben(&mut verzeichnis)?;
        }
        Ok(gerettet)
    }

    // ---------------------------------------------------------------- intern

    fn offen(&self) -> Ergebnis<&Offen> {
        self.offen.as_ref().ok_or(Fehler::Gesperrt)
    }

    fn dokument_pfad(&self, id: &str) -> PathBuf {
        self.ordner.join(DOKUMENTE).join(format!("{id}{ENDUNG}"))
    }

    /// Sortiert, was im Ordner liegt (ohne Prüfsummen zu rechnen).
    fn ordner_sichten(&self, verzeichnis: &Verzeichnis) -> Ergebnis<Befund> {
        let mut befund = Befund::default();
        for eintrag in fs::read_dir(&self.ordner)? {
            let name = eintrag?.file_name().to_string_lossy().into_owned();
            if name.ends_with(TEIL) {
                befund.unfertig.push(name);
            } else if ![SCHLUESSELDATEI, VERZEICHNISDATEI, DOKUMENTE, LIESMICH]
                .contains(&name.as_str())
            {
                befund.fremd.push(name);
            }
        }
        match fs::read_dir(self.ordner.join(DOKUMENTE)) {
            Ok(liste) => {
                for eintrag in liste {
                    let name = eintrag?.file_name().to_string_lossy().into_owned();
                    let rel = format!("{DOKUMENTE}/{name}");
                    match name.strip_suffix(ENDUNG) {
                        Some(id) if gueltige_id(id) => {
                            if !verzeichnis.dokumente.iter().any(|e| e.id == id) {
                                befund.verwaist.push(id.to_string());
                            }
                        }
                        _ if name.ends_with(TEIL) => befund.unfertig.push(rel),
                        _ => befund.fremd.push(rel),
                    }
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        befund.verwaist.sort();
        befund.unfertig.sort();
        befund.fremd.sort();
        Ok(befund)
    }

    fn verzeichnis_laden(&self) -> Ergebnis<Verzeichnis> {
        let offen = self.offen()?;
        let pfad = self.ordner.join(VERZEICHNISDATEI);
        match fs::metadata(&pfad) {
            Ok(m) if m.len() > MAX_KLEINDATEI => return Err(Fehler::VerzeichnisBeschaedigt),
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(Fehler::VerzeichnisFehlt),
            Err(e) => return Err(e.into()),
        }
        let mut klar = Zeroizing::new(Vec::new());
        entschluesseln_nach(&pfad, &offen.identitaet, &mut *klar).map_err(|e| match e {
            LeseFehler::Ziel(e) => Fehler::EinAusgabe(e),
            LeseFehler::Quelle(_) => Fehler::VerzeichnisBeschaedigt,
        })?;
        // Aufbau: erste Zeile HMAC-SHA-256 (hex) über den Rest, dann JSON.
        let trenner = klar
            .iter()
            .position(|b| *b == b'\n')
            .ok_or(Fehler::VerzeichnisBeschaedigt)?;
        let (mac_hex, json) = (&klar[..trenner], &klar[trenner + 1..]);
        let erwartet = hex::decode(mac_hex).map_err(|_| Fehler::VerzeichnisBeschaedigt)?;
        // `verify_slice` vergleicht ohne frühen Abbruch.
        verzeichnis_mac(&offen.pruef, json)
            .verify_slice(&erwartet)
            .map_err(|_| Fehler::VerzeichnisBeschaedigt)?;
        let kopf: NurFormat =
            serde_json::from_slice(json).map_err(|_| Fehler::VerzeichnisBeschaedigt)?;
        if kopf.format > FORMAT {
            return Err(Fehler::FormatZuNeu(kopf.format));
        }
        let verzeichnis: Verzeichnis =
            serde_json::from_slice(json).map_err(|_| Fehler::VerzeichnisBeschaedigt)?;
        if verzeichnis.dokumente.iter().any(|e| !gueltige_id(&e.id)) {
            return Err(Fehler::VerzeichnisBeschaedigt);
        }
        if verzeichnis.zaehler < offen.gesehen.get() {
            return Err(Fehler::VerzeichnisZurueckgesetzt);
        }
        offen.gesehen.set(verzeichnis.zaehler);
        Ok(verzeichnis)
    }

    fn verzeichnis_schreiben(&self, verzeichnis: &mut Verzeichnis) -> Ergebnis<()> {
        let offen = self.offen()?;
        verzeichnis.zaehler += 1;
        let json = Zeroizing::new(serde_json::to_vec(verzeichnis).map_err(io::Error::other)?);
        let mac = hex::encode(verzeichnis_mac(&offen.pruef, &json).finalize().into_bytes());
        let mut strom = verschluesseln(&offen.identitaet.to_public(), Vec::new())?;
        strom.write_all(mac.as_bytes())?;
        strom.write_all(b"\n")?;
        strom.write_all(&json)?;
        let geheim = strom.finish()?;
        ablage::atomar_schreiben(&self.ordner.join(VERZEICHNISDATEI), &geheim)?;
        offen.gesehen.set(verzeichnis.zaehler);
        Ok(())
    }
}

// ------------------------------------------------------------ Schlüsseldatei

/// Inhalt der Schlüsseldatei: eine gewöhnliche age-Schlüsseldatei
/// (Kommentarzeilen mit `#`, dann der Schlüssel), damit `age -i` sie versteht.
fn schluessel_text(offen: &Offen) -> Zeroizing<String> {
    let mut pruef_hex = Zeroizing::new(hex::encode(offen.pruef.as_slice()));
    let geheim = offen.identitaet.to_string();
    let text = Zeroizing::new(format!(
        "# Funkloch Tresor – Schlüsseldatei. Nicht weitergeben.\n{KOPF_FORMAT}{FORMAT}\n{KOPF_PRUEF}{}\n{}\n",
        pruef_hex.as_str(),
        geheim.expose_secret()
    ));
    pruef_hex.zeroize();
    text
}

fn schluessel_auswerten(text: &str) -> Ergebnis<Offen> {
    let mut format = None;
    let mut pruef = None;
    let mut identitaet = None;
    for zeile in text.lines() {
        if let Some(v) = zeile.strip_prefix(KOPF_FORMAT) {
            format = v.trim().parse::<u32>().ok();
        } else if let Some(v) = zeile.strip_prefix(KOPF_PRUEF) {
            let mut roh = Zeroizing::new([0u8; 32]);
            if hex::decode_to_slice(v.trim(), roh.as_mut_slice()).is_ok() {
                pruef = Some(roh);
            }
        } else if zeile.starts_with("AGE-SECRET-KEY-1") {
            identitaet = x25519::Identity::from_str(zeile.trim()).ok();
        }
    }
    match format {
        Some(f) if f > FORMAT => return Err(Fehler::FormatZuNeu(f)),
        Some(_) => {}
        None => return Err(Fehler::SchluesseldateiBeschaedigt),
    }
    match (identitaet, pruef) {
        (Some(identitaet), Some(pruef)) => Ok(Offen {
            identitaet,
            pruef,
            gesehen: Cell::new(0),
        }),
        _ => Err(Fehler::SchluesseldateiBeschaedigt),
    }
}

fn schluessel_lesen(pfad: &Path, passwort: &str) -> Ergebnis<Offen> {
    let roh = match fs::metadata(pfad) {
        Ok(m) if m.len() > MAX_KLEINDATEI => return Err(Fehler::SchluesseldateiBeschaedigt),
        Ok(_) => fs::read(pfad)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(Fehler::KeinTresor),
        Err(e) => return Err(e.into()),
    };
    let entschluessler =
        Decryptor::new_buffered(&roh[..]).map_err(|_| Fehler::SchluesseldateiBeschaedigt)?;
    if !entschluessler.is_scrypt() {
        return Err(Fehler::SchluesseldateiBeschaedigt);
    }
    let mut identitaet = scrypt::Identity::new(SecretString::from(passwort.to_owned()));
    identitaet.set_max_work_factor(MAX_ARBEITSFAKTOR);
    let mut strom = entschluessler
        .decrypt(iter::once(&identitaet as &dyn age::Identity))
        .map_err(|e| match e {
            // Die Rechenarbeit (scrypt) ist an dieser Stelle schon geleistet –
            // für ein falsches Passwort genauso wie für ein richtiges.
            DecryptError::DecryptionFailed
            | DecryptError::KeyDecryptionFailed
            | DecryptError::NoMatchingKeys => Fehler::FalschesPasswort,
            DecryptError::ExcessiveWork { .. } => Fehler::ZuVielRechenarbeit,
            _ => Fehler::SchluesseldateiBeschaedigt,
        })?;
    let mut text = Zeroizing::new(String::new());
    strom
        .read_to_string(&mut text)
        .map_err(|_| Fehler::SchluesseldateiBeschaedigt)?;
    schluessel_auswerten(&text)
}

/// Schreibt die Schlüsseldatei neu: erst vorläufig, dann **zur Probe mit dem
/// Passwort wieder öffnen**, erst danach die alte ersetzen. So kann ein
/// Schreibfehler niemanden aussperren.
fn schluessel_schreiben(
    ordner: &Path,
    passwort: &str,
    offen: &Offen,
    arbeitsfaktor: u8,
) -> Ergebnis<()> {
    let mut empfaenger = scrypt::Recipient::new(SecretString::from(passwort.to_owned()));
    empfaenger.set_work_factor(arbeitsfaktor);
    let mut strom = verschluesseln(&empfaenger, Vec::new())?;
    strom.write_all(schluessel_text(offen).as_bytes())?;
    let geheim = strom.finish()?;

    let ziel = ordner.join(SCHLUESSELDATEI);
    let teil = ablage::teil_pfad(&ziel);
    let ergebnis = (|| -> Ergebnis<()> {
        let mut datei = ablage::neu_anlegen(&teil)?;
        datei.write_all(&geheim)?;
        datei.sync_all()?;
        drop(datei);
        let probe = schluessel_lesen(&teil, passwort)?;
        let gleich = probe.identitaet.to_string().expose_secret()
            == offen.identitaet.to_string().expose_secret()
            && *probe.pruef == *offen.pruef;
        if !gleich {
            return Err(Fehler::SchluesseldateiBeschaedigt);
        }
        ablage::fertigstellen(&teil, &ziel)?;
        Ok(())
    })();
    if ergebnis.is_err() {
        let _ = fs::remove_file(&teil);
    }
    ergebnis
}

// ------------------------------------------------------------ age-Hilfen

fn verschluesseln<W: Write>(
    empfaenger: &dyn age::Recipient,
    ziel: W,
) -> Ergebnis<age::stream::StreamWriter<W>> {
    let verschluessler = Encryptor::with_recipients(iter::once(empfaenger))
        .map_err(|e| io::Error::other(format!("age: {e}")))?;
    Ok(verschluessler.wrap_output(ziel)?)
}

/// Fehler beim Entschlüsseln, getrennt nach Seite: Liegt es an der
/// verschlüsselten Datei oder am Ziel (z. B. Datenträger voll)?
#[derive(Debug)]
enum LeseFehler {
    Quelle(io::Error),
    Ziel(io::Error),
}

impl LeseFehler {
    fn fuer_dokument(self, id: &str) -> Fehler {
        match self {
            LeseFehler::Quelle(e) if e.kind() == io::ErrorKind::NotFound => {
                Fehler::DokumentFehlt(id.to_string())
            }
            LeseFehler::Quelle(_) => Fehler::DokumentBeschaedigt(id.to_string()),
            LeseFehler::Ziel(e) => Fehler::EinAusgabe(e),
        }
    }
}

/// Entschlüsselt eine age-Datei strömend nach `ziel`.
fn entschluesseln_nach(
    pfad: &Path,
    identitaet: &x25519::Identity,
    ziel: &mut dyn Write,
) -> Result<u64, LeseFehler> {
    let datei = File::open(pfad).map_err(LeseFehler::Quelle)?;
    let ungueltig = |e: DecryptError| match e {
        DecryptError::Io(e) => LeseFehler::Quelle(e),
        e => LeseFehler::Quelle(io::Error::new(io::ErrorKind::InvalidData, e.to_string())),
    };
    let mut strom = Decryptor::new_buffered(BufReader::new(datei))
        .map_err(ungueltig)?
        .decrypt(iter::once(identitaet as &dyn age::Identity))
        .map_err(ungueltig)?;
    let mut puffer = Zeroizing::new(vec![0u8; PUFFER]);
    let mut gesamt = 0u64;
    loop {
        let n = match strom.read(&mut puffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(LeseFehler::Quelle(e)),
        };
        ziel.write_all(&puffer[..n]).map_err(LeseFehler::Ziel)?;
        gesamt += n as u64;
    }
    ziel.flush().map_err(LeseFehler::Ziel)?;
    Ok(gesamt)
}

fn verzeichnis_mac(pruef: &[u8; 32], json: &[u8]) -> Hmac<Sha256> {
    let mut mac =
        <Hmac<Sha256> as KeyInit>::new_from_slice(pruef).expect("HMAC nimmt Schlüssel jeder Länge");
    mac.update(MAC_VORSPANN);
    mac.update(json);
    mac
}

// ------------------------------------------------------------ Kleinkram

fn passwort_pruefen(passwort: &str) -> Ergebnis<()> {
    let bewertung = passwort::bewerten(passwort);
    if bewertung.annehmbar() {
        Ok(())
    } else {
        Err(Fehler::PasswortZuSchwach(bewertung))
    }
}

fn neue_id() -> Ergebnis<String> {
    let mut roh = [0u8; 16];
    getrandom::fill(&mut roh).map_err(io::Error::other)?;
    Ok(hex::encode(roh))
}

fn gueltige_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn jetzt() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn name_pruefen(name: &str) -> Ergebnis<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Fehler::UngueltigeEingabe("der Name ist leer"));
    }
    if name.chars().count() > MAX_NAME {
        return Err(Fehler::UngueltigeEingabe("der Name ist zu lang"));
    }
    if name
        .chars()
        .any(|c| c.is_control() || c == '/' || c == '\\')
    {
        return Err(Fehler::UngueltigeEingabe(
            "der Name enthält Steuerzeichen oder Schrägstriche",
        ));
    }
    Ok(name.to_string())
}

fn notiz_pruefen(notiz: Option<&str>) -> Ergebnis<Option<String>> {
    let Some(notiz) = notiz.map(str::trim).filter(|n| !n.is_empty()) else {
        return Ok(None);
    };
    if notiz.chars().count() > MAX_NOTIZ {
        return Err(Fehler::UngueltigeEingabe("die Notiz ist zu lang"));
    }
    if notiz.chars().any(|c| c.is_control() && c != '\n') {
        return Err(Fehler::UngueltigeEingabe("die Notiz enthält Steuerzeichen"));
    }
    Ok(Some(notiz.to_string()))
}

#[cfg(test)]
#[path = "tresor_tests.rs"]
mod tests;
