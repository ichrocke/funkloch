//! Aussehen des Launchers – ausschließlich aus `design/theme.toml` abgeleitet.
//!
//! Außerhalb dieser Datei stehen im Launcher keine Farben, Rundungen oder
//! Schriftgrößen. Wer das Design tauschen will, tauscht nur `design/theme.toml`.

use eframe::egui::{
    self, Align, Color32, CornerRadius, FontFamily, FontId, Layout, Margin, RichText, Sense,
    Stroke, TextStyle, Theme as Mode, ThemePreference, Vec2,
};
use funkloch_core::state::ThemeChoice;
use funkloch_core::theme::{self, Palette, Rgb};

mod topo;
pub use topo::*;

/// `Rgb` → egui-Farbe.
pub fn col(c: Rgb) -> Color32 {
    Color32::from_rgb(c.0[0], c.0[1], c.0[2])
}

/// Farben des Modus, in dem `ui` gerade gezeichnet wird.
pub fn pal(ui: &egui::Ui) -> &'static Palette {
    let t = theme::builtin();
    if ui.visuals().dark_mode {
        &t.dark
    } else {
        &t.light
    }
}

/// `n` Grundabstände in Punkten.
pub fn space(n: f32) -> f32 {
    n * theme::builtin().shape.space as f32
}

fn line_width() -> f32 {
    theme::builtin().shape.line_width as f32
}

fn radius() -> CornerRadius {
    CornerRadius::same(theme::builtin().shape.radius.min(255) as u8)
}

fn margin(n: f32) -> i8 {
    space(n).round().min(127.0) as i8
}

/// Größe der Hauptschaltfläche.
pub fn big_button() -> Vec2 {
    egui::vec2(space(22.0), space(4.0))
}

/// Breite für eine Hauptaktion rechts in einer Zeile.
pub fn one_action() -> f32 {
    big_button().x
}

/// Größte Breite des Inhalts (Webseite: `content_max`).
pub fn content_max() -> f32 {
    theme::builtin().shape.content_max as f32
}

/// Größte Breite der Seite im Fenster: Programmliste plus Inhaltsspalte.
pub fn page_max() -> f32 {
    content_max() + nav_wide() + space(3.0)
}

/// Übersetzt die gespeicherte Wahl in die egui-Einstellung.
pub fn preference(choice: ThemeChoice) -> ThemePreference {
    match choice {
        ThemeChoice::System => ThemePreference::System,
        ThemeChoice::Light => ThemePreference::Light,
        ThemeChoice::Dark => ThemePreference::Dark,
    }
}

/// Setzt Schriften, Abstände und Farben für hell und dunkel.
pub fn install(ctx: &egui::Context) {
    crate::fonts::install(ctx);
    let t = theme::builtin();
    for (mode, p) in [(Mode::Light, &t.light), (Mode::Dark, &t.dark)] {
        ctx.set_visuals_of(mode, visuals(p, mode == Mode::Dark));
    }
    ctx.all_styles_mut(|style| {
        let font = |px: u32, family| FontId::new(px as f32, family);
        style.text_styles = [
            (
                TextStyle::Heading,
                font(
                    t.font.size_h1,
                    crate::fonts::family(crate::fonts::CONDENSED_BOLD),
                ),
            ),
            (
                TextStyle::Body,
                font(t.font.size_body, FontFamily::Proportional),
            ),
            (
                TextStyle::Button,
                font(
                    t.font.size_body,
                    crate::fonts::family(crate::fonts::SEMIBOLD),
                ),
            ),
            (
                TextStyle::Small,
                font(t.font.size_small, FontFamily::Proportional),
            ),
            (
                TextStyle::Monospace,
                font(t.font.size_small, FontFamily::Monospace),
            ),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(space(1.0), space(1.0));
        style.spacing.button_padding = egui::vec2(space(2.0), space(1.0));
        style.spacing.interact_size = egui::vec2(space(5.0), space(4.0));
        style.spacing.window_margin = Margin::same(margin(2.0));
        style.spacing.menu_margin = Margin::same(margin(1.0));
        style.spacing.indent = space(2.0);
        style.spacing.scroll = egui::style::ScrollStyle {
            floating_allocated_width: space(1.0),
            ..egui::style::ScrollStyle::floating()
        };
        style.spacing.icon_width = space(2.0);
        style.spacing.icon_width_inner = space(1.0);
        style.spacing.icon_spacing = space(1.0);
    });
}

/// Hell oder dunkel erzwingen oder dem System folgen.
pub fn apply_choice(ctx: &egui::Context, choice: ThemeChoice) {
    ctx.set_theme(preference(choice));
}

fn visuals(p: &Palette, dark: bool) -> egui::Visuals {
    let lw = line_width();
    let mut v = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    let (bg, surface, text, muted, line, accent, warn) = (
        col(p.bg),
        col(p.surface),
        col(p.text),
        col(p.muted),
        col(p.line),
        col(p.accent),
        col(p.warn),
    );
    let r = radius();
    let frame = Stroke::new(lw, line);
    let ink = Stroke::new(lw, text);
    for (w, stroke, fill) in [
        (&mut v.widgets.noninteractive, frame, bg),
        (&mut v.widgets.inactive, frame, surface),
        (&mut v.widgets.hovered, ink, surface),
        (&mut v.widgets.active, ink, bg),
        (&mut v.widgets.open, ink, surface),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = stroke;
        w.fg_stroke = ink;
        w.corner_radius = r;
        w.expansion = 0.0;
    }
    v.override_text_color = None;
    v.weak_text_color = Some(muted);
    v.hyperlink_color = accent;
    v.faint_bg_color = surface;
    v.extreme_bg_color = surface;
    v.text_edit_bg_color = Some(surface);
    v.code_bg_color = surface;
    v.warn_fg_color = warn;
    v.error_fg_color = warn;
    v.selection.bg_fill = accent.gamma_multiply(0.3);
    v.selection.stroke = Stroke::new(lw * 2.0, accent);
    v.text_cursor.stroke = Stroke::new(lw * 2.0, text);
    v.window_corner_radius = r;
    v.menu_corner_radius = r;
    v.window_fill = surface;
    v.window_stroke = frame;
    v.window_shadow = egui::Shadow::NONE;
    v.popup_shadow = egui::Shadow::NONE;
    v.panel_fill = bg;
    v.striped = false;
    v.indent_has_left_vline = false;
    v
}

// ----------------------------------------------------------------------
// Texte

/// Abschnittsüberschrift und Namen in Listen.
pub fn h2(text: impl Into<String>) -> RichText {
    RichText::new(text)
        .size(theme::builtin().font.size_h2 as f32)
        .family(crate::fonts::family(crate::fonts::SEMIBOLD))
}

/// Wert in Festbreite, gedämpft (Größen, Versionen, Lizenzen, Pfade).
pub fn value(text: impl Into<String>) -> RichText {
    RichText::new(text).monospace().weak()
}

/// Nebentext in normaler Schrift (Sätze, die kein Wert sind), gedämpft.
pub fn note(text: impl Into<String>) -> RichText {
    RichText::new(text).small().weak()
}

/// Fehlertext.
pub fn warn(ui: &egui::Ui, text: impl Into<String>) -> RichText {
    RichText::new(text).color(ui.visuals().error_fg_color)
}

// ----------------------------------------------------------------------
// Rahmen

/// Rahmen einer Leiste (ohne Innenabstand, damit die Teilstriche bis zum Rand reichen).
pub fn panel_frame(ui: &egui::Ui) -> egui::Frame {
    egui::Frame::new().fill(col(pal(ui).bg))
}

/// Innenabstand des Inhalts einer Leiste (den Inhalt mit [`centered`] mittig setzen).
pub fn bar_frame(_ui: &egui::Ui) -> egui::Frame {
    egui::Frame::new().inner_margin(Margin::symmetric(margin(2.0), margin(1.0)))
}

/// Rahmen des Hauptbereichs (den Inhalt mit [`centered`] mittig auf [`page_max`] begrenzen).
pub fn central_frame(ui: &egui::Ui) -> egui::Frame {
    egui::Frame::new()
        .fill(col(pal(ui).bg))
        .inner_margin(Margin::symmetric(margin(2.0), margin(2.0)))
}

/// Setzt den Inhalt mittig auf höchstens [`page_max`] Breite. So fluchten
/// Kopfleiste, Hauptbereich und Statuszeile bei jeder Fensterbreite.
pub fn centered<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let avail = ui.available_rect_before_wrap();
    let w = avail.width().min(page_max());
    let x = (avail.center().x - w / 2.0).round();
    let rect = egui::Rect::from_min_max(egui::pos2(x, avail.min.y), egui::pos2(x + w, avail.max.y));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(*ui.layout()));
    let r = add(&mut child);
    let used = child.min_rect();
    ui.advance_cursor_after_rect(egui::Rect::from_min_max(
        avail.min,
        egui::pos2(avail.max.x, used.max.y.max(avail.min.y)),
    ));
    r
}

