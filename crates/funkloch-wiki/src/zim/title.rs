//! Titelsuche und Zufallsartikel über den nach Titel sortierten Index.
//!
//! Der Index ist nach Bytes sortiert (Groß-/Kleinschreibung zählt). Ohne
//! eigenen Suchindex ist deshalb nur eine Präfixsuche per binärer Suche
//! möglich. Damit „berlin“ trotzdem „Berlin“ findet, werden einige
//! Schreibweisen der Anfrage ausprobiert (wie eingegeben, erster Buchstabe
//! groß, alles klein, jedes Wort groß, alles groß) und die Treffer
//! zusammengeführt. Umlaute werden dabei korrekt behandelt („ärzte“ → „Ärzte“).
//! Eine Volltextsuche (Xapian) gibt es bewusst nicht (Lizenz, siehe docs/zim.md).

use std::collections::BTreeMap;

use super::{Archive, Dirent, Result, Target};

/// Höchstzahl der Treffer einer Suche.
pub const MAX_SEARCH_RESULTS: usize = 50;
/// Höchstzahl der Einträge, die je Schreibweise durchgesehen werden
/// (begrenzt die Arbeit, wenn viele Nicht-Artikel dazwischen liegen).
const MAX_SCAN: usize = 2_000;

/// Ein Treffer der Titelsuche.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    /// Index des gefundenen Eintrags (kann eine Weiterleitung sein).
    pub index: u32,
    /// Titel des Eintrags.
    pub title: String,
    /// Pfad des Eintrags.
    pub path: String,
    /// Bei Weiterleitungen: Titel des Ziels.
    pub redirect_to: Option<String>,
    /// Stimmt der Titel (ohne Groß-/Kleinschreibung) genau mit der Anfrage überein?
    pub exact: bool,
}

/// Erster Buchstabe groß (Unicode-korrekt).
fn cap_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// Jedes Wort (getrennt durch Leerzeichen oder Bindestrich) beginnt groß.
fn title_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut start = true;
    for ch in s.chars() {
        if start {
            out.extend(ch.to_uppercase());
        } else {
            out.push(ch);
        }
        start = ch == ' ' || ch == '-';
    }
    out
}

/// Normalisiert eine Anfrage: Unterstriche wie Leerzeichen, Leerraum zusammengefasst.
pub fn normalize_query(q: &str) -> String {
    q.replace('_', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Schreibweisen, die nacheinander gesucht werden.
pub fn case_variants(q: &str) -> Vec<String> {
    let lower = q.to_lowercase();
    let mut out: Vec<String> = Vec::new();
    for v in [
        q.to_string(),
        cap_first(q),
        cap_first(&lower),
        lower.clone(),
        title_case(&lower),
        q.to_uppercase(),
    ] {
        if !v.is_empty() && !out.contains(&v) {
            out.push(v);
        }
    }
    out
}

impl Archive {
    /// Kleinster Platz in der Titelliste mit (Namensraum, Titel) ≥ (ns, key).
    fn title_lower_bound(&self, ns: u8, key: &[u8]) -> Result<u32> {
        let (mut lo, mut hi) = (0u32, self.title_count());
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let d = self.dirent(self.title_entry(mid)?)?;
            if (d.namespace, d.title.as_bytes()) < (ns, key) {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        Ok(lo)
    }

    /// Präfixsuche über die Titel der Artikel, tolerant bei Groß-/Kleinschreibung
    /// (siehe Moduldokumentation). Höchstens `limit` Treffer.
    pub fn title_search(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>> {
        let q = normalize_query(query);
        let limit = limit.min(MAX_SEARCH_RESULTS);
        if q.is_empty() || limit == 0 || !self.has_title_index() {
            return Ok(Vec::new());
        }
        let ns = self.content_namespace();
        let wanted = q.to_lowercase();
        let mut found: BTreeMap<u32, Dirent> = BTreeMap::new();
        for variant in case_variants(&q) {
            let mut i = self.title_lower_bound(ns, variant.as_bytes())?;
            let mut taken = 0;
            let mut scanned = 0;
            while i < self.title_count() && taken < limit && scanned < MAX_SCAN {
                let d = self.dirent(self.title_entry(i)?)?;
                i += 1;
                scanned += 1;
                if d.namespace != ns || !d.title.starts_with(&variant) {
                    break;
                }
                if !self.titles_articles_only && !self.is_article(&d) {
                    continue;
                }
                taken += 1;
                found.entry(d.index).or_insert(d);
            }
        }
        let mut hits: Vec<SearchHit> = found
            .into_values()
            .map(|d| {
                let redirect_to = match d.target {
                    Target::Redirect(t) => self.dirent(t).ok().map(|t| t.title),
                    _ => None,
                };
                SearchHit {
                    index: d.index,
                    exact: d.title.to_lowercase() == wanted,
                    title: d.title,
                    path: d.path,
                    redirect_to,
                }
            })
            .collect();
        hits.sort_by(|a, b| {
            b.exact
                .cmp(&a.exact)
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
                .then_with(|| a.title.cmp(&b.title))
        });
        hits.truncate(limit);
        Ok(hits)
    }

    /// Ein zufälliger Artikel (Weiterleitungen aufgelöst). `seed` liefert der Aufrufer.
    pub fn random_article(&self, mut seed: u64) -> Result<Option<Dirent>> {
        let mut next = || {
            // xorshift64*: für die Auswahl eines Artikels genügt das.
            seed ^= seed >> 12;
            seed ^= seed << 25;
            seed ^= seed >> 27;
            seed.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let ns = self.content_namespace();
        for _ in 0..64 {
            let index = if self.has_title_index() {
                self.title_entry((next() % u64::from(self.title_count())) as u32)?
            } else if self.entry_count() > 0 {
                (next() % u64::from(self.entry_count())) as u32
            } else {
                return Ok(None);
            };
            let d = self.dirent(index)?;
            if d.namespace != ns || !self.is_article(&d) {
                continue;
            }
            if let Ok(r) = self.resolve(index) {
                if self.mime(&r).starts_with("text/html") {
                    return Ok(Some(r));
                }
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variants() {
        let v = case_variants("new york");
        assert!(v.contains(&"New york".to_string()));
        assert!(v.contains(&"New York".to_string()));
        assert!(v.contains(&"NEW YORK".to_string()));
        let v = case_variants("ärzte");
        assert!(v.contains(&"Ärzte".to_string()));
        let v = case_variants("BERLIN");
        assert!(v.contains(&"Berlin".to_string()));
        assert_eq!(normalize_query("  New_York   City "), "New York City");
        assert!(case_variants("").is_empty());
    }
}
