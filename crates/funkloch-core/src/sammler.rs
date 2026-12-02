//! „Suche über alles“: fragt die laufenden Module über `GET /api/search`
//! (Format 1, `docs/suche.md`) ab und sammelt die Treffer je Programm.
//!
//! - Jedes Modul wird in einem eigenen Thread gefragt, mit kurzen Zeitlimits
//!   ([`VERBINDEN`], [`GESAMT`]) und höchstens [`MAX_ANTWORT`] Bytes Antwort.
//!   Ein langsames oder kaputtes Modul stört die anderen nicht.
//! - Gefragt wird nur auf diesem Rechner: Die Basis-Adresse (aus der
//!   `ready`-Zeile des Moduls) muss `http://127.0.0.1:<port>` oder
//!   `http://[::1]:<port>` sein. Weiterleitungen werden nicht verfolgt, ein
//!   Proxy aus der Umgebung wird nicht benutzt.
//! - Jeder Treffer wird geprüft: `url` muss ein relativer Pfad sein (führendes
//!   `/`, kein `//`, kein `\`, keine Steuer- oder Leerzeichen); sonst fällt der
//!   Treffer weg. Die Zieladresse ist Basis + Pfad (der Pfad trägt schon das
//!   `--base-path`-Präfix; die Module nehmen ihn auch direkt an). `title` und
//!   `snippet` werden zu einer Zeile Klartext und gekürzt; `art` gilt nur als
//!   kurzer Schlüssel aus Kleinbuchstaben, Ziffern und `-`.
//! - 503 heißt „noch nicht bereit“ (Karte baut ihr Ortsverzeichnis auf; Frist
//!   aus `Retry-After`), 404 „kennt die Suche nicht“ (ältere Version). Alles
//!   andere, was nicht passt, wird zu einer Gruppe mit Fehler – nie zu einem
//!   Absturz.
//! - [`Sammler`] zählt die Anfragen durch: Antworten einer älteren Anfrage
//!   (der Suchtext hat sich inzwischen geändert) werden verworfen.

use std::io::Read;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use url::Url;

use crate::suche::{kuerzen, LIMIT_MAX, MAX_AUSZUG, MAX_Q_ZEICHEN, MAX_TITEL};

/// Zeitlimit für den Verbindungsaufbau.
pub const VERBINDEN: Duration = Duration::from_secs(1);
/// Zeitlimit für die ganze Anfrage (Verbinden, Antwort, Lesen).
pub const GESAMT: Duration = Duration::from_millis(2500);
/// Größte angenommene Antwort in Bytes.
pub const MAX_ANTWORT: u64 = 256 * 1024;
/// Längster angenommener Pfad in `url`.
const MAX_PFAD: usize = 2048;
/// Längster Schlüssel in `art`.
const MAX_ART: usize = 32;
/// Frist, wenn ein Modul „noch nicht bereit“ meldet, aber keine nennt.
const FRIST_STANDARD: Duration = Duration::from_secs(2);
/// Längste angenommene Frist aus `Retry-After`.
const FRIST_MAX: Duration = Duration::from_secs(30);

/// Feste Reihenfolge der Gruppen: eigene Inhalte vor Nachschlagewerken.
/// Andere Module folgen danach (nach Kennung).
pub const REIHENFOLGE: &[&str] = &[
    "funkloch-notizen",
    "funkloch-vorsorge",
    "funkloch-brett",
    "funkloch-karte",
    "funkloch-wiki",
];

/// Platz eines Moduls in [`REIHENFOLGE`] (unbekannte Module danach).
pub fn rang(modul: &str) -> usize {
    REIHENFOLGE
        .iter()
        .position(|m| *m == modul)
        .unwrap_or(REIHENFOLGE.len())
}

/// Ein laufendes Modul, das gefragt werden soll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ziel {
    /// Modul-ID.
    pub modul: String,
    /// Adresse aus der `ready`-Zeile, z. B. `http://127.0.0.1:53412/`.
    pub basis: String,
}