/// Zeile/Karte: Fläche mit feinem Rahmen, kein Schatten.
pub fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(col(pal(ui).surface))
        .stroke(Stroke::new(line_width(), col(pal(ui).line)))
        .corner_radius(radius())
        .inner_margin(Margin::same(margin(2.0)))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
    ui.add_space(space(1.0));
}

/// Zeile mit Inhalt links (umbrechend) und Schaltflächen rechts
/// (`right_w` Breite reservieren).
pub fn row(
    ui: &mut egui::Ui,
    right_w: f32,
    left: impl FnOnce(&mut egui::Ui),
    right: impl FnOnce(&mut egui::Ui),
) {
    let total = ui.available_width();
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2((total - right_w - space(1.0)).max(space(10.0)), 0.0),
            Layout::top_down(Align::Min),
            left,
        );
        ui.with_layout(Layout::right_to_left(Align::TOP), right);
    });
}

/// Art eines Hinweises (bestimmt die Farbe des Balkens).
#[derive(Clone, Copy)]
pub enum Tone {
    /// Normaler Hinweis.
    Normal,
    /// Fehler.
    Error,
}

/// Hinweisfeld mit Balken links (wie `.status` auf der Webseite).
pub fn notice(ui: &mut egui::Ui, tone: Tone, add: impl FnOnce(&mut egui::Ui)) {
    let p = pal(ui);
    let bar = col(match tone {
        Tone::Normal => p.text,
        Tone::Error => p.warn,
    });
    let bar_w = space(0.5);
    let resp = egui::Frame::new()
        .fill(col(p.surface))
        .stroke(Stroke::new(line_width(), col(p.line)))
        .corner_radius(radius())
        .inner_margin(Margin {
            left: margin(2.0) + bar_w as i8,
            right: margin(2.0),
            top: margin(1.5),
            bottom: margin(1.5),
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
    let r = resp.response.rect;
    let bar_rect = egui::Rect::from_min_max(r.min, egui::pos2(r.min.x + bar_w, r.max.y));
    ui.painter().rect_filled(bar_rect, radius(), bar);
    ui.add_space(space(1.0));
}

/// Rahmen der Statuszeile am unteren Rand: feine Linie oben, kein Kasten;
/// der Inhalt fluchtet mit der Inhaltsspalte.
pub fn status_frame(ui: &egui::Ui) -> egui::Frame {
    egui::Frame::new()
        .fill(col(pal(ui).bg))
        .inner_margin(Margin::symmetric(margin(2.0), margin(0.5)))
}

/// Linie über der Statuszeile (über die ganze Fensterbreite).
pub fn status_rule(ui: &egui::Ui, rect: egui::Rect) {
    ui.painter().hline(
        rect.x_range(),
        rect.min.y + line_width() / 2.0,
        Stroke::new(line_width(), col(pal(ui).line)),
    );
}

/// Höhe einer Zeile der Statuszeile (bleibt gleich, auch wenn sie leer ist).
pub fn status_height() -> f32 {
    space(3.0)
}

/// Farbe einer Meldung der Statuszeile.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Leiser Hinweis (z. B. offline).
    Quiet,
    /// Fehler oder Warnung.
    Error,
}

/// Text der Statuszeile in der Farbe der Meldung.
pub fn status_text(ui: &egui::Ui, kind: Status, text: &str) -> RichText {
    match kind {
        Status::Quiet => RichText::new(text).color(col(pal(ui).muted)),
        Status::Error => warn(ui, text),
    }
}

/// Schlichte Textschaltfläche (ohne Rahmen) für die Statuszeile: „Schließen“, „und 2 weitere“.
pub fn text_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let t = RichText::new(text).color(col(pal(ui).accent));
    ui.add(egui::Button::new(t).frame(false))
}

