//! Bereitschafts-Check: Käme man mit dem, was installiert ist, offline zurecht?
//!
//! [`pruefen`] ist eine reine Funktion: Sie bekommt den installierten Zustand
//! (`state.json`), den geladenen Katalog (falls einer da ist) und ein paar
//! Messwerte ([`Eingaben`]) und liefert eine Liste von [`Befund`]en. Sie
//! enthält keine fertigen Sätze – jeder Befund trägt Zeilen mit einem
//! Schlüsselteil und Werten; die Oberfläche macht daraus Texte
//! (`i18n/de.ftl`, Schlüssel `bereit-<schluessel>`).
//!
//! Was als „Wiki-Paket“, „Kartenpaket“ oder „Sprachmodell“ zählt, ergibt sich
//! aus dem Feld `module` der Pakete (Zuordnung zum Programm). Nur wo der
//! Katalog keine Angabe hat, gibt es feste Kennungen (siehe die Konstanten).
//!
//! Dazu zwei kleine Messfunktionen mit Dateizugriff (nur Metadaten, keine
//! Prüfsummen): [`unvollstaendig`] und [`katalog_geladen_um`].

use std::collections::BTreeMap;

use crate::catalog::{localized, ModuleEntry, PackEntry};
use crate::names::compare_versions;
use crate::paths::DataDir;
use crate::platform::executable_file_name;
use crate::share::SHARE_MODULE;
use crate::state::{InstalledPack, State};

/// Programm zum Nachschlagen (Wikipedia und andere ZIM-Archive).
pub const WIKI_MODULE: &str = "funkloch-wiki";
/// Programm für Karten.
pub const KARTE_MODULE: &str = "funkloch-karte";
/// Programm für die KI (Sprachmodelle sind Pakete dieses Programms).
pub const KI_MODULE: &str = "funkloch-ki";
/// Programm für Notizen.
pub const NOTIZEN_MODULE: &str = "funkloch-notizen";
/// Programm für das schwarze Brett und die Dateiablage im Heimnetz.
pub const BRETT_MODULE: &str = "funkloch-brett";
/// Programm für Checklisten, Vorräte und Rechner zur Vorsorge.
pub const VORSORGE_MODULE: &str = "funkloch-vorsorge";
/// Programm zum Übersetzen (Sprachpakete sind Pakete dieses Programms).
pub const UEBERSETZER_MODULE: &str = "funkloch-uebersetzer";
/// Programm für Spracheingabe und Vorlesen (Erkennungsmodelle und Stimmen sind seine Pakete).
pub const SPRACHE_MODULE: &str = "funkloch-sprache";
/// Kennungsanfang der Erkennungsmodelle von Funkloch Sprache.
const ERKENNUNG_PREFIX: &str = "sprache-erkennung-";
/// Kennungsanfang der Stimmen von Funkloch Sprache.
const STIMME_PREFIX: &str = "stimme-";

/// Das Notfall-Paket ist ein Wiki-Paket wie andere auch; der Katalog hat kein
/// Feld dafür. Erkannt wird es an der Kennung: Sie beginnt mit `notfall`
/// (geplant: `notfall-de`, in FUNKLOCH.md noch `notfallvorsorge-de`).
pub const NOTFALL_PREFIX: &str = "notfall";

/// Kartenpakete, die nur eine grobe Übersicht ohne Straßen enthalten. Der
/// Katalog hat dafür kein Feld; „Europa – Übersicht“ hat Fernstraßen und
/// zählt deshalb nicht dazu.
pub const KARTE_OHNE_STRASSEN: &[&str] = &["karte-welt"];

/// Ab so vielen Monaten gilt der Stand eines Wiki-Pakets als alt.
pub const ALT_MONATE: u32 = 12;

/// Unter so viel freiem Platz im Datenordner gibt es einen Hinweis (2 GB).
pub const WENIG_PLATZ: u64 = 2_000_000_000;

/// Ab so vielen Tagen gilt der zuletzt geladene Katalog als alt.
pub const KATALOG_ALT_TAGE: u64 = 60;

/// Zustand eines Punkts. Die Reihenfolge ist die Schwere (`Fehlt` am
/// schwersten); `Zusaetzlich` ist kein Mangel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Zustand {
    /// In Ordnung.
    Ok,
    /// Wahlweise und nicht installiert – kein Mangel.
    Zusaetzlich,
    /// Da, aber mit Einschränkung.
    Hinweis,
    /// Fehlt; offline geht das nicht.
    Fehlt,
}

/// Die geprüften Punkte, in der Reihenfolge der Anzeige.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Punkt {
    /// Nachschlagen (Wiki und Wiki-Pakete).
    Nachschlagen,
    /// Karten.
    Karten,
    /// Notfall-Paket.
    Notfall,
    /// KI mit Sprachmodell (wahlweise).
    Ki,
    /// Notizen (wahlweise).
    Notizen,
    /// Schwarzes Brett und Dateiablage (wahlweise; nur, wo der Katalog es anbietet).
    Brett,
    /// Vorsorge: Checklisten, Vorräte, Rechner (wahlweise; nur, wo der Katalog es anbietet).
    Vorsorge,
    /// Übersetzen (wahlweise; nur, wo der Katalog es anbietet).
    Uebersetzer,
    /// Spracheingabe und Vorlesen (wahlweise; nur, wo der Katalog es anbietet).
    Sprache,
    /// Weitergeben im Heimnetz (Freigabe).
    Weitergeben,
    /// Speicherplatz im Datenordner.
    Speicher,
    /// Katalog und Updates.
    Aktualitaet,
    /// Startet alles ohne Internet, sind die Dateien vollständig?
    OhneInternet,
}

impl Punkt {
    /// Kurzname für Übersetzungsschlüssel (`bereit-punkt-<name>`).
    pub fn name(self) -> &'static str {
        match self {
            Punkt::Nachschlagen => "nachschlagen",
            Punkt::Karten => "karten",
            Punkt::Notfall => "notfall",
            Punkt::Ki => "ki",
            Punkt::Notizen => "notizen",
            Punkt::Brett => "brett",
            Punkt::Vorsorge => "vorsorge",
            Punkt::Uebersetzer => "uebersetzer",
            Punkt::Sprache => "sprache",
            Punkt::Weitergeben => "weitergeben",
            Punkt::Speicher => "speicher",
            Punkt::Aktualitaet => "aktualitaet",
            Punkt::OhneInternet => "ohne-internet",
        }
    }
}

/// Wohin ein Knopf beim Befund führt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ziel {
    /// Katalog mit diesem Programm ausgewählt.
    Katalog(String),
    /// Bibliothek.
    Bibliothek,
    /// Einstellungen.
    Einstellungen,
    /// Einstellungen, Abschnitt „Aufräumen“.
    Aufraeumen,
}

/// Ein Wert für den Text einer Zeile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wert {
    /// Text (z. B. ein Paketname).
    Text(String),
    /// Anzahl.
    Zahl(u64),
    /// Größe in Byte (die Oberfläche formatiert sie).
    Groesse(u64),
}

