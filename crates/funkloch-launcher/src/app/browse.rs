//! Katalog und Bibliothek in zwei Spalten: links die Programme, rechts nur das
//! gewählte Programm mit seinen Inhalten in (standardmäßig eingeklappten)
//! Gruppen. Beide Ansichten folgen demselben Muster.
//!
//! Mehrere Quellen: Gleiche Programme und Inhalte werden zusammengeführt. Es
//! gilt der gültige Eintrag mit der höchsten Version; bei gleicher Version der
//! von einer Quelle, auf der die Dateien schon liegen (USB-Stick), sonst der
//! aus der zuerst genannten Quelle. Installiert wird genau dieser Eintrag
//! (mit seiner Quelle) – der Installer stuft wie bisher nie zurück.

use std::collections::HashMap;

use eframe::egui;
use funkloch_core::catalog::{localized, CatalogLocation, LocalizedText, ModuleEntry, PackEntry};
use funkloch_core::i18n::Arg;
use funkloch_core::install::Installer;
use funkloch_core::names::compare_versions;
use funkloch_core::paths::available_space;
use funkloch_core::share::SHARE_MODULE;
use funkloch_core::state::{InstalledModule, InstalledPack};
use funkloch_core::Error;

use super::{
    display_name, license_block, source_label, toggle_info, Confirm, FunklochApp, LibraryActions,
    Offer, SourceStatus, View,
};
use crate::format;
use crate::icons;
use crate::modules::ModState;
use crate::outline::{self, Item, Outline, Prog, Within};
use crate::style;
use crate::worker::Task;

/// Auswahl in der Programmliste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Pick {
    /// Alle Treffer einer Suche.
    All,
    /// Ein Programm (Modul-ID).
    Program(String),
    /// Inhalte ohne (bekanntes bzw. installiertes) Programm.
    Other,
}

/// Merkt sich Auswahl und aufgeklappte Gruppen – nur für diese Sitzung.
#[derive(Default)]
pub(super) struct BrowseState {
    pub catalog: Option<Pick>,
    pub library: Option<Pick>,
    /// Aufgeklappte Gruppen ohne Suche.
    open: HashMap<String, bool>,
    /// Wie `open`, aber nur für die laufende Suche (aufgeklappt ist Standard).
    search_open: HashMap<String, bool>,
    /// Suchwörter, für die `search_open` gilt (Katalog, Bibliothek).
    seen: [String; 2],
    /// Suchtext der Bibliothek (der des Katalogs ist `FunklochApp::search`).
    pub lib_search: String,
    /// Freier Speicher, zuletzt ermittelt (Zeitpunkt, Wert) – nicht in jedem Bild.
    free: Option<(f64, Option<u64>)>,
}

/// Alle Kataloge zusammengeführt: je ID der beste Eintrag und seine Quelle.
pub(super) struct Merged<'a> {
    pub modules: Vec<(&'a ModuleEntry, usize)>,
    pub packs: Vec<(&'a PackEntry, usize)>,
}

impl<'a> Merged<'a> {
    pub fn pack(&self, id: &str) -> Option<&'a PackEntry> {
        self.packs.iter().find(|(p, _)| p.id == id).map(|(p, _)| *p)
    }
}

/// Zusätzliche Angaben zu einem Katalogeintrag (Herkunft, „enthalten in“).
#[derive(Default)]
struct RowExtra {
    /// Quelle, aus der installiert wird.
    origin: String,
    /// Kleinstes Paket, das diesen Inhalt auch enthält.
    also_in: Option<String>,
    /// Ein installiertes Paket enthält diesen Inhalt schon.
    covered_by: Option<String>,
    /// Was dieser Inhalt alles enthält.
    contains: Vec<String>,
    /// Satz für den Bestätigungsdialog.
    tip: Option<String>,
}

/// Was zu einem Katalogeintrag gezeigt wird (aus Katalog und Bibliothek berechnet).
struct OfferInfo<'a> {
    id: &'a str,
    label: String,
    description: &'a LocalizedText,
    version: &'a str,
    installed_version: Option<String>,
    update: bool,
    older: bool,
    unavailable: Option<Error>,
    size: Option<u64>,
    on_stick: Option<bool>,
}

/// Eintrag der Programmliste.
struct NavEntry {
    pick: Pick,
    name: String,
    count: Option<usize>,
    mark: style::Mark,
    hint: String,
    dimmed: bool,
}

/// Name ohne „Funkloch “ davor (die Liste zeigt ohnehin nur Funkloch-Programme).
fn short_program(name: &str, app: &str) -> String {
    name.strip_prefix(app)
        .map(str::trim_start)
        .filter(|s| !s.is_empty())
        .unwrap_or(name)
        .to_string()
}

/// Kurzname eines anderen Pakets im Zusammenhang von `here`: gleicher Teil vor
/// „ – “ (z. B. „Wikipedia Deutsch“) entfällt.
pub(super) fn short_relative(name: &str, here: &str) -> String {
    match (name.split_once(" – "), here.split_once(" – ")) {
        (Some((a, rest)), Some((b, _))) if a == b && !rest.is_empty() => rest.to_string(),
        _ => name.to_string(),
    }
}

/// Zwei Spalten: links die Programmliste (eigener Scrollbereich), rechts der
/// Inhalt. Ist das Fenster zu schmal, wird die Liste zur Auswahl oben.
/// Liefert die neue Auswahl, wenn links etwas gewählt wurde.
fn columns(
    ui: &mut egui::Ui,
    key: &str,
    entries: &[NavEntry],
    selected: &Pick,
    extra: Option<(&str, &mut bool)>,
    label: Option<&str>,
    right: impl FnOnce(&mut egui::Ui),
) -> Option<Pick> {
    let avail = ui.available_rect_before_wrap();
    let mut picked = None;
    match style::nav_width(avail.width()) {
        Some(nw) => {
            let left =
                egui::Rect::from_min_max(avail.min, egui::pos2(avail.min.x + nw, avail.max.y));
            let gap = style::column_gap();
            let right_rect =
                egui::Rect::from_min_max(egui::pos2(left.max.x + gap, avail.min.y), avail.max);
            let mut lui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt((key, "nav"))
                    .max_rect(left)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            egui::ScrollArea::vertical()
                .id_salt((key, "nav-scroll"))
                .auto_shrink([false, false])
                .show(&mut lui, |ui| {
                    if let Some(label) = label {
                        style::section_label(ui, label);
                    }
                    picked = nav_list(ui, entries, selected);
                    if let Some((text, clicked)) = extra {
                        ui.add_space(style::space(1.0));
                        ui.horizontal(|ui| {
                            ui.add_space(style::space(1.5));
                            *clicked = ui.link(style::note(text)).clicked();
                        });
                    }
                });
            style::column_rule(ui, left.max.x + gap / 2.0, avail.min.y, avail.max.y);
            let mut rui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt((key, "main"))
                    .max_rect(right_rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            egui::ScrollArea::vertical()
                .id_salt((key, "main-scroll"))
                .auto_shrink([false, false])
                .show(&mut rui, right);
            ui.advance_cursor_after_rect(avail);
        }
        None => {
            ui.horizontal(|ui| {
                let current = entries
                    .iter()
                    .find(|e| e.pick == *selected)
                    .map_or(String::new(), nav_text);
                egui::ComboBox::from_id_salt((key, "pick"))
                    .selected_text(current)
                    .width(ui.available_width() / 2.0)
                    .show_ui(ui, |ui| {
                        for e in entries {
                            if ui
                                .selectable_label(e.pick == *selected, nav_text(e))
                                .clicked()
                            {
                                picked = Some(e.pick.clone());
                            }
                        }
                    });
                if let Some((text, clicked)) = extra {
                    *clicked = ui.link(style::note(text)).clicked();
                }
            });
            ui.add_space(style::space(1.0));
            egui::ScrollArea::vertical()
                .id_salt((key, "main-scroll"))
                .auto_shrink([false, false])
                .show(ui, right);
        }
    }
    picked
}

fn nav_text(e: &NavEntry) -> String {
    match e.count {
        Some(c) => format!("{} · {c}", e.name),
        None => e.name.clone(),
    }
}

/// Die Programmliste. Pfeiltasten wechseln die Auswahl (und den Fokus).
fn nav_list(ui: &mut egui::Ui, entries: &[NavEntry], selected: &Pick) -> Option<Pick> {
    let mut picked = None;
    let mut focused = None;
    let mut ids = Vec::new();
    ui.spacing_mut().item_spacing.y = style::space(0.25);
    for (i, e) in entries.iter().enumerate() {
        let r = style::nav_item(
            ui,
            &style::NavItem {
                name: &e.name,
                // Keine Treffer: gedämpft und ohne „0“.
                count: e
                    .count
                    .filter(|&c| c > 0 || !e.dimmed)
                    .map(|c| c.to_string()),
                mark: e.mark,
                mark_hint: &e.hint,
                selected: e.pick == *selected,
                dimmed: e.dimmed,
            },
        );
        // Pfeiltasten selbst auswerten (statt egui den Fokus irgendwohin schieben zu lassen).
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                r.id,
                egui::EventFilter {
                    vertical_arrows: true,
                    ..Default::default()
                },
            )
        });
        if r.clicked() {
            picked = Some(e.pick.clone());
        }
        if r.has_focus() {
            focused = Some(i);
        }
        ids.push(r.id);
    }
    if let Some(i) = focused {
        let (down, up) = ui.input_mut(|inp| {
            (
                inp.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                inp.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
            )
        });
        let j = if down {
            (i + 1).min(entries.len() - 1)
        } else if up {
            i.saturating_sub(1)
        } else {
            i
        };
        if j != i {
            picked = Some(entries[j].pick.clone());
            ui.memory_mut(|m| m.request_focus(ids[j]));
        }
    }
    picked
}