/// Eine Zeile für einen laufenden Auftrag: Name | Fortschrittsbalken (Text
/// darin) | „Abbrechen“. Liefert `true`, wenn „Abbrechen“ geklickt wurde.
pub fn job_line(
    ui: &mut egui::Ui,
    name: &str,
    frac: f32,
    text: Option<String>,
    animate: bool,
    cancel: Option<(&str, bool)>,
) -> bool {
    let mut clicked = false;
    let cancel_w = space(11.0);
    let total = ui.available_width();
    ui.horizontal(|ui| {
        ui.set_min_height(space(3.0));
        let name_w = ((total - cancel_w) * 0.38).max(space(8.0));
        ui.allocate_ui_with_layout(
            egui::vec2(name_w, space(3.0)),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.add(egui::Label::new(name).truncate())
                    .on_hover_text(name);
            },
        );
        let text_w = if text.is_some() { space(15.0) } else { 0.0 };
        let bar_w = (total - name_w - text_w - cancel_w - space(3.0)).max(space(10.0));
        ui.add(
            egui::ProgressBar::new(frac)
                .fill(col(pal(ui).fill()))
                .animate(animate)
                .corner_radius(radius())
                .desired_width(bar_w)
                .desired_height(space(1.5)),
        );
        if let Some(t) = text {
            ui.allocate_ui_with_layout(
                egui::vec2(text_w, space(3.0)),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.add(egui::Label::new(note(t)).truncate());
                },
            );
        }
        if let Some((label, enabled)) = cancel {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                clicked = secondary(ui, enabled, label).clicked();
            });
        }
    });
    clicked
}

// ----------------------------------------------------------------------
// Schaltflächen

/// Hauptaktion (blau). Nicht verfügbar: schlichte, abgeblendete Umrandung.
pub fn primary(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    let p = pal(ui);
    let button = if enabled {
        egui::Button::new(RichText::new(text).color(col(p.on_fill())))
            .fill(col(p.fill()))
            .stroke(Stroke::new(line_width(), col(p.fill())))
    } else {
        egui::Button::new(text)
    };
    ui.scope(|ui| {
        ui.spacing_mut().button_padding.x = space(3.0);
        ui.add_enabled(enabled, button.min_size(egui::vec2(0.0, big_button().y)))
    })
    .inner
}

/// Nebenaktion: schlicht umrandet.
pub fn secondary(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    ui.add_enabled(enabled, egui::Button::new(text))
}

// ----------------------------------------------------------------------
// Kartendetails

/// Aufklappzeile: kleines Dreieck (zu: nach rechts, offen: nach unten) und Text.
pub fn disclosure(ui: &mut egui::Ui, open: bool, text: &str) -> egui::Response {
    let p = pal(ui);
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), space(4.0)), Sense::click());
    let ink = if resp.hovered() || resp.has_focus() {
        col(p.text)
    } else {
        col(p.muted)
    };
    let m = space(1.0);
    let c = egui::pos2(rect.min.x + m, rect.center().y);
    let points = if open {
        vec![
            egui::pos2(c.x - m * 0.5, c.y - m * 0.25),
            egui::pos2(c.x + m * 0.5, c.y - m * 0.25),
            egui::pos2(c.x, c.y + m * 0.5),
        ]
    } else {
        vec![
            egui::pos2(c.x - m * 0.25, c.y - m * 0.5),
            egui::pos2(c.x - m * 0.25, c.y + m * 0.5),
            egui::pos2(c.x + m * 0.5, c.y),
        ]
    };
    ui.painter()
        .add(egui::Shape::convex_polygon(points, ink, Stroke::NONE));
    // Wie ein Abschnittstitel: Festbreite, Großbuchstaben, gesperrt.
    let galley = egui::WidgetText::from(
        RichText::new(text.to_uppercase())
            .family(crate::fonts::family(crate::fonts::MONO_MEDIUM))
            .size(theme::builtin().font.size_small as f32)
            .extra_letter_spacing(1.0)
            .color(ink),
    )
    .into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        rect.width() - m * 3.0,
        TextStyle::Body,
    );
    ui.painter().galley(
        egui::pos2(
            rect.min.x + m * 2.5,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        ink,
    );
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect,
            radius(),
            Stroke::new(line_width(), col(p.text)),
            egui::StrokeKind::Inside,
        );
    }
    resp
}