/// Eine Zeile eines Befunds: Schlüsselteil und benannte Werte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zeile {
    /// Schlüsselteil, z. B. `wiki-nur-probe` → `bereit-wiki-nur-probe`.
    pub schluessel: &'static str,
    /// Werte für den Text.
    pub werte: Vec<(&'static str, Wert)>,
}

impl Zeile {
    fn neu(schluessel: &'static str) -> Self {
        Self {
            schluessel,
            werte: Vec::new(),
        }
    }

    fn mit(mut self, name: &'static str, wert: Wert) -> Self {
        self.werte.push((name, wert));
        self
    }

    fn text(self, name: &'static str, text: impl Into<String>) -> Self {
        self.mit(name, Wert::Text(text.into()))
    }
}

/// Ergebnis für einen Punkt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Befund {
    /// Welcher Punkt.
    pub punkt: Punkt,
    /// Gesamtzustand des Punkts (der schwerste seiner Zeilen).
    pub zustand: Zustand,
    /// Wahlweise (KI, Notizen): Fehlen ist kein Mangel.
    pub wahlweise: bool,
    /// Erste Zeile: die Aussage; weitere Zeilen: Ergänzungen.
    pub zeilen: Vec<Zeile>,
    /// Wohin der Knopf führt (falls es etwas zu tun gibt).
    pub ziel: Option<Ziel>,
    /// Diese Fähigkeit steht offline bereit (für die Gesamtaussage).
    pub bereit: bool,
}

impl Befund {
    fn neu(punkt: Punkt, zustand: Zustand, zeile: Zeile) -> Self {
        Self {
            punkt,
            zustand,
            wahlweise: false,
            zeilen: vec![zeile],
            ziel: None,
            bereit: false,
        }
    }

    fn ziel(mut self, ziel: Ziel) -> Self {
        self.ziel = Some(ziel);
        self
    }

    fn katalog(self, modul: &str) -> Self {
        self.ziel(Ziel::Katalog(modul.to_string()))
    }

    fn bereit(mut self) -> Self {
        self.bereit = true;
        self
    }

    fn wahlweise(mut self) -> Self {
        self.wahlweise = true;
        self
    }

    /// Weitere Zeile; der Zustand wird höchstens schwerer.
    fn dazu(&mut self, zustand: Zustand, zeile: Zeile) {
        self.zeilen.push(zeile);
        self.zustand = self.zustand.max(zustand);
    }
}

/// Der geladene Katalog (aus allen Quellen zusammengeführt).
#[derive(Debug, Default)]
pub struct KatalogSicht<'a> {
    /// Programme.
    pub modules: Vec<&'a ModuleEntry>,
    /// Inhalte.
    pub packs: Vec<&'a PackEntry>,
}

/// Alles, was [`pruefen`] braucht.
#[derive(Debug)]
pub struct Eingaben<'a> {
    /// Installierter Zustand.
    pub state: &'a State,
    /// Geladener Katalog; `None`, wenn keiner da ist (z. B. nie online gewesen).
    pub katalog: Option<KatalogSicht<'a>>,
    /// Sprache für Namen.
    pub lang: &'a str,
    /// Jetzt (Sekunden seit 1970, UTC).
    pub jetzt: u64,
    /// Freier Platz im Datenordner, falls messbar.
    pub frei: Option<u64>,
    /// Angefangene Downloads und liegen gebliebene Zwischendateien (Byte).
    pub reste: u64,
    /// Was sich mit der Standardauswahl von „Aufräumen“ frei machen ließe
    /// (Byte, siehe [`crate::aufraeumen::Plan::standard_summe`]).
    pub frei_machbar: u64,
    /// Belegter Platz je installiertem Paket (Kennung → Byte), zum Finden des größten.
    pub paket_groessen: BTreeMap<String, u64>,
    /// Wann der Katalog zuletzt erfolgreich geladen wurde (Sekunden seit 1970).
    pub katalog_geladen: Option<u64>,
    /// Angebotene neuere Launcher-Version, falls eine gefunden wurde.
    pub launcher_update: Option<String>,
    /// Installierte Programme und Inhalte, denen Dateien fehlen (Kennungen),
    /// siehe [`unvollstaendig`].
    pub unvollstaendig: Vec<String>,
}

/// Berechnet alle Befunde in der Reihenfolge der Anzeige.
///
/// Brett, Vorsorge, Übersetzer und Sprache erscheinen nur, wenn sie installiert sind
/// oder der geladene Katalog sie anbietet (siehe [`zusatzmodul`]).
pub fn pruefen(e: &Eingaben<'_>) -> Vec<Befund> {
    let mut out = vec![nachschlagen(e), karten(e), notfall(e), ki(e), notizen(e)];
    out.extend(brett(e));
    out.extend(vorsorge(e));
    out.extend(uebersetzer(e));
    out.extend(sprache(e));
    out.extend([
        weitergeben(e),
        speicher(e),
        aktualitaet(e),
        ohne_internet(e),
    ]);
    out
}

/// Bietet der geladene Katalog dieses Programm an? Ohne Katalog: nein.
fn im_katalog(e: &Eingaben<'_>, modul: &str) -> bool {
    e.katalog
        .as_ref()
        .is_some_and(|k| k.modules.iter().any(|m| m.id == modul))
}

fn installiert(e: &Eingaben<'_>, modul: &str) -> bool {
    e.state.modules.contains_key(modul)
}

fn name(e: &Eingaben<'_>, p: &InstalledPack) -> String {
    let n = localized(&p.name, e.lang);
    if n.is_empty() {
        p.id.clone()
    } else {
        n.to_string()
    }
}

fn pakete<'s>(e: &'s Eingaben<'_>, modul: &str) -> Vec<&'s InstalledPack> {
    e.state
        .packs
        .values()
        .filter(|p| p.module == modul)
        .collect()
}

fn ist_notfall(p: &InstalledPack) -> bool {
    p.id.starts_with(NOTFALL_PREFIX)
}

/// Probe-Pakete: Kennung endet auf `-probe` oder der Name nennt „Probe“
/// (so steht es im Katalog, z. B. „Karte Probe – Bielefeld“).
fn ist_probe(p: &InstalledPack) -> bool {
    p.id.ends_with("-probe") || p.name.values().any(|n| n.contains("Probe"))
}

/// Größe eines Pakets: gemessen, sonst aus dem Katalog.
fn groesse(e: &Eingaben<'_>, p: &InstalledPack) -> u64 {
    e.paket_groessen.get(&p.id).copied().unwrap_or_else(|| {
        e.katalog
            .as_ref()
            .and_then(|k| k.packs.iter().find(|c| c.id == p.id))
            .map_or(0, |c| c.total_size())
    })
}

