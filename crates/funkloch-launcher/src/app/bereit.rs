//! Bereich „Bereitschaft“: Käme man mit dem Installierten offline zurecht?
//!
//! Die Befunde rechnet `funkloch_core::bereitschaft::pruefen` aus; hier
//! entstehen nur die Texte (`bereit-…` in `i18n/de.ftl`) und die Ansicht.
//! Es wird nichts aus dem Netz geladen. Messwerte mit Dateizugriff (freier
//! Platz, Reste, fehlende Dateien, Alter des Katalogs) werden höchstens alle
//! fünf Sekunden neu ermittelt.

use eframe::egui::{self, RichText, Sense, Stroke};
use funkloch_core::bereitschaft::{
    self, Befund, Eingaben, KatalogSicht, Punkt, Wert, Zeile, Ziel, Zustand,
};
use funkloch_core::i18n::Arg;
use funkloch_core::paths::available_space;
use funkloch_core::state::now_unix;

use super::browse::Pick;
use super::{FunklochApp, View};
use crate::format;
use crate::style;

/// Messwerte mit Dateizugriff, zuletzt ermittelt.
#[derive(Default)]
pub(super) struct BereitState {
    messung: Option<(f64, Messung)>,
}

#[derive(Clone, Default)]
struct Messung {
    frei: Option<u64>,
    frei_machbar: u64,
    reste: u64,
    unvollstaendig: Vec<String>,
    katalog_geladen: Option<u64>,
}

/// Abschnitte der Seite mit ihren Punkten.
const GRUPPEN: [(&str, &[Punkt]); 3] = [
    (
        "bereit-gruppe-grund",
        &[Punkt::Nachschlagen, Punkt::Karten, Punkt::Notfall],
    ),
    (
        "bereit-gruppe-zusatz",
        &[
            Punkt::Ki,
            Punkt::Notizen,
            Punkt::Brett,
            Punkt::Vorsorge,
            Punkt::Uebersetzer,
            Punkt::Sprache,
            Punkt::Weitergeben,
        ],
    ),
    (
        "bereit-gruppe-geraet",
        &[Punkt::Speicher, Punkt::Aktualitaet, Punkt::OhneInternet],
    ),
];

impl BereitState {
    /// Beim nächsten Zeichnen neu messen (z. B. nach dem Aufräumen).
    pub(super) fn vergessen(&mut self) {
        self.messung = None;
    }
}

impl FunklochApp {
    fn bereit_messen(&mut self, now: f64) -> Messung {
        if let Some((t, m)) = &self.bereit.messung {
            if now - t < 5.0 {
                return m.clone();
            }
        }
        let frei_machbar = self.aufraeumen_frei_machbar(now);
        let m = match &self.installer {
            Some(i) => Messung {
                frei: available_space(i.data().root()),
                frei_machbar,
                reste: i.download_part_size() + i.split_temp_size(),
                unvollstaendig: bereitschaft::unvollstaendig(i.data(), &self.state),
                katalog_geladen: bereitschaft::katalog_geladen_um(i.data()),
            },
            None => Messung::default(),
        };
        self.bereit.messung = Some((now, m.clone()));
        m
    }

    fn bereit_befunde(&mut self, now: f64) -> Vec<Befund> {
        let m = self.bereit_messen(now);
        let merged = self.merged();
        let katalog =
            (!merged.modules.is_empty() || !merged.packs.is_empty()).then(|| KatalogSicht {
                modules: merged.modules.iter().map(|(e, _)| *e).collect(),
                packs: merged.packs.iter().map(|(e, _)| *e).collect(),
            });
        let paket_groessen = self
            .state
            .packs
            .keys()
            .filter_map(|id| Some((id.clone(), *self.sizes.get(&format!("p:{id}"))?)))
            .collect();
        bereitschaft::pruefen(&Eingaben {
            state: &self.state,
            katalog,
            lang: self.loc.lang(),
            jetzt: now_unix(),
            frei: m.frei,
            reste: m.reste,
            frei_machbar: m.frei_machbar,
            paket_groessen,
            katalog_geladen: m.katalog_geladen,
            launcher_update: self.update.as_ref().map(|u| u.version.clone()),
            unvollstaendig: m.unvollstaendig,
        })
    }

    /// „a, b und c“.
    fn bereit_liste(&self, teile: &[String]) -> String {
        match teile {
            [] => String::new(),
            [eins] => eins.clone(),
            [vorne @ .., letztes] => self.loc.tr_args(
                "bereit-und",
                &[
                    ("vorne", Arg::from(vorne.join(", "))),
                    ("letztes", Arg::from(letztes)),
                ],
            ),
        }
    }