/// Ein geprüfter Treffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Treffer {
    /// Titel (eine Zeile Klartext, höchstens [`MAX_TITEL`] Zeichen).
    pub titel: String,
    /// Auszug (eine Zeile Klartext, höchstens [`MAX_AUSZUG`] Zeichen; darf leer sein).
    pub auszug: String,
    /// Art des Treffers (`artikel`, `ort`, `notiz` …), wenn das Modul sie nennt.
    pub art: Option<String>,
    /// Zieladresse zum Öffnen im Browser (`http://127.0.0.1:<port>/<pfad>`).
    pub adresse: String,
}

/// Was schiefgehen kann.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fehler {
    /// Die Basis-Adresse ist keine Adresse auf diesem Rechner.
    Adresse,
    /// Keine Verbindung.
    Verbindung,
    /// Keine Antwort innerhalb von [`GESAMT`].
    Zeitlimit,
    /// Unerwarteter HTTP-Status.
    Status(u16),
    /// Antwort größer als [`MAX_ANTWORT`].
    ZuGross,
    /// Antwort ist kein JSON-Feld im Format 1.
    Antwort,
}

/// Ergebnis für ein Modul.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ergebnis {
    /// Treffer (kann leer sein: keine Treffer). `verworfen` zählt die
    /// Einträge, die die Prüfung nicht bestanden haben.
    Treffer {
        /// Die geprüften Treffer in der Reihenfolge des Moduls.
        treffer: Vec<Treffer>,
        /// Anzahl verworfener Einträge.
        verworfen: usize,
    },
    /// Modul bereitet die Suche noch vor (503); später noch einmal fragen.
    NichtBereit {
        /// Frist bis zur nächsten Frage (aus `Retry-After`, begrenzt).
        frist: Duration,
    },
    /// Modul kennt die Suche nicht (404): wird übersprungen, kein Fehler.
    KeineSuche,
    /// Fehler (Zeile „antwortet nicht“).
    Fehler(Fehler),
}

/// Ergebnis eines Moduls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gruppe {
    /// Modul-ID.
    pub modul: String,
    /// Was das Modul geliefert hat.
    pub ergebnis: Ergebnis,
}

impl Gruppe {
    /// Die Treffer (leer bei allen anderen Ergebnissen).
    pub fn treffer(&self) -> &[Treffer] {
        match &self.ergebnis {
            Ergebnis::Treffer { treffer, .. } => treffer,
            _ => &[],
        }
    }
}

/// Bringt die Gruppen in Anzeige-Reihenfolge: feste [`REIHENFOLGE`]
/// (eigene Inhalte vor Nachschlagewerken), dann nach Kennung. Bewusst ohne
/// Vorrang für genau passende Titel: Die eigenen Notizen stehen immer oben.
pub fn sortieren(gruppen: &mut [Gruppe]) {
    gruppen.sort_by_cached_key(|g| schluessel(&g.modul));
}

/// Sortierschlüssel einer Gruppe (siehe [`sortieren`]); für Aufrufer, die
/// die Gruppen in eigenen Typen halten.
pub fn schluessel(modul: &str) -> (usize, String) {
    (rang(modul), modul.to_string())
}

/// Basis-Adresse prüfen: nur `http://127.0.0.1:<port>` oder `http://[::1]:<port>`.
/// Liefert die Adresse ohne Pfad.
pub fn basis_pruefen(basis: &str) -> Option<Url> {
    let u = Url::parse(basis).ok()?;
    let lokal = match u.host()? {
        url::Host::Ipv4(ip) => ip == std::net::Ipv4Addr::LOCALHOST,
        url::Host::Ipv6(ip) => ip == std::net::Ipv6Addr::LOCALHOST,
        url::Host::Domain(_) => false,
    };
    if u.scheme() != "http" || !lokal || u.port().is_none() {
        return None;
    }
    if !u.username().is_empty() || u.password().is_some() {
        return None;
    }
    let mut ohne = u;
    ohne.set_path("/");
    ohne.set_query(None);
    ohne.set_fragment(None);
    Some(ohne)
}