/// Eingerückter Bereich mit feiner Linie links (Inhalte eines Programms).
pub fn nested(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let line = col(pal(ui).line);
    let resp = egui::Frame::new()
        .inner_margin(Margin {
            left: margin(2.0),
            right: 0,
            top: 0,
            bottom: 0,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
    let r = resp.response.rect;
    let x = r.min.x + space(0.5);
    ui.painter().line_segment(
        [egui::pos2(x, r.min.y), egui::pos2(x, r.max.y - space(1.0))],
        Stroke::new(line_width(), line),
    );
}

// ----------------------------------------------------------------------
// Tabellenzeilen (Katalog und Bibliothek)

/// Einheitliche Höhe einer Listenzeile.
pub fn row_height() -> f32 {
    space(5.5)
}

/// Breite der Aktionsspalte im Katalog.
pub fn action_col() -> f32 {
    space(17.0)
}

/// Breite der Aktionsspalte in der Bibliothek (passt für „Im Heimnetz freigeben“).
pub fn action_col_wide() -> f32 {
    space(30.0)
}

/// Breite von „Beenden“ rechts in der Bibliothekszeile eines laufenden Programms.
pub fn action_stop_w() -> f32 {
    space(10.0)
}

/// Breite der Hauptaktion („Starten“, „Im Browser öffnen“) in der Bibliothek:
/// links neben dem Platz für „Beenden“.
pub fn action_main_w() -> f32 {
    action_col_wide() - action_stop_w() - space(1.0)
}

/// Gewicht einer Schaltfläche in einer Listenzeile.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Emph {
    /// Blau gefüllt: nur für „Aktualisieren“, „Starten“, „Im Browser öffnen“.
    Filled,
    /// Schlicht umrandet, Schrift in Akzentfarbe: „Installieren“.
    Outline,
}

/// Schaltfläche in einer Listenzeile (feste Breite, damit die Spalten fluchten).
/// Nicht verfügbar: nur gedämpfter Text ohne Rahmen.
pub fn compact(ui: &mut egui::Ui, emph: Emph, enabled: bool, text: &str, w: f32) -> egui::Response {
    let p = pal(ui);
    let size = egui::vec2(w, space(3.5));
    if !enabled {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
        let font = TextStyle::Body.resolve(ui.style());
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            text,
            font,
            col(p.muted),
        );
        return resp;
    }
    let button = match emph {
        Emph::Filled => egui::Button::new(RichText::new(text).color(col(p.on_fill())))
            .fill(col(p.fill()))
            .stroke(Stroke::new(line_width(), col(p.fill()))),
        Emph::Outline => egui::Button::new(RichText::new(text).color(col(p.accent))),
    };
    // Schmaler Innenabstand: die feste Breite bestimmt die Größe, der Text
    // soll aber auch in schmalen Spalten (z. B. „Beenden“) hineinpassen.
    ui.scope(|ui| {
        ui.spacing_mut().button_padding.x = space(1.0);
        ui.add(button.min_size(size))
    })
    .inner
}

/// Inhalt einer Listenzeile.
pub struct ListRow<'a> {
    /// Eindeutig unter den Zeilen (für Widget-Kennungen).
    pub key: &'a str,
    pub name: &'a str,
    /// Programm (größer, mit Fläche) oder Inhalt (schlichte Zeile).
    pub program: bool,
    /// Zweite Zeile: Text und ob Warnfarbe.
    pub sub: Option<(&'a str, bool)>,
    pub version: &'a str,
    pub size: &'a str,
    pub action_w: f32,
    pub info_open: bool,
    pub info_label: &'a str,
    pub info_hint: &'a str,
}

/// Zeichnet eine Zeile: Name | Version | Größe | Aktion | Info. Liefert `true`, wenn „Info“ geklickt wurde.
pub fn list_row(ui: &mut egui::Ui, r: &ListRow<'_>, action: impl FnOnce(&mut egui::Ui)) -> bool {
    let p = pal(ui);
    let height = if r.program { space(6.0) } else { row_height() };
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::hover());
    let stroke = Stroke::new(line_width(), col(p.line));
    let pad = if r.program { space(1.5) } else { 0.0 };
    if r.program {
        ui.painter().rect(
            rect,
            radius(),
            col(p.surface),
            stroke,
            egui::StrokeKind::Inside,
        );
    } else {
        ui.painter()
            .hline(rect.x_range(), rect.max.y - line_width() / 2.0, stroke);
    }
    let gap = space(1.0);
    let (info_w, size_w, ver_w) = (space(6.0), space(9.0), space(8.0));
    let inner = rect.shrink2(egui::vec2(pad, 0.0));
    let col_rect = |right: f32, w: f32| {
        egui::Rect::from_min_max(
            egui::pos2(right - w, inner.min.y),
            egui::pos2(right, inner.max.y),
        )
    };
    let mut x = inner.max.x;
    let info_r = col_rect(x, info_w);
    x -= info_w + gap;
    let action_r = col_rect(x, r.action_w);
    x -= r.action_w + gap;
    let size_r = col_rect(x, size_w);
    x -= size_w + gap;
    let ver_r = col_rect(x, ver_w);
    x -= ver_w + gap;
    let name_r = egui::Rect::from_min_max(
        inner.min,
        egui::pos2(x.max(inner.min.x + space(8.0)), inner.max.y),
    );
    let child = |ui: &mut egui::Ui, rect, layout, tag: &str| {
        ui.new_child(
            egui::UiBuilder::new()
                .id_salt((r.key, tag))
                .max_rect(rect)
                .layout(layout),
        )
    };
    // Name (und kleine zweite Zeile)
    {
        let mut ui = child(ui, name_r, Layout::top_down(Align::Min), "name");
        ui.spacing_mut().item_spacing.y = 0.0;
        let name_text = if r.program {
            h2(r.name).strong()
        } else {
            RichText::new(r.name)
        };
        let mut h = TextStyle::Body.resolve(ui.style()).size * 1.25;
        if r.program {
            h = theme::builtin().font.size_h2 as f32 * 1.25;
        }
        if r.sub.is_some() {
            h += theme::builtin().font.size_small as f32 * 1.25;
        }
        ui.add_space(((height - h) / 2.0).max(0.0));
        ui.add(egui::Label::new(name_text).truncate())
            .on_hover_text(r.name);
        if let Some((text, warn)) = r.sub {
            let t = RichText::new(text).small();
            let t = if warn {
                t.color(ui.visuals().error_fg_color)
            } else {
                t.weak()
            };
            ui.add(egui::Label::new(t).truncate()).on_hover_text(text);
        }
    }
    {
        let mut ui = child(ui, ver_r, Layout::left_to_right(Align::Center), "ver");
        ui.add(egui::Label::new(value(r.version)).truncate());
    }
    {
        let mut ui = child(ui, size_r, Layout::right_to_left(Align::Center), "size");
        ui.add(egui::Label::new(value(r.size)).truncate());
    }
    {
        let mut ui = child(ui, action_r, Layout::right_to_left(Align::Center), "act");
        action(&mut ui);
    }
    let clicked;
    {
        let mut ui = child(ui, info_r, Layout::right_to_left(Align::Center), "info");
        let b = egui::Button::new(RichText::new(r.info_label).color(col(p.muted)))
            .frame_when_inactive(r.info_open)
            .selected(r.info_open)
            .min_size(egui::vec2(info_w, space(3.5)));
        clicked = ui.add(b).on_hover_text(r.info_hint).clicked();
    }
    clicked
}