    /// Ein Satz (oder zwei) über alles: was offline geht, was fehlt.
    fn bereit_gesamt(&self, befunde: &[Befund]) -> String {
        let kann: Vec<String> = befunde
            .iter()
            .filter(|b| b.bereit)
            .map(|b| self.loc.tr(&format!("bereit-kann-{}", b.punkt.name())))
            .collect();
        let fehlt: Vec<String> = befunde
            .iter()
            .filter(|b| b.zustand == Zustand::Fehlt && !b.wahlweise)
            .map(|b| self.loc.tr(&format!("bereit-fehlt-{}", b.punkt.name())))
            .collect();
        let erster = if kann.is_empty() {
            self.loc.tr("bereit-gesamt-nichts")
        } else {
            self.loc.tr_args(
                "bereit-gesamt-kann",
                &[("liste", Arg::from(self.bereit_liste(&kann)))],
            )
        };
        let zweiter = if !fehlt.is_empty() {
            self.loc.tr_args(
                "bereit-gesamt-fehlt",
                &[("liste", Arg::from(self.bereit_liste(&fehlt)))],
            )
        } else if befunde.iter().any(|b| b.zustand == Zustand::Hinweis) {
            self.loc.tr("bereit-gesamt-hinweise")
        } else {
            self.loc.tr("bereit-gesamt-gut")
        };
        format!("{erster} {zweiter}")
    }

    fn bereit_zeile(&self, z: &Zeile) -> String {
        let args: Vec<(&str, Arg)> = z
            .werte
            .iter()
            .map(|(name, w)| {
                let a = match w {
                    Wert::Text(t) => Arg::from(t),
                    Wert::Zahl(n) => Arg::from(*n),
                    Wert::Groesse(b) => Arg::from(format::size(&self.loc, *b)),
                };
                (*name, a)
            })
            .collect();
        self.loc.tr_args(&format!("bereit-{}", z.schluessel), &args)
    }

    pub(super) fn bereit_view(&mut self, ui: &mut egui::Ui) {
        let now = ui.input(|i| i.time);
        // Neu messen, wenn die fünf Sekunden um sind – auch ohne Mausbewegung.
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs(5));
        let befunde = self.bereit_befunde(now);
        style::page_title(
            ui,
            &self.loc.tr("bereit-title"),
            Some(&self.loc.tr("bereit-subtitle")),
        );
        ui.add_space(style::space(2.0));
        style::card(ui, |ui| {
            style::section_label(ui, &self.loc.tr("bereit-gesamt-title"));
            ui.add(
                egui::Label::new(
                    RichText::new(self.bereit_gesamt(&befunde))
                        .size(funkloch_core::theme::builtin().font.size_h2 as f32),
                )
                .wrap(),
            );
        });
        let mut ziel: Option<Ziel> = None;
        for (titel, punkte) in GRUPPEN {
            style::card(ui, |ui| {
                style::section_label(ui, &self.loc.tr(titel));
                let mut erste = true;
                for b in befunde.iter().filter(|b| punkte.contains(&b.punkt)) {
                    if !erste {
                        ui.add_space(style::space(1.0));
                        ui.separator();
                        ui.add_space(style::space(1.0));
                    }
                    erste = false;
                    if let Some(z) = self.bereit_punkt(ui, b) {
                        ziel = Some(z);
                    }
                }
            });
        }
        if let Some(z) = ziel {
            match z {
                Ziel::Katalog(id) => {
                    self.view = View::Catalog;
                    self.browse.catalog = Some(Pick::Program(id));
                }
                Ziel::Bibliothek => self.view = View::Library,
                Ziel::Einstellungen => self.view = View::Settings,
                Ziel::Aufraeumen => self.aufraeumen_oeffnen(),
            }
        }
    }

    /// Ein Punkt: Zustandszeichen, Name, Zustand als Wort, Sätze, rechts ein
    /// Knopf (falls es etwas zu tun gibt). Liefert das Ziel, wenn geklickt.
    fn bereit_punkt(&self, ui: &mut egui::Ui, b: &Befund) -> Option<Ziel> {
        // Knopf nur, wenn es etwas zu tun gibt.
        let knopf = b.ziel.clone().filter(|_| b.zustand != Zustand::Ok);
        let schmal = ui.available_width() < style::space(70.0);
        let right_w = if knopf.is_some() && !schmal {
            style::action_col_wide()
        } else {
            0.0
        };
        let mut unten = false;
        let mut rechts = false;
        let knopf_text = knopf.as_ref().map(|z| {
            self.loc.tr(match z {
                Ziel::Katalog(_) => "bereit-ziel-katalog",
                Ziel::Bibliothek => "bereit-ziel-bibliothek",
                Ziel::Einstellungen => "bereit-ziel-einstellungen",
                Ziel::Aufraeumen => "bereit-ziel-aufraeumen",
            })
        });
        style::row(
            ui,
            right_w,
            |ui| {
                ui.horizontal_top(|ui| {
                    zeichen(ui, b.zustand);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = style::space(0.5);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(
                                    self.loc.tr(&format!("bereit-punkt-{}", b.punkt.name())),
                                )
                                .strong(),
                            );
                            ui.label(zustand_text(ui, b.zustand, &self.zustand_wort(b.zustand)));
                        });
                        for (i, z) in b.zeilen.iter().enumerate() {
                            let text = self.bereit_zeile(z);
                            let rt = if i == 0 {
                                RichText::new(text)
                            } else {
                                style::note(text)
                            };
                            ui.add(egui::Label::new(rt).wrap());
                        }
                        // Schmal: Knopf unter dem Text statt rechts daneben.
                        if schmal {
                            if let Some(t) = &knopf_text {
                                ui.add_space(style::space(0.5));
                                unten = style::secondary(ui, true, t).clicked();
                            }
                        }
                    });
                });
            },
            |ui| {
                if !schmal {
                    if let Some(t) = &knopf_text {
                        rechts = style::compact(
                            ui,
                            style::Emph::Outline,
                            true,
                            t,
                            style::action_col_wide(),
                        )
                        .clicked();
                    }
                }
            },
        );
        if unten || rechts {
            knopf
        } else {
            None
        }
    }

    fn zustand_wort(&self, z: Zustand) -> String {
        self.loc.tr(match z {
            Zustand::Ok => "bereit-zustand-ok",
            Zustand::Hinweis => "bereit-zustand-hinweis",
            Zustand::Fehlt => "bereit-zustand-fehlt",
            Zustand::Zusaetzlich => "bereit-zustand-zusaetzlich",
        })
    }
}

