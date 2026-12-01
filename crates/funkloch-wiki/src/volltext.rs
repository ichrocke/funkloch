//! Volltextsuche über den Xapian-Index, den Kiwix-Archive mitbringen
//! (`X/fulltext/xapian`, siehe `docs/volltext.md`).
//!
//! Der Index wird nur gelesen, und zwar direkt in der ZIM-Datei (Xapian
//! öffnet ihn ab seiner Position, nichts wird umkopiert). Xapian selbst steckt
//! im Crate `funkloch-xapian` (Feature `volltext`, GPL). Ohne das Feature oder
//! ohne Index im Archiv gibt es nur die Titelsuche.
//!
//! Aufbereitung der Eingabe wie beim Indexieren durch libzim: klein
//! schreiben, Akzente entfernen (Unicode-Zerlegung, Zeichen der Kategorie
//! „Mark“ weg), dann in Xapian zerlegen und auf den Wortstamm in der Sprache
//! des Archivs bringen. Alle Wörter müssen vorkommen; findet sich so nichts,
//! genügen einige davon.

use std::time::Duration;

use crate::zim::{Archive, Blob, Dirent};

/// Ist die Volltextsuche in dieses Programm eingebaut?
#[cfg(feature = "volltext")]
pub const BUILT_IN: bool = funkloch_xapian::AVAILABLE;
/// Ist die Volltextsuche in dieses Programm eingebaut?
#[cfg(not(feature = "volltext"))]
pub const BUILT_IN: bool = false;

/// Längste Eingabe, die an den Index geht (Zeichen).
pub const MAX_QUERY_CHARS: usize = 200;

/// Klein schreiben und Akzente entfernen wie libzim (ICU
/// „Lower; NFD; [:M:] remove; NFC“): „Straße“ → „straße“, „Ärzte“ → „arzte“,
/// „Café“ → „cafe“.
pub fn normalize(s: &str) -> String {
    use icu_normalizer::{ComposingNormalizerBorrowed, DecomposingNormalizerBorrowed};
    use icu_properties::props::{GeneralCategory, GeneralCategoryGroup};
    use icu_properties::CodePointMapData;

    let lower = s.to_lowercase();
    let nfd = DecomposingNormalizerBorrowed::new_nfd().normalize(&lower);
    let gc = CodePointMapData::<GeneralCategory>::new();
    let stripped: String = nfd
        .chars()
        .filter(|&c| !GeneralCategoryGroup::Mark.contains(gc.get(c)))
        .collect();
    ComposingNormalizerBorrowed::new_nfc()
        .normalize(&stripped)
        .into_owned()
}

/// Umschreibung „ae/oe/ue“ → „a/o/u“ (nach [`normalize`] stehen Umlaute im
/// Index ohne Punkte). Nur als Rückfall, wenn sonst nichts gefunden wird.
pub fn umlaut_spelling(normalized: &str) -> String {
    normalized
        .replace("ae", "a")
        .replace("oe", "o")
        .replace("ue", "u")
}

/// Sprache des Archivs (ISO 639-3 wie in `M/Language`, oder 639-1, oder
/// `de_DE`) → Sprachcode für den Xapian-Stemmer; leer = kein Stemming.
/// Wie libzim (ICU bildet 639-3 auf 639-1 ab); nur Sprachen, die Xapian
/// 1.4 kennt.
pub fn stemmer_language(lang: &str) -> &'static str {
    let code = lang
        .split([',', '_', '-'])
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    const TABLE: &[(&str, &[&str])] = &[
        ("ar", &["ara"]),
        ("hy", &["hye", "arm"]),
        ("eu", &["eus", "baq"]),
        ("ca", &["cat"]),
        ("da", &["dan"]),
        ("nl", &["nld", "dut"]),
        ("en", &["eng"]),
        ("fi", &["fin"]),
        ("fr", &["fra", "fre"]),
        ("de", &["deu", "ger"]),
        ("hu", &["hun"]),
        ("id", &["ind"]),
        ("ga", &["gle"]),
        ("it", &["ita"]),
        ("lt", &["lit"]),
        ("ne", &["nep"]),
        ("nb", &["nob"]),
        ("nn", &["nno"]),
        ("no", &["nor"]),
        ("pt", &["por"]),
        ("ro", &["ron", "rum"]),
        ("ru", &["rus"]),
        ("es", &["spa"]),
        ("sv", &["swe"]),
        ("ta", &["tam"]),
        ("tr", &["tur"]),
    ];
    TABLE
        .iter()
        .find(|(two, three)| *two == code || three.contains(&code.as_str()))
        .map(|(two, _)| *two)
        .unwrap_or("")
}