/// Gültige Auswahl: die gemerkte, sonst das erste Programm; mit Suche das
/// erste Programm mit Treffern, falls die gemerkte keine hat.
fn resolve_pick(remembered: Option<Pick>, entries: &[NavEntry], searching: bool) -> Pick {
    let has = |p: &Pick| entries.iter().any(|e| e.pick == *p && !e.dimmed);
    let first_hit = entries
        .iter()
        .find(|e| !e.dimmed && e.pick != Pick::All)
        .or_else(|| entries.first())
        .map(|e| e.pick.clone());
    match remembered {
        Some(Pick::All) if searching && has(&Pick::All) => Pick::All,
        Some(p) if p != Pick::All && has(&p) => p,
        Some(p) if !searching && p != Pick::All && entries.iter().any(|e| e.pick == p) => p,
        _ => first_hit.unwrap_or(Pick::All),
    }
}

impl FunklochApp {
    // ------------------------------------------------------------------
    // Daten

    /// Alle geprüften Kataloge zusammengeführt (siehe Moduldoku).
    pub(super) fn merged(&self) -> Merged<'_> {
        let mut modules: Vec<(&ModuleEntry, usize)> = Vec::new();
        let mut packs: Vec<(&PackEntry, usize)> = Vec::new();
        for (si, sv) in self.sources.iter().enumerate() {
            let Some(vc) = sv.status.catalog() else {
                continue;
            };
            for m in &vc.catalog.modules {
                let rank = |m: &ModuleEntry, si: usize| {
                    let ok = self
                        .installer
                        .as_ref()
                        .is_none_or(|i| i.check_module(m).is_ok());
                    let here = self.sources[si].mirror.as_ref().is_some_and(|idx| {
                        funkloch_core::platform::select_module_build(&m.builds, None)
                            .is_some_and(|(_, f)| idx.has(f))
                    });
                    (ok, here)
                };
                match modules.iter_mut().find(|(x, _)| x.id == m.id) {
                    Some(slot) => {
                        if better(
                            rank(m, si),
                            &m.version,
                            rank(slot.0, slot.1),
                            &slot.0.version,
                        ) {
                            *slot = (m, si);
                        }
                    }
                    None => modules.push((m, si)),
                }
            }
            for p in &vc.catalog.packs {
                let rank = |p: &PackEntry, si: usize| {
                    let here = self.sources[si]
                        .mirror
                        .as_ref()
                        .is_some_and(|idx| idx.has_all(p.files.iter()));
                    (true, here)
                };
                match packs.iter_mut().find(|(x, _)| x.id == p.id) {
                    Some(slot) => {
                        if better(
                            rank(p, si),
                            &p.version,
                            rank(slot.0, slot.1),
                            &slot.0.version,
                        ) {
                            *slot = (p, si);
                        }
                    }
                    None => packs.push((p, si)),
                }
            }
        }
        Merged { modules, packs }
    }

    fn location(&self, si: usize) -> Option<&CatalogLocation> {
        self.sources
            .get(si)
            .and_then(|s| s.status.catalog())
            .map(|vc| &vc.location)
    }

    /// Freier Speicher im Datenverzeichnis (höchstens alle fünf Sekunden neu ermittelt).
    fn free_space(&mut self, ui: &egui::Ui) -> Option<u64> {
        let now = ui.input(|i| i.time);
        match self.browse.free {
            Some((t, v)) if now - t < 5.0 => v,
            _ => {
                let v = self
                    .installer
                    .as_ref()
                    .and_then(|i| available_space(i.data().root()));
                self.browse.free = Some((now, v));
                v
            }
        }
    }

    fn app_prefix(&self) -> String {
        self.loc.tr("app-name")
    }

    // ------------------------------------------------------------------
    // Kopf über beiden Spalten

    /// Suchfeld, rechts ein Satz und eine Schaltfläche. Liefert `true`, wenn
    /// die Schaltfläche geklickt wurde. Strg/Cmd+F setzt den Fokus, Esc leert.
    fn toolbar(&mut self, ui: &mut egui::Ui, catalog: bool, note: String, button: &str) -> bool {
        let id = ui.make_persistent_id(if catalog {
            "catalog-search"
        } else {
            "library-search"
        });
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let hint = self.loc.tr(if catalog {
            "catalog-search-hint"
        } else {
            "library-search-hint"
        });
        let clear_text = self.loc.tr("catalog-search-clear");
        let text = if catalog {
            &mut self.search
        } else {
            &mut self.browse.lib_search
        };
        let mut clear = false;
        let mut clicked = false;
        let wide = ui.available_width() >= style::space(100.0);
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), style::space(4.0)),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                clicked = style::secondary(ui, true, button).clicked();
                if wide {
                    ui.label(style::note(note));
                }
                if !text.is_empty() && style::secondary(ui, true, &clear_text).clicked() {
                    clear = true;
                }
                let resp = ui.add(
                    egui::TextEdit::singleline(text)
                        .id(id)
                        .hint_text(hint)
                        .margin(egui::Margin {
                            left: style::space(4.5) as i8,
                            right: style::space(1.0) as i8,
                            top: style::space(1.0) as i8,
                            bottom: style::space(1.0) as i8,
                        })
                        .desired_width(f32::INFINITY),
                );
                // Lupe links im Suchfeld.
                let s = style::space(2.5);
                let icon_r = egui::Rect::from_min_size(
                    egui::pos2(
                        resp.rect.min.x + style::space(1.5),
                        resp.rect.center().y - s / 2.0,
                    ),
                    egui::vec2(s, s),
                );
                icons::paint(
                    ui.painter(),
                    icon_r,
                    icons::SUCHE,
                    ui.visuals().weak_text_color(),
                );
                let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
                if esc && (resp.has_focus() || resp.lost_focus()) {
                    clear = true;
                }
            },
        );
        if clear {
            text.clear();
        }
        ui.add_space(style::space(1.0));
        clicked
    }

    /// Neue Suche: Die Auf-/Zu-Wahl der vorigen Suche gilt nicht mehr.
    fn note_search(&mut self, slot: usize, query: &str) -> bool {
        let folded = outline::terms(query).join(" ");
        if folded != self.browse.seen[slot] {
            self.browse
                .search_open
                .retain(|k, _| !k.starts_with(["c|", "l|"][slot]));
            self.browse.seen[slot] = folded;
        }
        !self.browse.seen[slot].is_empty()
    }

    /// Ist eine Gruppe aufgeklappt? Ohne Suche standardmäßig zu, mit Suche auf.
    fn group_is_open(&self, key: &str, name: &str, searching: bool) -> bool {
        #[allow(unused_mut)]
        let mut default = searching;
        #[cfg(feature = "screenshot")]
        if !searching {
            if let Some(o) = self.shot_open {
                default = o;
            }
            if self.shot_group.as_deref() == Some(name) {
                default = true;
            }
        }
        let _ = name;
        let map = if searching {
            &self.browse.search_open
        } else {
            &self.browse.open
        };
        map.get(key).copied().unwrap_or(default)
    }

    fn toggle_group(&mut self, key: String, open: bool, searching: bool) {
        let map = if searching {
            &mut self.browse.search_open
        } else {
            &mut self.browse.open
        };
        map.insert(key, !open);
    }

    // ------------------------------------------------------------------
    // Katalog

    pub(super) fn catalog_view(&mut self, ui: &mut egui::Ui) {
        let loading = self
            .sources
            .iter()
            .any(|s| matches!(s.status, SourceStatus::Loading));
        if self.sources.iter().all(|s| s.status.catalog().is_none()) {
            if loading {
                ui.label(self.loc.tr("catalog-loading"));
                return;
            }
            ui.add(egui::Label::new(style::h2(self.loc.tr("catalog-empty"))).wrap());
            ui.add_space(style::space(1.0));
            if style::primary(ui, true, &self.loc.tr("catalog-go-sources")).clicked() {
                self.view = View::Sources;
            }
            return;
        }
        let note = match self.free_space(ui) {
            Some(f) => self.loc.tr_args(
                "library-free",
                &[("free", Arg::from(format::size(&self.loc, f)))],
            ),
            None => String::new(),
        };
        style::page_title(
            ui,
            &self.loc.tr("catalog-title"),
            Some(&self.loc.tr("catalog-subtitle")),
        );
        ui.add_space(style::space(2.0));
        let reload_text = self.loc.tr("action-reload");
        if self.toolbar(ui, true, note, &reload_text) {
            self.reload_sources(true);
        }
        self.source_notes(ui, loading);
        let query = self.search.clone();
        let searching = self.note_search(0, &query);
        let lang = self.loc.lang().to_string();
        let app = self.app_prefix();

        let mut info = self.info_open.take();
        let mut action: Option<Confirm> = None;
        let mut toggles: Vec<(String, bool)> = Vec::new();
        let remembered = self.browse.catalog.clone();
        let mut chosen;
        let mut right_pick = None;
        {
            let merged = self.merged();
            let within = Within::new(merged.packs.iter().map(|(p, _)| *p));
            let progs: Vec<Prog> = merged
                .modules
                .iter()
                .map(|(m, _)| outline::module_prog(m, &lang))
                .collect();
            let items: Vec<Item> = merged
                .packs
                .iter()
                .map(|(p, _)| outline::pack_item(p, &lang))
                .collect();
            let o = outline::build(&progs, &items, &query);
            // Programme mit Inhalten zuerst, sonst in Katalogreihenfolge.
            let mut order: Vec<usize> = (0..progs.len()).collect();
            order.sort_by_key(|&i| (!items.iter().any(|it| it.module == progs[i].id), i));
            let mut entries = Vec::new();
            if searching && o.hits > 0 {
                entries.push(NavEntry {
                    pick: Pick::All,
                    name: self.loc.tr("browse-all"),
                    count: Some(o.hits),
                    mark: style::Mark::None,
                    hint: String::new(),
                    dimmed: false,
                });
            }
            for &mi in &order {
                let (m, _) = merged.modules[mi];
                let section = o.section(Some(mi));
                let total = items.iter().filter(|it| it.module == m.id).count();
                let count = if searching {
                    Some(section.map_or(0, |s| s.hits()))
                } else {
                    (total > 0).then_some(total)
                };
                let (mark, hint) = self.module_mark(&m.id, Some(&m.version));
                entries.push(NavEntry {
                    pick: Pick::Program(m.id.clone()),
                    name: short_program(&display_name(&m.name, &m.id, &lang), &app),
                    count,
                    mark,
                    hint,
                    dimmed: searching && section.is_none(),
                });
            }
            let orphans = items
                .iter()
                .filter(|it| !progs.iter().any(|p| p.id == it.module))
                .count();
            if orphans > 0 {
                let section = o.section(None);
                entries.push(NavEntry {
                    pick: Pick::Other,
                    name: self.loc.tr("browse-other"),
                    count: Some(if searching {
                        section.map_or(0, |s| s.hits())
                    } else {
                        orphans
                    }),
                    mark: style::Mark::None,
                    hint: String::new(),
                    dimmed: searching && section.is_none(),
                });
            }
            chosen = resolve_pick(remembered, &entries, searching);
            let ctx = CatalogCtx {
                merged: &merged,
                within: &within,
                items: &items,
                outline: &o,
                searching,
            };
            let programs_label = self.loc.tr("browse-section-programs");
            let left = columns(
                ui,
                "katalog",
                &entries,
                &chosen,
                None,
                Some(&programs_label),
                |ui| {
                    if searching && o.hits == 0 {
                        ui.add(
                            egui::Label::new(style::h2(self.loc.tr_args(
                                "catalog-search-none",
                                &[("query", Arg::from(query.trim()))],
                            )))
                            .wrap(),
                        );
                        return;
                    }
                    match &chosen {
                        Pick::All => {
                            right_pick = self.catalog_all(ui, &ctx, &mut info, &mut action);
                        }
                        Pick::Program(id) => {
                            if let Some(mi) = merged.modules.iter().position(|(m, _)| m.id == *id) {
                                self.catalog_program(
                                    ui,
                                    &ctx,
                                    mi,
                                    &mut info,
                                    &mut action,
                                    &mut toggles,
                                );
                            }
                        }
                        Pick::Other => {
                            if let Some(s) = o.section(None) {
                                self.catalog_rows(ui, &ctx, &s.packs, true, &mut info, &mut action);
                            }
                        }
                    }
                },
            );
            if let Some(p) = left.or(right_pick.take()) {
                chosen = p;
            }
        }
        self.browse.catalog = Some(chosen);
        for (k, open) in toggles {
            self.toggle_group(k, open, searching);
        }
        self.info_open = info;
        if action.is_some() {
            self.confirm = action;
        }
    }

    /// Ladehinweis und Quellen mit zuletzt geprüftem Stand – je eine Zeile.
    fn source_notes(&self, ui: &mut egui::Ui, loading: bool) {
        if loading {
            ui.label(style::note(self.loc.tr("catalog-loading")));
        }
        for sv in &self.sources {
            if let SourceStatus::Cached(_, msg) = &sv.status {
                let text = self.loc.tr_args(
                    "browse-cached",
                    &[
                        ("source", Arg::from(source_label(&sv.source))),
                        ("reason", Arg::from(&msg.text)),
                    ],
                );
                ui.add(egui::Label::new(style::warn(ui, &text)).truncate())
                    .on_hover_text(&text);
            }
        }
    }

    /// Zustandsmarke eines Programms (installiert / läuft / Update) samt Erklärung.
    fn module_mark(&self, id: &str, offered: Option<&str>) -> (style::Mark, String) {
        let Some(m) = self.state.modules.get(id) else {
            return (style::Mark::None, String::new());
        };
        let running = matches!(
            self.runner.state(id),
            Some(ModState::Running(_) | ModState::Starting)
        );
        let update = offered.is_some_and(|v| compare_versions(v, &m.version).is_gt());
        if update {
            (style::Mark::Update, self.loc.tr("browse-mark-update"))
        } else if running {
            (style::Mark::Running, self.loc.tr("browse-mark-running"))
        } else {
            (style::Mark::Installed, self.loc.tr("browse-mark-installed"))
        }
    }

    fn offer_info<'o>(
        &self,
        offer: &Offer<'o>,
        stick: Option<&funkloch_core::mirror::MirrorIndex>,
    ) -> OfferInfo<'o> {
        let lang = self.loc.lang();
        let (id, name, description, version) = match offer {
            Offer::Module(m, _) => (&m.id, &m.name, &m.description, &m.version),
            Offer::Pack(p, _) => (&p.id, &p.name, &p.description, &p.version),
        };
        let installed_version = match offer {
            Offer::Module(..) => self.state.modules.get(id).map(|m| m.version.clone()),
            Offer::Pack(..) => self.state.packs.get(id).map(|p| p.version.clone()),
        };
        let update = installed_version
            .as_deref()
            .is_some_and(|v| compare_versions(version, v).is_gt());
        let older = installed_version
            .as_deref()
            .is_some_and(|v| compare_versions(version, v).is_lt());
        let unavailable = match (offer, &self.installer) {
            (Offer::Module(m, _), Some(installer)) => installer.check_module(m).err(),
            _ => None,
        };
        let size = match offer {
            Offer::Module(m, _) => Installer::module_download_size(m),
            Offer::Pack(p, _) => Some(p.total_size()),
        };
        let on_stick = stick.map(|idx| match offer {
            Offer::Module(m, _) => funkloch_core::platform::select_module_build(&m.builds, None)
                .is_some_and(|(_, f)| idx.has(f)),
            Offer::Pack(p, _) => idx.has_all(p.files.iter()),
        });
        OfferInfo {
            id,
            label: display_name(name, id, lang),
            description,
            version,
            installed_version,
            update,
            older,
            unavailable,
            size,
            on_stick,
        }
    }
}