/// Ist `pfad` ein relativer Pfad, den man an die Basis hängen darf?
/// Führendes `/`, kein `//` (fremder Rechner), kein `\` (Browser lesen `/\`
/// wie `//`), keine Steuer- oder Leerzeichen, nicht zu lang.
pub fn pfad_erlaubt(pfad: &str) -> bool {
    pfad.len() <= MAX_PFAD
        && pfad.starts_with('/')
        && !pfad.starts_with("//")
        && !pfad.contains('\\')
        && !pfad.chars().any(|c| c.is_control() || c.is_whitespace())
}

/// Zieladresse aus Basis und Pfad; `None`, wenn der Pfad nicht erlaubt ist
/// oder das Ergebnis woanders hinzeigt als die Basis.
pub fn zieladresse(basis: &Url, pfad: &str) -> Option<String> {
    if !pfad_erlaubt(pfad) {
        return None;
    }
    let ziel = basis.join(pfad).ok()?;
    let gleich = ziel.scheme() == basis.scheme()
        && ziel.host() == basis.host()
        && ziel.port() == basis.port()
        && ziel.username().is_empty()
        && ziel.password().is_none();
    gleich.then(|| ziel.to_string())
}

/// Unsichtbare Zeichen, die die Leserichtung umdrehen (Täuschung im Titel).
fn richtungszeichen(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// Eine Zeile Klartext: Steuerzeichen werden zu Leerzeichen, Leerraum wird
/// zusammengefasst, Richtungszeichen fallen weg; höchstens `max` Zeichen.
pub fn klartext(s: &str, max: usize) -> String {
    let roh: String = s
        .chars()
        .take(max * 4)
        .filter(|c| !richtungszeichen(*c))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    kuerzen(&roh.split_whitespace().collect::<Vec<_>>().join(" "), max)
}

/// `art` nur als kurzer Schlüssel (`a-z`, `0-9`, `-`).
fn art_pruefen(art: Option<&str>) -> Option<String> {
    let a = art?.trim();
    let ok = !a.is_empty()
        && a.len() <= MAX_ART
        && a.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    ok.then(|| a.to_string())
}

/// Ein Eintrag, wie er vom Modul kommt (unbekannte Felder werden ignoriert).
#[derive(Deserialize)]
struct Roh {
    title: Option<serde_json::Value>,
    snippet: Option<serde_json::Value>,
    url: Option<serde_json::Value>,
    art: Option<serde_json::Value>,
}

/// Wertet den Rumpf einer 200-Antwort aus.
pub fn auswerten(basis: &Url, rumpf: &[u8]) -> Ergebnis {
    let Ok(liste) = serde_json::from_slice::<Vec<serde_json::Value>>(rumpf) else {
        return Ergebnis::Fehler(Fehler::Antwort);
    };
    let mut treffer = Vec::new();
    let mut verworfen = 0;
    for wert in liste {
        let geprueft = serde_json::from_value::<Roh>(wert).ok().and_then(|r| {
            let text = |v: &Option<serde_json::Value>| v.as_ref()?.as_str().map(str::to_string);
            let titel = klartext(&text(&r.title)?, MAX_TITEL);
            let adresse = zieladresse(basis, &text(&r.url)?)?;
            (!titel.is_empty()).then(|| Treffer {
                titel,
                auszug: klartext(&text(&r.snippet).unwrap_or_default(), MAX_AUSZUG),
                art: art_pruefen(text(&r.art).as_deref()),
                adresse,
            })
        });
        match geprueft {
            Some(t) if treffer.len() < LIMIT_MAX => treffer.push(t),
            Some(_) => {}
            None => verworfen += 1,
        }
    }
    Ergebnis::Treffer { treffer, verworfen }
}

/// Frist aus `Retry-After` (Sekunden), begrenzt auf 1 bis 30 s.
fn frist(kopf: Option<&str>) -> Duration {
    kopf.and_then(|v| v.trim().parse::<u64>().ok())
        .map(|s| Duration::from_secs(s).clamp(Duration::from_secs(1), FRIST_MAX))
        .unwrap_or(FRIST_STANDARD)
}

/// HTTP-Klient für die Abfragen (nur Loopback, kurze Zeitlimits).
#[derive(Clone)]
pub struct Klient {
    agent: ureq::Agent,
}

impl std::fmt::Debug for Klient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Klient")
    }
}

