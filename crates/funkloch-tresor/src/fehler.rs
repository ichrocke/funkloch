//! Fehler des Tresors. Jeder Fall ist so benannt, dass die Oberfläche später
//! einen verständlichen deutschen Satz daraus machen kann.

use std::fmt;
use std::io;

use crate::passwort::Bewertung;

/// Ergebnis mit [`Fehler`].
pub type Ergebnis<T> = Result<T, Fehler>;

#[derive(Debug)]
pub enum Fehler {
    /// Im Ordner liegt kein Tresor (keine Schlüsseldatei).
    KeinTresor,
    /// Im Ordner liegt schon ein Tresor (oder etwas anderes); es wird nichts überschrieben.
    SchonVorhanden,
    /// Der Tresor ist gesperrt; erst entsperren.
    Gesperrt,
    /// Das Passwort stimmt nicht. Eine im Inneren beschädigte Schlüsseldatei
    /// sieht genauso aus – beides lässt sich nicht unterscheiden.
    FalschesPasswort,
    /// Das neue Passwort ist zu kurz oder zu schwach.
    PasswortZuSchwach(Bewertung),
    /// Die Schlüsseldatei ist keine gültige age-Datei oder hat einen unerwarteten Inhalt.
    SchluesseldateiBeschaedigt,
    /// Die Schlüsseldatei verlangt mehr Rechenarbeit, als dieses Programm zulässt
    /// (vermutlich manipuliert).
    ZuVielRechenarbeit,
    /// Der Tresor wurde von einer neueren Programmversion angelegt.
    FormatZuNeu(u32),
    /// Das Verzeichnis (`verzeichnis.age`) fehlt.
    VerzeichnisFehlt,
    /// Das Verzeichnis ist beschädigt, gehört nicht zu diesem Tresor oder wurde verändert.
    VerzeichnisBeschaedigt,
    /// Das Verzeichnis ist älter als ein in dieser Sitzung schon gesehener Stand.
    VerzeichnisZurueckgesetzt,
    /// Kein Dokument mit dieser Kennung.
    UnbekanntesDokument,
    /// Das Dokument steht im Verzeichnis, die Datei fehlt aber.
    DokumentFehlt(String),
    /// Die Datei des Dokuments ist beschädigt, abgeschnitten oder vertauscht.
    DokumentBeschaedigt(String),
    /// Name oder Notiz sind leer, zu lang oder enthalten unzulässige Zeichen.
    UngueltigeEingabe(&'static str),
    /// Fehler des Datenträgers (voll, schreibgeschützt, entfernt …).
    EinAusgabe(io::Error),
}

impl fmt::Display for Fehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fehler::KeinTresor => write!(f, "In diesem Ordner liegt kein Tresor."),
            Fehler::SchonVorhanden => write!(
                f,
                "In diesem Ordner liegt schon ein Tresor oder andere Dateien; es wird nichts überschrieben."
            ),
            Fehler::Gesperrt => write!(f, "Der Tresor ist gesperrt."),
            Fehler::FalschesPasswort => write!(
                f,
                "Das Passwort stimmt nicht (oder die Schlüsseldatei ist beschädigt)."
            ),
            Fehler::PasswortZuSchwach(_) => write!(f, "Das Passwort ist zu kurz oder zu schwach."),
            Fehler::SchluesseldateiBeschaedigt => {
                write!(f, "Die Schlüsseldatei des Tresors ist beschädigt.")
            }
            Fehler::ZuVielRechenarbeit => write!(
                f,
                "Die Schlüsseldatei verlangt ungewöhnlich viel Rechenarbeit und wird nicht geöffnet."
            ),
            Fehler::FormatZuNeu(v) => write!(
                f,
                "Der Tresor hat das neuere Format {v}; bitte Funkloch Tresor aktualisieren."
            ),
            Fehler::VerzeichnisFehlt => write!(f, "Das Verzeichnis des Tresors fehlt."),
            Fehler::VerzeichnisBeschaedigt => {
                write!(f, "Das Verzeichnis des Tresors ist beschädigt oder wurde verändert.")
            }
            Fehler::VerzeichnisZurueckgesetzt => write!(
                f,
                "Das Verzeichnis des Tresors ist älter als der zuletzt gesehene Stand."
            ),
            Fehler::UnbekanntesDokument => write!(f, "Dieses Dokument gibt es nicht."),
            Fehler::DokumentFehlt(id) => write!(f, "Die Datei des Dokuments {id} fehlt."),
            Fehler::DokumentBeschaedigt(id) => write!(
                f,
                "Die Datei des Dokuments {id} ist beschädigt, unvollständig oder vertauscht."
            ),
            Fehler::UngueltigeEingabe(was) => write!(f, "Ungültige Eingabe: {was}."),
            Fehler::EinAusgabe(e) => write!(f, "Fehler beim Lesen oder Schreiben: {e}"),
        }
    }
}

impl std::error::Error for Fehler {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Fehler::EinAusgabe(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for Fehler {
    fn from(e: io::Error) -> Self {
        Fehler::EinAusgabe(e)
    }
}
