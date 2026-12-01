//! Design „Topografie“: Seitenleiste, Seitenkopf, Höhenlinien, Speicherbalken.
//!
//! Farben, die `design/theme.toml` (noch) nicht kennt, werden hier aus den
//! vorhandenen abgeleitet: Seitenleiste, Akzent als Text- und Symbolfarbe,
//! Höhenlinien. So stimmen sie automatisch, wenn sich das Theme ändert.

use super::{col, line_width, margin, pal, radius, space, value};
use crate::{fonts, icons};
use eframe::egui::{
    self, Align, Color32, FontFamily, FontId, Layout, Margin, RichText, Sense, Stroke,
};
use funkloch_core::theme::{self, Rgb};

/// Mischt `a` und `b` (`t` = 0: nur `a`, 1: nur `b`).
fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Rgb([m(a.0[0], b.0[0]), m(a.0[1], b.0[1]), m(a.0[2], b.0[2])])
}

/// Grund der Seitenleiste: dunkel etwas tiefer als der Seitengrund, hell etwas
/// zur Linienfarbe hin.
pub fn sidebar_fill(ui: &egui::Ui) -> Color32 {
    let p = pal(ui);
    if ui.visuals().dark_mode {
        col(mix(p.bg, Rgb([0, 0, 0]), 0.3))
    } else {
        col(mix(p.bg, p.line, 0.22))
    }
}

/// Akzent als Text- oder Symbolfarbe: der Akzent selbst, wenn er auf Grund und
/// Fläche mindestens 4,5:1 Kontrast hat, sonst schrittweise abgedunkelt
/// (hell), bzw. zur Textfarbe hin aufgehellt (dunkel), bis es reicht.
pub fn accent_ink(ui: &egui::Ui) -> Color32 {
    let p = pal(ui);
    col(accent_ink_of(p, ui.visuals().dark_mode))
}

fn accent_ink_of(p: &theme::Palette, dark: bool) -> Rgb {
    let ok = |c: Rgb| c.contrast(p.bg) >= 4.5 && c.contrast(p.surface) >= 4.5;
    let toward = if dark { p.text } else { Rgb([0, 0, 0]) };
    (0..=20)
        .map(|i| mix(p.accent, toward, i as f32 / 20.0))
        .find(|c| ok(*c))
        .unwrap_or(p.text)
}

/// Farbe der Höhenlinien: kaum sichtbar zwischen Grund und Linie.
fn contour_color(ui: &egui::Ui) -> Color32 {
    let p = pal(ui);
    col(mix(p.bg, p.line, 0.6))
}

/// Text der Bereiche in der Seitenleiste, wenn nicht gewählt.
fn nav_ink(ui: &egui::Ui) -> Color32 {
    let p = pal(ui);
    col(mix(p.text, p.muted, 0.4))
}

/// Breite der Seitenleiste für die Fensterbreite; `true`: nur Symbole.
pub fn sidebar_width(window: f32) -> (f32, bool) {
    if window >= space(100.0) {
        (space(28.0), false)
    } else {
        (space(8.0), true)
    }
}

/// Rahmen der Seitenleiste.
pub fn sidebar_frame(ui: &egui::Ui, compact: bool) -> egui::Frame {
    let pad = if compact { 1.0 } else { 2.0 };
    egui::Frame::new()
        .fill(sidebar_fill(ui))
        .inner_margin(Margin::symmetric(margin(pad), margin(3.0)))
}

/// Linie rechts an der Seitenleiste.
pub fn sidebar_rule(ui: &egui::Ui, rect: egui::Rect) {
    ui.painter().vline(
        rect.max.x - line_width() / 2.0,
        rect.y_range(),
        Stroke::new(line_width(), col(pal(ui).line)),
    );
}

/// Logo und Name oben in der Seitenleiste.
pub fn logo(ui: &mut egui::Ui, name: &str, compact: bool) {
    let accent = accent_ink(ui);
    let text = col(pal(ui).text);
    if compact {
        ui.vertical_centered(|ui| {
            icons::show(ui, icons::LOGO, space(3.75), accent).on_hover_text(name);
        });
    } else {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space(1.25);
            ui.add_space(space(1.0));
            icons::show(ui, icons::LOGO, space(3.75), accent);
            ui.label(
                RichText::new(name.to_uppercase())
                    .family(fonts::family(fonts::CONDENSED_BOLD))
                    .size(theme::builtin().font.size_h1 as f32 * 0.93)
                    .color(text)
                    .extra_letter_spacing(1.0),
            );
        });
    }
    ui.add_space(space(2.5));
}

