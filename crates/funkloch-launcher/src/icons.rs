//! Strich-Symbole des Designs „Topografie“ (Wiki, Karte, KI, Notizen, Brett, Vorsorge, Übersetzer, Sprache, Freigabe,
//! Bibliothek, Katalog, Bereitschaft, Stick, Einstellungen, Suche, Logo).
//!
//! Die Symbole stehen als SVG-Pfade (wie in der Designvorlage) im Code. Ein
//! kleiner Leser versteht genau die Befehle, die sie benutzen (M, L, H, V, A, Z,
//! groß und klein); Bögen werden in kurze Strecken zerlegt. Gezeichnet wird mit
//! dem egui-Painter als Linienzug – egui rastert erst beim Zeichnen, darum sind
//! die Symbole bei jeder Skalierung scharf. Keine neue Abhängigkeit.

use eframe::egui::{self, pos2, Color32, Pos2, Rect, Shape, Stroke, Vec2};

/// Ein Symbol: Pfad und Größe seines Koordinatenraums (Kantenlänge).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Icon {
    path: &'static str,
    /// Kantenlänge des Koordinatenraums (24 für die Bereichssymbole).
    units: u8,
    /// Strichstärke im Koordinatenraum.
    stroke_tenths: u8,
}

const fn icon(path: &'static str) -> Icon {
    Icon {
        path,
        units: 24,
        stroke_tenths: 18,
    }
}

pub const WIKI: Icon = icon("M5 4h11a3 3 0 0 1 3 3v13H8a3 3 0 0 1-3-3z M5 17a3 3 0 0 1 3-3h11");
pub const KARTE: Icon = icon("M9 4 3 6v14l6-2 6 2 6-2V4l-6 2-6-2z M9 4v14 M15 6v14");
pub const KI: Icon = icon("M4 5h16v11H10l-6 4z M8 9h8 M8 12h5");
pub const NOTIZEN: Icon = icon("M6 3h9l4 4v14H6z M15 3v4h4 M9 12h7 M9 16h7");
/// Brett: Tafel mit Pinnnadel und Zeilen (im selben Strichstil ergänzt).
pub const BRETT: Icon = icon("M4 6h16v14H4z M12 3v5 M8 12h8 M8 16h5");
/// Vorsorge: Vorratskiste mit Deckel und Griff (nicht das Schild der Bereitschaft).
pub const VORSORGE: Icon = icon("M3 9h18v11H3z M3 9l3-5h12l3 5 M10 13h4");
/// Übersetzer: Schriftzeichen links, „A“ rechts (Vorschlag aus docs/uebersetzer.md,
/// gleicher Pfad im Kopf der Übersetzer-Seite und auf der Freigabe-Startseite).
pub const UEBERSETZER: Icon =
    icon("M3 5h9 M7.5 3v2 M5 5c1 4 4 7 7 8 M10 5c-1 4-4 7-6 8 M12 21l4.5-10 4.5 10 M13.5 18h6");