/// Gemeinsame Daten der rechten Katalogspalte.
struct CatalogCtx<'c, 'a> {
    merged: &'c Merged<'a>,
    within: &'c Within,
    items: &'c [Item<'c>],
    outline: &'c Outline,
    searching: bool,
}

/// Besser als der bisherige Eintrag? Gültig vor ungültig, dann höhere Version,
/// dann „liegt auf dem Stick“; sonst bleibt der frühere (erste Quelle).
fn better(new: (bool, bool), new_v: &str, old: (bool, bool), old_v: &str) -> bool {
    if new.0 != old.0 {
        return new.0;
    }
    match compare_versions(new_v, old_v) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => new.1 && !old.1,
    }
}

impl FunklochApp {
    // ------------------------------------------------------------------
    // Katalog: rechte Spalte

    /// Kopf des gewählten Programms und seine Inhalte in Gruppen.
    fn catalog_program(
        &self,
        ui: &mut egui::Ui,
        ctx: &CatalogCtx<'_, '_>,
        mi: usize,
        info: &mut Option<(String, String)>,
        action: &mut Option<Confirm>,
        toggles: &mut Vec<(String, bool)>,
    ) {
        let lang = self.loc.lang();
        let (m, si) = ctx.merged.modules[mi];
        let Some(location) = self.location(si) else {
            return;
        };
        let offer = Offer::Module(m, location);
        let oi = self.offer_info(&offer, self.sources[si].mirror.as_ref());
        let extra = RowExtra {
            origin: source_label(&self.sources[si].source),
            ..Default::default()
        };
        if let Some(c) = self.offer_head(ui, &offer, &oi, &extra, info) {
            *action = Some(c);
        }
        ui.add_space(style::space(1.0));
        let desc = localized(&m.description, lang);
        if !desc.is_empty() {
            ui.add(egui::Label::new(style::note(desc)).wrap());
        }
        let name = oi.label.clone();
        let total = ctx.items.iter().filter(|it| it.module == m.id).count();
        if total == 0 {
            ui.add(
                egui::Label::new(style::note(
                    self.loc
                        .tr_args("browse-no-packs", &[("name", Arg::from(&name))]),
                ))
                .wrap(),
            );
            return;
        }
        if !self.state.modules.contains_key(&m.id) {
            ui.add(
                egui::Label::new(style::note(
                    self.loc
                        .tr_args("catalog-needs-module", &[("name", Arg::from(&name))]),
                ))
                .wrap(),
            );
        }
        ui.add_space(style::space(1.0));
        let Some(section) = ctx.outline.section(Some(mi)) else {
            ui.label(style::note(
                self.loc
                    .tr_args("browse-no-hits", &[("name", Arg::from(&name))]),
            ));
            return;
        };
        let groups = outline::groups(ctx.items, &section.packs);
        let note_of = |i: usize| localized(&ctx.merged.packs[i].0.group_note, lang);
        if groups.len() == 1 && groups[0].name.is_empty() {
            if let Some(n) = outline::first_note(&groups[0].items, note_of) {
                ui.add(egui::Label::new(style::note(n)).wrap());
            }
            self.catalog_rows(ui, ctx, &groups[0].items, false, info, action);
            return;
        }
        for g in &groups {
            let key = format!("c|{}|{}", m.id, g.name);
            let open = self.group_is_open(&key, &g.name, ctx.searching);
            let size: u64 = g
                .items
                .iter()
                .map(|&i| ctx.merged.packs[i].0.total_size())
                .sum();
            let all = ctx
                .items
                .iter()
                .filter(|it| it.module == m.id && it.group.trim() == g.name)
                .count();
            let title = self.group_title(&g.name, g.items.len(), all, size, ctx.searching);
            if style::disclosure(ui, open, &title).clicked() {
                toggles.push((key, open));
            }
            if !open {
                continue;
            }
            style::nested(ui, |ui| {
                if let Some(n) = outline::first_note(&g.items, note_of) {
                    ui.add(egui::Label::new(style::note(n)).wrap());
                }
                self.catalog_rows(ui, ctx, &g.items, false, info, action);
            });
            ui.add_space(style::space(1.0));
        }
    }