/// Inhalt einer Auswahlzeile (Ankreuzfeld, Name, Größe).
pub struct CheckRow<'a> {
    /// Eindeutig unter den Zeilen (für Widget-Kennungen).
    pub key: &'a str,
    pub name: &'a str,
    /// Programm (größer, mit Fläche) oder Inhalt (schlichte Zeile).
    pub program: bool,
    /// Zweite Zeile: Text und ob Warnfarbe.
    pub sub: Option<(&'a str, bool)>,
    pub size: &'a str,
    pub enabled: bool,
}

/// Kompakte Zeile mit Ankreuzfeld: [x] Name (zweite Zeile) … Größe. Ein Klick
/// auf die ganze Zeile schaltet um. Liefert `true`, wenn umgeschaltet wurde.
pub fn check_row(ui: &mut egui::Ui, r: &CheckRow<'_>, checked: &mut bool) -> bool {
    let p = pal(ui);
    let height = if r.program { space(6.0) } else { row_height() };
    let sense = if r.enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, row) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), sense);
    let stroke = Stroke::new(line_width(), col(p.line));
    if r.program {
        ui.painter().rect(
            rect,
            radius(),
            col(p.surface),
            stroke,
            egui::StrokeKind::Inside,
        );
    } else {
        ui.painter()
            .hline(rect.x_range(), rect.max.y - line_width() / 2.0, stroke);
    }
    let pad = if r.program { space(1.5) } else { 0.0 };
    let inner = rect.shrink2(egui::vec2(pad, 0.0));
    let size_w = space(10.0);
    let size_r = egui::Rect::from_min_max(egui::pos2(inner.max.x - size_w, inner.min.y), inner.max);
    let box_w = space(3.0);
    let box_r = egui::Rect::from_min_size(inner.min, egui::vec2(box_w, inner.height()));
    let name_r = egui::Rect::from_min_max(
        egui::pos2(box_r.max.x + space(0.5), inner.min.y),
        egui::pos2(size_r.min.x - space(1.0), inner.max.y),
    );
    let child = |ui: &mut egui::Ui, rect, layout, tag: &str| {
        ui.new_child(
            egui::UiBuilder::new()
                .id_salt((r.key, tag))
                .max_rect(rect)
                .layout(layout),
        )
    };
    let mut changed = false;
    let name_line;
    {
        let mut ui = child(ui, name_r, Layout::top_down(Align::Min), "name");
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut h = if r.program {
            theme::builtin().font.size_h2 as f32 * 1.25
        } else {
            TextStyle::Body.resolve(ui.style()).size * 1.25
        };
        if r.sub.is_some() {
            h += theme::builtin().font.size_small as f32 * 1.25;
        }
        ui.add_space(((height - h) / 2.0).max(0.0));
        let mut name = if r.program {
            h2(r.name).strong()
        } else {
            RichText::new(r.name)
        };
        if !r.enabled {
            name = name.weak();
        }
        name_line = ui
            .add(egui::Label::new(name).truncate().selectable(false))
            .on_hover_text(r.name)
            .rect;
        if let Some((text, warn_color)) = r.sub {
            let t = RichText::new(text).small();
            let t = if warn_color {
                t.color(ui.visuals().error_fg_color)
            } else {
                t.weak()
            };
            ui.add(egui::Label::new(t).truncate().selectable(false))
                .on_hover_text(text);
        }
    }
    {
        // Kästchen mittig auf der Namenszeile (nicht auf der ganzen Zeile).
        let h = ui.spacing().interact_size.y;
        let r_box = egui::Rect::from_min_size(
            egui::pos2(box_r.min.x, name_line.center().y - h / 2.0),
            egui::vec2(box_w, h),
        );
        let mut ui = child(ui, r_box, Layout::left_to_right(Align::Center), "box");
        changed |= ui
            .add_enabled(r.enabled, egui::Checkbox::without_text(checked))
            .changed();
    }
    {
        let r_size = egui::Rect::from_min_max(
            egui::pos2(size_r.min.x, name_line.min.y),
            egui::pos2(size_r.max.x, name_line.max.y),
        );
        let mut ui = child(ui, r_size, Layout::right_to_left(Align::Center), "size");
        ui.add(egui::Label::new(value(r.size)).truncate().selectable(false));
    }
    if r.enabled && row.clicked() && !changed {
        *checked = !*checked;
        changed = true;
    }
    changed
}

/// Fläche für den Detailbereich unter einer Zeile.
pub fn detail(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(col(pal(ui).surface))
        .stroke(Stroke::new(line_width(), col(pal(ui).line)))
        .corner_radius(radius())
        .inner_margin(Margin::same(margin(2.0)))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = space(1.0);
            add(ui);
        });
    ui.add_space(space(1.0));
}

