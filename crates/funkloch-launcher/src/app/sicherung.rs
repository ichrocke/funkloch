//! „Eigene Daten sichern“ und „Wiederherstellen“ in den Einstellungen (Kern:
//! `funkloch_core::sicherung`, Beschreibung: `docs/sicherung.md`).
//!
//! Sichern: Ordner wählen (oder, wenn Funkloch vom Stick läuft, direkt auf den
//! Stick) → ZIP schreiben im Hintergrund → Meldung mit Pfad.
//! Wiederherstellen: ZIP wählen (oder ins Fenster ziehen) → im Hintergrund
//! vollständig prüfen → Rückfrage mit Zusammenfassung → wiederherstellen.
//! Solange ein Programm läuft, das eigene Daten schreibt, wird nicht
//! wiederhergestellt (der Knopf in der Rückfrage ist gesperrt, und vor dem
//! Start wird noch einmal geprüft).

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};

use eframe::egui;
use funkloch_core::i18n::Arg;
use funkloch_core::sicherung::{self, Bericht, Wiederhergestellt, Zeit, Zusammenfassung};
use funkloch_core::state::now_unix;
use funkloch_core::{Error, Result};

use super::{Confirm, FunklochApp, Message, Notice};
use crate::format;
use crate::style;
use crate::worker::VERSION;

/// Wofür der offene Auswahldialog ist.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Picking {
    /// Zielordner der Sicherung.
    Ziel,
    /// Sicherung zum Wiederherstellen.
    Datei,
}

/// Was gerade im Hintergrund läuft.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Arbeit {
    Sichern,
    Pruefen,
    Wiederherstellen,
}

enum Fertig {
    Gesichert(Result<Bericht>),
    Geprueft(PathBuf, Result<Zusammenfassung>),
    Wiederhergestellt(Result<Wiederhergestellt>),
}

/// Zustand des Abschnitts „Eigene Daten“.
#[derive(Default)]
pub(super) struct SicherungState {
    /// Der offene Auswahldialog gilt der Sicherung.
    pub picking: Option<Picking>,
    job: Option<(Arbeit, Receiver<Fertig>)>,
    /// Zuletzt geschriebene Sicherung (in dieser Sitzung).
    letzte: Option<PathBuf>,
}

impl SicherungState {
    /// Läuft gerade Sichern, Prüfen oder Wiederherstellen?
    pub(super) fn beschaeftigt(&self) -> bool {
        self.job.is_some()
    }
}

