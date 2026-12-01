//! Gliederung von Katalog und Bibliothek: Programme, ihre Inhalte in Gruppen,
//! die Suche darin und welche Inhalte in größeren schon enthalten sind.
//!
//! Reine Logik ohne Oberfläche, damit sie sich ohne Fenster testen lässt.

use std::collections::{BTreeMap, BTreeSet};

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

/// Ein Programm, wie es die Gliederung braucht.
#[derive(Debug, Clone)]
pub struct Prog<'a> {
    pub id: &'a str,
    /// Durchsuchte Felder (Name, Beschreibung, Kennung).
    pub fields: Vec<&'a str>,
}

/// Ein Inhalt, wie ihn die Gliederung braucht (aus dem Katalog oder der Bibliothek).
#[derive(Debug, Clone)]
pub struct Item<'a> {
    pub id: &'a str,
    pub module: &'a str,
    pub name: &'a str,
    /// Gruppe; leer = ohne Gruppe („Weitere“).
    pub group: &'a str,
    pub order: Option<i64>,
    /// Durchsuchte Felder.
    pub fields: Vec<&'a str>,
}

/// Programm aus dem Katalog.
pub fn module_prog<'a>(m: &'a ModuleEntry, lang: &str) -> Prog<'a> {
    Prog {
        id: &m.id,
        fields: vec![
            localized(&m.name, lang),
            localized(&m.description, lang),
            &m.id,
        ],
    }
}

/// Inhalt aus dem Katalog.
pub fn pack_item<'a>(p: &'a PackEntry, lang: &str) -> Item<'a> {
    let name = localized(&p.name, lang);
    Item {
        id: &p.id,
        module: &p.module,
        name: if name.is_empty() { &p.id } else { name },
        group: localized(&p.group, lang),
        order: p.order,
        fields: vec![
            name,
            localized(&p.description, lang),
            localized(&p.group, lang),
            p.language.as_deref().unwrap_or(""),
            &p.license,
            &p.id,
        ],
    }
}

/// Ein Abschnitt: ein Programm mit seinen Inhalten (oder Inhalte ohne Programm).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    /// Index des Programms in `progs`; `None` für Inhalte ohne Programm.
    pub module: Option<usize>,
    /// Das Programm selbst passt zur Suche (ohne Suche: immer).
    pub module_hit: bool,
    /// Indizes der anzuzeigenden Inhalte in `items`, sortiert.
    pub packs: Vec<usize>,
    /// Anzahl aller Inhalte dieses Programms.
    pub packs_total: usize,
    /// Mindestens ein Inhalt passt zur Suche.
    pub pack_hit: bool,
}

impl Section {
    /// Treffer in diesem Abschnitt (für die Zahl in der Programmliste).
    pub fn hits(&self) -> usize {
        if self.pack_hit {
            self.packs.len()
        } else {
            usize::from(self.module_hit)
        }
    }
}

/// Ergebnis der Gliederung.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outline {
    pub sections: Vec<Section>,
    /// Treffer (Programme plus Inhalte).
    pub hits: usize,
    /// Alle Einträge.
    pub total: usize,
}

impl Outline {
    /// Abschnitt eines Programms (Index in `progs`), `None` für „ohne Programm“.
    pub fn section(&self, module: Option<usize>) -> Option<&Section> {
        self.sections.iter().find(|s| s.module == module)
    }
}