/// Fortschrittsbalken in Akzentfarbe.
pub fn progress(ui: &mut egui::Ui, frac: f32, text: Option<String>, animate: bool) {
    let bar = egui::ProgressBar::new(frac)
        .fill(col(pal(ui).fill()))
        .animate(animate)
        .corner_radius(radius())
        .desired_height(space(1.5));
    ui.add(bar);
    if let Some(t) = text {
        ui.label(note(t));
    }
}

/// Seitenlänge eines QR-Codes (einschließlich Ruhezone) in Punkten.
pub fn qr_side() -> f32 {
    space(22.0)
}

/// QR-Code: `n`×`n` Module, `dark(x, y)`. Immer dunkel auf hell (Farben der
/// hellen Palette, auch im dunklen Modus – manche Handy-Kameras lesen
/// invertierte Codes nicht) mit einer Ruhezone von vier Modulen. Die
/// Modulgröße wird auf ganze Bildschirmpixel gerundet, damit die Kanten scharf
/// bleiben.
pub fn qr(ui: &mut egui::Ui, n: usize, dark: impl Fn(usize, usize) -> bool) -> egui::Response {
    const QUIET: usize = 4;
    let t = theme::builtin();
    let (ink, paper) = (col(t.light.text), col(t.light.bg));
    let ppp = ui.ctx().pixels_per_point();
    let total = n + 2 * QUIET;
    let module_px = ((qr_side() * ppp) / total as f32).floor().max(1.0);
    let module = module_px / ppp;
    let side = module * total as f32;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(side, side), Sense::hover());
    // An Pixelraster ausrichten.
    let origin = egui::pos2(
        (rect.min.x * ppp).round() / ppp,
        (rect.min.y * ppp).round() / ppp,
    );
    let painter = ui.painter();
    painter.rect_filled(
        egui::Rect::from_min_size(origin, egui::vec2(side, side)),
        0.0,
        paper,
    );
    for y in 0..n {
        let mut x = 0;
        while x < n {
            if !dark(x, y) {
                x += 1;
                continue;
            }
            // Dunkle Module einer Zeile zu einem Rechteck zusammenfassen.
            let start = x;
            while x < n && dark(x, y) {
                x += 1;
            }
            let min = origin + egui::vec2((start + QUIET) as f32, (y + QUIET) as f32) * module;
            let r = egui::Rect::from_min_size(min, egui::vec2((x - start) as f32 * module, module));
            painter.rect_filled(r, 0.0, ink);
        }
    }
    resp
}

/// Adresse groß in Festbreite (die wichtigste Angabe der Freigabe).
pub fn address(text: impl Into<String>) -> RichText {
    RichText::new(text)
        .family(FontFamily::Monospace)
        .size(theme::builtin().font.size_h2 as f32)
        .strong()
}

// ----------------------------------------------------------------------
// Zwei Spalten: Programmliste links, gewähltes Programm rechts

/// Breite der Programmliste bei genug Platz.
fn nav_wide() -> f32 {
    space(22.0)
}

/// Abstand zwischen Programmliste und Inhaltsspalte (die Linie liegt mittig darin).
pub fn column_gap() -> f32 {
    space(3.0)
}

/// Breite der Programmliste für die verfügbare Breite; `None`: kein Platz für
/// zwei Spalten, die Liste wird zur einzeiligen Auswahl oben.
pub fn nav_width(avail: f32) -> Option<f32> {
    if avail >= space(100.0) {
        Some(nav_wide())
    } else if avail >= space(64.0) {
        Some(space(17.0))
    } else {
        None
    }
}

/// Feine senkrechte Linie zwischen den Spalten.
pub fn column_rule(ui: &egui::Ui, x: f32, top: f32, bottom: f32) {
    ui.painter().vline(
        x.round() + line_width() / 2.0,
        top..=bottom,
        Stroke::new(line_width(), col(pal(ui).line)),
    );
}

/// Zustandsmarke eines Programms in der Programmliste.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    None,
    /// Leeres Quadrat.
    Installed,
    /// Gefülltes Quadrat.
    Running,
    /// Kleines Dreieck nach oben in Akzentfarbe.
    Update,
}

/// Eintrag der Programmliste.
pub struct NavItem<'a> {
    pub name: &'a str,
    /// Zahl rechts (Inhalte bzw. Treffer).
    pub count: Option<String>,
    pub mark: Mark,
    /// Tooltip der Marke (sagt in Worten, was sie bedeutet).
    pub mark_hint: &'a str,
    pub selected: bool,
    /// Gedämpft (z. B. keine Treffer).
    pub dimmed: bool,
}

/// Höhe eines Eintrags der Programmliste.
pub fn nav_height() -> f32 {
    space(4.0)
}