impl Default for Klient {
    fn default() -> Self {
        Self::new(VERBINDEN, GESAMT)
    }
}

impl Klient {
    /// Klient mit eigenen Zeitlimits (Tests).
    pub fn new(verbinden: Duration, gesamt: Duration) -> Self {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .proxy(None)
            .user_agent("funkloch")
            .timeout_connect(Some(verbinden))
            .timeout_global(Some(gesamt))
            .build();
        Self {
            agent: config.new_agent(),
        }
    }

    /// Fragt ein Modul (blockiert höchstens etwa [`GESAMT`]).
    pub fn abfragen(&self, ziel: &Ziel, q: &str, limit: usize) -> Gruppe {
        Gruppe {
            modul: ziel.modul.clone(),
            ergebnis: self.ergebnis(ziel, q, limit),
        }
    }

    fn ergebnis(&self, ziel: &Ziel, q: &str, limit: usize) -> Ergebnis {
        let Some(basis) = basis_pruefen(&ziel.basis) else {
            return Ergebnis::Fehler(Fehler::Adresse);
        };
        let mut adresse = basis.clone();
        adresse.set_path("/api/search");
        let q: String = q.trim().chars().take(MAX_Q_ZEICHEN).collect();
        adresse
            .query_pairs_mut()
            .append_pair("q", &q)
            .append_pair("limit", &limit.clamp(1, LIMIT_MAX).to_string());
        let antwort = match self
            .agent
            .get(adresse.as_str())
            .header("Accept", "application/json")
            .call()
        {
            Ok(a) => a,
            Err(e) => return Ergebnis::Fehler(fehler_von(e)),
        };
        let status = antwort.status().as_u16();
        match status {
            200 => {}
            503 => {
                let kopf = antwort
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok());
                return Ergebnis::NichtBereit { frist: frist(kopf) };
            }
            404 => return Ergebnis::KeineSuche,
            s => return Ergebnis::Fehler(Fehler::Status(s)),
        }
        let mut rumpf = Vec::new();
        let gelesen = antwort
            .into_body()
            .into_reader()
            .take(MAX_ANTWORT + 1)
            .read_to_end(&mut rumpf);
        if let Err(e) = gelesen {
            return Ergebnis::Fehler(fehler_beim_lesen(e));
        }
        if rumpf.len() as u64 > MAX_ANTWORT {
            return Ergebnis::Fehler(Fehler::ZuGross);
        }
        auswerten(&basis, &rumpf)
    }
}

fn fehler_von(e: ureq::Error) -> Fehler {
    match e {
        // Unter Windows wird ein geschlossener Port nicht sofort abgewiesen, sondern läuft ins
        // Zeitlimit: Kommt schon die Verbindung nicht zustande, läuft dort nichts (mehr).
        ureq::Error::Timeout(ureq::Timeout::Connect) => Fehler::Verbindung,
        ureq::Error::Timeout(_) => Fehler::Zeitlimit,
        ureq::Error::Io(io) => fehler_beim_lesen(io),
        _ => Fehler::Verbindung,
    }
}

fn fehler_beim_lesen(e: std::io::Error) -> Fehler {
    if e.kind() == std::io::ErrorKind::TimedOut {
        return Fehler::Zeitlimit;
    }
    // ureq verpackt eigene Fehler (z. B. Zeitlimits) beim Lesen in io::Error.
    match e.downcast::<ureq::Error>() {
        Ok(ureq::Error::Timeout(_)) => Fehler::Zeitlimit,
        _ => Fehler::Verbindung,
    }
}

/// Fragt alle Ziele parallel und liefert die Gruppen sortiert ([`sortieren`]).
/// Blockiert höchstens etwa [`GESAMT`]. Gruppen „kennt die Suche nicht“ fallen weg.
pub fn sammeln(klient: &Klient, ziele: &[Ziel], q: &str, limit: usize) -> Vec<Gruppe> {
    let mut gruppen: Vec<Gruppe> = std::thread::scope(|s| {
        let faeden: Vec<_> = ziele
            .iter()
            .map(|z| s.spawn(move || klient.abfragen(z, q, limit)))
            .collect();
        faeden
            .into_iter()
            .zip(ziele)
            .map(|(f, z)| {
                f.join().unwrap_or_else(|_| Gruppe {
                    modul: z.modul.clone(),
                    ergebnis: Ergebnis::Fehler(Fehler::Antwort),
                })
            })
            .collect()
    });
    gruppen.retain(|g| g.ergebnis != Ergebnis::KeineSuche);
    sortieren(&mut gruppen);
    gruppen
}

