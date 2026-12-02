//! Abschnitt „Aufräumen“ in den Einstellungen (Kern:
//! `funkloch_core::aufraeumen`, Beschreibung: `docs/aufraeumen.md`).
//!
//! Der Plan wird höchstens alle fünf Sekunden neu ermittelt (er liest nur
//! Ordner). Gruppen lassen sich an- und abhaken und aufklappen; „Aufräumen“
//! fragt nach und löscht dann im Hintergrund. Solange ein Download, ein
//! Stick, eine Sicherung oder ein Wiederherstellen läuft, ist der Knopf
//! gesperrt. Laufende Programme schützt der Kern selbst.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver};
use std::time::SystemTime;

use eframe::egui::{self, RichText};
use funkloch_core::aufraeumen::{self, Art, Ausgang, Eintrag, Ergebnis, Grund, Gruppe, Plan};
use funkloch_core::i18n::Arg;
use funkloch_core::Error;

use super::{display_name, Confirm, FunklochApp, Message, Notice};
use crate::format;
use crate::style;

/// Zustand des Abschnitts.
#[derive(Default)]
pub(super) struct AufraeumenState {
    /// Zuletzt ermittelter Plan (Zeitpunkt, Plan oder Fehlertext).
    messung: Option<(f64, std::result::Result<Plan, String>)>,
    /// Vom Nutzer geänderte Häkchen (sonst gilt [`Gruppe::standard`]).
    gewaehlt: HashMap<Gruppe, bool>,
    /// Aufgeklappte Gruppen.
    offen: HashSet<Gruppe>,
    job: Option<Receiver<Ergebnis>>,
    /// Ergebnis des letzten Aufräumens (in dieser Sitzung).
    ergebnis: Option<Ergebnis>,
    /// Beim nächsten Zeichnen der Einstellungen zum Abschnitt springen.
    pub springen: bool,
}

impl AufraeumenState {
    fn an(&self, g: Gruppe) -> bool {
        self.gewaehlt.get(&g).copied().unwrap_or(g.standard())
    }
}

impl FunklochApp {
    /// Kennungen der gerade laufenden Programme.
    fn aufraeumen_laufend(&self) -> Vec<String> {
        self.state
            .modules
            .keys()
            .filter(|id| self.runner.state(id).is_some())
            .cloned()
            .collect()
    }

    /// Plan, höchstens alle fünf Sekunden neu ermittelt.
    pub(super) fn aufraeumen_plan(&mut self, now: f64) -> Option<&Plan> {
        let frisch = self
            .aufraeumen
            .messung
            .as_ref()
            .is_some_and(|(t, _)| now - t < 5.0);
        if !frisch {
            let installer = self.installer.as_ref()?;
            let laufend = self.aufraeumen_laufend();
            let plan = aufraeumen::plan(installer.data(), &laufend, SystemTime::now())
                .map_err(|e| self.loc.error(&e));
            self.aufraeumen.messung = Some((now, plan));
        }
        self.aufraeumen
            .messung
            .as_ref()
            .and_then(|(_, p)| p.as_ref().ok())
    }

    /// Was sich mit der Standardauswahl frei machen ließe.
    pub(super) fn aufraeumen_frei_machbar(&mut self, now: f64) -> u64 {
        self.aufraeumen_plan(now).map_or(0, Plan::standard_summe)
    }

    /// Läuft etwas, das in den Datenordner schreibt?
    fn aufraeumen_gesperrt(&self) -> bool {
        self.running.is_some()
            || !self.queue.is_empty()
            || self.stick.beschaeftigt()
            || self.sicherung.beschaeftigt()
            || self.aufraeumen.job.is_some()
    }

