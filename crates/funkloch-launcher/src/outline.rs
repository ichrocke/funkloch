//! Gliederung des Katalogs nach Programm und die Suche darin.
//!
//! Reine Logik ohne Oberfläche, damit sie sich ohne Fenster testen lässt.

use funkloch_core::catalog::{localized, ModuleEntry, PackEntry};

/// Vereinfacht Text für den Vergleich: klein, Umlaute als `ae`/`oe`/`ue`, `ß` als `ss`.
/// So findet „fuer“ auch „für“ und umgekehrt.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            'ä' | 'Ä' => out.push_str("ae"),
            'ö' | 'Ö' => out.push_str("oe"),
            'ü' | 'Ü' => out.push_str("ue"),
            'ß' | 'ẞ' => out.push_str("ss"),
            _ => out.extend(c.to_lowercase()),
        }
    }
    out
}

/// Zerlegt die Eingabe in Suchwörter (vereinfacht).
pub fn terms(query: &str) -> Vec<String> {
    fold(query).split_whitespace().map(str::to_owned).collect()
}

/// Trifft jedes Suchwort mindestens ein Feld? Ohne Suchwörter trifft alles.
pub fn matches(terms: &[String], fields: &[&str]) -> bool {
    if terms.is_empty() {
        return true;
    }
    let hay: Vec<String> = fields.iter().map(|f| fold(f)).collect();
    terms
        .iter()
        .all(|t| hay.iter().any(|h| h.contains(t.as_str())))
}

fn module_hit(terms: &[String], m: &ModuleEntry, lang: &str) -> bool {
    matches(
        terms,
        &[
            localized(&m.name, lang),
            localized(&m.description, lang),
            &m.id,
        ],
    )
}

fn pack_hit(terms: &[String], p: &PackEntry, lang: &str) -> bool {
    matches(
        terms,
        &[
            localized(&p.name, lang),
            localized(&p.description, lang),
            p.language.as_deref().unwrap_or(""),
            &p.license,
            &p.id,
        ],
    )
}

/// Ein Abschnitt: ein Programm mit seinen Inhalten (oder „Weitere Inhalte“).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    /// Index des Programms in `modules`; `None` für Inhalte ohne Programm im Katalog.
    pub module: Option<usize>,
    /// Das Programm selbst passt zur Suche (ohne Suche: immer).
    pub module_hit: bool,
    /// Indizes der anzuzeigenden Inhalte in `packs`.
    pub packs: Vec<usize>,
    /// Anzahl aller Inhalte dieses Programms im Katalog.
    pub packs_total: usize,
    /// Mindestens ein Inhalt passt zur Suche (nur dann klappt der Abschnitt von selbst auf).
    pub pack_hit: bool,
}

/// Reihenfolge der Inhalte innerhalb eines Abschnitts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    /// Nach Name (Umlaute und Groß-/Kleinschreibung egal).
    Name,
    /// Größte zuerst.
    Size,
}

/// Ergebnis der Gliederung.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outline {
    pub sections: Vec<Section>,
    /// Treffer (Programme plus Inhalte).
    pub hits: usize,
    /// Alle Einträge im Katalog.
    pub total: usize,
}