/// Farbe eines Zustands (zusätzlich zu Form und Wort).
fn farbe(ui: &egui::Ui, z: Zustand) -> egui::Color32 {
    let p = style::pal(ui);
    style::col(match z {
        Zustand::Ok => p.accent,
        Zustand::Hinweis => p.text,
        Zustand::Fehlt => p.warn,
        Zustand::Zusaetzlich => p.muted,
    })
}

/// Zustand als Wort in Festbreite und Großbuchstaben.
fn zustand_text(ui: &egui::Ui, z: Zustand, wort: &str) -> RichText {
    RichText::new(wort.to_uppercase())
        .monospace()
        .small()
        .color(farbe(ui, z))
}

/// Zustandszeichen – die Form allein sagt den Zustand: Haken im Kreis (in
/// Ordnung), Ausrufezeichen im Dreieck (Hinweis), Kreuz im Quadrat (fehlt),
/// Plus im gestrichelten Kreis (zusätzlich).
fn zeichen(ui: &mut egui::Ui, z: Zustand) {
    let size = style::space(2.75);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), Sense::hover());
    let c = farbe(ui, z);
    let stroke = Stroke::new(1.6, c);
    let p = ui.painter();
    let r = rect.shrink(1.0);
    let at = |x: f32, y: f32| r.min + egui::vec2(x * r.width(), y * r.height());
    match z {
        Zustand::Ok => {
            p.circle_stroke(r.center(), r.width() / 2.0, stroke);
            p.add(egui::Shape::line(
                vec![at(0.28, 0.52), at(0.44, 0.68), at(0.73, 0.36)],
                stroke,
            ));
        }
        Zustand::Hinweis => {
            p.add(egui::Shape::closed_line(
                vec![at(0.5, 0.04), at(0.98, 0.94), at(0.02, 0.94)],
                stroke,
            ));
            p.line_segment([at(0.5, 0.36), at(0.5, 0.64)], stroke);
            p.circle_filled(at(0.5, 0.79), 1.2, c);
        }
        Zustand::Fehlt => {
            p.rect_stroke(r, 0.0, stroke, egui::StrokeKind::Inside);
            p.line_segment([at(0.3, 0.3), at(0.7, 0.7)], stroke);
            p.line_segment([at(0.7, 0.3), at(0.3, 0.7)], stroke);
        }
        Zustand::Zusaetzlich => {
            let n = 12;
            for i in (0..n).step_by(2) {
                let a0 = i as f32 / n as f32 * std::f32::consts::TAU;
                let a1 = (i + 1) as f32 / n as f32 * std::f32::consts::TAU;
                let pt = |a: f32| r.center() + egui::vec2(a.cos(), a.sin()) * r.width() / 2.0;
                p.line_segment([pt(a0), pt(a1)], stroke);
            }
            p.line_segment([at(0.5, 0.3), at(0.5, 0.7)], stroke);
            p.line_segment([at(0.3, 0.5), at(0.7, 0.5)], stroke);
        }
    }
}