/// Sprache: Mikrofon (Kapsel, Bügel, Fuß) zwischen Schallwellen für Spracheingabe und Vorlesen
/// (gleicher Pfad auf der Freigabe-Startseite).
pub const SPRACHE: Icon = icon("M9 3.5a3 3 0 0 1 6 0v7a3 3 0 0 1-6 0z M6 11a6 6 0 0 0 12 0 M12 17v3.5 M9 20.5h6 M3.5 8a5 5 0 0 0 0 6 M20.5 8a5 5 0 0 1 0 6");
pub const FREIGABE: Icon = icon("M3 10a13 13 0 0 1 18 0 M6.5 13.5a8 8 0 0 1 11 0 M12 18h.01");
pub const BIBLIOTHEK: Icon = icon("M4 4h5v16H4z M10 4h5v16h-5z M16.5 6l3.5-1 3 14-3.5 1z");
pub const KATALOG: Icon = icon("M4 4h7v7H4z M13 4h7v7h-7z M4 13h7v7H4z M13 13h7v7h-7z");
/// Quellen: Ordner (nicht in der Vorlage; im selben Strichstil ergänzt).
pub const QUELLEN: Icon = icon("M3 6h6l2 2h10v11H3z M3 10h18");
/// Bereitschaft: Haken im Schild (nicht in der Vorlage; im selben Strichstil ergänzt).
pub const BEREIT: Icon = icon("M12 3 19 6v6l-2 4-5 5-5-5-2-4V6z M8.5 12l2.5 2.5 4.5-5");
pub const STICK: Icon = icon("M9 9h6v12H9z M10 9V4h4v5 M11.5 6.5h1");
pub const EINSTELLUNGEN: Icon = icon(
    "M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z M12 3v3 M12 18v3 M3 12h3 M18 12h3 \
     M5.6 5.6l2.1 2.1 M16.3 16.3l2.1 2.1 M5.6 18.4l2.1-2.1 M16.3 7.7l2.1-2.1",
);
/// Suche (Vorlage: 20er-Raum).
pub const SUCHE: Icon = Icon {
    path: "M9 3a6 6 0 1 0 0 12 6 6 0 0 0 0-12z M13.5 13.5 17 17",
    units: 20,
    stroke_tenths: 18,
};
/// Logo „Funkloch“: Funkwellen, durchgestrichen (Vorlage: 64er-Raum, Strich 4).
pub const LOGO: Icon = Icon {
    path: "M12 28a28 28 0 0 1 40 0 M20 37a16 16 0 0 1 24 0 M10 56L54 8 M32 46h.01",
    units: 64,
    stroke_tenths: 40,
};

/// Symbol zu einer Modulkennung (unbekannt: Katalog-Kacheln).
pub fn for_module(id: &str) -> Icon {
    match id {
        "funkloch-wiki" => WIKI,
        "funkloch-karte" => KARTE,
        "funkloch-ki" => KI,
        "funkloch-notizen" => NOTIZEN,
        "funkloch-brett" => BRETT,
        "funkloch-vorsorge" => VORSORGE,
        "funkloch-uebersetzer" => UEBERSETZER,
        "funkloch-sprache" => SPRACHE,
        "funkloch-freigabe" => FREIGABE,
        _ => KATALOG,
    }
}

/// Zeichnet `icon` in das Quadrat `rect` in der Farbe `color`.
pub fn paint(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let scale = rect.width().min(rect.height()) / icon.units as f32;
    let origin = rect.center() - Vec2::splat(icon.units as f32 * scale / 2.0);
    let width = icon.stroke_tenths as f32 / 10.0 * scale;
    let stroke = Stroke::new(width, color);
    for sub in parse(icon.path) {
        let pts: Vec<Pos2> = sub
            .points
            .iter()
            .map(|p| origin + p.to_vec2() * scale)
            .collect();
        let len: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
        if len < width * 0.5 {
            // Punkt (z. B. `h.01`): runde Kappe als Kreis.
            painter.circle_filled(pts[0], width / 2.0, color);
        } else if sub.closed {
            painter.add(Shape::closed_line(pts, stroke));
        } else {
            painter.add(Shape::line(pts, stroke));
        }
    }
}

/// Belegt ein Quadrat der Kantenlänge `size` und zeichnet `icon` hinein.
pub fn show(ui: &mut egui::Ui, icon: Icon, size: f32, color: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    paint(ui.painter(), rect, icon, color);
    resp
}

/// Ein Teilpfad als Punktfolge im Koordinatenraum des Symbols.
#[derive(Debug, Default)]
struct Sub {
    points: Vec<Pos2>,
    closed: bool,
}

/// Zerlegt die Pfadbeschreibung in Zahlen und Befehle.
fn tokens(d: &str) -> Vec<Tok> {
    let mut out = Vec::new();
    let b = d.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i] as char;
        if c.is_ascii_alphabetic() {
            out.push(Tok::Cmd(c));
            i += 1;
        } else if c == '-' || c == '.' || c.is_ascii_digit() {
            let start = i;
            i += 1;
            let mut dot = c == '.';
            while i < b.len() {
                let n = b[i] as char;
                if n.is_ascii_digit() {
                    i += 1;
                } else if n == '.' && !dot {
                    dot = true;
                    i += 1;
                } else {
                    break;
                }
            }
            out.push(Tok::Num(d[start..i].parse().unwrap_or(0.0)));
        } else {
            i += 1;
        }
    }
    out
}

