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
    egui::vec2(space(22.0), space(5.0))
}

/// Breite für eine Hauptaktion rechts in einer Zeile.
pub fn one_action() -> f32 {
    big_button().x
}

/// Breite für Hauptaktion plus Nebenaktion rechts in einer Zeile.
pub fn two_actions() -> f32 {
    big_button().x + space(13.0)
}

/// Größte Breite des Inhalts (Webseite: `content_max`).
pub fn content_max() -> f32 {
    theme::builtin().shape.content_max as f32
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
    let t = theme::builtin();
    for (mode, p) in [(Mode::Light, &t.light), (Mode::Dark, &t.dark)] {
        ctx.set_visuals_of(mode, visuals(p, mode == Mode::Dark));
    }
    ctx.all_styles_mut(|style| {
        let font = |px: u32, family| FontId::new(px as f32, family);
        style.text_styles = [
            (
                TextStyle::Heading,
                font(t.font.size_h1, FontFamily::Proportional),
            ),
            (
                TextStyle::Body,
                font(t.font.size_body, FontFamily::Proportional),
            ),
            (
                TextStyle::Button,
                font(t.font.size_body, FontFamily::Proportional),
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
    RichText::new(text).size(theme::builtin().font.size_h2 as f32)
}

/// Wert in Festbreite, gedämpft (Größen, Versionen, Lizenzen, Pfade).
pub fn value(text: impl Into<String>) -> RichText {
    RichText::new(text).monospace().weak()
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

/// Innenabstand des Inhalts einer Leiste; fluchtet mit der Inhaltsspalte.
pub fn bar_frame(ui: &egui::Ui) -> egui::Frame {
    let side = ((ui.available_width() - content_max()) / 2.0).max(space(2.0));
    egui::Frame::new().inner_margin(Margin::symmetric(
        side.round().min(127.0) as i8,
        margin(1.0),
    ))
}

/// Rahmen des Hauptbereichs; der Inhalt wird mittig auf `content_max` begrenzt.
pub fn central_frame(ui: &egui::Ui) -> egui::Frame {
    let side = ((ui.available_width() - content_max()) / 2.0).max(space(2.0));
    egui::Frame::new()
        .fill(col(pal(ui).bg))
        .inner_margin(Margin {
            left: side.round().min(127.0) as i8,
            right: side.round().min(127.0) as i8,
            top: margin(3.0),
            bottom: margin(2.0),
        })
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
    /// Leiser Hinweis (z. B. offline).
    Quiet,
    /// Fehler.
    Error,
}

/// Hinweisfeld mit Balken links (wie `.status` auf der Webseite).
pub fn notice(ui: &mut egui::Ui, tone: Tone, add: impl FnOnce(&mut egui::Ui)) {
    let p = pal(ui);
    let bar = col(match tone {
        Tone::Normal => p.text,
        Tone::Quiet => p.muted,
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

// ----------------------------------------------------------------------
// Schaltflächen

/// Hauptaktion (blau). Nicht verfügbar: schlichte, abgeblendete Umrandung.
pub fn primary(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    let p = pal(ui);
    let button = if enabled {
        egui::Button::new(RichText::new(text).color(col(p.on_accent)))
            .fill(col(p.accent))
            .stroke(Stroke::new(line_width(), col(p.accent)))
    } else {
        egui::Button::new(text)
    };
    ui.add_enabled(enabled, button.min_size(big_button()))
}

/// Nebenaktion: schlicht umrandet.
pub fn secondary(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    ui.add_enabled(enabled, egui::Button::new(text))
}

/// Reiter: Text, aktiv mit Unterstreichung in Akzentfarbe.
pub fn tab(ui: &mut egui::Ui, selected: bool, text: &str) -> egui::Response {
    let p = pal(ui);
    let font = TextStyle::Body.resolve(ui.style());
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        font,
        if selected { col(p.text) } else { col(p.muted) },
    );
    let pad = space(2.0);
    let size = egui::vec2(galley.size().x + 2.0 * pad, space(4.0));
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let color = if selected || resp.hovered() {
        col(p.text)
    } else {
        col(p.muted)
    };
    ui.painter().galley(
        egui::pos2(rect.min.x + pad, rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
    if selected {
        let h = line_width() * 3.0;
        ui.painter().rect_filled(
            egui::Rect::from_min_max(egui::pos2(rect.min.x, rect.max.y - h), rect.max),
            0.0,
            col(p.accent),
        );
    }
    resp
}

// ----------------------------------------------------------------------
// Kartendetails

/// Teilstriche am oberen Fensterrand (wie ein Kartenrand).
pub fn ticks(ui: &mut egui::Ui) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), space(1.0)), Sense::hover());
    let color = col(pal(ui).line);
    let mut x = rect.min.x;
    while x < rect.max.x {
        ui.painter().line_segment(
            [
                egui::pos2(x + 0.5, rect.min.y),
                egui::pos2(x + 0.5, rect.max.y),
            ],
            Stroke::new(line_width(), color),
        );
        x += space(1.0);
    }
}

/// Maßstabsbalken als Trenner: vier Segmente, abwechselnd gefüllt und leer.
pub fn scale_bar(ui: &mut egui::Ui) {
    ui.add_space(space(1.0));
    let (rect, _) = ui.allocate_exact_size(egui::vec2(space(20.0), space(1.0)), Sense::hover());
    let ink = col(pal(ui).text);
    let seg = rect.width() / 4.0;
    for i in [0.0_f32, 2.0] {
        let r = egui::Rect::from_min_size(
            egui::pos2(rect.min.x + seg * i, rect.min.y),
            egui::vec2(seg, rect.height()),
        );
        ui.painter().rect_filled(r, 0.0, ink);
    }
    ui.painter().rect_stroke(
        rect,
        0.0,
        Stroke::new(line_width(), ink),
        egui::StrokeKind::Inside,
    );
    ui.add_space(space(2.0));
}

/// Statusmarke: gefülltes Quadrat = verbunden, leeres = nicht verbunden.
pub fn status_badge(ui: &mut egui::Ui, filled: bool, muted: bool, text: &str) -> egui::Response {
    let p = pal(ui);
    let ink = if muted { col(p.muted) } else { col(p.text) };
    egui::Frame::new()
        .fill(col(p.surface))
        .stroke(Stroke::new(line_width(), col(p.line)))
        .corner_radius(radius())
        .inner_margin(Margin::symmetric(margin(1.5), margin(0.5)))
        .show(ui, |ui| {
            let galley = ui.painter().layout_no_wrap(
                text.to_owned(),
                TextStyle::Body.resolve(ui.style()),
                ink,
            );
            let m = space(1.0);
            let size = egui::vec2(m * 2.0 + galley.size().x, galley.size().y);
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let marker = egui::Rect::from_center_size(
                egui::pos2(rect.min.x + m / 2.0, rect.center().y),
                egui::vec2(m, m),
            );
            if filled {
                ui.painter().rect_filled(marker, 0.0, ink);
            } else {
                ui.painter().rect_stroke(
                    marker,
                    0.0,
                    Stroke::new(line_width(), ink),
                    egui::StrokeKind::Inside,
                );
            }
            ui.painter()
                .galley(egui::pos2(rect.min.x + m * 2.0, rect.min.y), galley, ink);
        })
        .response
}

/// Fortschrittsbalken in Akzentfarbe.
pub fn progress(ui: &mut egui::Ui, frac: f32, text: Option<String>, animate: bool) {
    let mut bar = egui::ProgressBar::new(frac)
        .fill(col(pal(ui).accent))
        .animate(animate)
        .corner_radius(radius())
        .desired_height(space(3.0));
    if let Some(t) = text {
        bar = bar.text(t);
    }
    ui.add(bar);
}