    /// „Bundesländer · 16 · 6,9 GB“ (mit Suche: „· 1 von 16 ·“).
    fn group_title(
        &self,
        name: &str,
        shown: usize,
        all: usize,
        size: u64,
        searching: bool,
    ) -> String {
        let name = if name.is_empty() {
            self.loc.tr("browse-group-other")
        } else {
            name.to_string()
        };
        let size = Arg::from(format::size(&self.loc, size));
        if searching && shown < all {
            self.loc.tr_args(
                "browse-group-filtered",
                &[
                    ("name", Arg::from(name)),
                    ("shown", Arg::from(shown)),
                    ("total", Arg::from(all)),
                    ("size", size),
                ],
            )
        } else {
            self.loc.tr_args(
                "browse-group",
                &[
                    ("name", Arg::from(name)),
                    ("count", Arg::from(shown)),
                    ("size", size),
                ],
            )
        }
    }

    /// Kompakte Zeilen der Inhalte (nur Sichtbares wird gezeichnet).
    fn catalog_rows(
        &self,
        ui: &mut egui::Ui,
        ctx: &CatalogCtx<'_, '_>,
        ids: &[usize],
        show_needs: bool,
        info: &mut Option<(String, String)>,
        action: &mut Option<Confirm>,
    ) {
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for &i in ids {
                let (p, si) = ctx.merged.packs[i];
                self.force_info(info, "c-p", &p.id);
                let is_open = info.as_ref().is_some_and(|(s, x)| s == "c-p" && *x == p.id);
                let rect = egui::Rect::from_min_size(
                    ui.cursor().min,
                    egui::vec2(ui.available_width(), style::row_height()),
                );
                // Nur sichtbare Zeilen zeichnen: so bleiben auch viele hundert Einträge flüssig.
                if !is_open && !ui.is_rect_visible(rect) {
                    ui.allocate_space(rect.size());
                    continue;
                }
                let Some(location) = self.location(si) else {
                    continue;
                };
                let offer = Offer::Pack(p, location);
                let oi = self.offer_info(&offer, self.sources[si].mirror.as_ref());
                let extra = self.pack_extra(ctx, p, si);
                if let Some(c) = self.offer_row(ui, &offer, &oi, &extra, show_needs, info) {
                    *action = Some(c);
                }
            }
        });
    }

    /// „Alle Treffer“: je Programm eine Zwischenzeile (ein Klick wählt es) und
    /// die passenden Inhalte ohne Gruppen.
    fn catalog_all(
        &self,
        ui: &mut egui::Ui,
        ctx: &CatalogCtx<'_, '_>,
        info: &mut Option<(String, String)>,
        action: &mut Option<Confirm>,
    ) -> Option<Pick> {
        let lang = self.loc.lang();
        let app = self.app_prefix();
        let mut picked = None;
        for s in &ctx.outline.sections {
            let (name, pick) = match s.module {
                Some(mi) => {
                    let m = ctx.merged.modules[mi].0;
                    (
                        short_program(&display_name(&m.name, &m.id, lang), &app),
                        Pick::Program(m.id.clone()),
                    )
                }
                None => (self.loc.tr("browse-other"), Pick::Other),
            };
            if subhead_link(ui, &format!("{name} · {}", s.hits())) {
                picked = Some(pick);
            }
            if s.pack_hit {
                self.catalog_rows(ui, ctx, &s.packs, s.module.is_none(), info, action);
            } else {
                ui.label(style::note(self.loc.tr("browse-program-hit")));
            }
            ui.add_space(style::space(2.0));
        }
        picked
    }

    /// Herkunft und „enthalten in“ eines Inhalts.
    fn pack_extra(&self, ctx: &CatalogCtx<'_, '_>, p: &PackEntry, si: usize) -> RowExtra {
        let lang = self.loc.lang();
        let here = display_name(&p.name, &p.id, lang);
        let name_of = |id: &str| {
            let full = ctx
                .merged
                .pack(id)
                .map_or(id.to_string(), |x| display_name(&x.name, &x.id, lang));
            short_relative(&full, &here)
        };
        let size_of = |id: &str| ctx.merged.pack(id).map_or(0, PackEntry::total_size);
        let installed = |id: &str| self.state.packs.contains_key(id);
        let smallest = outline::smallest(ctx.within.containers(&p.id).into_iter(), size_of);
        RowExtra {
            origin: source_label(&self.sources[si].source),
            also_in: smallest.map(name_of),
            covered_by: ctx
                .within
                .covered_by(&p.id, installed, size_of)
                .map(name_of),
            contains: ctx
                .within
                .contained(&p.id)
                .into_iter()
                .map(name_of)
                .collect(),
            tip: smallest.map(|id| {
                self.loc.tr_args(
                    "within-tip",
                    &[
                        ("name", Arg::from(name_of(id))),
                        ("size", Arg::from(format::size(&self.loc, size_of(id)))),
                    ],
                )
            }),
        }
    }

    /// Zustand in Worten (zweite Zeile): Update, nicht verfügbar, enthalten, Stick.
    fn offer_sub(&self, oi: &OfferInfo<'_>, extra: &RowExtra) -> Option<(String, bool)> {
        let mut parts: Vec<String> = Vec::new();
        let mut warn = false;
        if oi.unavailable.is_some() {
            parts.push(self.loc.tr("row-unavailable"));
            warn = true;
        } else if oi.update {
            parts.push(self.loc.tr("row-update"));
        } else if oi.older {
            parts.push(self.loc.tr("row-newer-installed"));
        }
        let installed = oi.installed_version.is_some();
        match (&extra.covered_by, &extra.also_in) {
            (Some(big), _) if installed => {
                let size = self
                    .sizes
                    .get(&format!("p:{}", oi.id))
                    .copied()
                    .unwrap_or(0);
                parts.push(self.loc.tr_args(
                    "within-superfluous",
                    &[
                        ("name", Arg::from(big)),
                        ("size", Arg::from(format::size(&self.loc, size))),
                    ],
                ));
            }
            (Some(big), _) => parts.push(
                self.loc
                    .tr_args("within-covered", &[("name", Arg::from(big))]),
            ),
            (None, Some(big)) if !installed => {
                parts.push(self.loc.tr_args("within-also", &[("name", Arg::from(big))]))
            }
            _ => {}
        }
        if let Some(on) = oi.on_stick {
            parts.push(self.loc.tr(if on {
                "row-on-stick"
            } else {
                "row-not-on-stick"
            }));
        }
        (!parts.is_empty()).then(|| (parts.join(" · "), warn))
    }

    fn offer_confirm(&self, offer: &Offer<'_>, label: &str, tip: Option<String>) -> Confirm {
        match offer {
            Offer::Module(m, loc) => self.install_module_confirm(m, loc, label),
            Offer::Pack(p, loc) => Confirm::Install {
                label: label.to_string(),
                size: p.total_size(),
                largest: p.largest_file(),
                task: Task::InstallPack((*loc).clone(), Box::new((*p).clone())),
                tip,
            },
        }
    }

    /// Die Schaltfläche eines Eintrags. `main`: gefüllt (Hauptaktion des Bereichs).
    fn offer_button(
        &self,
        ui: &mut egui::Ui,
        offer: &Offer<'_>,
        oi: &OfferInfo<'_>,
        extra: &RowExtra,
        w: f32,
        main: bool,
    ) -> Option<Confirm> {
        let off = |ui: &mut egui::Ui, key: &str| {
            style::compact(ui, style::Emph::Outline, false, &self.loc.tr(key), w)
        };
        if self.is_busy_with(oi.id) {
            off(ui, "action-busy");
            return None;
        }
        if oi.unavailable.is_some() {
            off(ui, "action-unavailable");
            return None;
        }
        if let (Some(big), None) = (&extra.covered_by, &oi.installed_version) {
            off(ui, "within-covered-short").on_hover_text(
                self.loc
                    .tr_args("within-covered", &[("name", Arg::from(big))]),
            );
            return None;
        }
        let install = if main {
            style::Emph::Filled
        } else {
            style::Emph::Outline
        };
        let (key, emph, enabled) = match &oi.installed_version {
            None => ("action-install", install, true),
            Some(_) if oi.update => ("action-update", style::Emph::Filled, true),
            Some(_) => ("action-installed", style::Emph::Outline, false),
        };
        style::compact(ui, emph, enabled, &self.loc.tr(key), w)
            .clicked()
            .then(|| self.offer_confirm(offer, &oi.label, extra.tip.clone()))
    }

    /// Kopf eines Programms im Katalog samt Info-Bereich.
    fn offer_head(
        &self,
        ui: &mut egui::Ui,
        offer: &Offer<'_>,
        oi: &OfferInfo<'_>,
        extra: &RowExtra,
        info: &mut Option<(String, String)>,
    ) -> Option<Confirm> {
        self.force_info(info, "c-m", oi.id);
        let is_open = info.as_ref().is_some_and(|(s, i)| s == "c-m" && i == oi.id);
        let values = match oi.size {
            Some(s) => format!("{} · {}", oi.version, format::size(&self.loc, s)),
            None => oi.version.to_string(),
        };
        let sub = self.offer_sub(oi, extra);
        let (info_label, info_hint) = self.row_info_texts();
        let w = style::action_col();
        let key = format!("c-m:{}", oi.id);
        let mut result = None;
        let clicked = style::head(
            ui,
            &style::Head {
                key: &key,
                name: &oi.label,
                values: &values,
                status: sub.as_ref().map(|(t, w)| (t.as_str(), *w)),
                action_w: w,
                info_open: is_open,
                info_label: &info_label,
                info_hint: &info_hint,
                icon: icons::for_module(oi.id),
            },
            |ui| result = self.offer_button(ui, offer, oi, extra, w, true),
        );
        toggle_info(info, clicked, "c-m", oi.id);
        if is_open {
            ui.add_space(style::space(1.0));
            if let Some(c) = self.offer_detail(ui, offer, oi, extra, false) {
                result = Some(c);
            }
        }
        result
    }

    /// Eine Zeile eines Inhalts im Katalog samt Info-Bereich.
    fn offer_row(
        &self,
        ui: &mut egui::Ui,
        offer: &Offer<'_>,
        oi: &OfferInfo<'_>,
        extra: &RowExtra,
        show_needs: bool,
        info: &mut Option<(String, String)>,
    ) -> Option<Confirm> {
        let is_open = info.as_ref().is_some_and(|(s, i)| s == "c-p" && i == oi.id);
        let size_text = oi
            .size
            .map_or(String::new(), |s| format::size(&self.loc, s));
        let sub = self.offer_sub(oi, extra);
        let (info_label, info_hint) = self.row_info_texts();
        let w = style::action_col();
        let key = format!("c-p:{}", oi.id);
        let mut result = None;
        let clicked = style::list_row(
            ui,
            &style::ListRow {
                key: &key,
                name: &oi.label,
                program: false,
                sub: sub.as_ref().map(|(t, w)| (t.as_str(), *w)),
                version: oi.version,
                size: &size_text,
                action_w: w,
                info_open: is_open,
                info_label: &info_label,
                info_hint: &info_hint,
            },
            |ui| result = self.offer_button(ui, offer, oi, extra, w, false),
        );
        toggle_info(info, clicked, "c-p", oi.id);
        if is_open {
            ui.add_space(style::space(1.0));
            if let Some(c) = self.offer_detail(ui, offer, oi, extra, show_needs) {
                result = Some(c);
            }
        }
        result
    }

    /// Info-Bereich eines Katalogeintrags.
    fn offer_detail(
        &self,
        ui: &mut egui::Ui,
        offer: &Offer<'_>,
        oi: &OfferInfo<'_>,
        extra: &RowExtra,
        show_needs: bool,
    ) -> Option<Confirm> {
        let mut result = None;
        style::detail(ui, |ui| {
            let desc = localized(oi.description, self.loc.lang());
            if !desc.is_empty() {
                ui.add(egui::Label::new(desc).wrap());
            }
            if let Some(e) = &oi.unavailable {
                ui.add(egui::Label::new(style::warn(ui, self.loc.error(e))).wrap());
            }
            if !extra.contains.is_empty() {
                ui.add(
                    egui::Label::new(self.loc.tr_args(
                        "within-contains",
                        &[("names", Arg::from(extra.contains.join(", ")))],
                    ))
                    .wrap(),
                );
            }
            let mut facts = Vec::new();
            if let (Some(v), true) = (&oi.installed_version, oi.update) {
                facts.push(
                    self.loc
                        .tr_args("label-installed-version", &[("version", Arg::from(v))]),
                );
            }
            if let Offer::Pack(p, _) = offer {
                if let Some(l) = &p.language {
                    facts.push(
                        self.loc
                            .tr_args("label-language", &[("language", Arg::from(l))]),
                    );
                }
            }
            facts.push(self.loc.tr_args("label-id", &[("id", Arg::from(oi.id))]));
            ui.add(egui::Label::new(style::value(facts.join(" · "))).wrap());
            if !extra.origin.is_empty() {
                ui.add(
                    egui::Label::new(style::value(
                        self.loc
                            .tr_args("browse-origin", &[("source", Arg::from(&extra.origin))]),
                    ))
                    .wrap(),
                );
            }
            if let Offer::Pack(p, _) = offer {
                if show_needs && !self.state.modules.contains_key(&p.module) {
                    ui.add(
                        egui::Label::new(
                            self.loc
                                .tr_args("label-needs-module", &[("module", Arg::from(&p.module))]),
                        )
                        .wrap(),
                    );
                }
                license_block(
                    ui,
                    &self.loc,
                    &p.license,
                    p.attribution.as_deref(),
                    p.source.as_deref(),
                );
            }
            // „Schon enthalten“: Installieren bleibt hier trotzdem möglich.
            if extra.covered_by.is_some()
                && oi.installed_version.is_none()
                && !self.is_busy_with(oi.id)
                && style::secondary(ui, true, &self.loc.tr("within-install-anyway")).clicked()
            {
                result = Some(self.offer_confirm(offer, &oi.label, extra.tip.clone()));
            }
        });
        result
    }
}