#[derive(Debug, Clone, Copy)]
enum Tok {
    Cmd(char),
    Num(f32),
}

fn parse(d: &str) -> Vec<Sub> {
    let toks = tokens(d);
    let mut subs: Vec<Sub> = Vec::new();
    let mut cur = Sub::default();
    let (mut p, mut start) = (Pos2::ZERO, Pos2::ZERO);
    let mut cmd = 'M';
    let mut i = 0;
    let nums = |i: &mut usize, n: usize| -> Option<Vec<f32>> {
        let mut v = Vec::with_capacity(n);
        while v.len() < n {
            match toks.get(*i) {
                Some(Tok::Num(x)) => {
                    v.push(*x);
                    *i += 1;
                }
                _ => return None,
            }
        }
        Some(v)
    };
    while i < toks.len() {
        if let Tok::Cmd(c) = toks[i] {
            cmd = c;
            i += 1;
            if c == 'z' || c == 'Z' {
                cur.closed = true;
                p = start;
                subs.push(std::mem::take(&mut cur));
                continue;
            }
        }
        let rel = cmd.is_ascii_lowercase();
        if cur.points.is_empty() && !matches!(cmd, 'M' | 'm') {
            // Nach Z ohne neues M geht es am Startpunkt weiter.
            cur.points.push(p);
        }
        let base = if rel { p.to_vec2() } else { Vec2::ZERO };
        match cmd.to_ascii_uppercase() {
            'M' => {
                let Some(v) = nums(&mut i, 2) else { break };
                if !cur.points.is_empty() {
                    subs.push(std::mem::take(&mut cur));
                }
                p = pos2(v[0], v[1]) + base;
                start = p;
                cur.points.push(p);
                // Weitere Koordinatenpaare nach M sind Linien.
                cmd = if rel { 'l' } else { 'L' };
            }
            'L' => {
                let Some(v) = nums(&mut i, 2) else { break };
                p = pos2(v[0], v[1]) + base;
                cur.points.push(p);
            }
            'H' => {
                let Some(v) = nums(&mut i, 1) else { break };
                p.x = v[0] + base.x;
                cur.points.push(p);
            }
            'V' => {
                let Some(v) = nums(&mut i, 1) else { break };
                p.y = v[0] + base.y;
                cur.points.push(p);
            }
            'A' => {
                let Some(v) = nums(&mut i, 7) else { break };
                let end = pos2(v[5], v[6]) + base;
                arc(
                    &mut cur.points,
                    p,
                    end,
                    v[0],
                    v[1],
                    v[2],
                    v[3] != 0.0,
                    v[4] != 0.0,
                );
                p = end;
            }
            'C' => {
                let Some(v) = nums(&mut i, 6) else { break };
                let (c1, c2) = (pos2(v[0], v[1]) + base, pos2(v[2], v[3]) + base);
                let end = pos2(v[4], v[5]) + base;
                // Kubische Bézierkurve in 16 Strecken (die Symbole sind klein).
                for j in 1..=16 {
                    let t = j as f32 / 16.0;
                    let u = 1.0 - t;
                    let q = p.to_vec2() * (u * u * u)
                        + c1.to_vec2() * (3.0 * u * u * t)
                        + c2.to_vec2() * (3.0 * u * t * t)
                        + end.to_vec2() * (t * t * t);
                    cur.points.push(q.to_pos2());
                }
                p = end;
            }
            _ => break,
        }
    }
    if !cur.points.is_empty() {
        subs.push(cur);
    }
    subs.retain(|s| s.points.len() > 1);
    subs
}