impl FunklochApp {
    /// Abschnitt „Eigene Daten“ der Einstellungen.
    pub(super) fn backup_settings(&mut self, ui: &mut egui::Ui) {
        if self.installer.is_none() {
            return;
        }
        let busy = self.sicherung.job.is_some() || self.picker.is_some();
        let picking = self.picker.is_some() && self.sicherung.picking.is_some();
        let stick = self.stick.found.clone();
        let (mut save, mut save_stick, mut restore) = (false, false, false);
        style::card(ui, |ui| {
            style::section_label(ui, &self.loc.tr("backup-title"));
            ui.add(egui::Label::new(self.loc.tr("backup-text")).wrap());
            ui.add(egui::Label::new(style::note(self.loc.tr("backup-plain"))).wrap());
            ui.add_space(style::space(1.0));
            ui.horizontal_wrapped(|ui| {
                let save_text = if picking && self.sicherung.picking == Some(Picking::Ziel) {
                    self.loc.tr("backup-pick-busy")
                } else {
                    self.loc.tr("backup-save")
                };
                save = style::primary(ui, !busy, &save_text).clicked();
                if stick.is_some() {
                    save_stick =
                        style::secondary(ui, !busy, &self.loc.tr("backup-save-stick")).clicked();
                }
                let restore_text = if picking && self.sicherung.picking == Some(Picking::Datei) {
                    self.loc.tr("backup-pick-busy")
                } else {
                    self.loc.tr("backup-restore")
                };
                restore = style::secondary(ui, !busy, &restore_text).clicked();
            });
            if let Some((arbeit, _)) = &self.sicherung.job {
                let key = match arbeit {
                    Arbeit::Sichern => "backup-running-save",
                    Arbeit::Pruefen => "backup-running-check",
                    Arbeit::Wiederherstellen => "backup-running-restore",
                };
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(style::note(self.loc.tr(key)));
                });
            } else if let Some(p) = &self.sicherung.letzte {
                ui.add(
                    egui::Label::new(style::note(self.loc.tr_args(
                        "backup-last",
                        &[("path", Arg::from(p.display().to_string()))],
                    )))
                    .wrap(),
                );
            }
        });
        // Nur Screenshot: zum Abschnitt scrollen (er liegt weit unten).
        #[cfg(feature = "screenshot")]
        if self
            .shot_state
            .as_deref()
            .is_some_and(|s| s.starts_with("sicherung-"))
        {
            ui.scroll_to_cursor(Some(egui::Align::Center));
        }
        if save {
            self.sicherung.picking = Some(Picking::Ziel);
            self.picker = Some(crate::picker::Picker::open(
                &self.loc.tr("backup-pick-folder-title"),
                ui.ctx().clone(),
            ));
        }
        if let (true, Some(dir)) = (save_stick, stick) {
            self.backup_save(dir);
        }
        if restore {
            self.sicherung.picking = Some(Picking::Datei);
            self.picker = Some(crate::picker::Picker::open_file(
                &self.loc.tr("backup-pick-file-title"),
                &self.loc.tr("backup-pick-file-filter"),
                &["zip"],
                ui.ctx().clone(),
            ));
        }
    }

    /// Ergebnis des Auswahldialogs, wenn er der Sicherung galt.
    pub(super) fn backup_picked(&mut self, picking: Picking, result: crate::picker::Picked) {
        use crate::picker::Picked;
        match (picking, result) {
            (Picking::Ziel, Picked::Folder(dir)) => self.backup_save(dir),
            (Picking::Datei, Picked::File(file)) => self.backup_check(file),
            (Picking::Ziel, Picked::Unavailable) => {
                // Ohne Auswahlfenster in den Datenordner sichern.
                if let Some(i) = &self.installer {
                    let dir = i.data().root().join(sicherung::SICHERUNGEN_ORDNER);
                    let _ = std::fs::create_dir_all(&dir);
                    self.notices
                        .push(Notice::Info(self.loc.tr("backup-saved-here")));
                    self.backup_save(dir);
                }
            }
            (Picking::Datei, Picked::Unavailable) => self
                .notices
                .push(Notice::Info(self.loc.tr("backup-pick-unavailable"))),
            _ => {}
        }
    }

    /// Im Hintergrund nach `dir` sichern.
    fn backup_save(&mut self, dir: PathBuf) {
        let Some(installer) = &self.installer else {
            return;
        };
        let data = installer.data().clone();
        let settings = self.state.settings.clone();
        self.backup_spawn(Arbeit::Sichern, move || {
            Fertig::Gesichert(sicherung::sichern(
                &data,
                &settings,
                VERSION,
                &dir,
                now_unix(),
            ))
        });
    }

    /// Eine Sicherung im Hintergrund prüfen; danach kommt die Rückfrage.
    pub(super) fn backup_check(&mut self, file: PathBuf) {
        if self.sicherung.job.is_some() {
            return;
        }
        self.backup_spawn(Arbeit::Pruefen, move || {
            let r = sicherung::pruefen(&file);
            Fertig::Geprueft(file, r)
        });
    }

    /// Nach der Rückfrage: wiederherstellen (wenn nichts Schreibendes läuft).
    pub(super) fn backup_restore(&mut self, file: PathBuf, ids: &[String]) {
        let running = self.backup_blockers(ids);
        if !running.is_empty() {
            self.notices
                .push(Notice::Error(Message::plain(self.loc.tr_args(
                    "backup-busy-running",
                    &[("names", Arg::from(running.join(", ")))],
                ))));
            return;
        }
        let Some(installer) = &self.installer else {
            return;
        };
        let data = installer.data().clone();
        self.backup_spawn(Arbeit::Wiederherstellen, move || {
            Fertig::Wiederhergestellt(sicherung::wiederherstellen(
                &data,
                &file,
                VERSION,
                now_unix(),
            ))
        });
    }

    fn backup_spawn(&mut self, arbeit: Arbeit, f: impl FnOnce() -> Fertig + Send + 'static) {
        let (tx, rx) = channel();
        let ctx = self.ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("sicherung".into())
            .spawn(move || {
                let _ = tx.send(f());
                if let Some(c) = ctx {
                    c.request_repaint();
                }
            });
        match spawned {
            Ok(_) => self.sicherung.job = Some((arbeit, rx)),
            Err(e) => {
                let err = Error::io(std::path::Path::new("."), e);
                self.notices
                    .push(Notice::Error(Message::from_error(&self.loc, &err)));
            }
        }
    }

    /// Laufende Programme, die eigene Daten schreiben (Datenordner oder in der
    /// Sicherung enthalten) – als Anzeigenamen.
    pub(super) fn backup_blockers(&self, ids: &[String]) -> Vec<String> {
        self.state
            .modules
            .values()
            .filter(|m| m.data_dir || ids.contains(&m.id))
            .filter(|m| self.runner.state(&m.id).is_some())
            .map(|m| self.module_label(&m.id))
            .collect()
    }

    /// Ergebnisse aus dem Hintergrund abholen.
    pub(super) fn poll_backup(&mut self) {
        let Some((_, rx)) = &self.sicherung.job else {
            return;
        };
        let Ok(fertig) = rx.try_recv() else {
            return;
        };
        self.sicherung.job = None;
        match fertig {
            Fertig::Gesichert(Ok(b)) => {
                self.notices.push(Notice::Success(self.loc.tr_args(
                    "backup-done",
                    &[
                        ("count", Arg::from(b.dateien())),
                        ("path", Arg::from(b.pfad.display().to_string())),
                    ],
                )));
                if !b.uebersprungen.is_empty() {
                    self.notices.push(Notice::Info(self.loc.tr_args(
                        "backup-skipped",
                        &[("names", Arg::from(b.uebersprungen.join(", ")))],
                    )));
                }
                self.sicherung.letzte = Some(b.pfad);
            }
            Fertig::Gesichert(Err(e)) => self.backup_error("backup-failed", &e),
            Fertig::Geprueft(pfad, Ok(inhalt)) => {
                self.confirm = Some(Confirm::Restore {
                    pfad,
                    inhalt: Box::new(inhalt),
                });
            }
            Fertig::Geprueft(_, Err(e)) => self.backup_error("backup-check-failed", &e),
            Fertig::Wiederhergestellt(Ok(w)) => {
                if let Some(e) = w.einstellungen {
                    self.set_settings(|s| e.anwenden(s));
                    if let Some(ctx) = &self.ctx {
                        style::apply_choice(ctx, self.state.settings.theme);
                    }
                }
                let text = match &w.vorher {
                    Some(p) => self.loc.tr_args(
                        "backup-restored",
                        &[("path", Arg::from(p.display().to_string()))],
                    ),
                    None => self.loc.tr("backup-restored-empty"),
                };
                self.notices.push(Notice::Success(text));
            }
            Fertig::Wiederhergestellt(Err(e)) => self.backup_error("backup-restore-failed", &e),
        }
    }

    fn backup_error(&mut self, key: &str, e: &Error) {
        let reason = self.loc.error(e);
        self.notices.push(Notice::Error(Message {
            text: self.loc.tr_args(key, &[("reason", Arg::from(reason))]),
            detail: Some(e.to_string()),
            offline: false,
        }));
    }

    /// Inhalt der Rückfrage vor dem Wiederherstellen; liefert, ob der
    /// Ja-Knopf frei ist.
    pub(super) fn backup_confirm_body(&self, ui: &mut egui::Ui, inhalt: &Zusammenfassung) -> bool {
        ui.label(style::dialog_title(self.loc.tr("backup-confirm-title")));
        ui.add_space(style::space(1.0));
        let kopf = &inhalt.kopf;
        let date = Arg::from(Zeit::ortszeit(kopf.erstellt).deutsch());
        let from = if kopf.launcher.is_empty() {
            self.loc
                .tr_args("backup-confirm-from-unknown", &[("date", date)])
        } else {
            self.loc.tr_args(
                "backup-confirm-from",
                &[("date", date), ("version", Arg::from(&kopf.launcher))],
            )
        };
        ui.label(style::value(from));
        ui.add_space(style::space(1.0));
        if inhalt.module.is_empty() {
            ui.add(egui::Label::new(style::note(self.loc.tr("backup-confirm-empty"))).wrap());
        }
        for m in &inhalt.module {
            ui.label(self.loc.tr_args(
                "backup-confirm-module",
                &[
                    ("name", Arg::from(self.module_label(&m.id))),
                    ("count", Arg::from(m.dateien)),
                ],
            ));
        }
        if !inhalt.module.is_empty() {
            ui.label(style::note(self.loc.tr_args(
                "backup-confirm-total",
                &[
                    ("count", Arg::from(inhalt.dateien())),
                    ("size", Arg::from(format::size(&self.loc, inhalt.bytes()))),
                ],
            )));
        }
        ui.add_space(style::space(1.0));
        ui.add(egui::Label::new(self.loc.tr("backup-confirm-replace")).wrap());
        if kopf.einstellungen.is_some() {
            ui.add(egui::Label::new(self.loc.tr("backup-confirm-settings")).wrap());
        }
        ui.add(egui::Label::new(style::note(self.loc.tr("backup-confirm-copy"))).wrap());
        let ids: Vec<String> = inhalt.module.iter().map(|m| m.id.clone()).collect();
        let running = self.backup_blockers(&ids);
        if !running.is_empty() {
            ui.add_space(style::space(1.0));
            ui.add(
                egui::Label::new(style::warn(
                    ui,
                    self.loc.tr_args(
                        "backup-confirm-running",
                        &[("names", Arg::from(running.join(", ")))],
                    ),
                ))
                .wrap(),
            );
        }
        running.is_empty()
    }

    /// Nur Screenshot: Rückfrage bzw. letzte Sicherung vorführen.
    #[cfg(feature = "screenshot")]
    pub(super) fn shot_backup(&mut self, state: &str) {
        use funkloch_core::sicherung::{Einstellungen, Kopf, ModulInhalt, FORMAT};
        match state {
            "sicherung-wiederherstellen" if self.confirm.is_none() => {
                let modul = |id: &str, dateien, bytes| ModulInhalt {
                    id: id.to_string(),
                    dateien,
                    bytes,
                };
                self.confirm = Some(Confirm::Restore {
                    pfad: PathBuf::from("funkloch-sicherung-2026-11-28-1930.zip"),
                    inhalt: Box::new(Zusammenfassung {
                        kopf: Kopf {
                            format: FORMAT,
                            erstellt: 1_795_890_600,
                            erstellt_ortszeit: String::new(),
                            launcher: VERSION.to_string(),
                            module: Vec::new(),
                            einstellungen: Some(Einstellungen::default()),
                        },
                        module: vec![
                            modul("funkloch-brett", 4, 12_400),
                            modul("funkloch-karte", 1, 3_100),
                            modul("funkloch-notizen", 23, 61_800),
                            modul("funkloch-vorsorge", 3, 9_700),
                        ],
                    }),
                });
            }
            "sicherung-gesichert" if self.sicherung.letzte.is_none() => {
                self.sicherung.letzte = Some(PathBuf::from(
                    "/Volumes/FUNKLOCH/funkloch-sicherung-2026-12-02-1930.zip",
                ));
            }
            _ => {}
        }
    }
}