/// Zwischenzeile, die sich anklicken lässt (wählt das Programm).
fn subhead_link(ui: &mut egui::Ui, text: &str) -> bool {
    ui.add(egui::Label::new(style::subhead(text)).sense(egui::Sense::click()))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// Ein installierter Inhalt mit den Angaben aus dem Katalog (Gruppe, Reihenfolge).
struct LibPack {
    id: String,
    module: String,
    name: String,
    group: String,
    order: Option<i64>,
    note: String,
    fields: Vec<String>,
    /// Steckt in einem anderen installierten Inhalt (dessen Kurzname).
    superfluous: Option<String>,
}

/// Was die Bibliothek aus Zustand und Katalog braucht (ohne Verweis auf `self`).
struct LibData {
    /// Installierte Programme in Katalogreihenfolge.
    modules: Vec<InstalledModule>,
    packs: Vec<LibPack>,
    /// Anzahl der Inhalte je (Programm, Gruppe) im Katalog.
    group_totals: HashMap<(String, String), usize>,
    /// Neuere Version eines Programms im Katalog.
    offered: HashMap<String, String>,
}

impl FunklochApp {
    fn library_data(&self) -> LibData {
        let lang = self.loc.lang();
        let merged = self.merged();
        let within = Within::new(merged.packs.iter().map(|(p, _)| *p));
        let rank = |id: &str| {
            merged
                .modules
                .iter()
                .position(|(m, _)| m.id == id)
                .unwrap_or(usize::MAX)
        };
        let mut modules: Vec<InstalledModule> = self.state.modules.values().cloned().collect();
        let has_packs = |m: &InstalledModule| self.state.packs.values().any(|p| p.module == m.id);
        modules.sort_by_key(|m| (!has_packs(m), rank(&m.id), m.id.clone()));
        let mut group_totals = HashMap::new();
        for (p, _) in &merged.packs {
            *group_totals
                .entry((
                    p.module.clone(),
                    localized(&p.group, lang).trim().to_string(),
                ))
                .or_insert(0) += 1;
        }
        let offered = merged
            .modules
            .iter()
            .map(|(m, _)| (m.id.clone(), m.version.clone()))
            .collect();
        let size_of = |id: &str| self.sizes.get(&format!("p:{id}")).copied().unwrap_or(0);
        let packs =
            self.state
                .packs
                .values()
                .map(|p: &InstalledPack| {
                    let entry = merged.pack(&p.id);
                    let name = display_name(&p.name, &p.id, lang);
                    let superfluous = within
                        .covered_by(&p.id, |id| self.state.packs.contains_key(id), size_of)
                        .map(|big| {
                            let full =
                                self.state.packs.get(big).map_or(big.to_string(), |b| {
                                    display_name(&b.name, &b.id, lang)
                                });
                            short_relative(&full, &name)
                        });
                    LibPack {
                        id: p.id.clone(),
                        module: p.module.clone(),
                        group: entry.map_or(String::new(), |e| {
                            localized(&e.group, lang).trim().to_string()
                        }),
                        order: entry.and_then(|e| e.order),
                        note: entry.map_or(String::new(), |e| {
                            localized(&e.group_note, lang).to_string()
                        }),
                        fields: vec![
                            name.clone(),
                            p.language.clone().unwrap_or_default(),
                            p.license.clone(),
                            p.id.clone(),
                            entry.map_or(String::new(), |e| localized(&e.group, lang).to_string()),
                        ],
                        name,
                        superfluous,
                    }
                })
                .collect();
        LibData {
            modules,
            packs,
            group_totals,
            offered,
        }
    }

    pub(super) fn library_view(&mut self, ui: &mut egui::Ui) {
        if self.installer.is_none() {
            return;
        }
        if self.state.modules.is_empty() && self.state.packs.is_empty() {
            ui.add(egui::Label::new(style::h2(self.loc.tr("library-empty"))).wrap());
            ui.add_space(style::space(1.0));
            if style::primary(ui, true, &self.loc.tr("library-go-catalog")).clicked() {
                self.view = View::Catalog;
            }
            return;
        }
        let total: u64 = self.sizes.values().sum();
        let used_text = self.loc.tr_args(
            "library-storage",
            &[("used", Arg::from(format::size(&self.loc, total)))],
        );
        let free = self.free_space(ui);
        let free_text = free.map(|f| {
            self.loc.tr_args(
                "library-free",
                &[("free", Arg::from(format::size(&self.loc, f)))],
            )
        });
        // Seitenkopf: Überschrift links, Speicherbalken rechts unten bündig
        // mit dem Titel (wenn Platz ist).
        let bar_w = style::space(37.5);
        let full = ui.available_rect_before_wrap();
        let title_w = (full.width() - bar_w - style::space(3.0)).max(0.0);
        let title = ui
            .allocate_ui_with_layout(
                egui::vec2(title_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| style::page_title(ui, &self.loc.tr("library-title"), None),
            )
            .response
            .rect;
        let bar_shown = free.is_some() && title_w > style::space(20.0);
        if let Some(f) = free.filter(|_| bar_shown) {
            let h = style::storage_bar_height(ui);
            let rect = egui::Rect::from_min_max(
                egui::pos2(full.max.x - bar_w, title.max.y - h),
                egui::pos2(full.max.x, title.max.y),
            );
            let mut bui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("speicherbalken")
                    .max_rect(rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            let frac = total as f32 / (total + f).max(1) as f32;
            style::storage_bar(
                &mut bui,
                frac,
                &used_text,
                free_text.as_deref().unwrap_or_default(),
                bar_w,
            );
        }
        ui.add_space(style::space(2.0));
        self.aufraeumen_hinweis(ui);
        // Steht der Speicher schon im Kopf, nicht noch einmal in der Suchzeile.
        let note = match free_text {
            _ if bar_shown => String::new(),
            Some(f) => format!("{used_text} · {f}"),
            None => used_text,
        };
        let stick_text = self.loc.tr("stick-open");
        let to_stick = self.toolbar(ui, false, note, &stick_text);
        let query = self.browse.lib_search.clone();
        let searching = self.note_search(1, &query);
        let lang = self.loc.lang().to_string();
        let app = self.app_prefix();

        let data = self.library_data();
        let progs: Vec<Prog> = data
            .modules
            .iter()
            .map(|m| Prog {
                id: &m.id,
                fields: vec![localized(&m.name, &lang), &m.id],
            })
            .collect();
        let items: Vec<Item> = data
            .packs
            .iter()
            .map(|p| Item {
                id: &p.id,
                module: &p.module,
                name: &p.name,
                group: &p.group,
                order: p.order,
                fields: p.fields.iter().map(String::as_str).collect(),
            })
            .collect();
        let o = outline::build(&progs, &items, &query);
        let mut entries = Vec::new();
        if searching && o.hits > 0 {
            entries.push(NavEntry {
                pick: Pick::All,
                name: self.loc.tr("browse-all"),
                count: Some(o.hits),
                mark: style::Mark::None,
                hint: String::new(),
                dimmed: false,
            });
        }
        for (mi, m) in data.modules.iter().enumerate() {
            let section = o.section(Some(mi));
            let total = items.iter().filter(|it| it.module == m.id).count();
            let (mark, hint) = self.module_mark(&m.id, data.offered.get(&m.id).map(String::as_str));
            entries.push(NavEntry {
                pick: Pick::Program(m.id.clone()),
                name: short_program(&display_name(&m.name, &m.id, &lang), &app),
                count: if searching {
                    Some(section.map_or(0, |s| s.hits()))
                } else {
                    (total > 0).then_some(total)
                },
                // In der Bibliothek ist alles installiert: nur „läuft“ und „Update“ zeigen.
                mark: if mark == style::Mark::Installed {
                    style::Mark::None
                } else {
                    mark
                },
                hint,
                dimmed: searching && section.is_none(),
            });
        }
        let orphans = items
            .iter()
            .filter(|it| !progs.iter().any(|p| p.id == it.module))
            .count();
        if orphans > 0 {
            let section = o.section(None);
            entries.push(NavEntry {
                pick: Pick::Other,
                name: self.loc.tr("browse-other"),
                count: Some(if searching {
                    section.map_or(0, |s| s.hits())
                } else {
                    orphans
                }),
                mark: style::Mark::None,
                hint: String::new(),
                dimmed: searching && section.is_none(),
            });
        }
        let mut chosen = resolve_pick(self.browse.library.clone(), &entries, searching);
        let mut acts = LibraryActions::default();
        let mut info = self.info_open.take();
        let mut toggles = Vec::new();
        let mut more = false;
        let more_text = self.loc.tr("browse-more-in-catalog");
        let mut right_pick = None;
        let programs_label = self.loc.tr("browse-section-programs");
        let left = columns(
            ui,
            "bibliothek",
            &entries,
            &chosen,
            Some((&more_text, &mut more)),
            Some(&programs_label),
            |ui| {
                if searching && o.hits == 0 {
                    ui.add(
                        egui::Label::new(style::h2(self.loc.tr_args(
                            "catalog-search-none",
                            &[("query", Arg::from(query.trim()))],
                        )))
                        .wrap(),
                    );
                    return;
                }
                let lib = LibCtx {
                    data: &data,
                    items: &items,
                    outline: &o,
                    searching,
                };
                match &chosen {
                    Pick::All => {
                        for s in &o.sections {
                            let (name, pick) = match s.module {
                                Some(mi) => {
                                    let m = &data.modules[mi];
                                    (
                                        short_program(&display_name(&m.name, &m.id, &lang), &app),
                                        Pick::Program(m.id.clone()),
                                    )
                                }
                                None => (self.loc.tr("browse-other"), Pick::Other),
                            };
                            if subhead_link(ui, &format!("{name} · {}", s.hits())) {
                                right_pick = Some(pick);
                            }
                            if s.pack_hit {
                                self.library_rows(ui, &lib, &s.packs, &mut info, &mut acts);
                            } else {
                                ui.label(style::note(self.loc.tr("browse-program-hit")));
                            }
                            ui.add_space(style::space(2.0));
                        }
                    }
                    Pick::Program(id) => {
                        if let Some(mi) = data.modules.iter().position(|m| m.id == *id) {
                            self.library_program(ui, &lib, mi, &mut info, &mut acts, &mut toggles);
                        }
                    }
                    Pick::Other => {
                        if let Some(s) = o.section(None) {
                            self.library_rows(ui, &lib, &s.packs, &mut info, &mut acts);
                        }
                    }
                }
            },
        );
        if let Some(p) = left.or(right_pick) {
            chosen = p;
        }
        self.browse.library = Some(chosen);
        for (k, open) in toggles {
            self.toggle_group(k, open, searching);
        }
        self.info_open = info;
        if more {
            self.view = View::Catalog;
        }
        if to_stick {
            self.stick_open();
        }
        self.apply_library_actions(acts);
    }

    fn apply_library_actions(&mut self, acts: LibraryActions) {
        if let Some(id) = acts.start {
            self.start_module(&id);
        }
        if let Some(id) = acts.restart {
            self.restart_module(&id);
        }
        if let Some(id) = acts.stop {
            // Die Zeile zeigt „Wird beendet …“ und dann wieder „Starten“.
            self.runner.stop(&id);
        }
        if let Some(url) = acts.open {
            self.open_browser(&url);
        }
        if acts.to_catalog {
            self.view = View::Catalog;
        }
        if let Some(id) = acts.catalog_pick {
            self.view = View::Catalog;
            self.browse.catalog = Some(Pick::Program(id));
        }
        if acts.remove.is_some() {
            self.confirm = acts.remove;
        }
        if acts.share_on {
            self.share_turn_on();
        }
        if acts.share_off {
            self.share_stop();
        }
    }

    /// Kopf des gewählten Programms, darunter Freigabe bzw. die Inhalte in Gruppen.
    fn library_program(
        &mut self,
        ui: &mut egui::Ui,
        lib: &LibCtx<'_>,
        mi: usize,
        info: &mut Option<(String, String)>,
        acts: &mut LibraryActions,
        toggles: &mut Vec<(String, bool)>,
    ) {
        let m = &lib.data.modules[mi];
        self.library_head(ui, m, lib.data.offered.get(&m.id), info, acts);
        ui.add_space(style::space(1.0));
        let name = display_name(&m.name, &m.id, self.loc.lang());
        if m.id == SHARE_MODULE {
            let shown = self.share.on;
            self.share_panel(ui);
            if !shown {
                ui.add(egui::Label::new(style::note(self.loc.tr("browse-share-off"))).wrap());
            }
            return;
        }
        let total = lib.items.iter().filter(|it| it.module == m.id).count();
        if total == 0 {
            if !m.needs_packs || m.accepts_packs.is_empty() {
                ui.add(
                    egui::Label::new(style::note(
                        self.loc
                            .tr_args("browse-no-packs-library", &[("name", Arg::from(&name))]),
                    ))
                    .wrap(),
                );
            } else {
                ui.add(
                    egui::Label::new(style::note(
                        self.loc
                            .tr_args("browse-none-installed", &[("name", Arg::from(&name))]),
                    ))
                    .wrap(),
                );
                if ui.link(self.loc.tr("browse-show-in-catalog")).clicked() {
                    acts.catalog_pick = Some(m.id.clone());
                }
            }
            return;
        }
        let Some(section) = lib.outline.section(Some(mi)) else {
            ui.label(style::note(
                self.loc
                    .tr_args("browse-no-hits", &[("name", Arg::from(&name))]),
            ));
            return;
        };
        let groups = outline::groups(lib.items, &section.packs);
        let note_of = |i: usize| lib.data.packs[i].note.as_str();
        style::section_label(ui, &self.loc.tr("library-section-packs"));
        if groups.len() == 1 && groups[0].name.is_empty() {
            self.library_rows(ui, lib, &groups[0].items, info, acts);
            return;
        }
        for g in &groups {
            let key = format!("l|{}|{}", m.id, g.name);
            let open = self.group_is_open(&key, &g.name, lib.searching);
            let size: u64 = g
                .items
                .iter()
                .map(|&i| {
                    self.sizes
                        .get(&format!("p:{}", lib.data.packs[i].id))
                        .copied()
                        .unwrap_or(0)
                })
                .sum();
            let in_catalog = lib
                .data
                .group_totals
                .get(&(m.id.clone(), g.name.clone()))
                .copied()
                .unwrap_or(0);
            let title = if in_catalog > g.items.len() && !lib.searching {
                let label = if g.name.is_empty() {
                    self.loc.tr("browse-group-other")
                } else {
                    g.name.clone()
                };
                self.loc.tr_args(
                    "library-group",
                    &[
                        ("name", Arg::from(label)),
                        ("count", Arg::from(g.items.len())),
                        ("total", Arg::from(in_catalog)),
                        ("size", Arg::from(format::size(&self.loc, size))),
                    ],
                )
            } else {
                let all = lib
                    .items
                    .iter()
                    .filter(|it| it.module == m.id && it.group.trim() == g.name)
                    .count();
                self.group_title(&g.name, g.items.len(), all, size, lib.searching)
            };
            if style::disclosure(ui, open, &title).clicked() {
                toggles.push((key, open));
            }
            if !open {
                continue;
            }
            style::nested(ui, |ui| {
                if let Some(n) = outline::first_note(&g.items, note_of) {
                    ui.add(egui::Label::new(style::note(n)).wrap());
                }
                self.library_rows(ui, lib, &g.items, info, acts);
            });
            ui.add_space(style::space(1.0));
        }
    }

    /// Kopf eines installierten Programms: Starten/Im Browser öffnen, Beenden, Info.
    fn library_head(
        &self,
        ui: &mut egui::Ui,
        m: &InstalledModule,
        offered: Option<&String>,
        info: &mut Option<(String, String)>,
        acts: &mut LibraryActions,
    ) {
        let is_share = m.id == SHARE_MODULE;
        let has_packs = is_share || funkloch_core::launch::can_start(m, self.state.packs.values());
        let run_state = self.runner.state(&m.id);
        let name = display_name(&m.name, &m.id, self.loc.lang());
        let size = self.sizes.get(&format!("m:{}", m.id)).copied().unwrap_or(0);
        let values = format!("{} · {}", m.version, format::size(&self.loc, size));
        let busy = self.is_busy_with(&m.id);
        let mut sub = match &run_state {
            _ if is_share => Some(self.share_row_sub()),
            Some(ModState::Running(p)) => {
                let running = self
                    .loc
                    .tr_args("module-running", &[("url", Arg::from(p.url()))]);
                Some(match self.helper_hint(&m.id) {
                    Some(hint) => format!("{running} · {hint}"),
                    None => running,
                })
            }
            Some(ModState::Starting) => Some(self.loc.tr("action-starting")),
            Some(ModState::Stopping) => Some(self.loc.tr("action-stopping")),
            None if !has_packs => Some(self.loc.tr("row-needs-pack")),
            None => None,
        };
        if offered.is_some_and(|v| compare_versions(v, &m.version).is_gt()) {
            let up = self.loc.tr("row-update");
            sub = Some(match sub {
                Some(s) => format!("{up} · {s}"),
                None => up,
            });
        }
        let (label, hint) = self.row_info_texts();
        self.force_info(info, "lib-m", &m.id);
        let is_open = info
            .as_ref()
            .is_some_and(|(s, i)| s == "lib-m" && *i == m.id);
        let key = format!("lib-m:{}", m.id);
        let w = style::action_col_wide();
        let clicked = style::head(
            ui,
            &style::Head {
                key: &key,
                name: &name,
                values: &values,
                status: sub.as_deref().map(|t| (t, false)),
                action_w: w,
                info_open: is_open,
                info_label: &label,
                info_hint: &hint,
                icon: icons::for_module(&m.id),
            },
            |ui| {
                if is_share {
                    // Eine einzige Schaltfläche über die ganze Spalte: sie ist selbst „beenden“.
                    let (on, key) = match run_state {
                        Some(ModState::Stopping) => (true, "action-stopping"),
                        Some(_) => (true, "share-action-off"),
                        None => (false, "share-action-on"),
                    };
                    let emph = if on {
                        style::Emph::Outline
                    } else {
                        style::Emph::Filled
                    };
                    let enabled = !busy && !matches!(run_state, Some(ModState::Stopping));
                    if style::compact(ui, emph, enabled, &self.loc.tr(key), w).clicked() {
                        if on {
                            acts.share_off = true;
                        } else {
                            acts.share_on = true;
                        }
                    }
                    return;
                }
                // Rechts: „Beenden“ (nur wenn etwas läuft oder startet), links
                // davon die Hauptaktion; ohne „Beenden“ steht sie direkt neben „Info“.
                let stop_w = style::action_stop_w();
                let main_w = style::action_main_w();
                if matches!(run_state, Some(ModState::Running(_) | ModState::Starting))
                    && style::compact(
                        ui,
                        style::Emph::Outline,
                        true,
                        &self.loc.tr("action-stop"),
                        stop_w,
                    )
                    .clicked()
                {
                    acts.stop = Some(m.id.clone());
                }
                let filled = |ui: &mut egui::Ui, enabled: bool, key: &str| {
                    style::compact(ui, style::Emph::Filled, enabled, &self.loc.tr(key), main_w)
                };
                match &run_state {
                    Some(ModState::Running(p)) => {
                        if filled(ui, true, "action-open-browser").clicked() {
                            acts.open = Some(p.url().to_string());
                        }
                    }
                    Some(ModState::Starting) => {
                        filled(ui, false, "action-starting");
                    }
                    Some(ModState::Stopping) => {
                        filled(ui, false, "action-stopping");
                    }
                    None => {
                        if filled(ui, has_packs && !busy, "action-start")
                            .on_disabled_hover_text(self.loc.tr("module-needs-pack"))
                            .clicked()
                        {
                            acts.start = Some(m.id.clone());
                        }
                    }
                }
            },
        );
        toggle_info(info, clicked, "lib-m", &m.id);
        if !is_open {
            return;
        }
        ui.add_space(style::space(1.0));
        style::detail(ui, |ui| {
            if let Some(i) = &self.installer {
                if let Ok(dir) = i.data().module_dir(&m.id, &m.version) {
                    ui.add(
                        egui::Label::new(style::value(self.loc.tr_args(
                            "label-location",
                            &[("path", Arg::from(dir.display().to_string()))],
                        )))
                        .wrap(),
                    );
                }
            }
            ui.add(
                egui::Label::new(style::value(
                    self.loc
                        .tr_args("label-platform", &[("platform", Arg::from(&m.platform))]),
                ))
                .wrap(),
            );
            ui.add(
                egui::Label::new(style::value(
                    self.loc.tr_args("label-id", &[("id", Arg::from(&m.id))]),
                ))
                .wrap(),
            );
            if let Some(own) = self.module_data_path(m) {
                ui.add(
                    egui::Label::new(self.loc.tr_args(
                        "module-data-kept",
                        &[("path", Arg::from(own.display().to_string()))],
                    ))
                    .wrap(),
                );
            }
            if run_state.is_none() && !has_packs {
                ui.add(egui::Label::new(self.loc.tr("module-needs-pack")).wrap());
                if ui.link(self.loc.tr("library-go-catalog")).clicked() {
                    acts.catalog_pick = Some(m.id.clone());
                }
            }
            if matches!(run_state, Some(ModState::Running(_))) {
                self.helper_restart_buttons(ui, m, acts);
            }
            ui.horizontal(|ui| match &run_state {
                Some(_) if is_share => {}
                Some(ModState::Running(_) | ModState::Starting) => {
                    if style::secondary(ui, true, &self.loc.tr("action-stop")).clicked() {
                        acts.stop = Some(m.id.clone());
                    }
                }
                Some(ModState::Stopping) => {}
                None => {
                    if style::secondary(ui, !busy, &self.loc.tr("action-remove")).clicked() {
                        acts.remove = Some(Confirm::Remove {
                            label: name.clone(),
                            task: Task::RemoveModule(m.id.clone()),
                        });
                    }
                }
            });
        });
    }

    /// Zeilen installierter Inhalte samt Info-Bereich.
    fn library_rows(
        &self,
        ui: &mut egui::Ui,
        lib: &LibCtx<'_>,
        ids: &[usize],
        info: &mut Option<(String, String)>,
        acts: &mut LibraryActions,
    ) {
        let (label, hint) = self.row_info_texts();
        // Aktionsspalte nur, wenn eine Zeile „Entfernen“ anbietet (sonst Platz für den Namen).
        let w = if ids.iter().any(|&i| lib.data.packs[i].superfluous.is_some()) {
            style::action_col()
        } else {
            0.0
        };
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for &i in ids {
                let lp = &lib.data.packs[i];
                let Some(p) = self.state.packs.get(&lp.id) else {
                    continue;
                };
                self.force_info(info, "lib-p", &p.id);
                let is_open = info
                    .as_ref()
                    .is_some_and(|(s, x)| s == "lib-p" && *x == p.id);
                let rect = egui::Rect::from_min_size(
                    ui.cursor().min,
                    egui::vec2(ui.available_width(), style::row_height()),
                );
                if !is_open && !ui.is_rect_visible(rect) {
                    ui.allocate_space(rect.size());
                    continue;
                }
                let size = self.sizes.get(&format!("p:{}", p.id)).copied().unwrap_or(0);
                let size_text = format::size(&self.loc, size);
                let missing = !self.state.modules.contains_key(&p.module);
                let sub = if missing {
                    Some(self.loc.tr("row-module-missing"))
                } else {
                    lp.superfluous.as_ref().map(|big| {
                        self.loc.tr_args(
                            "within-superfluous",
                            &[
                                ("name", Arg::from(big)),
                                ("size", Arg::from(size_text.as_str())),
                            ],
                        )
                    })
                };
                let in_use = self.state.modules.values().any(|m| {
                    self.runner.state(&m.id).is_some()
                        && !funkloch_core::launch::pack_files(m, p).is_empty()
                });
                let busy = self.is_busy_with(&p.id) || in_use;
                let remove = || Confirm::Remove {
                    label: lp.name.clone(),
                    task: Task::RemovePack(p.id.clone()),
                };
                let rkey = format!("lib-p:{}", p.id);
                let clicked = style::list_row(
                    ui,
                    &style::ListRow {
                        key: &rkey,
                        name: &lp.name,
                        program: false,
                        sub: sub.as_deref().map(|t| (t, false)),
                        version: &p.version,
                        size: &size_text,
                        action_w: w,
                        info_open: is_open,
                        info_label: &label,
                        info_hint: &hint,
                    },
                    |ui| {
                        if lp.superfluous.is_some()
                            && style::compact(
                                ui,
                                style::Emph::Outline,
                                !busy,
                                &self.loc.tr("action-remove"),
                                w,
                            )
                            .on_disabled_hover_text(self.loc.tr("pack-in-use"))
                            .clicked()
                        {
                            acts.remove = Some(remove());
                        }
                    },
                );
                toggle_info(info, clicked, "lib-p", &p.id);
                if !is_open {
                    continue;
                }
                ui.add_space(style::space(1.0));
                style::detail(ui, |ui| {
                    if missing {
                        ui.add(
                            egui::Label::new(self.loc.tr_args(
                                "label-needs-module",
                                &[("module", Arg::from(&p.module))],
                            ))
                            .wrap(),
                        );
                    }
                    if let Some(l) = &p.language {
                        ui.label(style::value(
                            self.loc
                                .tr_args("label-language", &[("language", Arg::from(l))]),
                        ));
                    }
                    license_block(
                        ui,
                        &self.loc,
                        &p.license,
                        p.attribution.as_deref(),
                        p.source.as_deref(),
                    );
                    if let Some(i) = &self.installer {
                        if let Ok(dir) = i.data().pack_dir(&p.id, &p.version) {
                            ui.add(
                                egui::Label::new(style::value(self.loc.tr_args(
                                    "label-location",
                                    &[("path", Arg::from(dir.display().to_string()))],
                                )))
                                .wrap(),
                            );
                        }
                    }
                    ui.add(
                        egui::Label::new(style::value(
                            self.loc.tr_args("label-id", &[("id", Arg::from(&p.id))]),
                        ))
                        .wrap(),
                    );
                    // Solange ein Modul das Paket geöffnet hat, nicht löschen
                    // (unter Windows ginge es ohnehin nicht).
                    if style::secondary(ui, !busy, &self.loc.tr("action-remove"))
                        .on_disabled_hover_text(self.loc.tr("pack-in-use"))
                        .clicked()
                    {
                        acts.remove = Some(remove());
                    }
                });
            }
        });
    }

    /// Nach dem Installieren eines größeren Inhalts: Hinweis auf jetzt
    /// überflüssige kleinere (nichts wird automatisch gelöscht).
    pub(super) fn note_superfluous(&mut self, big: &str) {
        let lang = self.loc.lang().to_string();
        let notes: Vec<String> = {
            let merged = self.merged();
            let within = Within::new(merged.packs.iter().map(|(p, _)| *p));
            let big_name = self
                .state
                .packs
                .get(big)
                .map_or(big.to_string(), |p| display_name(&p.name, &p.id, &lang));
            within
                .contained(big)
                .into_iter()
                .filter_map(|small| self.state.packs.get(small))
                .map(|p| {
                    let size = self.sizes.get(&format!("p:{}", p.id)).copied().unwrap_or(0);
                    let small_name = display_name(&p.name, &p.id, &lang);
                    self.loc.tr_args(
                        "within-superfluous-notice",
                        &[
                            ("small", Arg::from(short_relative(&small_name, &big_name))),
                            ("size", Arg::from(format::size(&self.loc, size))),
                        ],
                    )
                })
                .collect()
        };
        for n in notes {
            self.notices.push(super::Notice::Info(n));
        }
    }
}

/// Gemeinsame Daten der rechten Bibliotheksspalte.
struct LibCtx<'c> {
    data: &'c LibData,
    items: &'c [Item<'c>],
    outline: &'c Outline,
    searching: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn program_names_lose_the_prefix() {
        assert_eq!(short_program("Funkloch Karte", "Funkloch"), "Karte");
        assert_eq!(short_program("Funkloch", "Funkloch"), "Funkloch");
        assert_eq!(short_program("Andere Karte", "Funkloch"), "Andere Karte");
    }

    #[test]
    fn related_names_are_shortened() {
        assert_eq!(
            short_relative(
                "Wikipedia Deutsch – Alle Artikel (ohne Bilder)",
                "Wikipedia Deutsch – Probe"
            ),
            "Alle Artikel (ohne Bilder)"
        );
        assert_eq!(
            short_relative("Karte Nordrhein-Westfalen", "Karte Probe – Bielefeld"),
            "Karte Nordrhein-Westfalen"
        );
        assert_eq!(
            short_relative("Wikipedia Deutsch – Alle Artikel", "Medizin und Gesundheit"),
            "Wikipedia Deutsch – Alle Artikel"
        );
    }

    #[test]
    fn better_prefers_valid_then_newer_then_on_stick() {
        assert!(better((true, false), "1", (false, false), "2"));
        assert!(better((true, false), "2", (true, true), "1"));
        assert!(!better((true, false), "1", (true, false), "1"));
        assert!(better((true, true), "1", (true, false), "1"));
        assert!(!better((true, true), "1", (true, false), "2"));
    }

    fn entry(pick: Pick, dimmed: bool) -> NavEntry {
        NavEntry {
            pick,
            name: String::new(),
            count: None,
            mark: style::Mark::None,
            hint: String::new(),
            dimmed,
        }
    }

    #[test]
    fn pick_falls_back_and_jumps_to_hits() {
        let p = |s: &str| Pick::Program(s.into());
        let list = [entry(p("wiki"), false), entry(p("karte"), false)];
        assert_eq!(resolve_pick(None, &list, false), p("wiki"));
        assert_eq!(resolve_pick(Some(p("karte")), &list, false), p("karte"));
        assert_eq!(resolve_pick(Some(p("weg")), &list, false), p("wiki"));
        assert_eq!(resolve_pick(Some(Pick::All), &list, false), p("wiki"));
        // Suche: Gewähltes ohne Treffer → erstes mit Treffern.
        let search = [
            entry(Pick::All, false),
            entry(p("wiki"), true),
            entry(p("karte"), false),
        ];
        assert_eq!(resolve_pick(Some(p("wiki")), &search, true), p("karte"));
        assert_eq!(resolve_pick(Some(Pick::All), &search, true), Pick::All);
        assert_eq!(resolve_pick(Some(p("karte")), &search, true), p("karte"));
    }
}