/// Ein Bereich in der Seitenleiste: Symbol und Name; gewählt mit Fläche und
/// Akzentfarbe. `compact`: nur das Symbol (Name als Hinweis beim Darüberfahren).
pub fn side_item(
    ui: &mut egui::Ui,
    icon: icons::Icon,
    text: &str,
    selected: bool,
    compact: bool,
) -> egui::Response {
    let p = pal(ui);
    let size = egui::vec2(ui.available_width(), space(5.5));
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hovered = resp.hovered() || resp.has_focus();
    if selected {
        ui.painter().rect_filled(rect, radius(), col(p.surface));
    } else if hovered {
        ui.painter()
            .rect_filled(rect, radius(), col(p.surface).gamma_multiply(0.5));
    }
    let ink = if selected {
        accent_ink(ui)
    } else if hovered {
        col(p.text)
    } else {
        nav_ink(ui)
    };
    let icon_size = space(3.0);
    let icon_x = if compact {
        rect.center().x - icon_size / 2.0
    } else {
        rect.min.x + space(1.5)
    };
    let icon_rect = egui::Rect::from_min_size(
        egui::pos2(icon_x, rect.center().y - icon_size / 2.0),
        egui::vec2(icon_size, icon_size),
    );
    icons::paint(ui.painter(), icon_rect, icon, ink);
    if !compact {
        let font = FontId::new(
            theme::builtin().font.size_body as f32,
            fonts::family(fonts::MEDIUM),
        );
        let x = icon_rect.max.x + space(1.5);
        let galley = ui.painter().layout(
            text.to_owned(),
            font,
            ink,
            (rect.max.x - x - space(1.0)).max(space(4.0)),
        );
        ui.painter().galley(
            egui::pos2(x, rect.center().y - galley.size().y / 2.0),
            galley,
            ink,
        );
    }
    let resp = if compact {
        resp.on_hover_text(text)
    } else {
        resp
    };
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Kasten unten in der Seitenleiste: Verbindungszustand (Punkt, Wort in
/// Großbuchstaben) und ein kurzer Satz dazu. Schmal: nur der Punkt.
pub fn net_box(
    ui: &mut egui::Ui,
    filled: bool,
    muted: bool,
    label: &str,
    hint: &str,
    compact: bool,
) {
    let p = pal(ui);
    let dot = if muted { col(p.muted) } else { accent_ink(ui) };
    let paint_dot = |ui: &mut egui::Ui| {
        let (r, resp) = ui.allocate_exact_size(egui::vec2(space(1.0), space(1.0)), Sense::hover());
        if filled {
            ui.painter().circle_filled(r.center(), r.width() / 2.0, dot);
        } else {
            ui.painter().circle_stroke(
                r.center(),
                r.width() / 2.0 - line_width() / 2.0,
                Stroke::new(line_width(), dot),
            );
        }
        resp
    };
    if compact {
        ui.vertical_centered(|ui| {
            paint_dot(ui).on_hover_text(format!("{label}\n{hint}"));
        });
        return;
    }
    egui::Frame::new()
        .stroke(Stroke::new(line_width(), col(p.line)))
        .corner_radius(radius())
        .inner_margin(Margin::same(margin(1.5)))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Eigene Reihenfolge von oben nach unten (die Leiste füllt von unten).
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = space(1.0);
                    paint_dot(ui);
                    ui.label(
                        RichText::new(label.to_uppercase())
                            .family(FontFamily::Monospace)
                            .size(theme::builtin().font.size_small as f32 - 1.0)
                            .color(col(p.text))
                            .extra_letter_spacing(0.8),
                    );
                });
                ui.add(egui::Label::new(RichText::new(hint).small().color(col(p.muted))).wrap());
            });
        });
}

/// Kleine Zeile in Festbreite unten in der Seitenleiste (Version).
pub fn sidebar_foot(ui: &mut egui::Ui, text: &str, compact: bool) {
    let t = RichText::new(text)
        .family(FontFamily::Monospace)
        .size(theme::builtin().font.size_small as f32 - 1.0)
        .color(col(pal(ui).muted));
    if compact {
        // Zu schmal für die Version: nur als Hinweis über dem Logo-Bereich.
        ui.vertical_centered(|ui| {
            ui.add(egui::Label::new(
                RichText::new("·").color(col(pal(ui).muted)),
            ))
            .on_hover_text(text)
        });
    } else {
        ui.horizontal(|ui| {
            ui.add_space(space(0.5));
            ui.label(t);
        });
    }
}