/// Reihenfolge der Inhalte: `order` (fehlt: zuletzt), dann Name, dann Kennung.
fn sort_items(items: &[Item<'_>], ids: &mut [usize]) {
    ids.sort_by_cached_key(|&i| {
        (
            items[i].order.unwrap_or(i64::MAX),
            fold(items[i].name),
            items[i].id.to_string(),
        )
    });
}

/// Ordnet Inhalte ihrem Programm zu und filtert nach `query`.
///
/// - Passt ein Inhalt, bleibt sein Programm stehen und nur die passenden
///   Inhalte werden gezeigt.
/// - Passt nur das Programm, bleiben alle seine Inhalte erreichbar.
/// - Inhalte, deren Programm fehlt, stehen zuletzt in einem Abschnitt ohne Programm.
/// - Ohne Suche erscheint jedes Programm, mit Suche nur die mit Treffern.
pub fn build(progs: &[Prog<'_>], items: &[Item<'_>], query: &str) -> Outline {
    let t = terms(query);
    let searching = !t.is_empty();
    let mut sections = Vec::new();
    let mut hits = 0;
    let mut place = |module: Option<usize>, ids: Vec<usize>| {
        let m_hit = module.is_some_and(|i| matches(&t, &progs[i].fields));
        let packs_total = ids.len();
        let matching: Vec<usize> = ids
            .iter()
            .copied()
            .filter(|&i| matches(&t, &items[i].fields))
            .collect();
        if searching && !m_hit && matching.is_empty() {
            return;
        }
        let pack_hit = searching && !matching.is_empty();
        hits += usize::from(m_hit) + matching.len();
        let mut shown = if pack_hit { matching } else { ids };
        sort_items(items, &mut shown);
        sections.push(Section {
            module,
            module_hit: m_hit,
            packs: shown,
            packs_total,
            pack_hit,
        });
    };
    for (mi, m) in progs.iter().enumerate() {
        let ids = (0..items.len())
            .filter(|&i| items[i].module == m.id)
            .collect();
        place(Some(mi), ids);
    }
    let orphans: Vec<usize> = (0..items.len())
        .filter(|&i| !progs.iter().any(|m| m.id == items[i].module))
        .collect();
    if !orphans.is_empty() {
        place(None, orphans);
    }
    Outline {
        sections,
        hits,
        total: progs.len() + items.len(),
    }
}

/// Bis zu so vielen Inhalten stehen die Zeilen ohne Gruppen direkt da.
pub const FLAT_MAX: usize = 5;

/// Eine Gruppe von Inhalten.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// Name; leer = ohne Gruppe („Weitere“).
    pub name: String,
    /// Indizes in `items`, in der Reihenfolge von `shown`.
    pub items: Vec<usize>,
}

/// Teilt die gezeigten Inhalte eines Programms in Gruppen.
///
/// Gruppen stehen nach dem kleinsten `order` ihrer Inhalte (dann nach dem
/// ersten Auftreten), Inhalte ohne Gruppe zuletzt. Bei höchstens
/// [`FLAT_MAX`] Inhalten oder nur einer Gruppe entfällt die Gliederung: Dann
/// kommt genau eine Gruppe ohne Namen zurück.
pub fn groups(items: &[Item<'_>], shown: &[usize]) -> Vec<Group> {
    let mut out: Vec<(i64, usize, Group)> = Vec::new();
    for (pos, &i) in shown.iter().enumerate() {
        let name = items[i].group.trim();
        let order = items[i].order.unwrap_or(i64::MAX);
        match out.iter_mut().find(|(_, _, g)| g.name == name) {
            Some((o, _, g)) => {
                *o = (*o).min(order);
                g.items.push(i);
            }
            None => out.push((
                order,
                pos,
                Group {
                    name: name.to_string(),
                    items: vec![i],
                },
            )),
        }
    }
    if shown.len() <= FLAT_MAX || out.len() <= 1 {
        return vec![Group {
            name: String::new(),
            items: shown.to_vec(),
        }];
    }
    out.sort_by_key(|(o, pos, g)| (g.name.is_empty(), *o, *pos));
    out.into_iter().map(|(_, _, g)| g).collect()
}

/// Erster Orientierungssatz einer Gruppe (aus dem ersten Inhalt, der einen hat).
pub fn first_note<'a>(ids: &[usize], note: impl Fn(usize) -> &'a str) -> Option<&'a str> {
    ids.iter().map(|&i| note(i)).find(|n| !n.trim().is_empty())
}

/// Welche Inhalte in größeren schon enthalten sind (`contains`, transitiv).
#[derive(Debug, Default, Clone)]
pub struct Within {
    /// Paket → alle (transitiv) enthaltenen Pakete.
    contains: BTreeMap<String, BTreeSet<String>>,
}

impl Within {
    pub fn new<'a>(packs: impl IntoIterator<Item = &'a PackEntry>) -> Self {
        Self {
            contains: funkloch_core::catalog::containment(packs),
        }
    }

    /// Pakete, die `id` enthalten.
    pub fn containers(&self, id: &str) -> Vec<&str> {
        self.contains
            .iter()
            .filter(|(_, inner)| inner.contains(id))
            .map(|(k, _)| k.as_str())
            .collect()
    }

    /// Pakete, die `id` enthält.
    pub fn contained(&self, id: &str) -> Vec<&str> {
        self.contains
            .get(id)
            .map(|s| s.iter().map(String::as_str).collect())
            .unwrap_or_default()
    }

    /// Ein installiertes Paket, das `id` enthält (das kleinste nach `size`).
    pub fn covered_by<'s>(
        &'s self,
        id: &str,
        installed: impl Fn(&str) -> bool,
        size: impl Fn(&str) -> u64,
    ) -> Option<&'s str> {
        smallest(
            self.containers(id).into_iter().filter(|c| installed(c)),
            size,
        )
    }
}