/// Wird aufgerufen, wenn eine Antwort angekommen ist (z. B. neu zeichnen).
pub type Wecker = Arc<dyn Fn() + Send + Sync>;

/// Antwort eines Moduls zu einer Anfrage.
struct Antwort {
    nummer: u64,
    gruppe: Gruppe,
}

/// Sammler im Hintergrund: [`Sammler::suchen`] startet eine Anfrage (jedes
/// Modul in einem eigenen Thread), [`Sammler::abholen`] liefert, was bis
/// jetzt angekommen ist – nur Antworten zur neuesten Anfrage.
pub struct Sammler {
    klient: Klient,
    nummer: u64,
    q: String,
    limit: usize,
    tx: Sender<Antwort>,
    rx: Receiver<Antwort>,
}

impl Default for Sammler {
    fn default() -> Self {
        Self::new(Klient::default())
    }
}

impl std::fmt::Debug for Sammler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sammler")
            .field("nummer", &self.nummer)
            .finish()
    }
}

impl Sammler {
    /// Sammler mit diesem Klienten.
    pub fn new(klient: Klient) -> Self {
        let (tx, rx) = channel();
        Self {
            klient,
            nummer: 0,
            q: String::new(),
            limit: LIMIT_MAX,
            tx,
            rx,
        }
    }

    /// Nummer der neuesten Anfrage (0 = noch keine).
    pub fn nummer(&self) -> u64 {
        self.nummer
    }

    /// Neue Anfrage: frühere Antworten zählen ab jetzt nicht mehr.
    pub fn suchen(&mut self, ziele: Vec<Ziel>, q: &str, limit: usize, wecker: Wecker) -> u64 {
        self.nummer += 1;
        self.q = q.to_string();
        self.limit = limit;
        // Alte, noch nicht abgeholte Antworten wegwerfen.
        while self.rx.try_recv().is_ok() {}
        for ziel in ziele {
            self.nachfragen(ziel, Arc::clone(&wecker));
        }
        self.nummer
    }

    /// Ein weiteres Modul zur laufenden Anfrage fragen (gerade gestartet,
    /// oder nach „noch nicht bereit“ noch einmal).
    pub fn nachfragen(&self, ziel: Ziel, wecker: Wecker) {
        let (klient, tx) = (self.klient.clone(), self.tx.clone());
        let (nummer, q, limit) = (self.nummer, self.q.clone(), self.limit);
        let modul = ziel.modul.clone();
        let gestartet = std::thread::Builder::new()
            .name(format!("suche-{modul}"))
            .spawn(move || {
                let gruppe = klient.abfragen(&ziel, &q, limit);
                let _ = tx.send(Antwort { nummer, gruppe });
                wecker();
            });
        if gestartet.is_err() {
            let _ = self.tx.send(Antwort {
                nummer,
                gruppe: Gruppe {
                    modul,
                    ergebnis: Ergebnis::Fehler(Fehler::Verbindung),
                },
            });
        }
    }