/// Eine Zeile der Programmliste: Name, Marke, Zahl. Ausgewählt: Fläche und
/// Akzentlinie links. Tastatur: fokussierbar (Pfeiltasten wertet der Aufrufer aus).
pub fn nav_item(ui: &mut egui::Ui, item: &NavItem<'_>) -> egui::Response {
    let p = pal(ui);
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), nav_height()),
        Sense::click(),
    );
    let painter = ui.painter();
    if item.selected {
        painter.rect_filled(rect, radius(), col(p.surface));
        let bar =
            egui::Rect::from_min_size(rect.min, egui::vec2(line_width() * 3.0, rect.height()));
        painter.rect_filled(bar, 0.0, col(p.accent));
    } else if resp.hovered() {
        painter.rect_stroke(
            rect,
            radius(),
            Stroke::new(line_width(), col(p.line)),
            egui::StrokeKind::Inside,
        );
    }
    if resp.has_focus() {
        painter.rect_stroke(
            rect,
            radius(),
            Stroke::new(line_width(), col(p.text)),
            egui::StrokeKind::Inside,
        );
    }
    let ink = if item.dimmed && !item.selected {
        col(p.muted)
    } else {
        col(p.text)
    };
    let pad = space(1.5);
    let mut right = rect.max.x - space(1.0);
    if let Some(c) = &item.count {
        let g = painter.layout_no_wrap(
            c.clone(),
            TextStyle::Monospace.resolve(ui.style()),
            col(p.muted),
        );
        right -= g.size().x;
        painter.galley(
            egui::pos2(right, rect.center().y - g.size().y / 2.0),
            g,
            col(p.muted),
        );
        right -= space(1.0);
    }
    let m = space(1.0);
    let mark_rect = egui::Rect::from_center_size(
        egui::pos2(right - m / 2.0, rect.center().y),
        egui::vec2(m, m),
    );
    let stroke = Stroke::new(line_width(), col(p.muted));
    match item.mark {
        Mark::None => {}
        Mark::Installed => {
            painter.rect_stroke(mark_rect, 0.0, stroke, egui::StrokeKind::Inside);
        }
        Mark::Running => {
            painter.rect_filled(mark_rect, 0.0, col(p.text));
        }
        Mark::Update => {
            painter.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(mark_rect.center().x, mark_rect.min.y),
                    egui::pos2(mark_rect.max.x, mark_rect.max.y),
                    egui::pos2(mark_rect.min.x, mark_rect.max.y),
                ],
                col(p.accent),
                Stroke::NONE,
            ));
        }
    }
    if item.mark != Mark::None {
        right -= m + space(1.0);
        let hover =
            egui::Rect::from_center_size(mark_rect.center(), egui::vec2(m * 2.0, rect.height()));
        let id = resp.id.with("mark");
        ui.interact(hover, id, Sense::hover())
            .on_hover_text(item.mark_hint);
    }
    let font = TextStyle::Body.resolve(ui.style());
    let max_w = (right - rect.min.x - pad).max(space(2.0));
    let job = egui::text::LayoutJob {
        wrap: egui::text::TextWrapping::truncate_at_width(max_w),
        ..egui::text::LayoutJob::simple_singleline(item.name.to_owned(), font, ink)
    };
    let g = painter.layout_job(job);
    painter.galley(
        egui::pos2(rect.min.x + pad, rect.center().y - g.size().y / 2.0),
        g,
        ink,
    );
    resp
}

/// Kopf des gewählten Programms: Name, darunter Werte und Zustand; rechts
/// die Aktionen und „Info“.
pub struct Head<'a> {
    pub key: &'a str,
    pub name: &'a str,
    /// Version und Größe (Festbreite).
    pub values: &'a str,
    /// Zustand in Worten, ggf. Warnfarbe.
    pub status: Option<(&'a str, bool)>,
    pub action_w: f32,
    pub info_open: bool,
    pub info_label: &'a str,
    pub info_hint: &'a str,
    /// Symbol im Kästchen links (Design „Topografie“).
    pub icon: crate::icons::Icon,
}

/// Zeichnet den Programmkopf. Liefert `true`, wenn „Info“ geklickt wurde.
pub fn head(ui: &mut egui::Ui, h: &Head<'_>, action: impl FnOnce(&mut egui::Ui)) -> bool {
    let p = pal(ui);
    let height = space(8.0);
    let (card, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::hover());
    // Zeilen-Karte: Fläche, feine Linie, links ein Kästchen mit dem Symbol.
    ui.painter().rect(
        card,
        radius(),
        col(p.surface),
        Stroke::new(line_width(), col(p.line)),
        egui::StrokeKind::Inside,
    );
    // Schmal: ohne Symbolkästchen, damit Name und Werte Platz haben.
    let narrow = card.width() < space(60.0);
    let box_s = if narrow { 0.0 } else { space(5.5) };
    let box_r = egui::Rect::from_min_size(
        egui::pos2(card.min.x + space(2.0), card.center().y - box_s / 2.0),
        egui::vec2(box_s, box_s),
    );
    if !narrow {
        ui.painter().rect(
            box_r,
            radius(),
            col(p.bg),
            Stroke::new(line_width(), col(p.line)),
            egui::StrokeKind::Inside,
        );
        crate::icons::paint(
            ui.painter(),
            box_r.shrink((box_s - space(3.0)) / 2.0),
            h.icon,
            accent_ink(ui),
        );
    }
    let left = if narrow {
        card.min.x + space(1.5)
    } else {
        box_r.max.x + space(2.0)
    };
    let rect = egui::Rect::from_min_max(
        egui::pos2(left, card.min.y),
        egui::pos2(card.max.x - space(1.5), card.max.y),
    );
    let info_w = space(6.0);
    let gap = space(1.0);
    let info_r = egui::Rect::from_min_max(egui::pos2(rect.max.x - info_w, rect.min.y), rect.max);
    let action_r = egui::Rect::from_min_max(
        egui::pos2(info_r.min.x - gap - h.action_w, rect.min.y),
        egui::pos2(info_r.min.x - gap, rect.max.y),
    );
    let child = |ui: &mut egui::Ui, r, layout, tag: &str| {
        ui.new_child(
            egui::UiBuilder::new()
                .id_salt((h.key, tag))
                .max_rect(r)
                .layout(layout),
        )
    };
    // Erst die Aktionen (rechtsbündig), dann bekommt der Name allen Platz links davon.
    let used_left = {
        let mut ui = child(ui, action_r, Layout::right_to_left(Align::Center), "act");
        action(&mut ui);
        ui.min_rect().min.x.min(action_r.max.x)
    };
    let name_r = egui::Rect::from_min_max(
        rect.min,
        egui::pos2((used_left - gap).max(rect.min.x + space(4.0)), rect.max.y),
    );
    {
        let mut ui = child(ui, name_r, Layout::top_down(Align::Min), "name");
        ui.spacing_mut().item_spacing.y = 0.0;
        let t = theme::builtin();
        let used = t.font.size_h2 as f32 * 1.25 + t.font.size_small as f32 * 1.25;
        ui.add_space(((height - used) / 2.0).max(0.0));
        ui.add(egui::Label::new(h2(h.name).strong()).truncate())
            .on_hover_text(h.name);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space(1.0);
            ui.add(egui::Label::new(value(h.values)).truncate());
            if let Some((text, warn)) = h.status {
                let t = RichText::new(text).small();
                let t = if warn {
                    t.color(ui.visuals().error_fg_color)
                } else {
                    t.weak()
                };
                ui.add(egui::Label::new(t).truncate()).on_hover_text(text);
            }
        });
    }
    let clicked;
    {
        let mut ui = child(ui, info_r, Layout::right_to_left(Align::Center), "info");
        let b = egui::Button::new(RichText::new(h.info_label).color(col(p.muted)))
            .frame_when_inactive(h.info_open)
            .selected(h.info_open)
            .min_size(egui::vec2(info_w, space(3.5)));
        clicked = ui.add(b).on_hover_text(h.info_hint).clicked();
    }
    clicked
}