fn nachschlagen(e: &Eingaben<'_>) -> Befund {
    let punkt = Punkt::Nachschlagen;
    if !installiert(e, WIKI_MODULE) {
        return Befund::neu(punkt, Zustand::Fehlt, Zeile::neu("wiki-fehlt")).katalog(WIKI_MODULE);
    }
    let packs: Vec<_> = pakete(e, WIKI_MODULE)
        .into_iter()
        .filter(|p| !ist_notfall(p))
        .collect();
    let Some(groesstes) = packs.iter().copied().max_by_key(|p| groesse(e, p)) else {
        return Befund::neu(punkt, Zustand::Fehlt, Zeile::neu("wiki-ohne-paket"))
            .katalog(WIKI_MODULE);
    };
    let paket = name(e, groesstes);
    let stand = groesstes.version.clone();
    let mut b = if packs.iter().all(|p| ist_probe(p)) {
        Befund::neu(
            punkt,
            Zustand::Hinweis,
            Zeile::neu("wiki-nur-probe").text("name", paket),
        )
        .katalog(WIKI_MODULE)
    } else {
        Befund::neu(
            punkt,
            Zustand::Ok,
            Zeile::neu("wiki-ok")
                .text("name", paket)
                .mit("weitere", Wert::Zahl(packs.len() as u64 - 1)),
        )
    }
    .bereit();
    match monate_alt(&stand, e.jetzt) {
        Some(m) if m > ALT_MONATE => {
            b.dazu(
                Zustand::Hinweis,
                Zeile::neu("wiki-alt")
                    .text("stand", stand)
                    .mit("monate", Wert::Zahl(u64::from(m))),
            );
            b.ziel.get_or_insert(Ziel::Katalog(WIKI_MODULE.to_string()));
        }
        _ => b.dazu(Zustand::Ok, Zeile::neu("wiki-stand").text("stand", stand)),
    }
    b
}

fn karten(e: &Eingaben<'_>) -> Befund {
    let punkt = Punkt::Karten;
    if !installiert(e, KARTE_MODULE) {
        return Befund::neu(punkt, Zustand::Fehlt, Zeile::neu("karte-fehlt")).katalog(KARTE_MODULE);
    }
    let mut packs = pakete(e, KARTE_MODULE);
    if packs.is_empty() {
        return Befund::neu(punkt, Zustand::Fehlt, Zeile::neu("karte-ohne-paket"))
            .katalog(KARTE_MODULE);
    }
    // Größte zuerst: Die wichtigste Karte steht vorn.
    packs.sort_by_key(|p| std::cmp::Reverse(groesse(e, p)));
    let gebiete = packs
        .iter()
        .map(|p| name(e, p))
        .collect::<Vec<_>>()
        .join(", ");
    let ohne_strassen = |p: &InstalledPack| KARTE_OHNE_STRASSEN.contains(&p.id.as_str());
    let b = if packs.iter().all(|p| ohne_strassen(p)) {
        Befund::neu(
            punkt,
            Zustand::Hinweis,
            Zeile::neu("karte-nur-welt").text("gebiete", gebiete),
        )
        .katalog(KARTE_MODULE)
    } else if packs.iter().all(|p| ohne_strassen(p) || ist_probe(p)) {
        Befund::neu(
            punkt,
            Zustand::Hinweis,
            Zeile::neu("karte-nur-probe").text("gebiete", gebiete),
        )
        .katalog(KARTE_MODULE)
    } else {
        Befund::neu(
            punkt,
            Zustand::Ok,
            Zeile::neu("karte-ok").text("gebiete", gebiete),
        )
    };
    b.bereit()
}

fn notfall(e: &Eingaben<'_>) -> Befund {
    let punkt = Punkt::Notfall;
    if let Some(p) = e.state.packs.values().find(|p| ist_notfall(p)) {
        let mut b = Befund::neu(
            punkt,
            Zustand::Ok,
            Zeile::neu("notfall-ok").text("name", name(e, p)),
        );
        if installiert(e, WIKI_MODULE) {
            b = b.bereit();
        } else {
            b.dazu(Zustand::Fehlt, Zeile::neu("notfall-ohne-wiki"));
            b = b.katalog(WIKI_MODULE);
        }
        return b;
    }
    let im_katalog = e
        .katalog
        .as_ref()
        .map(|k| k.packs.iter().any(|p| p.id.starts_with(NOTFALL_PREFIX)));
    match im_katalog {
        // Im Katalog noch nicht zu haben: ehrlich sagen, kein Mangel des Nutzers.
        Some(false) => Befund::neu(punkt, Zustand::Hinweis, Zeile::neu("notfall-nicht-da")),
        _ => Befund::neu(punkt, Zustand::Fehlt, Zeile::neu("notfall-fehlt")).katalog(WIKI_MODULE),
    }
}

fn ki(e: &Eingaben<'_>) -> Befund {
    let punkt = Punkt::Ki;
    if !installiert(e, KI_MODULE) {
        return Befund::neu(punkt, Zustand::Zusaetzlich, Zeile::neu("ki-fehlt"))
            .katalog(KI_MODULE)
            .wahlweise();
    }
    match pakete(e, KI_MODULE).first() {
        None => Befund::neu(punkt, Zustand::Hinweis, Zeile::neu("ki-ohne-modell"))
            .katalog(KI_MODULE)
            .wahlweise(),
        Some(p) => Befund::neu(
            punkt,
            Zustand::Ok,
            Zeile::neu("ki-ok").text("name", name(e, p)),
        )
        .wahlweise()
        .bereit(),
    }
}

fn notizen(e: &Eingaben<'_>) -> Befund {
    let punkt = Punkt::Notizen;
    if installiert(e, NOTIZEN_MODULE) {
        Befund::neu(punkt, Zustand::Ok, Zeile::neu("notizen-ok"))
            .wahlweise()
            .bereit()
    } else {
        Befund::neu(punkt, Zustand::Zusaetzlich, Zeile::neu("notizen-fehlt"))
            .katalog(NOTIZEN_MODULE)
            .wahlweise()
    }
}

/// Wahlweises Zusatzprogramm: installiert → in Ordnung (erster Schlüssel);
/// nicht installiert → „zusätzlich“ mit Knopf zum Katalog (zweiter Schlüssel),
/// aber nur, wenn der Katalog es anbietet; sonst `None` (nichts Unerreichbares
/// empfehlen).
fn zusatzmodul(
    e: &Eingaben<'_>,
    punkt: Punkt,
    modul: &str,
    schluessel: (&'static str, &'static str),
) -> Option<Befund> {
    if installiert(e, modul) {
        Some(Befund::neu(punkt, Zustand::Ok, Zeile::neu(schluessel.0)).wahlweise())
    } else if im_katalog(e, modul) {
        Some(
            Befund::neu(punkt, Zustand::Zusaetzlich, Zeile::neu(schluessel.1))
                .katalog(modul)
                .wahlweise(),
        )
    } else {
        None
    }
}

fn brett(e: &Eingaben<'_>) -> Option<Befund> {
    let mut b = zusatzmodul(e, Punkt::Brett, BRETT_MODULE, ("brett-ok", "brett-fehlt"))?;
    if b.zustand == Zustand::Ok {
        // Für andere Geräte braucht das Brett die Freigabe und einen Code;
        // das ist ein Hinweis zur Nutzung, kein Mangel (Zustand bleibt „in Ordnung“).
        if !installiert(e, SHARE_MODULE) {
            b.dazu(Zustand::Ok, Zeile::neu("brett-ohne-freigabe"));
            if im_katalog(e, SHARE_MODULE) {
                b.ziel = Some(Ziel::Katalog(SHARE_MODULE.to_string()));
            }
        } else if e.state.settings.freigabe.code().is_none() {
            b.dazu(Zustand::Ok, Zeile::neu("brett-ohne-code"));
            b.ziel = Some(Ziel::Einstellungen);
        }
    }
    Some(b)
}