/// Hängt einen elliptischen Bogen (SVG-Endpunktform) als Strecken an
/// (Umrechnung in die Mittelpunktform nach SVG 1.1, Anhang F.6.5).
#[allow(clippy::too_many_arguments)]
fn arc(
    out: &mut Vec<Pos2>,
    a: Pos2,
    b: Pos2,
    rx: f32,
    ry: f32,
    rot_deg: f32,
    large: bool,
    sweep: bool,
) {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx == 0.0 || ry == 0.0 || a == b {
        out.push(b);
        return;
    }
    let phi = rot_deg.to_radians();
    let (s, c) = phi.sin_cos();
    let dx = (a.x - b.x) / 2.0;
    let dy = (a.y - b.y) / 2.0;
    let x1 = c * dx + s * dy;
    let y1 = -s * dx + c * dy;
    let lam = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lam > 1.0 {
        rx *= lam.sqrt();
        ry *= lam.sqrt();
    }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut k = (num / den).max(0.0).sqrt();
    if large == sweep {
        k = -k;
    }
    let cx1 = k * rx * y1 / ry;
    let cy1 = -k * ry * x1 / rx;
    let cx = c * cx1 - s * cy1 + (a.x + b.x) / 2.0;
    let cy = s * cx1 + c * cy1 + (a.y + b.y) / 2.0;
    let ang = |ux: f32, uy: f32| uy.atan2(ux);
    let t1 = ang((x1 - cx1) / rx, (y1 - cy1) / ry);
    let t2 = ang((-x1 - cx1) / rx, (-y1 - cy1) / ry);
    let mut dt = t2 - t1;
    let tau = std::f32::consts::TAU;
    if sweep && dt < 0.0 {
        dt += tau;
    } else if !sweep && dt > 0.0 {
        dt -= tau;
    }
    // Feine Stückelung: höchstens ~6° je Strecke.
    let n = ((dt.abs() / 0.1).ceil() as usize).max(2);
    for j in 1..=n {
        let t = t1 + dt * j as f32 / n as f32;
        let (st, ct) = t.sin_cos();
        let x = rx * ct;
        let y = ry * st;
        out.push(pos2(c * x - s * y + cx, s * x + c * y + cy));
    }
    // Genau auf dem Endpunkt enden.
    if let Some(last) = out.last_mut() {
        *last = b;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alle_symbole_lesbar() {
        for icon in [
            WIKI,
            KARTE,
            KI,
            NOTIZEN,
            BRETT,
            VORSORGE,
            UEBERSETZER,
            SPRACHE,
            FREIGABE,
            BIBLIOTHEK,
            KATALOG,
            STICK,
            QUELLEN,
            EINSTELLUNGEN,
            SUCHE,
            LOGO,
        ] {
            let subs = parse(icon.path);
            assert!(!subs.is_empty(), "{}", icon.path);
            for s in &subs {
                for p in &s.points {
                    let u = icon.units as f32;
                    assert!(
                        (-0.5..=u + 0.5).contains(&p.x) && (-0.5..=u + 0.5).contains(&p.y),
                        "{} außerhalb: {p:?}",
                        icon.path
                    );
                }
            }
        }
    }

    #[test]
    fn karte_hat_drei_teilpfade() {
        let subs = parse(KARTE.path);
        assert_eq!(subs.len(), 3);
        assert!(subs[0].closed);
        assert_eq!(subs[0].points[1], pos2(3.0, 6.0));
    }

    #[test]
    fn kreis_aus_zwei_boegen() {
        // Einstellungen: Kreis um (12, 12) mit Radius 3.
        let subs = parse(EINSTELLUNGEN.path);
        for p in &subs[0].points {
            assert!((p.distance(pos2(12.0, 12.0)) - 3.0).abs() < 0.01, "{p:?}");
        }
    }

    #[test]
    fn punkt_bleibt_punkt() {
        let subs = parse(FREIGABE.path);
        let dot = subs.last().unwrap();
        assert_eq!(dot.points.len(), 2);
        assert!(dot.points[0].distance(dot.points[1]) < 0.1);
    }

    #[test]
    fn uebersetzer_mit_kurven() {
        let subs = parse(UEBERSETZER.path);
        // Strich, Haken, zwei Kurven, „A“ (zwei Schenkel), Querstrich.
        assert_eq!(subs.len(), 6);
        // Kurve „c1 4 4 7 7 8“ ab (5, 5) endet genau bei (12, 13).
        let kurve = &subs[2];
        assert_eq!(kurve.points.len(), 17);
        assert!(kurve.points.last().unwrap().distance(pos2(12.0, 13.0)) < 1e-4);
        // „A“: (12, 21) → (16.5, 11) → (21, 21).
        assert_eq!(
            subs[4].points,
            [pos2(12.0, 21.0), pos2(16.5, 11.0), pos2(21.0, 21.0)]
        );
    }
}