    /// Kurzer Hinweis mit Sprung zum Abschnitt (Bibliothek), ab
    /// [`aufraeumen::HINWEIS_AB`].
    pub(super) fn aufraeumen_hinweis(&mut self, ui: &mut egui::Ui) {
        let now = ui.input(|i| i.time);
        let frei = self.aufraeumen_frei_machbar(now);
        if frei < aufraeumen::HINWEIS_AB {
            return;
        }
        let mut los = false;
        style::notice(ui, style::Tone::Normal, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(self.loc.tr_args(
                    "aufraeumen-hinweis",
                    &[("size", Arg::from(format::size(&self.loc, frei)))],
                ));
                los = style::text_button(ui, &self.loc.tr("aufraeumen-hinweis-los")).clicked();
            });
        });
        if los {
            self.aufraeumen_oeffnen();
        }
    }

    /// Zu Einstellungen → Aufräumen wechseln.
    pub(super) fn aufraeumen_oeffnen(&mut self) {
        self.view = super::View::Settings;
        self.aufraeumen.springen = true;
    }

    /// Name eines Eintrags für die Liste.
    fn aufraeumen_name(&self, e: &Eintrag) -> String {
        let lang = self.loc.lang();
        let name = |art: &Art, id: &str| match art {
            Art::Programm => self
                .state
                .modules
                .get(id)
                .map(|m| display_name(&m.name, id, lang)),
            Art::Paket => self
                .state
                .packs
                .get(id)
                .map(|p| display_name(&p.name, id, lang)),
        };
        match &e.grund {
            Grund::AlteVersion {
                art, id, version, ..
            } => {
                let n = name(art, id).unwrap_or_else(|| id.clone());
                self.loc.tr_args(
                    "aufraeumen-version",
                    &[("name", Arg::from(n)), ("version", Arg::from(version))],
                )
            }
            Grund::Zwischenspeicher { modul } => self.loc.tr_args(
                "aufraeumen-cache",
                &[(
                    "name",
                    Arg::from(name(&Art::Programm, modul).unwrap_or_else(|| modul.clone())),
                )],
            ),
            _ => e.relativ.clone(),
        }
    }

    /// Grund eines Eintrags in Worten.
    fn aufraeumen_grund(&self, e: &Eintrag) -> String {
        let link = if e.link {
            format!(" {}", self.loc.tr("aufraeumen-grund-link"))
        } else {
            String::new()
        };
        let text = match &e.grund {
            Grund::AlteVersion { aktiv, .. } => self
                .loc
                .tr_args("aufraeumen-grund-alt", &[("version", Arg::from(aktiv))]),
            Grund::AngefangenerDownload => self.loc.tr("aufraeumen-grund-download"),
            Grund::StickZwischendatei => self.loc.tr("aufraeumen-grund-stick"),
            Grund::InstallRest => self.loc.tr("aufraeumen-grund-installation"),
            Grund::WiederherstellRest => self.loc.tr("aufraeumen-grund-wiederherstellen"),
            Grund::Zwischenspeicher { .. } => self.loc.tr("aufraeumen-grund-cache"),
            Grund::Unbekannt { version: None, .. } => self.loc.tr("aufraeumen-grund-unbekannt"),
            Grund::Unbekannt {
                version: Some(_), ..
            } => self.loc.tr("aufraeumen-grund-unbekannt-version"),
        };
        format!("{text}{link}")
    }

    /// Abschnitt „Aufräumen“ der Einstellungen.
    pub(super) fn aufraeumen_settings(&mut self, ui: &mut egui::Ui) {
        if self.installer.is_none() {
            return;
        }
        if std::mem::take(&mut self.aufraeumen.springen) {
            ui.scroll_to_cursor(Some(egui::Align::Min));
        }
        // Nur Screenshot: zum Abschnitt scrollen (er liegt weit unten).
        #[cfg(feature = "screenshot")]
        if self
            .shot_state
            .as_deref()
            .is_some_and(|s| s.starts_with("aufraeumen"))
        {
            ui.scroll_to_cursor(Some(egui::Align::Min));
        }
        let now = ui.input(|i| i.time);
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs(5));
        self.aufraeumen_plan(now);
        let plan = match self.aufraeumen.messung.as_ref().map(|(_, p)| p) {
            Some(Ok(p)) => Ok(p.clone()),
            Some(Err(e)) => Err(e.clone()),
            None => return,
        };
        let gesperrt = self.aufraeumen_gesperrt();
        let laeuft = self.aufraeumen.job.is_some();
        let mut los = false;
        style::card(ui, |ui| {
            style::section_label(ui, &self.loc.tr("aufraeumen-title"));
            ui.add(egui::Label::new(self.loc.tr("aufraeumen-text")).wrap());
            let plan = match plan {
                Ok(p) => p,
                Err(e) => {
                    ui.add(egui::Label::new(style::warn(ui, e)).wrap());
                    return;
                }
            };
            ui.add_space(style::space(1.0));
            if plan.ist_leer() {
                ui.label(style::h2(self.loc.tr("aufraeumen-leer")));
            }
            for g in Gruppe::ALLE {
                let posten: Vec<&Eintrag> = plan.gruppe(g).collect();
                if posten.is_empty() {
                    continue;
                }
                self.aufraeumen_gruppe(ui, g, &posten, gesperrt);
            }
            let summe: u64 = Gruppe::ALLE
                .iter()
                .filter(|g| self.aufraeumen.an(**g))
                .map(|g| plan.summe(*g))
                .sum();
            let anzahl = plan
                .eintraege
                .iter()
                .filter(|e| self.aufraeumen.an(e.gruppe))
                .count();
            if !plan.ist_leer() {
                ui.add_space(style::space(1.0));
                ui.label(style::value(self.loc.tr_args(
                    "aufraeumen-summe",
                    &[("size", Arg::from(format::size(&self.loc, summe)))],
                )));
                ui.add_space(style::space(1.0));
                ui.horizontal_wrapped(|ui| {
                    let text = self.loc.tr(if laeuft {
                        "aufraeumen-laeuft"
                    } else {
                        "aufraeumen-los"
                    });
                    los = style::primary(ui, !gesperrt && anzahl > 0, &text).clicked();
                    if laeuft {
                        ui.spinner();
                    }
                });
                if gesperrt && !laeuft {
                    ui.add(
                        egui::Label::new(style::note(self.loc.tr("aufraeumen-gesperrt"))).wrap(),
                    );
                }
            }
            if plan.sicherungen > 0 {
                ui.add(
                    egui::Label::new(style::note(self.loc.tr_args(
                        "aufraeumen-sicherungen",
                        &[("size", Arg::from(format::size(&self.loc, plan.sicherungen)))],
                    )))
                    .wrap(),
                );
            }
            if let Some(erg) = &self.aufraeumen.ergebnis {
                ui.add_space(style::space(1.0));
                self.aufraeumen_ergebnis(ui, erg);
            }
            if los {
                self.confirm = Some(Confirm::Aufraeumen {
                    bytes: summe,
                    anzahl,
                });
            }
        });
    }

    /// Eine Gruppe: Häkchen, Name, Erklärung, Größe; aufklappbar.
    fn aufraeumen_gruppe(
        &mut self,
        ui: &mut egui::Ui,
        g: Gruppe,
        posten: &[&Eintrag],
        gesperrt: bool,
    ) {
        let name = self.loc.tr(&format!("aufraeumen-gruppe-{}", g.name()));
        let sub = self.loc.tr(&format!("aufraeumen-gruppe-{}-text", g.name()));
        let summe: u64 = posten.iter().map(|e| e.bytes).sum();
        let size = format::size(&self.loc, summe);
        let mut an = self.aufraeumen.an(g);
        let key = format!("aufraeumen-{}", g.name());
        if style::check_row(
            ui,
            &style::CheckRow {
                key: &key,
                name: &name,
                program: false,
                sub: Some((&sub, false)),
                size: &size,
                enabled: !gesperrt,
            },
            &mut an,
        ) {
            self.aufraeumen.gewaehlt.insert(g, an);
        }
        let offen = self.aufraeumen.offen.contains(&g);
        let zeigen = self.loc.tr_args(
            "aufraeumen-posten",
            &[("count", Arg::from(posten.len() as u64))],
        );
        if style::disclosure(ui, offen, &zeigen).clicked() {
            if offen {
                self.aufraeumen.offen.remove(&g);
            } else {
                self.aufraeumen.offen.insert(g);
            }
        }
        if offen {
            style::nested(ui, |ui| {
                ui.spacing_mut().item_spacing.y = style::space(0.25);
                for e in posten {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(self.aufraeumen_name(e)));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(style::value(format::size(&self.loc, e.bytes)));
                        });
                    });
                    ui.add(egui::Label::new(style::note(self.aufraeumen_grund(e))).wrap());
                    ui.add_space(style::space(0.5));
                }
            });
        }
    }

    fn aufraeumen_ergebnis(&self, ui: &mut egui::Ui, erg: &Ergebnis) {
        ui.label(RichText::new(self.loc.tr_args(
            "aufraeumen-fertig",
            &[("size", Arg::from(format::size(&self.loc, erg.frei())))],
        )));
        let uebersprungen = erg.uebersprungen();
        if uebersprungen > 0 {
            ui.add(
                egui::Label::new(style::note(self.loc.tr_args(
                    "aufraeumen-uebersprungen",
                    &[("count", Arg::from(uebersprungen as u64))],
                )))
                .wrap(),
            );
        }
        for p in erg.fehler() {
            let Ausgang::Fehler(detail) = &p.ausgang else {
                continue;
            };
            ui.add(
                egui::Label::new(style::warn(
                    ui,
                    self.loc.tr_args(
                        "aufraeumen-fehler",
                        &[("name", Arg::from(self.aufraeumen_name(&p.eintrag)))],
                    ),
                ))
                .wrap(),
            )
            .on_hover_text(detail);
        }
    }

    /// Inhalt der Rückfrage.
    pub(super) fn aufraeumen_confirm_body(&self, ui: &mut egui::Ui, bytes: u64, anzahl: usize) {
        ui.label(style::dialog_title(self.loc.tr("aufraeumen-confirm-title")));
        ui.add_space(style::space(1.0));
        ui.add(
            egui::Label::new(self.loc.tr_args(
                "aufraeumen-confirm-text",
                &[
                    ("count", Arg::from(anzahl as u64)),
                    ("size", Arg::from(format::size(&self.loc, bytes))),
                ],
            ))
            .wrap(),
        );
    }

    /// Nach der Rückfrage: die gewählten Gruppen im Hintergrund löschen.
    pub(super) fn aufraeumen_starten(&mut self) {
        if self.aufraeumen_gesperrt() {
            return;
        }
        let Some(installer) = &self.installer else {
            return;
        };
        let Some((_, Ok(plan))) = &self.aufraeumen.messung else {
            return;
        };
        let auswahl: Vec<Eintrag> = plan
            .eintraege
            .iter()
            .filter(|e| self.aufraeumen.an(e.gruppe))
            .cloned()
            .collect();
        let data = installer.data().clone();
        let laufend = self.aufraeumen_laufend();
        let (tx, rx) = channel();
        let ctx = self.ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("aufraeumen".into())
            .spawn(move || {
                let _ = tx.send(aufraeumen::ausfuehren(
                    &data,
                    &auswahl,
                    &laufend,
                    SystemTime::now(),
                ));
                if let Some(c) = ctx {
                    c.request_repaint();
                }
            });
        match spawned {
            Ok(_) => {
                self.aufraeumen.job = Some(rx);
                self.aufraeumen.ergebnis = None;
            }
            Err(e) => {
                let err = Error::io(installer.data().root(), e);
                self.notices
                    .push(Notice::Error(Message::from_error(&self.loc, &err)));
            }
        }
    }

    /// Ergebnis aus dem Hintergrund abholen.
    pub(super) fn poll_aufraeumen(&mut self) {
        let Some(rx) = &self.aufraeumen.job else {
            return;
        };
        let Ok(erg) = rx.try_recv() else {
            return;
        };
        self.aufraeumen.job = None;
        self.aufraeumen.messung = None;
        self.notices.push(Notice::Success(self.loc.tr_args(
            "aufraeumen-fertig",
            &[("size", Arg::from(format::size(&self.loc, erg.frei())))],
        )));
        self.aufraeumen.ergebnis = Some(erg);
        // Belegt-Anzeige der Bibliothek und Bereitschaft neu messen.
        self.reload_state();
        self.bereit.vergessen();
    }

    /// Nur Screenshot: ein Ergebnis vorführen.
    #[cfg(feature = "screenshot")]
    pub(super) fn shot_aufraeumen(&mut self, state: &str) {
        match state {
            "aufraeumen-offen" => {
                self.aufraeumen.offen.extend(Gruppe::ALLE);
            }
            "aufraeumen-fertig" if self.aufraeumen.ergebnis.is_none() => {
                let eintrag = |relativ: &str, bytes| Eintrag {
                    gruppe: Gruppe::AlteVersionen,
                    grund: Grund::InstallRest,
                    pfad: relativ.into(),
                    relativ: relativ.into(),
                    bytes,
                    geaendert: None,
                    link: false,
                };
                self.aufraeumen.ergebnis = Some(Ergebnis {
                    posten: vec![
                        aufraeumen::Posten {
                            eintrag: eintrag("packs/wikipedia-de/2026-10", 4 << 30),
                            ausgang: Ausgang::Geloescht,
                            frei: 4 << 30,
                        },
                        aufraeumen::Posten {
                            eintrag: eintrag("modules/funkloch-ki/0.1.5", 40 << 20),
                            ausgang: Ausgang::Fehler("Zugriff verweigert (os error 32)".into()),
                            frei: 0,
                        },
                    ],
                });
            }
            "aufraeumen-fragen" if self.confirm.is_none() => {
                let now = 0.0;
                let bytes = self.aufraeumen_frei_machbar(now);
                let anzahl = self.aufraeumen_plan(now).map_or(0, |p| {
                    p.eintraege.iter().filter(|e| e.gruppe.standard()).count()
                });
                self.confirm = Some(Confirm::Aufraeumen { bytes, anzahl });
            }
            _ => {}
        }
    }
}