fn vorsorge(e: &Eingaben<'_>) -> Option<Befund> {
    let b = zusatzmodul(
        e,
        Punkt::Vorsorge,
        VORSORGE_MODULE,
        ("vorsorge-ok", "vorsorge-fehlt"),
    )?;
    Some(if b.zustand == Zustand::Ok {
        b.bereit()
    } else {
        b
    })
}

/// Übersetzer: ohne Sprachpaket kann er nichts übersetzen (Hinweis mit Knopf
/// zum Katalog); mit Paketen steht er offline bereit.
fn uebersetzer(e: &Eingaben<'_>) -> Option<Befund> {
    let b = zusatzmodul(
        e,
        Punkt::Uebersetzer,
        UEBERSETZER_MODULE,
        ("uebersetzer-ok", "uebersetzer-fehlt"),
    )?;
    if b.zustand != Zustand::Ok {
        return Some(b);
    }
    let n = pakete(e, UEBERSETZER_MODULE).len() as u64;
    Some(if n == 0 {
        Befund::neu(
            Punkt::Uebersetzer,
            Zustand::Hinweis,
            Zeile::neu("uebersetzer-ohne-paket"),
        )
        .katalog(UEBERSETZER_MODULE)
        .wahlweise()
    } else {
        Befund::neu(
            Punkt::Uebersetzer,
            Zustand::Ok,
            Zeile::neu("uebersetzer-ok").mit("anzahl", Wert::Zahl(n)),
        )
        .wahlweise()
        .bereit()
    })
}

/// Sprache: Spracheingabe braucht ein Erkennungsmodell, Vorlesen eine Stimme.
/// Ohne beides kann das Programm nichts tun (Hinweis mit Knopf zum Katalog);
/// mit einer Hälfte steht es bereit und sagt, was für die andere fehlt.
fn sprache(e: &Eingaben<'_>) -> Option<Befund> {
    let b = zusatzmodul(
        e,
        Punkt::Sprache,
        SPRACHE_MODULE,
        ("sprache-ok", "sprache-fehlt"),
    )?;
    if b.zustand != Zustand::Ok {
        return Some(b);
    }
    let pakete = pakete(e, SPRACHE_MODULE);
    let erkennung = pakete.iter().any(|p| p.id.starts_with(ERKENNUNG_PREFIX));
    let stimme = pakete.iter().any(|p| p.id.starts_with(STIMME_PREFIX));
    let (zustand, schluessel) = match (erkennung, stimme) {
        (true, true) => (Zustand::Ok, "sprache-ok"),
        (true, false) => (Zustand::Ok, "sprache-ohne-stimme"),
        (false, true) => (Zustand::Ok, "sprache-ohne-erkennung"),
        (false, false) => (Zustand::Hinweis, "sprache-ohne-paket"),
    };
    let b = Befund::neu(Punkt::Sprache, zustand, Zeile::neu(schluessel)).wahlweise();
    Some(if zustand == Zustand::Ok {
        b.bereit()
    } else {
        b.katalog(SPRACHE_MODULE)
    })
}

fn weitergeben(e: &Eingaben<'_>) -> Befund {
    let punkt = Punkt::Weitergeben;
    if !installiert(e, SHARE_MODULE) {
        return Befund::neu(punkt, Zustand::Zusaetzlich, Zeile::neu("freigabe-fehlt"))
            .katalog(SHARE_MODULE)
            .wahlweise();
    }
    let b = if e.state.settings.freigabe.code().is_some() {
        Befund::neu(punkt, Zustand::Ok, Zeile::neu("freigabe-ok"))
    } else {
        Befund::neu(punkt, Zustand::Hinweis, Zeile::neu("freigabe-ohne-code"))
            .ziel(Ziel::Einstellungen)
    };
    b.wahlweise().bereit()
}

fn speicher(e: &Eingaben<'_>) -> Befund {
    let punkt = Punkt::Speicher;
    let mut b = match e.frei {
        None => Befund::neu(punkt, Zustand::Hinweis, Zeile::neu("speicher-unbekannt")),
        Some(frei) if frei < WENIG_PLATZ => Befund::neu(
            punkt,
            Zustand::Hinweis,
            Zeile::neu("speicher-wenig").mit("frei", Wert::Groesse(frei)),
        )
        .ziel(Ziel::Bibliothek),
        Some(frei) => Befund::neu(
            punkt,
            Zustand::Ok,
            Zeile::neu("speicher-ok").mit("frei", Wert::Groesse(frei)),
        ),
    };
    if e.frei_machbar >= crate::aufraeumen::HINWEIS_AB {
        b.dazu(
            Zustand::Hinweis,
            Zeile::neu("speicher-aufraeumen").mit("groesse", Wert::Groesse(e.frei_machbar)),
        );
        b.ziel = Some(Ziel::Aufraeumen);
    } else if e.reste > 0 {
        b.dazu(
            Zustand::Hinweis,
            Zeile::neu("speicher-reste").mit("groesse", Wert::Groesse(e.reste)),
        );
        b.ziel.get_or_insert(Ziel::Einstellungen);
    }
    b
}

/// Installierte Programme und Inhalte, für die der Katalog eine neuere Version hat.
fn updates(e: &Eingaben<'_>, k: &KatalogSicht<'_>) -> u64 {
    let module = e.state.modules.values().filter(|m| {
        k.modules
            .iter()
            .any(|c| c.id == m.id && compare_versions(&c.version, &m.version).is_gt())
    });
    let packs = e.state.packs.values().filter(|p| {
        k.packs
            .iter()
            .any(|c| c.id == p.id && compare_versions(&c.version, &p.version).is_gt())
    });
    (module.count() + packs.count()) as u64
}

fn aktualitaet(e: &Eingaben<'_>) -> Befund {
    let punkt = Punkt::Aktualitaet;
    let Some(k) = &e.katalog else {
        return Befund::neu(punkt, Zustand::Hinweis, Zeile::neu("katalog-fehlt"))
            .ziel(Ziel::Einstellungen);
    };
    let mut b = match e.katalog_geladen {
        None => Befund::neu(punkt, Zustand::Ok, Zeile::neu("katalog-da")),
        Some(t) => {
            let tage = e.jetzt.saturating_sub(t) / 86_400;
            let zeile = Zeile::neu(if tage > KATALOG_ALT_TAGE {
                "katalog-alt"
            } else {
                "katalog-stand"
            })
            .mit("tage", Wert::Zahl(tage));
            if tage > KATALOG_ALT_TAGE {
                Befund::neu(punkt, Zustand::Hinweis, zeile).ziel(Ziel::Einstellungen)
            } else {
                Befund::neu(punkt, Zustand::Ok, zeile)
            }
        }
    };
    let n = updates(e, k);
    if n > 0 {
        b.dazu(
            Zustand::Hinweis,
            Zeile::neu("updates").mit("anzahl", Wert::Zahl(n)),
        );
        b.ziel = Some(Ziel::Bibliothek);
    } else if !e.state.modules.is_empty() || !e.state.packs.is_empty() {
        b.dazu(Zustand::Ok, Zeile::neu("updates-keine"));
    }
    match &e.launcher_update {
        Some(v) => b.dazu(
            Zustand::Hinweis,
            Zeile::neu("launcher-update").text("version", v.clone()),
        ),
        None => b.dazu(Zustand::Ok, Zeile::neu("launcher-aktuell")),
    }
    b
}