/// Ordnet Inhalte ihrem Programm zu und filtert nach `query`.
///
/// - Passt ein Inhalt, bleibt sein Programm als Überschrift stehen und nur die
///   passenden Inhalte werden gezeigt.
/// - Passt nur das Programm, bleiben alle seine Inhalte erreichbar.
/// - Inhalte, deren Programm im Katalog fehlt, stehen zuletzt in einem Abschnitt ohne Programm.
pub fn build(
    modules: &[ModuleEntry],
    packs: &[PackEntry],
    query: &str,
    lang: &str,
    sort: Sort,
) -> Outline {
    let t = terms(query);
    let searching = !t.is_empty();
    let mut sections = Vec::new();
    let mut hits = 0;
    let mut place = |module: Option<usize>, ids: Vec<usize>| {
        let m_hit = match module {
            Some(i) => module_hit(&t, &modules[i], lang),
            None => false,
        };
        let packs_total = ids.len();
        let matching: Vec<usize> = ids
            .iter()
            .copied()
            .filter(|&i| pack_hit(&t, &packs[i], lang))
            .collect();
        if searching && !m_hit && matching.is_empty() {
            return;
        }
        let pack_hit = searching && !matching.is_empty();
        hits += usize::from(m_hit) + matching.len();
        let mut shown = if searching && pack_hit { matching } else { ids };
        match sort {
            Sort::Name => shown.sort_by_cached_key(|&i| {
                (fold(localized(&packs[i].name, lang)), packs[i].id.clone())
            }),
            Sort::Size => shown.sort_by_key(|&i| std::cmp::Reverse(packs[i].total_size())),
        }
        sections.push(Section {
            module,
            module_hit: m_hit,
            packs: shown,
            packs_total,
            pack_hit,
        });
    };
    for (mi, m) in modules.iter().enumerate() {
        let ids = (0..packs.len())
            .filter(|&i| packs[i].module == m.id)
            .collect();
        place(Some(mi), ids);
    }
    let orphans: Vec<usize> = (0..packs.len())
        .filter(|&i| !modules.iter().any(|m| m.id == packs[i].module))
        .collect();
    if !orphans.is_empty() {
        place(None, orphans);
    }
    Outline {
        sections,
        hits,
        total: modules.len() + packs.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> std::collections::BTreeMap<String, String> {
        [("de".to_string(), s.to_string())].into()
    }

    fn module(id: &str, name: &str, desc: &str) -> ModuleEntry {
        ModuleEntry {
            id: id.into(),
            name: text(name),
            description: text(desc),
            version: "1.0.0".into(),
            min_launcher: None,
            builds: Default::default(),
        }
    }

    fn pack(id: &str, module: &str, name: &str, lang: Option<&str>, license: &str) -> PackEntry {
        PackEntry {
            id: id.into(),
            module: module.into(),
            name: text(name),
            description: text(""),
            version: "1".into(),
            language: lang.map(str::to_owned),
            files: vec![],
            license: license.into(),
            source: None,
            attribution: None,
        }
    }

    fn demo() -> (Vec<ModuleEntry>, Vec<PackEntry>) {
        (
            vec![
                module(
                    "funkloch-wiki",
                    "Funkloch Wiki",
                    "Liest Wikipedia ohne Netz.",
                ),
                module("funkloch-karte", "Funkloch Karte", "Karten für unterwegs."),
            ],
            vec![
                pack(
                    "wp-de",
                    "funkloch-wiki",
                    "Wikipedia Deutsch",
                    Some("de"),
                    "CC BY-SA 4.0",
                ),
                pack(
                    "wp-fr",
                    "funkloch-wiki",
                    "Wikipédia Français",
                    Some("fr"),
                    "CC BY-SA 4.0",
                ),
                pack(
                    "koeln",
                    "funkloch-karte",
                    "Köln und Umgebung",
                    Some("de"),
                    "ODbL",
                ),
                pack("alt", "weg", "Verwaistes Paket", None, "CC0"),
            ],
        )
    }

    #[test]
    fn fold_makes_umlauts_and_case_tolerant() {
        assert_eq!(fold("Köln ÄÖÜ ß"), "koeln aeoeue ss");
        assert!(matches(&terms("koeln"), &["Köln"]));
        assert!(matches(&terms("KÖLN"), &["koeln"]));
        assert!(matches(&terms("Straße"), &["Strasse"]));
    }

    #[test]
    fn all_words_must_match_in_any_field() {
        let f = ["Wikipedia Deutsch", "de", "CC BY-SA 4.0"];
        assert!(matches(&terms("wikipedia cc"), &f));
        assert!(matches(&terms("  wikipedia   de "), &f));
        assert!(!matches(&terms("wikipedia odbl"), &f));
        assert!(matches(&terms(""), &f));
        assert!(matches(&terms("   "), &f));
    }

    #[test]
    fn empty_query_shows_everything_grouped() {
        let (m, p) = demo();
        let o = build(&m, &p, "", "de", Sort::Name);
        assert_eq!(o.sections.len(), 3);
        assert_eq!(o.total, 6);
        assert_eq!(o.hits, 6);
        assert_eq!(o.sections[0].module, Some(0));
        assert_eq!(o.sections[0].packs, vec![0, 1]);
        assert!(o.sections[0].module_hit && !o.sections[0].pack_hit);
        assert_eq!(o.sections[1].packs, vec![2]);
        assert_eq!(o.sections[2].module, None);
        assert_eq!(o.sections[2].packs, vec![3]);
    }

    #[test]
    fn pack_hit_keeps_program_as_heading_and_filters_packs() {
        let (m, p) = demo();
        let o = build(&m, &p, "fr", "de", Sort::Name);
        assert_eq!(o.sections.len(), 1);
        assert_eq!(o.sections[0].packs, vec![1]);
        assert!(o.sections[0].pack_hit);
        assert!(!o.sections[0].module_hit);
        assert_eq!(o.sections[0].packs_total, 2);
        assert_eq!(o.hits, 1);
    }

    #[test]
    fn program_hit_keeps_all_its_packs_reachable() {
        let (m, p) = demo();
        let o = build(&m, &p, "karte", "de", Sort::Name);
        assert_eq!(o.sections.len(), 1);
        let s = &o.sections[0];
        assert!(s.module_hit && !s.pack_hit);
        assert_eq!(s.packs, vec![2]);
        assert_eq!(o.hits, 1);
    }

    #[test]
    fn search_by_license_language_and_id() {
        let (m, p) = demo();
        assert_eq!(
            build(&m, &p, "odbl", "de", Sort::Name).sections[0].packs,
            vec![2]
        );
        assert_eq!(
            build(&m, &p, "wp-de", "de", Sort::Name).sections[0].packs,
            vec![0]
        );
        let o = build(&m, &p, "verwaist", "de", Sort::Name);
        assert_eq!(o.sections.len(), 1);
        assert_eq!(o.sections[0].module, None);
    }

    #[test]
    fn packs_are_sorted_by_name_or_size() {
        let (m, mut p) = demo();
        p.push(pack("aa", "funkloch-wiki", "Ärzte-Lexikon", None, "CC0"));
        p[1].files = vec![funkloch_core::catalog::FileRef {
            url: "x".into(),
            sha256: "0".repeat(64),
            size: 5,
        }];
        let by_name = build(&m, &p, "", "de", Sort::Name);
        // „Ärzte“ wird wie „Aerzte“ einsortiert, also vor „Wikipedia“.
        assert_eq!(by_name.sections[0].packs, vec![4, 0, 1]);
        let by_size = build(&m, &p, "", "de", Sort::Size);
        assert_eq!(by_size.sections[0].packs[0], 1);
    }

    #[test]
    fn no_match_gives_empty_outline() {
        let (m, p) = demo();
        let o = build(&m, &p, "gibtesnicht", "de", Sort::Name);
        assert!(o.sections.is_empty());
        assert_eq!(o.hits, 0);
        assert_eq!(o.total, 6);
    }

    #[test]
    fn umlaut_query_finds_umlaut_text() {
        let (m, p) = demo();
        assert_eq!(build(&m, &p, "koeln", "de", Sort::Name).hits, 1);
        assert_eq!(build(&m, &p, "köln", "de", Sort::Name).hits, 1);
    }
}