/// Zwischenüberschrift (z. B. ein Programm unter „Alle Treffer“).
pub fn subhead(text: impl Into<String>) -> RichText {
    RichText::new(text).strong()
}

// ----------------------------------------------------------------------
// Suche

/// Suchfeld mit Lupe links (Bibliothek, Katalog und „Alles durchsuchen“).
pub fn search_edit(
    ui: &mut egui::Ui,
    text: &mut String,
    id: egui::Id,
    hint: &str,
) -> egui::Response {
    let resp = ui.add(
        egui::TextEdit::singleline(text)
            .id(id)
            .hint_text(hint)
            .margin(Margin {
                left: margin(4.5),
                right: margin(1.0),
                top: margin(1.0),
                bottom: margin(1.0),
            })
            .desired_width(f32::INFINITY),
    );
    let s = space(2.5);
    let icon_r = egui::Rect::from_min_size(
        egui::pos2(resp.rect.min.x + space(1.5), resp.rect.center().y - s / 2.0),
        egui::vec2(s, s),
    );
    crate::icons::paint(
        ui.painter(),
        icon_r,
        crate::icons::SUCHE,
        ui.visuals().weak_text_color(),
    );
    resp
}

/// Textschaltfläche in Akzentfarbe, die mit der Tastatur gewählt sein kann
/// (dann mit Rahmen): „Alle 7 anzeigen“, „starten und durchsuchen“.
pub fn choice_button(ui: &mut egui::Ui, text: &str, selected: bool) -> egui::Response {
    let t = RichText::new(text).color(col(pal(ui).accent));
    ui.add(
        egui::Button::new(t)
            .frame_when_inactive(selected)
            .selected(selected),
    )
}

/// Ein Treffer der Suche über alles.
pub struct HitRow<'a> {
    pub title: &'a str,
    /// Auszug (eine Zeile, darf leer sein).
    pub snippet: &'a str,
    /// Kleines Kennzeichen rechts (Art des Treffers).
    pub tag: Option<&'a str>,
    /// Mit der Tastatur gewählt.
    pub selected: bool,
}

/// Zeichnet einen Treffer: Titel, darunter der Auszug; rechts die Art.
/// Gewählt: Fläche und Akzentlinie links (wie in der Programmliste).
pub fn hit_row(ui: &mut egui::Ui, r: &HitRow<'_>) -> egui::Response {
    let p = pal(ui);
    let t = theme::builtin();
    let body = TextStyle::Body.resolve(ui.style());
    let small = FontId::new(t.font.size_small as f32, body.family.clone());
    let line_h = body.size * 1.25;
    let small_h = small.size * 1.25;
    let pad_y = space(1.0);
    let height = pad_y * 2.0 + line_h + if r.snippet.is_empty() { 0.0 } else { small_h };
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::click());
    let painter = ui.painter();
    if r.selected {
        painter.rect_filled(rect, radius(), col(p.surface));
        let bar =
            egui::Rect::from_min_size(rect.min, egui::vec2(line_width() * 3.0, rect.height()));
        painter.rect_filled(bar, 0.0, col(p.accent));
    } else if resp.hovered() {
        painter.rect_stroke(
            rect,
            radius(),
            Stroke::new(line_width(), col(p.line)),
            egui::StrokeKind::Inside,
        );
    } else {
        painter.hline(
            rect.x_range(),
            rect.max.y - line_width() / 2.0,
            Stroke::new(line_width(), col(p.line)),
        );
    }
    let pad_x = space(1.5);
    let mut right = rect.max.x - pad_x;
    if let Some(tag) = r.tag {
        let mono = FontId::new(small.size, TextStyle::Monospace.resolve(ui.style()).family);
        let g = painter.layout_no_wrap(tag.to_owned(), mono, col(p.muted));
        right -= g.size().x;
        painter.galley(
            egui::pos2(right, rect.min.y + pad_y + (line_h - g.size().y) / 2.0),
            g,
            col(p.muted),
        );
        right -= space(1.5);
    }
    let left = rect.min.x + pad_x;
    let line = |text: &str, font: FontId, ink: Color32, max_w: f32| {
        let job = egui::text::LayoutJob {
            wrap: egui::text::TextWrapping::truncate_at_width(max_w.max(space(2.0))),
            ..egui::text::LayoutJob::simple_singleline(text.to_owned(), font, ink)
        };
        painter.layout_job(job)
    };
    let title = line(r.title, body, col(p.text), right - left);
    painter.galley(egui::pos2(left, rect.min.y + pad_y), title, col(p.text));
    if !r.snippet.is_empty() {
        let g = line(r.snippet, small, col(p.muted), rect.max.x - pad_x - left);
        painter.galley(
            egui::pos2(left, rect.min.y + pad_y + line_h),
            g,
            col(p.muted),
        );
    }
    resp
}