    /// Bisher angekommene Antworten zur neuesten Anfrage (blockiert nicht).
    pub fn abholen(&self) -> Vec<Gruppe> {
        self.rx
            .try_iter()
            .filter(|a| a.nummer == self.nummer)
            .map(|a| a.gruppe)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;
    use std::time::Instant;

    /// Attrappe: beantwortet jede Verbindung mit `antwort` (nach `warten`).
    /// Merkt sich die erste Anfragezeile.
    fn attrappe(antwort: Vec<u8>, warten: Duration) -> (String, Arc<std::sync::Mutex<String>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let zeile = Arc::new(std::sync::Mutex::new(String::new()));
        let z2 = Arc::clone(&zeile);
        std::thread::spawn(move || {
            for s in l.incoming() {
                let Ok(mut s) = s else { continue };
                let (antwort, z2) = (antwort.clone(), Arc::clone(&z2));
                std::thread::spawn(move || {
                    // Anfrage bis zum Ende des Kopfes lesen (ein einzelnes `read` kann
                    // einen Teil liefern; ungelesene Bytes beim Schließen lösen unter
                    // Windows einen Abbruch aus).
                    let mut buf = [0u8; 4096];
                    let mut text = Vec::new();
                    while !text.windows(4).any(|w| w == b"\r\n\r\n") {
                        match s.read(&mut buf) {
                            Ok(n) if n > 0 => text.extend_from_slice(&buf[..n]),
                            _ => break,
                        }
                    }
                    let text = String::from_utf8_lossy(&text).to_string();
                    *z2.lock().unwrap() = text.lines().next().unwrap_or("").to_string();
                    std::thread::sleep(warten);
                    let _ = s.write_all(&antwort);
                    // Sauber schließen: erst Senden beenden, dann den Rest abholen.
                    let _ = s.shutdown(std::net::Shutdown::Write);
                    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
                    while matches!(s.read(&mut buf), Ok(n) if n > 0) {}
                });
            }
        });
        (format!("http://127.0.0.1:{port}/"), zeile)
    }

    fn http(status: &str, kopf: &str, rumpf: &str) -> Vec<u8> {
        format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{kopf}Connection: close\r\n\r\n{rumpf}",
            rumpf.len()
        )
        .into_bytes()
    }

    fn ziel(modul: &str, basis: &str) -> Ziel {
        Ziel {
            modul: modul.into(),
            basis: basis.into(),
        }
    }