/// Höhenlinien oben rechts im Hauptbereich: fünf gedrehte Ellipsen wie in der
/// Vorlage, dezent, hinter dem Inhalt.
pub fn contours(ui: &egui::Ui, area: egui::Rect) {
    let color = contour_color(ui);
    let clip = egui::Rect::from_min_max(
        egui::pos2((area.max.x - 896.0).max(area.min.x), area.min.y),
        egui::pos2(area.max.x, area.min.y + 200.0),
    );
    let painter = ui.painter().with_clip_rect(clip);
    let center = egui::pos2(area.max.x - 136.0, area.min.y + 30.0);
    let (s, c) = (-14.0_f32).to_radians().sin_cos();
    for (cx, cy, rx, ry) in [
        (0.0, 0.0, 50.0, 28.0),
        (6.0, 4.0, 110.0, 62.0),
        (14.0, 8.0, 180.0, 104.0),
        (24.0, 12.0, 260.0, 152.0),
        (36.0, 16.0, 350.0, 206.0),
    ] {
        let n = 120;
        let pts: Vec<egui::Pos2> = (0..n)
            .map(|i| {
                let t = i as f32 / n as f32 * std::f32::consts::TAU;
                let (x, y) = (cx + rx * t.cos(), cy + ry * t.sin());
                center + egui::vec2(c * x - s * y, s * x + c * y)
            })
            .collect();
        painter.add(egui::Shape::closed_line(pts, Stroke::new(1.2, color)));
    }
}

/// Überschrift eines Dialogs oder Hinweises: Barlow Condensed, Großbuchstaben.
pub fn dialog_title(text: impl Into<String>) -> RichText {
    RichText::new(text.into().to_uppercase())
        .family(fonts::family(fonts::CONDENSED_BOLD))
        .size(theme::builtin().font.size_h2 as f32 * 1.3)
}

/// Seitenkopf: große Überschrift in Großbuchstaben, darunter eine Zeile.
pub fn page_title(ui: &mut egui::Ui, title: &str, sub: Option<&str>) {
    let p = pal(ui);
    ui.label(
        RichText::new(title.to_uppercase())
            .family(fonts::family(fonts::CONDENSED_BOLD))
            .size(theme::builtin().font.size_h1 as f32 * 1.5)
            .color(col(p.text)),
    );
    if let Some(sub) = sub {
        ui.add(egui::Label::new(RichText::new(sub).color(col(p.muted))).wrap());
    }
}

/// Kleiner Abschnittstitel in Festbreite und Großbuchstaben („PROGRAMME“).
pub fn section_label(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(text.to_uppercase())
            .family(fonts::family(fonts::MONO_MEDIUM))
            .size(theme::builtin().font.size_small as f32)
            .color(col(pal(ui).muted))
            .extra_letter_spacing(1.3),
    );
}

/// Höhe von [`storage_bar`] (Wertezeile, Abstand, Balken).
pub fn storage_bar_height(ui: &egui::Ui) -> f32 {
    let row = ui.text_style_height(&egui::TextStyle::Monospace);
    row + ui.spacing().item_spacing.y + space(1.0)
}

/// Speicherbalken: oben zwei Werte (links, rechts), darunter der Balken.
pub fn storage_bar(ui: &mut egui::Ui, frac: f32, left: &str, right: &str, width: f32) {
    let p = pal(ui);
    ui.allocate_ui_with_layout(egui::vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
        // Ohne Werte nur der Balken (z. B. unter einem Satz, der sie schon nennt).
        if !(left.is_empty() && right.is_empty()) {
            ui.horizontal(|ui| {
                ui.label(value(left));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(value(right));
                });
            });
        }
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, space(1.0)), Sense::hover());
        ui.painter().rect(
            rect,
            radius(),
            col(p.surface),
            Stroke::new(line_width(), col(p.line)),
            egui::StrokeKind::Inside,
        );
        let mut fill = rect.shrink(line_width());
        let frac = frac.clamp(0.0, 1.0);
        // Ist überhaupt etwas belegt, bleibt der gefüllte Teil sichtbar (mind. 3 px).
        let min = if frac > 0.0 { 3.0 } else { 0.0 };
        fill.max.x = fill.min.x + (fill.width() * frac).max(min).min(fill.width());
        if fill.width() > 0.0 {
            ui.painter().rect_filled(fill, radius(), col(p.fill()));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn akzent_als_text_hat_genug_kontrast() {
        let t = theme::builtin();
        for (p, dark) in [(&t.light, false), (&t.dark, true)] {
            let c = accent_ink_of(p, dark);
            assert!(c.contrast(p.bg) >= 4.5, "{c:?}");
            assert!(c.contrast(p.surface) >= 4.5, "{c:?}");
        }
    }

    #[test]
    fn orange_wird_hell_zu_rostbraun() {
        // Zielwerte des Designs „Topografie“ (hell): Akzent #FF8A3D auf #EDF1EC/#FFFFFF.
        let p = theme::Palette {
            accent: Rgb([0xFF, 0x8A, 0x3D]),
            bg: Rgb([0xED, 0xF1, 0xEC]),
            surface: Rgb([0xFF, 0xFF, 0xFF]),
            ..theme::builtin().light.clone()
        };
        let c = accent_ink_of(&p, false);
        assert!(c.contrast(p.surface) >= 4.5);
        assert!(c.0[0] > c.0[2], "bleibt warm: {c:?}");
    }
}
