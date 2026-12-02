//! Schutz vor Überlastung durch einzelne Geräte: Zeitlimits je Phase und
//! Plätze je Quelladresse.
//!
//! Jedes Gerät im Heimnetz erreicht die Freigabe ohne Anmeldung. Ohne Grenzen
//! kann ein einziges Gerät alle Plätze belegen (große Antworten anfordern und
//! nicht lesen, Anfragen quälend langsam schicken, viele Verbindungen offen
//! halten). Deshalb:
//!
//! - **Leerlauf-Limits** statt eines Gesamtlimits: Abgebrochen wird, wenn in
//!   einer Richtung eine Zeit lang kein einziges Byte fließt. Lange Downloads
//!   und über Minuten gestreamte Antworten laufen weiter, solange sie fließen.
//! - **Plätze je Quelladresse**: Verbindungen und gleichzeitig bearbeitete
//!   Anfragen sind je Adresse begrenzt, dazu insgesamt. Der eigene Rechner
//!   (Loopback) ist von den Grenzen je Adresse ausgenommen und hat eine
//!   Reserve, die andere Geräte nicht belegen können.
//!
//! Die Werte lassen sich für Tests über die Umgebungsvariable
//! [`UMGEBUNG`] verkleinern (`name=wert,name=wert`; Zeiten in Millisekunden).

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Umgebungsvariable zum Überschreiben einzelner Werte (für Tests).
pub const UMGEBUNG: &str = "FUNKLOCH_FREIGABE_GRENZEN";

/// Alle Grenzen und Zeitlimits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grenzen {
    /// So lange darf eine offene Verbindung ohne (neue) Anfrage bleiben.
    pub ruhe: Duration,
    /// So lange darf es vom ersten Byte bis zum Ende der Kopfzeilen dauern
    /// (Gesamtzeit, kein Leerlauf: Kopfzeilen sind klein).
    pub kopf: Duration,
    /// Leerlauf beim Lesen des Anfragekörpers.
    pub koerper: Duration,
    /// Leerlauf beim Schreiben zur Gegenstelle.
    pub schreiben: Duration,
    /// Verbindungsaufbau zum Modul.
    pub modul_verbinden: Duration,
    /// Bis das Modul mit den Kopfzeilen antwortet (auch: Leerlauf beim Senden
    /// des Körpers ans Modul).
    pub modul_kopf: Duration,
    /// Leerlauf mitten in einer Antwort des Moduls.
    pub modul_pause: Duration,
    /// Leerlauf bei Ereignisströmen (`text/event-stream`) des Moduls.
    pub modul_strom: Duration,
    /// Offene Verbindungen insgesamt.
    pub verbindungen: usize,
    /// Offene Verbindungen je Quelladresse.
    pub verbindungen_je_ip: usize,
    /// Gleichzeitig bearbeitete Anfragen (Module, Dateien) insgesamt.
    pub anfragen: usize,
    /// Gleichzeitig bearbeitete Anfragen je Quelladresse.
    pub anfragen_je_ip: usize,
    /// So viele Plätze (Verbindungen und Anfragen) bleiben dem eigenen Rechner.
    pub reserve: usize,
    /// Die Grenzen je Adresse auch für den eigenen Rechner anwenden (Tests).
    pub auch_lokal: bool,
    /// Größter Anfragekörper, der an ein Modul geht (Bytes).
    pub max_anfrage: u64,
    /// Bis zu dieser Größe wird ein Anfragekörper erst ganz gelesen und dann mit
    /// Längenangabe ans Modul gegeben; Größeres wird durchgereicht.
    pub puffer: usize,
}

impl Default for Grenzen {
    fn default() -> Self {
        Grenzen {
            ruhe: Duration::from_secs(30),
            kopf: Duration::from_secs(10),
            koerper: Duration::from_secs(30),
            schreiben: Duration::from_secs(60),
            modul_verbinden: Duration::from_secs(3),
            modul_kopf: Duration::from_secs(30),
            modul_pause: Duration::from_secs(120),
            modul_strom: Duration::from_secs(30 * 60),
            verbindungen: 512,
            verbindungen_je_ip: 64,
            anfragen: 256,
            anfragen_je_ip: 32,
            reserve: 16,
            auch_lokal: false,
            max_anfrage: 256 * 1024 * 1024,
            puffer: 256 * 1024,
        }
    }
}

