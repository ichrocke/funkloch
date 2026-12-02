//! „Suche über alles“: Suchfeld oben im Hauptfenster und Trefferliste
//! (Kern: `funkloch_core::sammler`, Beschreibung: `docs/suche.md`).
//!
//! - Gefragt werden die installierten Programme mit `suche = true` in
//!   `module.toml`, die gerade laufen. Die Abfragen laufen im Hintergrund
//!   (je Programm ein Thread); die Oberfläche holt bei jedem Bild ab, was da
//!   ist. Ein neuer Suchtext (nach 250 ms Pause oder mit Enter) verwirft alle
//!   älteren Antworten.
//! - Nicht laufende Programme: Zeile „… ist nicht gestartet – starten und
//!   durchsuchen“. Mit der Einstellung `suche_starten` startet die Suche sie
//!   selbst. So gestartete Programme öffnen kein Browserfenster.
//! - „Noch nicht bereit“ (503, Karte baut ihr Ortsverzeichnis auf): nach der
//!   Frist noch einmal fragen, höchstens [`NACHFRAGEN_MAX`] Mal.
//! - Tastatur: Strg/Cmd+K setzt den Fokus, Pfeiltasten wählen, Enter öffnet,
//!   Esc leert und schließt.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use eframe::egui;
use funkloch_core::i18n::Arg;
use funkloch_core::manifest::ModuleManifest;
use funkloch_core::sammler::{self, Ergebnis, Fehler, Gruppe, Sammler, Treffer, Ziel};

use super::FunklochApp;
use crate::modules::ModState;
use crate::style;

/// Pause nach dem Tippen, bevor gesucht wird (Sekunden).
const ENTPRELLEN: f64 = 0.25;
/// So viele Treffer je Programm zunächst.
const ZUERST: usize = 5;
/// So oft wird nach „noch nicht bereit“ höchstens noch einmal gefragt.
const NACHFRAGEN_MAX: u32 = 15;

/// Arten, für die es ein Kennzeichen gibt (`suche-art-<art>` in `i18n/de.ftl`).
/// Unbekannte Arten bekommen keins.
pub(super) const ARTEN: &[&str] = &[
    "artikel",
    "ort",
    "strasse",
    "eigener-ort",
    "notiz",
    "checkliste",
    "vorrat",
    "geraet",
    "funk",
    "garten",
    "aushang",
    "datei",
];

/// Zustand der Suche.
#[derive(Default)]
pub(super) struct SucheState {
    /// Text im Suchfeld.
    pub text: String,
    /// Suchtext der laufenden Anfrage (leer = keine).
    gesucht: String,
    /// Zuletzt gesehener Text und wann er sich geändert hat (Entprellen).
    zuletzt: (String, f64),
    sammler: Sammler,
    /// Antworten zur laufenden Anfrage: Modul → (Basis-Adresse, Gruppe).
    gruppen: HashMap<String, (String, Gruppe)>,
    /// Gefragt, Antwort steht aus: Modul → Basis-Adresse.
    ausstehend: HashMap<String, String>,
    /// Nach „noch nicht bereit“: Modul → (Zeitpunkt, Anzahl Versuche).
    nachfragen: HashMap<String, (f64, u32)>,
    /// Gruppen, die alle Treffer zeigen.
    mehr: HashSet<String>,
    /// Mit der Tastatur gewählte Zeile.
    auswahl: Option<usize>,
    /// Für die Suche gestartet: kein Browserfenster öffnen.
    fuer_suche: HashSet<String>,
    /// Installierte Programme mit `suche = true` (beim Laden des Zustands ermittelt).
    pub module: Vec<String>,
    /// Nur Screenshot: laufende Programme (Modul → Adresse) statt des Runners.
    #[cfg(feature = "screenshot")]
    pub kuenstlich: Option<HashMap<String, String>>,
}