/// Das kleinste Paket nach `size` (bei Gleichstand das erste).
pub fn smallest<'s>(
    ids: impl Iterator<Item = &'s str>,
    size: impl Fn(&str) -> u64,
) -> Option<&'s str> {
    ids.min_by_key(|id| size(id))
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
            group: Default::default(),
            order: None,
            group_note: Default::default(),
            contains: vec![],
        }
    }

    fn grouped(id: &str, group: &str, order: Option<i64>) -> PackEntry {
        let mut p = pack(id, "funkloch-karte", &format!("Karte {id}"), None, "ODbL");
        if !group.is_empty() {
            p.group = text(group);
        }
        p.order = order;
        p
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

    fn run(m: &[ModuleEntry], p: &[PackEntry], q: &str) -> Outline {
        let progs: Vec<Prog> = m.iter().map(|m| module_prog(m, "de")).collect();
        let items: Vec<Item> = p.iter().map(|p| pack_item(p, "de")).collect();
        build(&progs, &items, q)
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
        let o = run(&m, &p, "");
        assert_eq!(o.sections.len(), 3);
        assert_eq!(o.total, 6);
        assert_eq!(o.hits, 6);
        assert_eq!(o.sections[0].module, Some(0));
        assert_eq!(o.sections[0].packs, vec![0, 1]);
        assert!(o.sections[0].module_hit && !o.sections[0].pack_hit);
        assert_eq!(o.sections[1].packs, vec![2]);
        assert_eq!(o.sections[2].module, None);
        assert_eq!(o.sections[2].packs, vec![3]);
        assert_eq!(o.section(None).unwrap().packs, vec![3]);
    }

    #[test]
    fn pack_hit_keeps_program_and_filters_packs() {
        let (m, p) = demo();
        let o = run(&m, &p, "fr");
        assert_eq!(o.sections.len(), 1);
        assert_eq!(o.sections[0].packs, vec![1]);
        assert!(o.sections[0].pack_hit);
        assert!(!o.sections[0].module_hit);
        assert_eq!(o.sections[0].packs_total, 2);
        assert_eq!(o.sections[0].hits(), 1);
        assert_eq!(o.hits, 1);
    }

    #[test]
    fn program_hit_keeps_all_its_packs_reachable() {
        let (m, p) = demo();
        let o = run(&m, &p, "karte");
        assert_eq!(o.sections.len(), 1);
        let s = &o.sections[0];
        assert!(s.module_hit && !s.pack_hit);
        assert_eq!(s.packs, vec![2]);
        assert_eq!(s.hits(), 1);
        assert_eq!(o.hits, 1);
    }

    #[test]
    fn search_by_license_language_group_and_id() {
        let (m, mut p) = demo();
        assert_eq!(run(&m, &p, "odbl").sections[0].packs, vec![2]);
        assert_eq!(run(&m, &p, "wp-de").sections[0].packs, vec![0]);
        let o = run(&m, &p, "verwaist");
        assert_eq!(o.sections.len(), 1);
        assert_eq!(o.sections[0].module, None);
        p[2].group = text("Rheinland");
        assert_eq!(run(&m, &p, "rheinl").sections[0].packs, vec![2]);
    }

    #[test]
    fn packs_are_sorted_by_order_then_name() {
        let (m, mut p) = demo();
        p.push(pack("aa", "funkloch-wiki", "Ärzte-Lexikon", None, "CC0"));
        // „Ärzte“ wird wie „Aerzte“ einsortiert, also vor „Wikipedia“.
        assert_eq!(run(&m, &p, "").sections[0].packs, vec![4, 0, 1]);
        p[1].order = Some(1);
        p[0].order = Some(2);
        assert_eq!(run(&m, &p, "").sections[0].packs, vec![1, 0, 4]);
    }

    #[test]
    fn no_match_gives_empty_outline() {
        let (m, p) = demo();
        let o = run(&m, &p, "gibtesnicht");
        assert!(o.sections.is_empty());
        assert_eq!(o.hits, 0);
        assert_eq!(o.total, 6);
    }

    #[test]
    fn umlaut_query_finds_umlaut_text() {
        let (m, p) = demo();
        assert_eq!(run(&m, &p, "koeln").hits, 1);
        assert_eq!(run(&m, &p, "köln").hits, 1);
    }

    fn karte() -> Vec<PackEntry> {
        let mut p = vec![
            grouped("welt", "Übersicht", Some(10)),
            grouped("bielefeld", "Übersicht", Some(12)),
            grouped("deutschland", "Deutschland", Some(20)),
            grouped("dach", "Deutschland", Some(21)),
            grouped("sonstwas", "", None),
        ];
        for land in ["bayern", "berlin", "bremen", "hessen"] {
            p.push(grouped(land, "Bundesländer", Some(30)));
        }
        p
    }

    #[test]
    fn groups_follow_order_and_put_ungrouped_last() {
        let m = [module("funkloch-karte", "Funkloch Karte", "")];
        let p = karte();
        let progs: Vec<Prog> = m.iter().map(|m| module_prog(m, "de")).collect();
        let items: Vec<Item> = p.iter().map(|p| pack_item(p, "de")).collect();
        let o = build(&progs, &items, "");
        let g = groups(&items, &o.sections[0].packs);
        let names: Vec<&str> = g.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["Übersicht", "Deutschland", "Bundesländer", ""]);
        assert_eq!(g[0].items, vec![0, 1]);
        // Innerhalb der Gruppe gleicher `order`: nach Name.
        let laender: Vec<&str> = g[2].items.iter().map(|&i| items[i].id).collect();
        assert_eq!(laender, ["bayern", "berlin", "bremen", "hessen"]);
        assert_eq!(g[3].items, vec![4]);
    }

    #[test]
    fn few_items_or_one_group_are_flat() {
        let p = karte();
        let items: Vec<Item> = p.iter().map(|p| pack_item(p, "de")).collect();
        // Höchstens fünf: flach (z. B. Suchtreffer aus zwei Gruppen).
        let g = groups(&items, &[0, 5, 6]);
        assert_eq!(g.len(), 1);
        assert!(g[0].name.is_empty());
        assert_eq!(g[0].items, vec![0, 5, 6]);
        // Nur eine Gruppe, aber viele Inhalte: ebenfalls flach.
        let same: Vec<PackEntry> = (0..8)
            .map(|i| grouped(&format!("l{i}"), "Bundesländer", None))
            .collect();
        let items: Vec<Item> = same.iter().map(|p| pack_item(p, "de")).collect();
        let all: Vec<usize> = (0..8).collect();
        assert_eq!(groups(&items, &all).len(), 1);
        assert!(groups(&items, &[]).len() == 1);
    }

    #[test]
    fn first_note_skips_empty() {
        let notes = ["", "  ", "Nur eine nötig.", "später"];
        assert_eq!(
            first_note(&[0, 1, 2, 3], |i| notes[i]),
            Some("Nur eine nötig.")
        );
        assert_eq!(first_note(&[0, 1], |i| notes[i]), None);
    }

    fn wiki() -> Vec<PackEntry> {
        let mut alle = pack("alle", "funkloch-wiki", "Alle", None, "CC");
        alle.contains = vec!["wichtig".into(), "medizin".into(), "unbekannt".into()];
        let mut wichtig = pack("wichtig", "funkloch-wiki", "Wichtig", None, "CC");
        wichtig.contains = vec!["probe".into()];
        vec![
            alle,
            wichtig,
            pack("probe", "funkloch-wiki", "Probe", None, "CC"),
            pack("medizin", "funkloch-wiki", "Medizin", None, "CC"),
            pack("reise", "funkloch-wiki", "Reise", None, "CC"),
        ]
    }

    #[test]
    fn within_is_transitive_and_ignores_unknown_ids() {
        let w = Within::new(&wiki());
        assert_eq!(w.containers("probe"), ["alle", "wichtig"]);
        assert_eq!(w.containers("medizin"), ["alle"]);
        assert!(w.containers("reise").is_empty());
        assert!(w.containers("unbekannt").is_empty());
        assert_eq!(w.contained("alle"), ["medizin", "probe", "wichtig"]);
        assert!(w.contained("probe").is_empty());
    }

    #[test]
    fn within_survives_a_cycle() {
        let mut p = wiki();
        p[2].contains = vec!["alle".into()];
        let w = Within::new(&p);
        assert!(w.contained("alle").contains(&"probe"));
        assert!(!w.contained("alle").contains(&"alle"));
    }

    #[test]
    fn already_covered_by_smallest_installed_container() {
        let w = Within::new(&wiki());
        let size = |id: &str| match id {
            "alle" => 100,
            "wichtig" => 10,
            _ => 1,
        };
        assert_eq!(w.covered_by("probe", |_| false, size), None);
        assert_eq!(w.covered_by("probe", |i| i == "alle", size), Some("alle"));
        assert_eq!(w.covered_by("probe", |_| true, size), Some("wichtig"));
        assert_eq!(w.covered_by("alle", |_| true, size), None);
        assert_eq!(
            smallest(["alle", "wichtig"].into_iter(), size),
            Some("wichtig")
        );
    }
}