/// So viele abgewiesene Verbindungen warten höchstens auf ihre kurze Antwort.
pub const ABWEISER_SCHLANGE: usize = 8;

/// Offene Dateien, die das Programm neben Verbindungen und Anfragen braucht
/// (Ein-/Ausgabe, lauschender Socket, mDNS, abgewiesene Verbindungen, Luft).
const DATEIEN_SONST: u64 = 32;

impl Grenzen {
    /// Verkleinert die Plätze, wenn das Betriebssystem dem Programm nur
    /// `limit` offene Dateien erlaubt: Jede Verbindung braucht eine, jede
    /// Anfrage eine weitere (Verbindung zum Modul oder Datei). Sonst nähme der
    /// Server irgendwann nichts mehr an, statt mit 503 zu antworten.
    pub fn an_dateigrenze(mut self, limit: u64) -> Self {
        let frei = usize::try_from(limit.saturating_sub(DATEIEN_SONST)).unwrap_or(usize::MAX);
        if frei < self.verbindungen + self.anfragen {
            self.verbindungen = (frei * 2 / 3).max(2);
            self.anfragen = (frei / 3).max(1);
            self.reserve = self.reserve.min(self.verbindungen / 4);
            self.verbindungen_je_ip = self.verbindungen_je_ip.min(self.verbindungen);
            self.anfragen_je_ip = self.anfragen_je_ip.min(self.anfragen);
        }
        self
    }

    /// Überschreibt einzelne Werte (`name=wert,…`). Unbekanntes ist ein Fehler,
    /// damit sich ein Test nicht still auf Standardwerte verlässt.
    pub fn mit(mut self, text: &str) -> Result<Self, String> {
        for teil in text.split(',').map(str::trim).filter(|t| !t.is_empty()) {
            let (name, wert) = teil
                .split_once('=')
                .ok_or_else(|| format!("{UMGEBUNG}: „{teil}“ ohne ="))?;
            let zahl: u64 = wert
                .trim()
                .parse()
                .map_err(|_| format!("{UMGEBUNG}: {name}: keine Zahl: {wert}"))?;
            let ms = Duration::from_millis(zahl.max(1));
            let anzahl = usize::try_from(zahl).unwrap_or(usize::MAX);
            match name.trim() {
                "ruhe_ms" => self.ruhe = ms,
                "kopf_ms" => self.kopf = ms,
                "koerper_ms" => self.koerper = ms,
                "schreiben_ms" => self.schreiben = ms,
                "modul_verbinden_ms" => self.modul_verbinden = ms,
                "modul_kopf_ms" => self.modul_kopf = ms,
                "modul_pause_ms" => self.modul_pause = ms,
                "modul_strom_ms" => self.modul_strom = ms,
                "verbindungen" => self.verbindungen = anzahl,
                "verbindungen_je_ip" => self.verbindungen_je_ip = anzahl,
                "anfragen" => self.anfragen = anzahl,
                "anfragen_je_ip" => self.anfragen_je_ip = anzahl,
                "reserve" => self.reserve = anzahl,
                "auch_lokal" => self.auch_lokal = zahl != 0,
                "max_anfrage" => self.max_anfrage = zahl,
                "puffer" => self.puffer = anzahl,
                n => return Err(format!("{UMGEBUNG}: unbekannter Name: {n}")),
            }
        }
        Ok(self)
    }
}

/// Warum es keinen Platz gibt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Voll {
    /// Diese Quelladresse hat ihre Plätze ausgeschöpft (429).
    Geraet,
    /// Insgesamt ist alles belegt (503).
    Gesamt,
}

/// Welche Art Platz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Art {
    Verbindung,
    Anfrage,
}

#[derive(Default)]
struct Stand {
    verbindungen: usize,
    anfragen: usize,
    /// Je Quelladresse: (Verbindungen, Anfragen).
    je_ip: HashMap<IpAddr, (usize, usize)>,
}

/// Zählt belegte Plätze.
#[derive(Default)]
pub struct Zaehler {
    stand: Mutex<Stand>,
}