fn ohne_internet(e: &Eingaben<'_>) -> Befund {
    let punkt = Punkt::OhneInternet;
    if e.state.modules.is_empty() {
        return Befund::neu(punkt, Zustand::Hinweis, Zeile::neu("start-leer"))
            .ziel(Ziel::Katalog(WIKI_MODULE.to_string()));
    }
    if e.unvollstaendig.is_empty() {
        return Befund::neu(
            punkt,
            Zustand::Ok,
            Zeile::neu("start-ok")
                .mit("programme", Wert::Zahl(e.state.modules.len() as u64))
                .mit("inhalte", Wert::Zahl(e.state.packs.len() as u64)),
        );
    }
    let namen = e
        .unvollstaendig
        .iter()
        .map(|id| {
            e.state
                .modules
                .get(id)
                .map(|m| localized(&m.name, e.lang).to_string())
                .or_else(|| e.state.packs.get(id).map(|p| name(e, p)))
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| id.clone())
        })
        .collect::<Vec<_>>()
        .join(", ");
    Befund::neu(
        punkt,
        Zustand::Fehlt,
        Zeile::neu("start-unvollstaendig").text("namen", namen),
    )
    .ziel(Ziel::Bibliothek)
}

/// Monate zwischen einem Stand wie `2026-10` (auch `2026-10a`) und `jetzt`;
/// `None`, wenn die Version kein solcher Stand ist.
pub fn monate_alt(version: &str, jetzt: u64) -> Option<u32> {
    let jahr: u32 = version.get(..4)?.parse().ok()?;
    if version.as_bytes().get(4) != Some(&b'-') {
        return None;
    }
    let monat: u32 = version.get(5..7)?.parse().ok()?;
    if !(1..=12).contains(&monat) {
        return None;
    }
    let (j, m) = jahr_monat(jetzt);
    let jetzt_m = j * 12 + m;
    let stand_m = jahr * 12 + monat;
    Some(jetzt_m.saturating_sub(stand_m))
}

/// Jahr und Monat (1–12) zu Sekunden seit 1970 (UTC).
fn jahr_monat(sekunden: u64) -> (u32, u32) {
    // Nach Howard Hinnant, „civil_from_days“.
    let z = (sekunden / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y as u32, m as u32)
}

/// Kennungen der installierten Programme und Inhalte, denen Dateien fehlen:
/// Programmdatei bzw. eine der Paketdateien ist nicht da. Prüft nur, ob die
/// Dateien existieren (keine Prüfsummen) – schnell genug für jedes Öffnen.
pub fn unvollstaendig(data: &DataDir, state: &State) -> Vec<String> {
    let mut out = Vec::new();
    for m in state.modules.values() {
        let ok = data
            .module_dir(&m.id, &m.version)
            .map(|d| d.join(executable_file_name(&m.executable)).exists())
            .unwrap_or(false);
        if !ok {
            out.push(m.id.clone());
        }
    }
    for p in state.packs.values() {
        let ok = data
            .pack_dir(&p.id, &p.version)
            .map(|d| p.files.iter().all(|f| d.join(f).is_file()))
            .unwrap_or(false);
        if !ok {
            out.push(p.id.clone());
        }
    }
    out
}