/// Zustand der Volltextsuche für ein Archiv.
#[derive(Debug)]
pub enum State {
    /// Index geöffnet.
    Ready(Fulltext),
    /// Das Archiv hat keinen Volltextindex.
    NoIndex,
    /// Index vorhanden, aber Xapian ist nicht in dieses Programm eingebaut.
    NotBuiltIn,
    /// Index vorhanden, aber nicht lesbar (beschädigt, komprimiert …).
    Broken(String),
}

impl State {
    /// Kurzform für Protokoll und `/health`.
    pub fn label(&self) -> &'static str {
        match self {
            State::Ready(_) => "ready",
            State::NoIndex => "none",
            State::NotBuiltIn => "not-built-in",
            State::Broken(_) => "broken",
        }
    }
}

/// Ein Treffer im Index.
#[derive(Debug, Clone, PartialEq)]
pub struct TextHit {
    /// Dokumentdaten (libzim: Pfad samt Namensraum, z. B. `C/Berlin`).
    pub data: String,
    /// Gewicht (größer = besser).
    pub weight: f64,
}

/// Eine Seite Treffer.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextResult {
    /// Geschätzte Gesamtzahl.
    pub estimate: u64,
    /// Suchbegriffe, wie sie im Index stehen (für die Hervorhebung).
    pub terms: Vec<String>,
    /// Nicht alle Wörter gefunden – Treffer mit einigen davon.
    pub partial: bool,
    /// Treffer, bester zuerst.
    pub hits: Vec<TextHit>,
}

/// Der geöffnete Volltextindex eines Archivs.
pub struct Fulltext {
    #[cfg(feature = "volltext")]
    index: std::sync::Mutex<funkloch_xapian::Index>,
    /// Anzahl der Dokumente im Index.
    pub documents: u64,
    /// Sprache laut Index (`language`), sonst laut Archiv.
    pub language: String,
    /// Stemmer-Sprache (leer = keiner).
    pub stemmer: &'static str,
}

impl std::fmt::Debug for Fulltext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Fulltext")
            .field("documents", &self.documents)
            .field("language", &self.language)
            .field("stemmer", &self.stemmer)
            .finish()
    }
}

/// Wo der Volltextindex liegt: neue Archive `X/fulltext/xapian`, alte
/// `Z/fulltextIndex/xapian`.
fn find_index(archive: &Archive) -> Option<Dirent> {
    for (ns, path) in [
        (b'X', "fulltext/xapian"),
        (b'Z', "/fulltextIndex/xapian"),
        (b'Z', "fulltextIndex/xapian"),
    ] {
        if let Ok(Some(i)) = archive.find(ns, path) {
            if let Ok(d) = archive.resolve(i) {
                return Some(d);
            }
        }
    }
    None
}

/// Öffnet den Volltextindex eines Archivs (falls vorhanden).
pub fn open(archive: &Archive) -> State {
    let Some(d) = find_index(archive) else {
        return State::NoIndex;
    };
    if !BUILT_IN {
        return State::NotBuiltIn;
    }
    let (start, len) = match archive.content(&d) {
        Ok(Blob::File { start, len, .. }) => (start, len),
        // Komprimiert gespeichert: Xapian könnte ihn nur nach dem Entpacken in
        // eine eigene Datei lesen. Kommt bei Kiwix nicht vor.
        Ok(Blob::Memory { .. }) => return State::Broken("index is stored compressed".into()),
        Err(e) => return State::Broken(e.to_string()),
    };
    if len < 1024 {
        return State::Broken("index is too small".into());
    }
    open_at(archive, start)
}

#[cfg(feature = "volltext")]
fn open_at(archive: &Archive, start: u64) -> State {
    // Eigens geöffnet: Xapian setzt die Dateiposition und schließt die Datei.
    let file = match std::fs::File::open(archive.path()) {
        Ok(f) => f,
        Err(e) => return State::Broken(e.to_string()),
    };
    let mut index = match funkloch_xapian::Index::open(file, start) {
        Ok(i) => i,
        Err(e) => return State::Broken(e.to_string()),
    };
    let documents = match index.doc_count() {
        Ok(n) => n,
        Err(e) => return State::Broken(e.to_string()),
    };
    let language = index
        .metadata("language")
        .ok()
        .filter(|l| !l.trim().is_empty())
        .or_else(|| archive.metadata("Language"))
        .unwrap_or_default();
    let mut stemmer = stemmer_language(&language);
    match index.set_stemmer(stemmer) {
        Ok(true) => {}
        Ok(false) => stemmer = "",
        Err(e) => return State::Broken(e.to_string()),
    }
    State::Ready(Fulltext {
        index: std::sync::Mutex::new(index),
        documents,
        language,
        stemmer,
    })
}