/// Ein belegter Platz; wird beim Verwerfen frei.
pub struct Platz {
    zaehler: Arc<Zaehler>,
    ip: IpAddr,
    art: Art,
}

/// Dieselbe Adresse in einheitlicher Form (IPv4 in IPv6 → IPv4).
pub fn einheitlich(ip: IpAddr) -> IpAddr {
    ip.to_canonical()
}

impl Zaehler {
    /// Platz für eine Verbindung dieser Quelladresse.
    pub fn verbindung(self: &Arc<Self>, ip: IpAddr, g: &Grenzen) -> Result<Platz, Voll> {
        self.belegen(ip, g, Art::Verbindung)
    }

    /// Platz für eine Anfrage dieser Quelladresse (Modul oder Datei).
    pub fn anfrage(self: &Arc<Self>, ip: IpAddr, g: &Grenzen) -> Result<Platz, Voll> {
        self.belegen(ip, g, Art::Anfrage)
    }

    fn belegen(self: &Arc<Self>, ip: IpAddr, g: &Grenzen, art: Art) -> Result<Platz, Voll> {
        let ip = einheitlich(ip);
        let eigener = ip.is_loopback() && !g.auch_lokal;
        let (gesamt, je_ip) = match art {
            Art::Verbindung => (g.verbindungen, g.verbindungen_je_ip),
            Art::Anfrage => (g.anfragen, g.anfragen_je_ip),
        };
        // Andere Geräte lassen dem eigenen Rechner eine Reserve.
        let gesamt = if eigener {
            gesamt
        } else {
            gesamt.saturating_sub(g.reserve).max(1)
        };
        let mut s = self.stand.lock().unwrap_or_else(|e| e.into_inner());
        let belegt = match art {
            Art::Verbindung => s.verbindungen,
            Art::Anfrage => s.anfragen,
        };
        if belegt >= gesamt {
            return Err(Voll::Gesamt);
        }
        let eintrag = s.je_ip.entry(ip).or_insert((0, 0));
        let bei_ip = match art {
            Art::Verbindung => &mut eintrag.0,
            Art::Anfrage => &mut eintrag.1,
        };
        if !eigener && *bei_ip >= je_ip {
            let leer = *eintrag == (0, 0);
            if leer {
                s.je_ip.remove(&ip);
            }
            return Err(Voll::Geraet);
        }
        *bei_ip += 1;
        match art {
            Art::Verbindung => s.verbindungen += 1,
            Art::Anfrage => s.anfragen += 1,
        }
        Ok(Platz {
            zaehler: Arc::clone(self),
            ip,
            art,
        })
    }

    /// Belegte Plätze: (Verbindungen, Anfragen, Adressen).
    #[cfg(test)]
    fn belegt(&self) -> (usize, usize, usize) {
        let s = self.stand.lock().unwrap_or_else(|e| e.into_inner());
        (s.verbindungen, s.anfragen, s.je_ip.len())
    }
}