/// Was in einer Gruppe steht.
enum Anzeige<'a> {
    Sucht,
    Treffer(&'a [Treffer]),
    Keine,
    NichtGestartet,
    Startet,
    NichtBereit,
    Fehler(&'a Fehler),
}

/// Eine wählbare Zeile.
#[derive(Clone, PartialEq, Eq)]
enum Wahl {
    Treffer(String),
    Mehr(String),
    Starten(String),
}

impl FunklochApp {
    /// Programme mit `suche = true` neu ermitteln (nach dem Laden des Zustands).
    pub(super) fn suche_module_ermitteln(&mut self) {
        let Some(installer) = &self.installer else {
            return;
        };
        let mut module: Vec<String> = self
            .state
            .modules
            .values()
            .filter(|m| {
                installer
                    .data()
                    .module_dir(&m.id, &m.version)
                    .and_then(|d| ModuleManifest::load(&d))
                    .is_ok_and(|man| man.suche)
            })
            .filter(|m| funkloch_core::launch::can_start(m, self.state.packs.values()))
            .map(|m| m.id.clone())
            .collect();
        module.sort_by_key(|m| (sammler::rang(m), m.clone()));
        self.suche.module = module;
    }

    /// Adresse des laufenden Programms (sonst `None`).
    fn suche_basis(&self, id: &str) -> Option<String> {
        #[cfg(feature = "screenshot")]
        if let Some(k) = &self.suche.kuenstlich {
            return k.get(id).cloned();
        }
        match self.runner.state(id) {
            Some(ModState::Running(p)) => Some(p.url().to_string()),
            _ => None,
        }
    }

    fn suche_wecker(&self) -> sammler::Wecker {
        let ctx = self.ctx.clone();
        Arc::new(move || {
            if let Some(c) = &ctx {
                c.request_repaint();
            }
        })
    }

    /// Wurde dieses Programm für die Suche gestartet? Dann kein Browserfenster.
    /// (Die Markierung gilt einmal.)
    pub(super) fn suche_gestartet(&mut self, id: &str) -> bool {
        self.suche.fuer_suche.remove(id)
    }

    /// Start eines Programms für die Suche ist fehlgeschlagen.
    pub(super) fn suche_start_fehlgeschlagen(&mut self, id: &str) {
        self.suche.fuer_suche.remove(id);
    }

    /// Startet ein Programm, ohne danach den Browser zu öffnen.
    fn suche_starten(&mut self, id: &str) {
        if self.runner.state(id).is_some() {
            return;
        }
        self.suche.fuer_suche.insert(id.to_string());
        self.start_module(id);
        if self.runner.state(id).is_none() {
            self.suche.fuer_suche.remove(id);
        }
    }

    /// Neue Anfrage mit dem aktuellen Text.
    fn suche_los(&mut self) {
        let q = self.suche.text.trim().to_string();
        self.suche.gesucht = q.clone();
        self.suche.gruppen.clear();
        self.suche.ausstehend.clear();
        self.suche.nachfragen.clear();
        self.suche.mehr.clear();
        self.suche.auswahl = None;
        if q.is_empty() {
            return;
        }
        let mut ziele = Vec::new();
        for id in self.suche.module.clone() {
            if let Some(basis) = self.suche_basis(&id) {
                self.suche.ausstehend.insert(id.clone(), basis.clone());
                ziele.push(Ziel { modul: id, basis });
            } else if self.state.settings.suche_starten {
                self.suche_starten(&id);
            }
        }
        let wecker = self.suche_wecker();
        self.suche
            .sammler
            .suchen(ziele, &q, funkloch_core::suche::LIMIT_MAX, wecker);
    }

    /// Ein (gerade gestartetes oder noch nicht bereites) Programm fragen.
    fn suche_nachfragen(&mut self, id: &str, basis: String) {
        self.suche.ausstehend.insert(id.to_string(), basis.clone());
        let wecker = self.suche_wecker();
        self.suche.sammler.nachfragen(
            Ziel {
                modul: id.to_string(),
                basis,
            },
            wecker,
        );
    }

    /// Bei jedem Bild: entprellen, Antworten abholen, nachfragen.
    pub(super) fn poll_suche(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let text = self.suche.text.trim().to_string();
        if text != self.suche.zuletzt.0 {
            self.suche.zuletzt = (text.clone(), now);
        }
        if text != self.suche.gesucht {
            let warten = self.suche.zuletzt.1 + ENTPRELLEN - now;
            if text.is_empty() || warten <= 0.0 {
                self.suche_los();
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(warten + 0.01));
            }
        }
        for g in self.suche.sammler.abholen() {
            let Some(basis) = self.suche.ausstehend.remove(&g.modul) else {
                continue;
            };
            if let Ergebnis::NichtBereit { frist } = &g.ergebnis {
                let n = self.suche.nachfragen.get(&g.modul).map_or(0, |(_, n)| *n);
                if n < NACHFRAGEN_MAX {
                    let um = now + frist.as_secs_f64();
                    self.suche.nachfragen.insert(g.modul.clone(), (um, n + 1));
                    ctx.request_repaint_after(*frist);
                }
            } else {
                self.suche.nachfragen.remove(&g.modul);
            }
            self.suche.gruppen.insert(g.modul.clone(), (basis, g));
        }
        if self.suche.gesucht.is_empty() {
            return;
        }
        #[cfg(feature = "screenshot")]
        if self.suche.kuenstlich.is_some() {
            return;
        }
        // Laufende Programme ohne (gültige) Antwort fragen: gerade gestartet,
        // neu gestartet (andere Adresse) oder nach der Frist noch einmal.
        for id in self.suche.module.clone() {
            let Some(basis) = self.suche_basis(&id) else {
                continue;
            };
            if self.suche.ausstehend.get(&id) == Some(&basis) {
                continue;
            }
            let frage = match self.suche.gruppen.get(&id) {
                None => true,
                Some((b, _)) if *b != basis => true,
                Some(_) => self
                    .suche
                    .nachfragen
                    .get(&id)
                    .is_some_and(|(um, _)| now >= *um),
            };
            if frage {
                if let Some(e) = self.suche.nachfragen.get_mut(&id) {
                    // Bis zur Antwort nicht noch einmal.
                    e.0 = f64::INFINITY;
                }
                self.suche_nachfragen(&id, basis);
            }
        }
    }

    /// Ist die Trefferliste offen (Text im Suchfeld)?
    pub(super) fn suche_offen(&self) -> bool {
        !self.suche.text.trim().is_empty()
    }

    /// Suchfeld oben im Hauptfenster (auf jeder Seite).
    pub(super) fn suche_feld(&mut self, ui: &mut egui::Ui) {
        let id = ui.make_persistent_id("suche-ueber-alles");
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::K)) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let fokus = ui.memory(|m| m.has_focus(id));
        // Pfeiltasten wählen in der Trefferliste (nicht im Textfeld).
        let (runter, hoch) = if fokus && self.suche_offen() {
            ui.input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                )
            })
        } else {
            (false, false)
        };
        let zeilen = self.suche_zeilen();
        if runter && !zeilen.is_empty() {
            self.suche.auswahl = Some(self.suche.auswahl.map_or(0, |a| (a + 1) % zeilen.len()));
        }
        if hoch && !zeilen.is_empty() {
            self.suche.auswahl = Some(
                self.suche
                    .auswahl
                    .map_or(zeilen.len() - 1, |a| (a + zeilen.len() - 1) % zeilen.len()),
            );
        }
        let taste = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Strg"
        };
        let hint = self
            .loc
            .tr_args("suche-hint", &[("taste", Arg::from(taste))]);
        let leeren = self.loc.tr("suche-leeren");
        let mut leer = false;
        let mut enter = false;
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), style::space(4.0)),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                if !self.suche.text.is_empty() && style::secondary(ui, true, &leeren).clicked() {
                    leer = true;
                }
                let resp = style::search_edit(ui, &mut self.suche.text, id, &hint);
                let (esc, ret) = ui.input(|i| {
                    (
                        i.key_pressed(egui::Key::Escape),
                        i.key_pressed(egui::Key::Enter),
                    )
                });
                if esc && (resp.has_focus() || resp.lost_focus()) {
                    leer = true;
                    resp.surrender_focus();
                }
                if ret && resp.lost_focus() {
                    enter = true;
                    // Weiter tippen können.
                    ui.memory_mut(|m| m.request_focus(id));
                }
            },
        );
        if leer {
            self.suche.text.clear();
            self.suche_los();
        }
        if enter {
            let text = self.suche.text.trim().to_string();
            if text != self.suche.gesucht {
                // Enter wartet nicht auf die Pause nach dem Tippen.
                self.suche_los();
            } else {
                let zeilen = self.suche_zeilen();
                let wahl = self.suche.auswahl.unwrap_or(0);
                if let Some(z) = zeilen.get(wahl).cloned() {
                    self.suche_ausfuehren(&z);
                }
            }
        }
        #[cfg(feature = "screenshot")]
        if self.shot.is_some()
            && self
                .shot_state
                .as_deref()
                .is_some_and(|s| s.starts_with("suche"))
        {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let fokus = ui.memory(|m| m.has_focus(id));
        if fokus && !self.suche_offen() {
            let text = if self.suche.module.is_empty() {
                self.loc.tr("suche-leer-keine")
            } else {
                let namen: Vec<String> = self
                    .suche
                    .module
                    .iter()
                    .map(|m| self.module_label(m))
                    .collect();
                self.loc.tr_args(
                    "suche-leer-hinweis",
                    &[("programme", Arg::from(namen.join(", ")))],
                )
            };
            ui.add(egui::Label::new(style::note(text)).wrap());
        }
        ui.add_space(style::space(1.0));
    }

    /// Gruppen in Anzeige-Reihenfolge: zuerst die mit Treffern (Notizen,
    /// Vorsorge, Brett, Karte, Wiki), dann Zustände (sucht, startet, bereitet vor, Fehler, nicht
    /// gestartet); Programme ohne Treffer zuletzt in einer Zeile.
    fn suche_anzeige(&self) -> Vec<(String, Anzeige<'_>)> {
        let mut out: Vec<(String, Anzeige<'_>)> = Vec::new();
        for id in &self.suche.module {
            let basis = self.suche_basis(id);
            let anzeige = match (basis, self.suche.gruppen.get(id)) {
                (Some(b), Some((gb, g))) if *gb == b => match &g.ergebnis {
                    Ergebnis::Treffer { treffer, .. } if treffer.is_empty() => Anzeige::Keine,
                    Ergebnis::Treffer { treffer, .. } => Anzeige::Treffer(treffer),
                    Ergebnis::NichtBereit { .. } => Anzeige::NichtBereit,
                    Ergebnis::KeineSuche => continue,
                    Ergebnis::Fehler(f) => Anzeige::Fehler(f),
                },
                (Some(_), _) => Anzeige::Sucht,
                (None, _) => match self.runner.state(id) {
                    Some(ModState::Starting) => Anzeige::Startet,
                    _ => Anzeige::NichtGestartet,
                },
            };
            out.push((id.clone(), anzeige));
        }
        out.sort_by_cached_key(|(id, a)| {
            let stufe = match a {
                Anzeige::Treffer(_) => 0,
                Anzeige::Sucht | Anzeige::Startet | Anzeige::NichtBereit => 1,
                Anzeige::Fehler(_) => 2,
                Anzeige::NichtGestartet => 3,
                Anzeige::Keine => 4,
            };
            (stufe, sammler::schluessel(id))
        });
        out
    }

    /// Wählbare Zeilen in Anzeige-Reihenfolge (für die Tastatur).
    fn suche_zeilen(&self) -> Vec<Wahl> {
        let mut z = Vec::new();
        for (id, a) in self.suche_anzeige() {
            match a {
                Anzeige::Treffer(t) => {
                    let n = if self.suche.mehr.contains(&id) {
                        t.len()
                    } else {
                        t.len().min(ZUERST)
                    };
                    z.extend(t[..n].iter().map(|t| Wahl::Treffer(t.adresse.clone())));
                    if t.len() > ZUERST {
                        z.push(Wahl::Mehr(id));
                    }
                }
                Anzeige::NichtGestartet => z.push(Wahl::Starten(id)),
                _ => {}
            }
        }
        z
    }

    fn suche_ausfuehren(&mut self, z: &Wahl) {
        match z {
            Wahl::Treffer(adresse) => {
                if !self.screenshot_mode() {
                    self.open_browser(adresse);
                }
            }
            Wahl::Mehr(id) => {
                if !self.suche.mehr.remove(id) {
                    self.suche.mehr.insert(id.clone());
                }
            }
            Wahl::Starten(id) => self.suche_starten(id),
        }
    }

    /// Text zu einem Fehler.
    fn suche_grund(&self, f: &Fehler) -> String {
        match f {
            Fehler::Adresse => self.loc.tr("suche-grund-adresse"),
            Fehler::Verbindung => self.loc.tr("suche-grund-verbindung"),
            Fehler::Zeitlimit => self.loc.tr("suche-grund-zeitlimit"),
            Fehler::Status(s) => self
                .loc
                .tr_args("suche-grund-status", &[("status", Arg::from(*s as u64))]),
            Fehler::ZuGross => self.loc.tr("suche-grund-zu-gross"),
            Fehler::Antwort => self.loc.tr("suche-grund-antwort"),
        }
    }

    /// Kennzeichen der Art (nur bekannte Arten).
    fn suche_art(&self, art: Option<&str>) -> Option<String> {
        let art = art.filter(|a| ARTEN.contains(a))?;
        Some(self.loc.tr(&format!("suche-art-{art}")))
    }

    /// Trefferliste (statt der Seite, solange Text im Suchfeld steht).
    pub(super) fn suche_ansicht(&mut self, ui: &mut egui::Ui) {
        let anzeige = self.suche_anzeige();
        let auswahl = self.suche.auswahl;
        let q = self.suche.text.trim().to_string();
        let mut aktion: Option<Wahl> = None;
        let mut index = 0usize;
        let mut keine: Vec<String> = Vec::new();
        let treffer_da = anzeige
            .iter()
            .any(|(_, a)| matches!(a, Anzeige::Treffer(_)));
        let offen = anzeige
            .iter()
            .any(|(_, a)| matches!(a, Anzeige::Sucht | Anzeige::Startet | Anzeige::NichtBereit));
        style::page_title(
            ui,
            &self.loc.tr_args("suche-titel", &[("query", Arg::from(&q))]),
            None,
        );
        ui.add_space(style::space(1.0));
        let warten = self.suche.gesucht != q;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if !treffer_da && !offen && !warten {
                    ui.label(self.loc.tr_args("suche-keine", &[("query", Arg::from(&q))]));
                    ui.add_space(style::space(1.0));
                }
                for (id, a) in &anzeige {
                    let name = self.module_label(id);
                    match a {
                        Anzeige::Treffer(t) => {
                            ui.horizontal(|ui| {
                                ui.label(style::subhead(&name));
                                ui.label(style::note(self.loc.tr_args(
                                    "suche-treffer-zahl",
                                    &[("count", Arg::from(t.len()))],
                                )));
                            });
                            let alle = self.suche.mehr.contains(id);
                            let n = if alle { t.len() } else { t.len().min(ZUERST) };
                            for h in &t[..n] {
                                let tag = self.suche_art(h.art.as_deref());
                                let gewaehlt = auswahl == Some(index);
                                let resp = style::hit_row(
                                    ui,
                                    &style::HitRow {
                                        title: &h.titel,
                                        snippet: &h.auszug,
                                        tag: tag.as_deref(),
                                        selected: gewaehlt,
                                    },
                                );
                                if gewaehlt {
                                    resp.scroll_to_me(None);
                                }
                                if resp.on_hover_text(&h.adresse).clicked() {
                                    aktion = Some(Wahl::Treffer(h.adresse.clone()));
                                }
                                index += 1;
                            }
                            if t.len() > ZUERST {
                                let text = if alle {
                                    self.loc.tr("suche-weniger")
                                } else {
                                    self.loc
                                        .tr_args("suche-mehr", &[("count", Arg::from(t.len()))])
                                };
                                let gewaehlt = auswahl == Some(index);
                                let resp = style::choice_button(ui, &text, gewaehlt);
                                if resp.clicked() {
                                    aktion = Some(Wahl::Mehr(id.clone()));
                                }
                                index += 1;
                            }
                            ui.add_space(style::space(2.0));
                        }
                        Anzeige::Keine => keine.push(name),
                        Anzeige::Sucht => {
                            ui.label(style::note(format!(
                                "{name}: {}",
                                self.loc.tr("suche-sucht")
                            )));
                        }
                        Anzeige::Startet => {
                            ui.label(style::note(
                                self.loc
                                    .tr_args("suche-startet", &[("name", Arg::from(&name))]),
                            ));
                        }
                        Anzeige::NichtBereit => {
                            ui.label(style::note(
                                self.loc
                                    .tr_args("suche-nicht-bereit", &[("name", Arg::from(&name))]),
                            ));
                        }
                        Anzeige::Fehler(f) => {
                            let text = self.loc.tr_args(
                                "suche-fehler",
                                &[
                                    ("name", Arg::from(&name)),
                                    ("grund", Arg::from(self.suche_grund(f))),
                                ],
                            );
                            ui.add(egui::Label::new(style::warn(ui, text)).wrap());
                        }
                        Anzeige::NichtGestartet => {
                            let gewaehlt = auswahl == Some(index);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    egui::RichText::new(self.loc.tr_args(
                                        "suche-nicht-gestartet",
                                        &[("name", Arg::from(&name))],
                                    ))
                                    .weak(),
                                );
                                let resp = style::choice_button(
                                    ui,
                                    &self.loc.tr("suche-starten"),
                                    gewaehlt,
                                );
                                if resp.clicked() {
                                    aktion = Some(Wahl::Starten(id.clone()));
                                }
                            });
                            index += 1;
                        }
                    }
                }
                if !keine.is_empty() && (treffer_da || offen) {
                    ui.add_space(style::space(1.0));
                    ui.label(style::note(self.loc.tr_args(
                        "suche-keine-in",
                        &[("programme", Arg::from(keine.join(", ")))],
                    )));
                }
                if warten && !treffer_da {
                    ui.label(style::note(self.loc.tr("suche-sucht")));
                }
            });
        if let Some(z) = aktion {
            self.suche_ausfuehren(&z);
        }
    }

    /// Abschnitt „Suche“ in den Einstellungen.
    pub(super) fn suche_einstellungen(&mut self, ui: &mut egui::Ui) {
        style::card(ui, |ui| {
            style::section_label(ui, &self.loc.tr("settings-suche-title"));
            let mut an = self.state.settings.suche_starten;
            if ui
                .checkbox(&mut an, self.loc.tr("settings-suche-starten"))
                .changed()
            {
                self.set_settings(|s| s.suche_starten = an);
            }
            ui.add(egui::Label::new(style::note(self.loc.tr("settings-suche-hint"))).wrap());
        });
    }

    /// Nur Screenshot: Trefferliste mit künstlichen Antworten vorführen.
    #[cfg(feature = "screenshot")]
    pub(super) fn shot_suche(&mut self, state: &str) {
        if !state.starts_with("suche") || self.suche.kuenstlich.is_some() {
            return;
        }
        let basis = |port: u16| format!("http://127.0.0.1:{port}/");
        let t = |titel: &str, auszug: &str, art: &str, pfad: &str| Treffer {
            titel: titel.into(),
            auszug: auszug.into(),
            art: Some(art.into()),
            adresse: format!("http://127.0.0.1:1/{pfad}"),
        };
        let gruppe = |modul: &str, ergebnis| Gruppe {
            modul: modul.into(),
            ergebnis,
        };
        let treffer = |treffer: Vec<Treffer>| Ergebnis::Treffer {
            treffer,
            verworfen: 0,
        };
        let mut laufend = HashMap::new();
        let mut gruppen: Vec<Gruppe> = Vec::new();
        let text = match state {
            "suche-leer" => "",
            "suche-keine" => "Zeltheringe",
            _ => "Wasser",
        };
        match state {
            "suche-treffer" => {
                gruppen.push(gruppe(
                    "funkloch-notizen",
                    treffer(vec![
                        t(
                            "Wasser kaufen",
                            "10 Liter Trinkwasser pro Person, Kanister im Keller prüfen",
                            "notiz",
                            "notizen/n/wasser-kaufen",
                        ),
                        t(
                            "Nachbarn",
                            "Frau Krüger hat einen Wasserfilter und kann Wasser abkochen",
                            "notiz",
                            "notizen/n/nachbarn",
                        ),
                        t(
                            "Einkaufsliste",
                            "Mineralwasser, Reis, Nudeln, Kerzen",
                            "notiz",
                            "notizen/n/einkauf",
                        ),
                    ]),
                ));
                gruppen.push(gruppe(
                    "funkloch-vorsorge",
                    treffer(vec![
                        t(
                            "Trinkwasser",
                            "20 von 28 Litern · haltbar bis 03/2028",
                            "vorrat",
                            "vorsorge/vorrat",
                        ),
                        t(
                            "Notfallrucksack",
                            "… Wasserflasche (1 l), Wasserfilter, Taschenlampe …",
                            "checkliste",
                            "vorsorge/checklisten/rucksack",
                        ),
                        t(
                            "Wasseraufbereitung",
                            "Abkochen: 1 Minute sprudelnd kochen lassen",
                            "garten",
                            "vorsorge/garten",
                        ),
                        t(
                            "Wasserkanister 10 l",
                            "2 Stück · Keller",
                            "geraet",
                            "vorsorge/geraete",
                        ),
                        t(
                            "Hochwasser",
                            "Warnung über Radio: WDR 2 auf UKW",
                            "funk",
                            "vorsorge/funk",
                        ),
                        t(
                            "Wasser im Garten",
                            "Regentonne leeren vor dem Frost",
                            "garten",
                            "vorsorge/garten",
                        ),
                        t(
                            "Haus winterfest",
                            "… Wasserleitung im Gartenhaus entleeren …",
                            "checkliste",
                            "vorsorge/checklisten/winter",
                        ),
                    ]),
                ));
                gruppen.push(gruppe("funkloch-brett", treffer(Vec::new())));
                gruppen.push(gruppe(
                    "funkloch-karte",
                    Ergebnis::NichtBereit {
                        frist: std::time::Duration::from_secs(2),
                    },
                ));
                gruppen.push(gruppe(
                    "funkloch-wiki",
                    treffer(vec![
                        t(
                            "Wasser",
                            "Wasser ist eine chemische Verbindung aus Sauerstoff und Wasserstoff …",
                            "artikel",
                            "wiki/lesen/a/Wasser",
                        ),
                        t(
                            "Trinkwasser",
                            "Trinkwasser ist Wasser für den menschlichen Gebrauch …",
                            "artikel",
                            "wiki/lesen/a/Trinkwasser",
                        ),
                    ]),
                ));
                self.suche.auswahl = Some(1);
            }
            "suche-nicht-gestartet" => {
                gruppen.push(gruppe(
                    "funkloch-notizen",
                    treffer(vec![t(
                        "Wasser kaufen",
                        "10 Liter Trinkwasser pro Person",
                        "notiz",
                        "notizen/n/wasser",
                    )]),
                ));
            }
            "suche-keine" => {
                for m in [
                    "funkloch-notizen",
                    "funkloch-vorsorge",
                    "funkloch-brett",
                    "funkloch-karte",
                ] {
                    gruppen.push(gruppe(m, treffer(Vec::new())));
                }
                gruppen.push(gruppe("funkloch-wiki", Ergebnis::Fehler(Fehler::Zeitlimit)));
            }
            _ => {}
        }
        for (i, g) in gruppen.into_iter().enumerate() {
            let b = basis(40000 + i as u16);
            laufend.insert(g.modul.clone(), b.clone());
            self.suche.gruppen.insert(g.modul.clone(), (b, g));
        }
        self.suche.module = sammler::REIHENFOLGE.iter().map(|s| s.to_string()).collect();
        self.suche.kuenstlich = Some(laufend);
        self.suche.text = text.to_string();
        self.suche.gesucht = text.to_string();
        self.suche.zuletzt = (text.to_string(), 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alle_kennzeichen_haben_text() {
        let loc = crate::i18n::load();
        for art in ARTEN {
            assert!(loc.has(&format!("suche-art-{art}")), "{art}");
        }
    }
}