    #[test]
    fn mehrere_module_mit_allen_faellen() {
        let notizen = attrappe(
            http(
                "200 OK",
                "",
                r#"[{"title":"Wasser\nkaufen","snippet":"10 Liter <b>Trinkwasser</b>","url":"/notizen/n/wasser","art":"notiz"},
                    {"title":"Böse","snippet":"","url":"//evil.example/x"},
                    {"title":"Böse 2","snippet":"","url":"javascript:alert(1)"},
                    {"title":"Böse 3","snippet":"","url":"/\\evil.example"},
                    {"title":"Böse 4","snippet":"","url":"/a\tb"},
                    {"title":"","snippet":"","url":"/leer"},
                    {"title":42,"url":"/zahl"},
                    {"title":"Komisch","snippet":"x","url":"/k","art":"<script>"}]"#,
            ),
            Duration::ZERO,
        );
        let langsam = attrappe(http("200 OK", "", "[]"), Duration::from_secs(5));
        let karte = attrappe(
            http("503 Service Unavailable", "Retry-After: 4\r\n", "[]"),
            Duration::ZERO,
        );
        let kaputt = attrappe(http("200 OK", "", "{\"title\":"), Duration::ZERO);
        let alt = attrappe(http("404 Not Found", "", ""), Duration::ZERO);
        let gross = attrappe(
            http("200 OK", "", &format!("[\"{}\"]", "x".repeat(300 * 1024))),
            Duration::ZERO,
        );
        let ziele = vec![
            ziel("funkloch-wiki", &langsam.0),
            ziel("funkloch-karte", &karte.0),
            ziel("funkloch-notizen", &notizen.0),
            ziel("funkloch-brett", &kaputt.0),
            ziel("funkloch-alt", &alt.0),
            ziel("funkloch-vorsorge", &gross.0),
            ziel("funkloch-fremd", "http://192.168.1.5:80/"),
        ];
        let klient = Klient::new(Duration::from_millis(500), Duration::from_millis(800));
        let start = Instant::now();
        let g = sammeln(&klient, &ziele, "wasser", 5);
        assert!(start.elapsed() < Duration::from_secs(3), "Zeitlimit greift");
        let module: Vec<_> = g.iter().map(|g| g.modul.as_str()).collect();
        // 404 fällt weg; Reihenfolge: Notizen, Vorsorge, Brett, Karte, Wiki, Rest.
        assert_eq!(
            module,
            [
                "funkloch-notizen",
                "funkloch-vorsorge",
                "funkloch-brett",
                "funkloch-karte",
                "funkloch-wiki",
                "funkloch-fremd"
            ]
        );
        let Ergebnis::Treffer { treffer, verworfen } = &g[0].ergebnis else {
            panic!("{:?}", g[0]);
        };
        assert_eq!(*verworfen, 6);
        assert_eq!(treffer.len(), 2);
        assert_eq!(treffer[0].titel, "Wasser kaufen");
        assert_eq!(
            treffer[0].auszug, "10 Liter <b>Trinkwasser</b>",
            "nur Text, nichts gerendert"
        );
        assert_eq!(treffer[0].art.as_deref(), Some("notiz"));
        assert_eq!(treffer[0].adresse, format!("{}notizen/n/wasser", notizen.0));
        assert_eq!(treffer[1].art, None, "unbekannte Zeichen in art");
        assert_eq!(g[1].ergebnis, Ergebnis::Fehler(Fehler::ZuGross));
        assert_eq!(g[2].ergebnis, Ergebnis::Fehler(Fehler::Antwort));
        assert_eq!(
            g[3].ergebnis,
            Ergebnis::NichtBereit {
                frist: Duration::from_secs(4)
            }
        );
        assert_eq!(g[4].ergebnis, Ergebnis::Fehler(Fehler::Zeitlimit));
        assert_eq!(g[5].ergebnis, Ergebnis::Fehler(Fehler::Adresse));
        // Anfrage: Pfad und Parameter.
        let zeile = notizen.1.lock().unwrap().clone();
        assert_eq!(zeile, "GET /api/search?q=wasser&limit=5 HTTP/1.1");
    }

    #[test]
    fn nicht_erreichbar_ist_fehler() {
        // Fester, praktisch nie belegter Port. Ein eben freigegebener zufälliger Port taugt
        // nicht: Windows vergibt ihn sofort neu, und dann antwortet die Attrappe eines
        // gleichzeitig laufenden Tests.
        let g = Klient::default().abfragen(&ziel("x", "http://127.0.0.1:1/"), "a", 5);
        // Auch das Zeitlimit beim Verbinden (Windows) heißt „keine Verbindung“.
        assert_eq!(g.ergebnis, Ergebnis::Fehler(Fehler::Verbindung));
    }

    #[test]
    fn feste_reihenfolge_auch_bei_genauem_titel() {
        let t = |titel: &str| Treffer {
            titel: titel.into(),
            auszug: String::new(),
            art: None,
            adresse: "http://127.0.0.1:1/".into(),
        };
        let gruppe = |m: &str, titel: &str| Gruppe {
            modul: m.into(),
            ergebnis: Ergebnis::Treffer {
                treffer: vec![t(titel)],
                verworfen: 0,
            },
        };
        let mut g = vec![
            gruppe("funkloch-wiki", "Bielefeld"),
            gruppe("funkloch-karte", "Bielefeld-Mitte"),
            gruppe("funkloch-notizen", "Ausflug nach Bielefeld"),
        ];
        sortieren(&mut g);
        let m: Vec<_> = g.iter().map(|g| g.modul.as_str()).collect();
        assert_eq!(m, ["funkloch-notizen", "funkloch-karte", "funkloch-wiki"]);
    }

    #[test]
    fn adressen_und_pfade() {
        for ok in [
            "http://127.0.0.1:5/",
            "http://127.0.0.1:5",
            "http://[::1]:8/wiki/",
        ] {
            assert!(basis_pruefen(ok).is_some(), "{ok}");
        }
        for bad in [
            "https://127.0.0.1:5/",
            "http://localhost:5/",
            "http://127.0.0.2:5/",
            "http://192.168.1.2:5/",
            "http://evil.example:5/",
            "http://u:p@127.0.0.1:5/",
            "http://127.0.0.1/",
            "file:///etc/passwd",
            "",
        ] {
            assert!(basis_pruefen(bad).is_none(), "{bad}");
        }
        let b = basis_pruefen("http://[::1]:8/wiki/").unwrap();
        assert_eq!(b.as_str(), "http://[::1]:8/");
        assert_eq!(
            zieladresse(&b, "/wiki/lesen/a/Köln").as_deref(),
            Some("http://[::1]:8/wiki/lesen/a/K%C3%B6ln")
        );
        assert_eq!(
            zieladresse(&b, "/karte/?ziel=52.0,8.5#12/52.0/8.5").as_deref(),
            Some("http://[::1]:8/karte/?ziel=52.0,8.5#12/52.0/8.5")
        );
        for bad in [
            "",
            "relativ",
            "//evil.example/",
            "/\\evil.example",
            "/a b",
            "/a\nb",
            "/a\u{0}",
            "http://127.0.0.1:8/",
            "javascript:alert(1)",
        ] {
            assert_eq!(zieladresse(&b, bad), None, "{bad:?}");
        }
        assert_eq!(zieladresse(&b, &format!("/{}", "a".repeat(3000))), None);
        // Pfad mit .. bleibt auf demselben Rechner.
        assert_eq!(
            zieladresse(&b, "/../../x").as_deref(),
            Some("http://[::1]:8/x")
        );
    }

    #[test]
    fn klartext_und_fristen() {
        assert_eq!(klartext("  a\n\tb  c ", 10), "a b c");
        assert_eq!(klartext("ab\u{202E}cd", 10), "abcd");
        assert_eq!(klartext(&"x".repeat(500), 200).chars().count(), 200);
        assert_eq!(frist(Some("3")), Duration::from_secs(3));
        assert_eq!(frist(Some("0")), Duration::from_secs(1));
        assert_eq!(frist(Some("9999")), FRIST_MAX);
        assert_eq!(frist(Some("Wed, 21 Oct 2015 07:28:00 GMT")), FRIST_STANDARD);
        assert_eq!(frist(None), FRIST_STANDARD);
        assert_eq!(
            art_pruefen(Some("eigener-ort")).as_deref(),
            Some("eigener-ort")
        );
        assert_eq!(art_pruefen(Some("Ort")), None);
        assert_eq!(art_pruefen(Some("")), None);
        let b = basis_pruefen("http://127.0.0.1:1/").unwrap();
        assert_eq!(auswerten(&b, b"{}"), Ergebnis::Fehler(Fehler::Antwort));
        assert_eq!(auswerten(&b, b"\xff"), Ergebnis::Fehler(Fehler::Antwort));
        let viele = format!(
            "[{}]",
            vec![r#"{"title":"t","snippet":"","url":"/x"}"#; 80].join(",")
        );
        assert!(matches!(auswerten(&b, viele.as_bytes()),
            Ergebnis::Treffer { treffer, verworfen: 0 } if treffer.len() == LIMIT_MAX));
    }

    #[test]
    fn veraltete_antworten_werden_verworfen() {
        let langsam = attrappe(
            http("200 OK", "", r#"[{"title":"alt","snippet":"","url":"/a"}]"#),
            Duration::from_millis(300),
        );
        let schnell = attrappe(
            http("200 OK", "", r#"[{"title":"neu","snippet":"","url":"/n"}]"#),
            Duration::ZERO,
        );
        let mut s = Sammler::default();
        let wecker: Wecker = Arc::new(|| {});
        let erste = s.suchen(
            vec![ziel("funkloch-wiki", &langsam.0)],
            "a",
            5,
            Arc::clone(&wecker),
        );
        let zweite = s.suchen(vec![ziel("funkloch-notizen", &schnell.0)], "ab", 5, wecker);
        assert!(zweite > erste);
        assert_eq!(s.nummer(), zweite);
        let start = Instant::now();
        let mut gesehen = Vec::new();
        // Warten, bis auch die langsame (veraltete) Antwort angekommen wäre.
        while start.elapsed() < Duration::from_millis(1200) {
            gesehen.extend(s.abholen());
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(gesehen.len(), 1, "{gesehen:?}");
        assert_eq!(gesehen[0].modul, "funkloch-notizen");
        assert_eq!(gesehen[0].treffer()[0].titel, "neu");
        assert!(langsam.1.lock().unwrap().contains("q=a&"));
        assert!(schnell.1.lock().unwrap().contains("q=ab&"));
    }
}