/// Wann ein Katalog zuletzt erfolgreich geladen und abgelegt wurde: die
/// jüngste Änderungszeit der Katalogkopien in `catalog/` (Sekunden seit 1970).
pub fn katalog_geladen_um(data: &DataDir) -> Option<u64> {
    std::fs::read_dir(data.catalog_dir())
        .ok()?
        .flatten()
        .filter_map(|d| {
            std::fs::metadata(d.path().join(crate::catalog::CATALOG_FILE))
                .and_then(|m| m.modified())
                .ok()
        })
        .filter_map(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::InstalledModule;

    /// 2026-12-01 00:00 UTC.
    const JETZT: u64 = 1_796_083_200;

    fn modul(id: &str) -> InstalledModule {
        InstalledModule {
            id: id.into(),
            version: "1.0.0".into(),
            name: [("de".to_string(), id.to_string())].into(),
            platform: "test".into(),
            executable: id.into(),
            accepts_packs: Vec::new(),
            needs_packs: true,
            data_dir: false,
            installed_at: 0,
        }
    }

    fn paket(id: &str, module: &str, version: &str, name: &str) -> InstalledPack {
        InstalledPack {
            id: id.into(),
            version: version.into(),
            module: module.into(),
            name: [("de".to_string(), name.to_string())].into(),
            files: vec![format!("{id}.dat")],
            language: Some("de".into()),
            license: "CC0".into(),
            source: None,
            attribution: None,
            installed_at: 0,
        }
    }

    fn mit_modulen(ids: &[&str]) -> State {
        let mut s = State::default();
        for id in ids {
            s.modules.insert(id.to_string(), modul(id));
        }
        s
    }

    fn add(s: &mut State, p: InstalledPack) {
        s.packs.insert(p.id.clone(), p);
    }

    fn eingaben(state: &State) -> Eingaben<'_> {
        Eingaben {
            state,
            katalog: Some(KatalogSicht::default()),
            lang: "de",
            jetzt: JETZT,
            frei: Some(50_000_000_000),
            reste: 0,
            frei_machbar: 0,
            paket_groessen: BTreeMap::new(),
            katalog_geladen: Some(JETZT - 3600),
            launcher_update: None,
            unvollstaendig: Vec::new(),
        }
    }

    fn befund(b: &[Befund], p: Punkt) -> &Befund {
        b.iter().find(|x| x.punkt == p).unwrap()
    }

    fn schluessel(b: &Befund) -> Vec<&'static str> {
        b.zeilen.iter().map(|z| z.schluessel).collect()
    }

    fn voll() -> State {
        let mut s = mit_modulen(&[
            WIKI_MODULE,
            KARTE_MODULE,
            KI_MODULE,
            NOTIZEN_MODULE,
            SHARE_MODULE,
        ]);
        add(
            &mut s,
            paket("wikipedia-de-wichtig", WIKI_MODULE, "2026-10", "Wichtig"),
        );
        add(
            &mut s,
            paket("notfall-de", WIKI_MODULE, "2026-12", "Notfall"),
        );
        add(&mut s, paket("karte-nrw", KARTE_MODULE, "2026-11", "NRW"));
        add(&mut s, paket("ki-klein", KI_MODULE, "2512", "Klein"));
        s.settings.freigabe.code = Some("geheim".into());
        s
    }

    fn katalog_mit(module: &[ModuleEntry]) -> Option<KatalogSicht<'_>> {
        Some(KatalogSicht {
            modules: module.iter().collect(),
            packs: Vec::new(),
        })
    }

    fn angebot(id: &str) -> ModuleEntry {
        ModuleEntry {
            id: id.into(),
            name: Default::default(),
            description: Default::default(),
            version: "0.1.0".into(),
            min_launcher: None,
            builds: BTreeMap::new(),
        }
    }

    fn punkte(b: &[Befund]) -> Vec<Punkt> {
        b.iter().map(|x| x.punkt).collect()
    }

    #[test]
    fn brett_und_vorsorge_ohne_angebot_fehlen_in_der_liste() {
        // Weder installiert noch im (leeren oder fehlenden) Katalog.
        let s = State::default();
        let b = pruefen(&eingaben(&s));
        assert!(!punkte(&b).contains(&Punkt::Brett));
        assert!(!punkte(&b).contains(&Punkt::Vorsorge));
        let mut e = eingaben(&s);
        e.katalog = None;
        let b = pruefen(&e);
        assert!(!punkte(&b).contains(&Punkt::Brett));
        assert!(!punkte(&b).contains(&Punkt::Vorsorge));
        // Katalog bietet nur andere Programme an.
        let m = [angebot(NOTIZEN_MODULE)];
        let mut e = eingaben(&s);
        e.katalog = katalog_mit(&m);
        assert!(!punkte(&pruefen(&e)).contains(&Punkt::Brett));
    }

    #[test]
    fn brett_und_vorsorge_im_katalog_sind_zusaetzlich() {
        let s = State::default();
        let m = [angebot(BRETT_MODULE), angebot(VORSORGE_MODULE)];
        let mut e = eingaben(&s);
        e.katalog = katalog_mit(&m);
        let b = pruefen(&e);
        // Reihenfolge: nach den Notizen, vor „Weitergeben“.
        let p = punkte(&b);
        let pos = |x| p.iter().position(|y| *y == x).unwrap();
        assert_eq!(pos(Punkt::Brett), pos(Punkt::Notizen) + 1);
        assert_eq!(pos(Punkt::Vorsorge), pos(Punkt::Brett) + 1);
        assert_eq!(pos(Punkt::Weitergeben), pos(Punkt::Vorsorge) + 1);
        for (punkt, modul, key) in [
            (Punkt::Brett, BRETT_MODULE, "brett-fehlt"),
            (Punkt::Vorsorge, VORSORGE_MODULE, "vorsorge-fehlt"),
        ] {
            let x = befund(&b, punkt);
            assert_eq!(x.zustand, Zustand::Zusaetzlich);
            assert!(x.wahlweise && !x.bereit);
            assert_eq!(schluessel(x), [key]);
            assert_eq!(x.ziel, Some(Ziel::Katalog(modul.into())));
        }
    }

    #[test]
    fn uebersetzer_wie_brett_und_vorsorge() {
        // Nicht angeboten: fehlt in der Liste.
        let s = State::default();
        assert!(!punkte(&pruefen(&eingaben(&s))).contains(&Punkt::Uebersetzer));
        // Angeboten: „zusätzlich“, nach Vorsorge, vor „Weitergeben“.
        let m = [angebot(VORSORGE_MODULE), angebot(UEBERSETZER_MODULE)];
        let mut e = eingaben(&s);
        e.katalog = katalog_mit(&m);
        let b = pruefen(&e);
        let p = punkte(&b);
        let pos = |x| p.iter().position(|y| *y == x).unwrap();
        assert_eq!(pos(Punkt::Uebersetzer), pos(Punkt::Vorsorge) + 1);
        assert_eq!(pos(Punkt::Weitergeben), pos(Punkt::Uebersetzer) + 1);
        let u = befund(&b, Punkt::Uebersetzer);
        assert_eq!(u.zustand, Zustand::Zusaetzlich);
        assert_eq!(schluessel(u), ["uebersetzer-fehlt"]);
        // Installiert ohne Sprachpaket: Hinweis, Knopf zum Katalog, nicht bereit.
        let mut s = mit_modulen(&[UEBERSETZER_MODULE]);
        let b = pruefen(&eingaben(&s));
        let u = befund(&b, Punkt::Uebersetzer);
        assert_eq!(u.zustand, Zustand::Hinweis);
        assert!(u.wahlweise && !u.bereit);
        assert_eq!(schluessel(u), ["uebersetzer-ohne-paket"]);
        assert_eq!(u.ziel, Some(Ziel::Katalog(UEBERSETZER_MODULE.into())));
        // Mit Sprachpaketen: in Ordnung und bereit.
        add(
            &mut s,
            paket("uebersetzer-de", UEBERSETZER_MODULE, "3.0", "Deutsch"),
        );
        add(
            &mut s,
            paket("uebersetzer-fr", UEBERSETZER_MODULE, "3.0", "Französisch"),
        );
        let b = pruefen(&eingaben(&s));
        let u = befund(&b, Punkt::Uebersetzer);
        assert_eq!(u.zustand, Zustand::Ok);
        assert!(u.bereit);
        assert_eq!(u.zeilen[0].werte, [("anzahl", Wert::Zahl(2))]);
    }

    #[test]
    fn sprache_braucht_erkennung_oder_stimme() {
        // Nicht angeboten: fehlt in der Liste.
        let s = State::default();
        assert!(!punkte(&pruefen(&eingaben(&s))).contains(&Punkt::Sprache));
        // Angeboten: „zusätzlich“, nach Übersetzer, vor „Weitergeben“.
        let m = [angebot(UEBERSETZER_MODULE), angebot(SPRACHE_MODULE)];
        let mut e = eingaben(&s);
        e.katalog = katalog_mit(&m);
        let b = pruefen(&e);
        let p = punkte(&b);
        let pos = |x| p.iter().position(|y| *y == x).unwrap();
        assert_eq!(pos(Punkt::Sprache), pos(Punkt::Uebersetzer) + 1);
        assert_eq!(pos(Punkt::Weitergeben), pos(Punkt::Sprache) + 1);
        let x = befund(&b, Punkt::Sprache);
        assert_eq!(x.zustand, Zustand::Zusaetzlich);
        assert_eq!(schluessel(x), ["sprache-fehlt"]);
        // Installiert ohne Modell und Stimme: Hinweis, Knopf zum Katalog, nicht bereit.
        let mut s = mit_modulen(&[SPRACHE_MODULE]);
        let b = pruefen(&eingaben(&s));
        let x = befund(&b, Punkt::Sprache);
        assert_eq!(x.zustand, Zustand::Hinweis);
        assert!(x.wahlweise && !x.bereit);
        assert_eq!(schluessel(x), ["sprache-ohne-paket"]);
        assert_eq!(x.ziel, Some(Ziel::Katalog(SPRACHE_MODULE.into())));
        // Nur ein Erkennungsmodell: bereit, Hinweis auf die fehlende Stimme.
        add(
            &mut s,
            paket(
                "sprache-erkennung-mittel",
                SPRACHE_MODULE,
                "1",
                "Erkennung mittel",
            ),
        );
        let b = pruefen(&eingaben(&s));
        let x = befund(&b, Punkt::Sprache);
        assert_eq!(x.zustand, Zustand::Ok);
        assert!(x.bereit);
        assert_eq!(schluessel(x), ["sprache-ohne-stimme"]);
        // Beides: bereit.
        add(
            &mut s,
            paket("stimme-de-kerstin", SPRACHE_MODULE, "1", "Kerstin"),
        );
        let b = pruefen(&eingaben(&s));
        let x = befund(&b, Punkt::Sprache);
        assert!(x.bereit);
        assert_eq!(schluessel(x), ["sprache-ok"]);
        // Nur eine Stimme: bereit, Hinweis auf das fehlende Erkennungsmodell.
        let mut s = mit_modulen(&[SPRACHE_MODULE]);
        add(
            &mut s,
            paket("stimme-de-kerstin", SPRACHE_MODULE, "1", "Kerstin"),
        );
        let b = pruefen(&eingaben(&s));
        let x = befund(&b, Punkt::Sprache);
        assert!(x.bereit);
        assert_eq!(schluessel(x), ["sprache-ohne-erkennung"]);
    }

    #[test]
    fn brett_und_vorsorge_installiert() {
        let mut s = mit_modulen(&[BRETT_MODULE, VORSORGE_MODULE]);
        // Auch ohne Katalog: Installiertes wird gezeigt.
        let mut e = eingaben(&s);
        e.katalog = None;
        let b = pruefen(&e);
        let v = befund(&b, Punkt::Vorsorge);
        assert_eq!(v.zustand, Zustand::Ok);
        assert!(v.bereit && v.wahlweise);
        assert_eq!(schluessel(v), ["vorsorge-ok"]);
        // Brett ohne Freigabe: Hinweis auf die Freigabe, kein Mangel.
        let br = befund(&b, Punkt::Brett);
        assert_eq!(br.zustand, Zustand::Ok);
        assert_eq!(schluessel(br), ["brett-ok", "brett-ohne-freigabe"]);
        assert_eq!(br.ziel, None, "Freigabe nicht im Katalog: kein Knopf");
        // Freigabe im Katalog: Knopf dorthin.
        let m = [angebot(SHARE_MODULE)];
        let mut e = eingaben(&s);
        e.katalog = katalog_mit(&m);
        let b = pruefen(&e);
        assert_eq!(
            befund(&b, Punkt::Brett).ziel,
            Some(Ziel::Katalog(SHARE_MODULE.into()))
        );
        // Freigabe da, aber ohne Code.
        s.modules.insert(SHARE_MODULE.into(), modul(SHARE_MODULE));
        let b = pruefen(&eingaben(&s));
        let br = befund(&b, Punkt::Brett);
        assert_eq!(schluessel(br), ["brett-ok", "brett-ohne-code"]);
        assert_eq!(br.zustand, Zustand::Ok);
        assert_eq!(br.ziel, Some(Ziel::Einstellungen));
        // Mit Code: nur die Aussage.
        s.settings.freigabe.code = Some("geheim".into());
        let b = pruefen(&eingaben(&s));
        let br = befund(&b, Punkt::Brett);
        assert_eq!(schluessel(br), ["brett-ok"]);
        assert_eq!(br.ziel, None);
    }

    #[test]
    fn nichts_installiert() {
        let s = State::default();
        let b = pruefen(&eingaben(&s));
        assert_eq!(befund(&b, Punkt::Nachschlagen).zustand, Zustand::Fehlt);
        assert_eq!(befund(&b, Punkt::Karten).zustand, Zustand::Fehlt);
        assert_eq!(befund(&b, Punkt::Ki).zustand, Zustand::Zusaetzlich);
        assert_eq!(befund(&b, Punkt::Notizen).zustand, Zustand::Zusaetzlich);
        assert_eq!(befund(&b, Punkt::OhneInternet).zustand, Zustand::Hinweis);
        assert!(b.iter().all(|x| !x.bereit));
        assert_eq!(
            befund(&b, Punkt::Nachschlagen).ziel,
            Some(Ziel::Katalog(WIKI_MODULE.into()))
        );
        // Ohne Installiertes keine Zeile „keine Updates“.
        assert_eq!(
            schluessel(befund(&b, Punkt::Aktualitaet)),
            ["katalog-stand", "launcher-aktuell"]
        );
    }

    #[test]
    fn nur_launcher_ohne_katalog() {
        let s = State::default();
        let mut e = eingaben(&s);
        e.katalog = None;
        e.katalog_geladen = None;
        let b = pruefen(&e);
        let a = befund(&b, Punkt::Aktualitaet);
        assert_eq!(a.zustand, Zustand::Hinweis);
        assert_eq!(schluessel(a), ["katalog-fehlt"]);
        // Ohne Katalog ist unbekannt, ob es das Notfall-Paket gibt: fehlt.
        assert_eq!(befund(&b, Punkt::Notfall).zustand, Zustand::Fehlt);
    }

    #[test]
    fn wiki_ohne_paket() {
        let s = mit_modulen(&[WIKI_MODULE]);
        let b = pruefen(&eingaben(&s));
        let w = befund(&b, Punkt::Nachschlagen);
        assert_eq!(w.zustand, Zustand::Fehlt);
        assert_eq!(schluessel(w), ["wiki-ohne-paket"]);
        assert!(!w.bereit);
        // Programmdatei geprüft: alles da.
        assert_eq!(befund(&b, Punkt::OhneInternet).zustand, Zustand::Ok);
    }

    #[test]
    fn nur_probe() {
        let mut s = mit_modulen(&[WIKI_MODULE, KARTE_MODULE]);
        add(
            &mut s,
            paket(
                "wikipedia-de-probe",
                WIKI_MODULE,
                "2026-10",
                "Wikipedia – Probe",
            ),
        );
        add(
            &mut s,
            paket(
                "karte-bielefeld",
                KARTE_MODULE,
                "2026-11",
                "Karte Probe – Bielefeld",
            ),
        );
        add(
            &mut s,
            paket("karte-welt", KARTE_MODULE, "2026-11", "Karte Welt"),
        );
        let mut e = eingaben(&s);
        e.paket_groessen.insert("karte-welt".into(), 45_000_000);
        e.paket_groessen
            .insert("karte-bielefeld".into(), 22_000_000);
        let b = pruefen(&e);
        let w = befund(&b, Punkt::Nachschlagen);
        assert_eq!(w.zustand, Zustand::Hinweis);
        assert_eq!(schluessel(w), ["wiki-nur-probe", "wiki-stand"]);
        assert!(w.bereit);
        let k = befund(&b, Punkt::Karten);
        assert_eq!(schluessel(k), ["karte-nur-probe"]);
        assert_eq!(
            k.zeilen[0].werte,
            [(
                "gebiete",
                Wert::Text("Karte Welt, Karte Probe – Bielefeld".into())
            )]
        );
    }

    #[test]
    fn nur_weltuebersicht() {
        let mut s = mit_modulen(&[KARTE_MODULE]);
        add(
            &mut s,
            paket("karte-welt", KARTE_MODULE, "2026-11", "Karte Welt"),
        );
        let b = pruefen(&eingaben(&s));
        let k = befund(&b, Punkt::Karten);
        assert_eq!(k.zustand, Zustand::Hinweis);
        assert_eq!(schluessel(k), ["karte-nur-welt"]);
    }

    #[test]
    fn groesstes_wiki_paket_und_alter_stand() {
        let mut s = mit_modulen(&[WIKI_MODULE]);
        add(
            &mut s,
            paket("wikipedia-de-probe", WIKI_MODULE, "2026-10", "Probe"),
        );
        add(
            &mut s,
            paket("wikipedia-de-alle", WIKI_MODULE, "2025-06", "Alle Artikel"),
        );
        let mut e = eingaben(&s);
        e.paket_groessen.insert("wikipedia-de-probe".into(), 100);
        e.paket_groessen.insert("wikipedia-de-alle".into(), 18_000);
        let b = pruefen(&e);
        let w = befund(&b, Punkt::Nachschlagen);
        assert_eq!(w.zustand, Zustand::Hinweis);
        assert_eq!(schluessel(w), ["wiki-ok", "wiki-alt"]);
        assert_eq!(
            w.zeilen[0].werte[0],
            ("name", Wert::Text("Alle Artikel".into()))
        );
        assert_eq!(
            w.zeilen[1].werte,
            [
                ("stand", Wert::Text("2025-06".into())),
                ("monate", Wert::Zahl(18))
            ]
        );
    }

    #[test]
    fn alles_da() {
        let s = voll();
        let b = pruefen(&eingaben(&s));
        for x in &b {
            assert_eq!(x.zustand, Zustand::Ok, "{:?}", x.punkt);
        }
        assert!(befund(&b, Punkt::Notfall).bereit);
        assert!(befund(&b, Punkt::Ki).bereit);
        assert_eq!(
            schluessel(befund(&b, Punkt::Aktualitaet)),
            ["katalog-stand", "updates-keine", "launcher-aktuell"]
        );
    }

    #[test]
    fn notfall_nicht_im_katalog_ist_kein_mangel() {
        let mut s = voll();
        s.packs.remove("notfall-de");
        let b = pruefen(&eingaben(&s));
        let n = befund(&b, Punkt::Notfall);
        assert_eq!(n.zustand, Zustand::Hinweis);
        assert_eq!(schluessel(n), ["notfall-nicht-da"]);
        assert_eq!(n.ziel, None);
    }

    #[test]
    fn updates_und_alter_katalog() {
        let s = voll();
        let neu = PackEntry {
            id: "karte-nrw".into(),
            module: KARTE_MODULE.into(),
            name: Default::default(),
            description: Default::default(),
            version: "2026-12".into(),
            language: None,
            files: Vec::new(),
            license: "ODbL".into(),
            source: None,
            attribution: None,
            group: Default::default(),
            order: None,
            group_note: Default::default(),
            contains: Vec::new(),
        };
        let mut e = eingaben(&s);
        e.katalog = Some(KatalogSicht {
            modules: Vec::new(),
            packs: vec![&neu],
        });
        e.katalog_geladen = Some(JETZT - 90 * 86_400);
        e.launcher_update = Some("9.9.9".into());
        let b = pruefen(&e);
        let a = befund(&b, Punkt::Aktualitaet);
        assert_eq!(a.zustand, Zustand::Hinweis);
        assert_eq!(schluessel(a), ["katalog-alt", "updates", "launcher-update"]);
        assert_eq!(a.zeilen[1].werte, [("anzahl", Wert::Zahl(1))]);
        assert_eq!(a.ziel, Some(Ziel::Bibliothek));
    }

    #[test]
    fn wenig_platz_und_reste() {
        let s = voll();
        let mut e = eingaben(&s);
        e.frei = Some(1_500_000_000);
        e.reste = 300_000_000;
        let b = pruefen(&e);
        let sp = befund(&b, Punkt::Speicher);
        assert_eq!(sp.zustand, Zustand::Hinweis);
        assert_eq!(schluessel(sp), ["speicher-wenig", "speicher-reste"]);
        assert_eq!(sp.ziel, Some(Ziel::Bibliothek));
    }

    #[test]
    fn aufraeumen_hinweis_ab_100_mb() {
        let s = voll();
        let mut e = eingaben(&s);
        e.reste = 5_000_000;
        e.frei_machbar = 99_000_000;
        let b = pruefen(&e);
        let sp = befund(&b, Punkt::Speicher);
        assert_eq!(schluessel(sp), ["speicher-ok", "speicher-reste"]);
        e.frei_machbar = 2_000_000_000;
        let b = pruefen(&e);
        let sp = befund(&b, Punkt::Speicher);
        assert_eq!(sp.zustand, Zustand::Hinweis);
        assert_eq!(schluessel(sp), ["speicher-ok", "speicher-aufraeumen"]);
        assert_eq!(
            sp.zeilen[1].werte,
            [("groesse", Wert::Groesse(2_000_000_000))]
        );
        assert_eq!(sp.ziel, Some(Ziel::Aufraeumen));
    }

    #[test]
    fn unvollstaendige_dateien() {
        let s = voll();
        let mut e = eingaben(&s);
        e.unvollstaendig = vec![KARTE_MODULE.into(), "karte-nrw".into()];
        let b = pruefen(&e);
        let o = befund(&b, Punkt::OhneInternet);
        assert_eq!(o.zustand, Zustand::Fehlt);
        assert_eq!(
            o.zeilen[0].werte,
            [("namen", Wert::Text(format!("{KARTE_MODULE}, NRW")))]
        );
    }

    #[test]
    fn freigabe_ohne_code_ist_hinweis() {
        let mut s = voll();
        s.settings.freigabe.code = None;
        let b = pruefen(&eingaben(&s));
        let f = befund(&b, Punkt::Weitergeben);
        assert_eq!(f.zustand, Zustand::Hinweis);
        assert_eq!(f.ziel, Some(Ziel::Einstellungen));
    }

    #[test]
    fn monate() {
        assert_eq!(jahr_monat(JETZT), (2026, 12));
        assert_eq!(jahr_monat(0), (1970, 1));
        assert_eq!(monate_alt("2026-10", JETZT), Some(2));
        assert_eq!(monate_alt("2026-10a", JETZT), Some(2));
        assert_eq!(monate_alt("2025-11", JETZT), Some(13));
        assert_eq!(monate_alt("2512", JETZT), None);
        assert_eq!(monate_alt("0.1.0", JETZT), None);
    }

    #[test]
    fn dateien_pruefen() {
        let dir = tempfile::tempdir().unwrap();
        let data = DataDir::open(dir.path()).unwrap();
        let mut s = mit_modulen(&[WIKI_MODULE]);
        add(&mut s, paket("p", WIKI_MODULE, "1", "P"));
        assert_eq!(unvollstaendig(&data, &s), [WIKI_MODULE, "p"]);
        let md = data.module_dir(WIKI_MODULE, "1.0.0").unwrap();
        std::fs::create_dir_all(&md).unwrap();
        std::fs::write(md.join(executable_file_name(WIKI_MODULE)), b"x").unwrap();
        let pd = data.pack_dir("p", "1").unwrap();
        std::fs::create_dir_all(&pd).unwrap();
        std::fs::write(pd.join("p.dat"), b"x").unwrap();
        assert!(unvollstaendig(&data, &s).is_empty());
        assert_eq!(katalog_geladen_um(&data), None);
    }
}