impl Drop for Platz {
    fn drop(&mut self) {
        let mut s = self.zaehler.stand.lock().unwrap_or_else(|e| e.into_inner());
        match self.art {
            Art::Verbindung => s.verbindungen = s.verbindungen.saturating_sub(1),
            Art::Anfrage => s.anfragen = s.anfragen.saturating_sub(1),
        }
        if let Some(e) = s.je_ip.get_mut(&self.ip) {
            match self.art {
                Art::Verbindung => e.0 = e.0.saturating_sub(1),
                Art::Anfrage => e.1 = e.1.saturating_sub(1),
            }
            if *e == (0, 0) {
                s.je_ip.remove(&self.ip);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    fn klein() -> Grenzen {
        Grenzen {
            verbindungen: 6,
            verbindungen_je_ip: 3,
            anfragen: 5,
            anfragen_je_ip: 2,
            reserve: 2,
            ..Grenzen::default()
        }
    }

    #[test]
    fn je_adresse_und_gesamt() {
        let g = klein();
        let z = Arc::new(Zaehler::default());
        let a = ip("192.168.1.5");
        let plaetze: Vec<Platz> = (0..3).map(|_| z.verbindung(a, &g).unwrap()).collect();
        assert_eq!(z.verbindung(a, &g).err(), Some(Voll::Geraet));
        // Dieselbe Adresse als IPv4-in-IPv6 zählt mit.
        assert_eq!(
            z.verbindung(ip("::ffff:192.168.1.5"), &g).err(),
            Some(Voll::Geraet)
        );
        // Ein zweites Gerät bekommt den letzten Platz außerhalb der Reserve …
        let b = z.verbindung(ip("192.168.1.6"), &g).unwrap();
        assert_eq!(
            z.verbindung(ip("192.168.1.7"), &g).err(),
            Some(Voll::Gesamt)
        );
        // … der eigene Rechner kommt trotzdem durch, ohne Grenze je Adresse.
        let l1 = z.verbindung(ip("127.0.0.1"), &g).unwrap();
        let l2 = z.verbindung(ip("::1"), &g).unwrap();
        assert_eq!(z.verbindung(ip("127.0.0.1"), &g).err(), Some(Voll::Gesamt));
        assert_eq!(z.belegt(), (6, 0, 4));
        drop((plaetze, b, l1, l2));
        assert_eq!(z.belegt(), (0, 0, 0));
    }

    #[test]
    fn anfragen_getrennt_gezaehlt() {
        let g = klein();
        let z = Arc::new(Zaehler::default());
        let a = ip("10.0.0.2");
        let _v = z.verbindung(a, &g).unwrap();
        let p1 = z.anfrage(a, &g).unwrap();
        let _p2 = z.anfrage(a, &g).unwrap();
        assert_eq!(z.anfrage(a, &g).err(), Some(Voll::Geraet));
        drop(p1);
        assert!(z.anfrage(a, &g).is_ok());
        assert_eq!(z.belegt(), (1, 1, 1));
        // Abgewiesene Adressen hinterlassen keinen Eintrag.
        let eng = Grenzen {
            anfragen_je_ip: 0,
            ..klein()
        };
        assert_eq!(z.anfrage(ip("10.0.0.3"), &eng).err(), Some(Voll::Geraet));
        assert_eq!(z.belegt().2, 1);
    }

    #[test]
    fn auch_lokal_begrenzt_loopback() {
        let g = Grenzen {
            auch_lokal: true,
            ..klein()
        };
        let z = Arc::new(Zaehler::default());
        let l = ip("127.0.0.1");
        let _p: Vec<Platz> = (0..3).map(|_| z.verbindung(l, &g).unwrap()).collect();
        assert_eq!(z.verbindung(l, &g).err(), Some(Voll::Geraet));
    }

    #[test]
    fn kleine_dateigrenze_verkleinert_die_plaetze() {
        let voll = Grenzen::default();
        assert_eq!(voll.clone().an_dateigrenze(2048), voll);
        assert_eq!(voll.clone().an_dateigrenze(u64::MAX), voll);
        let g = voll.clone().an_dateigrenze(256);
        assert_eq!((g.verbindungen, g.anfragen), (149, 74));
        assert!(g.verbindungen + g.anfragen + 32 <= 256);
        assert_eq!((g.verbindungen_je_ip, g.anfragen_je_ip), (64, 32));
        let g = voll.clone().an_dateigrenze(40);
        assert_eq!((g.verbindungen, g.anfragen, g.reserve), (5, 2, 1));
        assert_eq!((g.verbindungen_je_ip, g.anfragen_je_ip), (5, 2));
        let g = voll.an_dateigrenze(0);
        assert_eq!((g.verbindungen, g.anfragen, g.reserve), (2, 1, 0));
    }

    #[test]
    fn werte_ueberschreiben() {
        let g = Grenzen::default()
            .mit("kopf_ms=250, anfragen_je_ip=4,auch_lokal=1,max_anfrage=1000")
            .unwrap();
        assert_eq!(g.kopf, Duration::from_millis(250));
        assert_eq!(
            (g.anfragen_je_ip, g.auch_lokal, g.max_anfrage),
            (4, true, 1000)
        );
        assert_eq!(g.ruhe, Grenzen::default().ruhe);
        assert!(Grenzen::default().mit("gibtsnicht=1").is_err());
        assert!(Grenzen::default().mit("kopf_ms=x").is_err());
        assert!(Grenzen::default().mit("kopf_ms").is_err());
        assert_eq!(Grenzen::default().mit("").unwrap(), Grenzen::default());
    }
}