#[cfg(not(feature = "volltext"))]
fn open_at(_archive: &Archive, _start: u64) -> State {
    State::NotBuiltIn
}

impl Fulltext {
    /// Sucht `query` (wie eingegeben). Liefert die Treffer `first .. first + max`.
    pub fn search(
        &self,
        query: &str,
        first: u32,
        max: u32,
        time_limit: Duration,
    ) -> Result<TextResult, String> {
        let text: String = normalize(query).chars().take(MAX_QUERY_CHARS).collect();
        if text.trim().is_empty() {
            return Ok(TextResult::default());
        }
        let r = self.search_normalized(&text, first, max, time_limit)?;
        // Nichts gefunden und „ae/oe/ue“ getippt (Tastatur ohne Umlaute)?
        // Der Index kennt „Hauptstädte“ als „hauptstadt…“.
        let alt = umlaut_spelling(&text);
        if r.estimate == 0 && alt != text {
            return self.search_normalized(&alt, first, max, time_limit);
        }
        Ok(r)
    }

    #[cfg(feature = "volltext")]
    fn search_normalized(
        &self,
        text: &str,
        first: u32,
        max: u32,
        time_limit: Duration,
    ) -> Result<TextResult, String> {
        let mut index = self
            .index
            .lock()
            .map_err(|_| "index lock poisoned".to_string())?;
        let m = index
            .search(text, first, max, time_limit)
            .map_err(|e| e.to_string())?;
        Ok(TextResult {
            estimate: m.estimate,
            terms: m.terms,
            partial: m.partial,
            hits: m
                .hits
                .into_iter()
                .map(|h| TextHit {
                    data: h.data,
                    weight: h.weight,
                })
                .collect(),
        })
    }

    #[cfg(not(feature = "volltext"))]
    fn search_normalized(
        &self,
        _text: &str,
        _first: u32,
        _max: u32,
        _time_limit: Duration,
    ) -> Result<TextResult, String> {
        Err("full text search is not built in".into())
    }
}

/// Dokumentdaten eines Treffers → Eintrag im Archiv (Weiterleitungen
/// aufgelöst). libzim speichert `C/Pfad` (`data = fullPath`); ältere Indizes
/// nur den Pfad im Artikel-Namensraum.
pub fn entry_for(archive: &Archive, data: &str) -> Option<Dirent> {
    let b = data.as_bytes();
    let with_ns =
        (b.len() > 2 && b[1] == b'/' && b[0].is_ascii_alphabetic()).then(|| (b[0], &data[2..]));
    let candidates = with_ns
        .into_iter()
        .chain(std::iter::once((archive.content_namespace(), data)));
    for (ns, path) in candidates {
        if let Ok(Some(i)) = archive.find(ns, path) {
            return archive.resolve(i).ok();
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_like_libzim() {
        assert_eq!(normalize("Hauptstadt"), "hauptstadt");
        assert_eq!(normalize("Ärzte ÖL über"), "arzte ol uber");
        assert_eq!(normalize("Straße"), "straße");
        assert_eq!(normalize("Café Crème"), "cafe creme");
        assert_eq!(normalize("Ångström"), "angstrom");
        assert_eq!(normalize("Йошкар-Ола"), "иошкар-ола");
        assert_eq!(normalize("ΆΈΉ"), "αεη");
        assert_eq!(normalize(""), "");
    }

    #[test]
    fn umlaut_spellings() {
        assert_eq!(umlaut_spelling("hauptstaedte"), "hauptstadte");
        assert_eq!(umlaut_spelling("muenchen goethe"), "munchen gothe");
        assert_eq!(umlaut_spelling("berlin"), "berlin");
    }

    #[test]
    fn stemmer_languages() {
        assert_eq!(stemmer_language("deu"), "de");
        assert_eq!(stemmer_language("de"), "de");
        assert_eq!(stemmer_language("de_DE"), "de");
        assert_eq!(stemmer_language("eng,deu"), "en");
        assert_eq!(stemmer_language("FRA"), "fr");
        assert_eq!(stemmer_language("zho"), "");
        assert_eq!(stemmer_language("mul"), "");
        assert_eq!(stemmer_language(""), "");
    }
}
