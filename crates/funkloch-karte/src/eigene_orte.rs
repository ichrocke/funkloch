//! Eigene Orte: Punkte mit Name und Notiz (Treffpunkt, Wasserstelle, Lager …),
//! gespeichert als GeoJSON im Datenordner (`<daten>/eigene-orte.geojson`), von
//! Hand lesbar und änderbar. Export und Import als GPX-Wegpunkte.
//!
//! Sicherheit: Namen und Notizen sind fremde Eingaben – sie werden auf Länge
//! begrenzt, Steuerzeichen fallen weg, und sie gehen nur als Text (JSON bzw.
//! maskiertes XML) hinaus. Eine Datei, die sich nicht lesen lässt, wird nie
//! überschrieben: Dann ist Schreiben gesperrt, bis jemand sie repariert oder
//! entfernt. Der GPX-Leser ist absichtlich einfach (kein XML-Parser, keine
//! DTD, keine Entitäten außer den fünf vordefinierten und Zeichenreferenzen).

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use serde_json::{json, Value};

/// Dateiname im Datenordner.
pub const DATEI: &str = "eigene-orte.geojson";
/// Höchstlänge eines Namens (Zeichen).
pub const MAX_NAME: usize = 80;
/// Höchstlänge einer Notiz (Zeichen).
pub const MAX_NOTIZ: usize = 500;
/// Höchstens so viele eigene Orte.
pub const MAX_ORTE: usize = 2000;
/// Größte GPX-Datei beim Import (Bytes).
pub const MAX_GPX: usize = 1024 * 1024;

/// Ein eigener Ort.
#[derive(Debug, Clone, PartialEq)]
pub struct Ort {
    /// Kennung (fortlaufend, in der Datei gespeichert).
    pub id: u64,
    /// Name.
    pub name: String,
    /// Notiz (darf leer sein).
    pub notiz: String,
    /// Breite.
    pub lat: f64,
    /// Länge.
    pub lon: f64,
}

/// Warum etwas nicht ging.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fehler {
    /// Kein Datenordner: eigene Orte gibt es nicht.
    KeinOrdner,
    /// Die Datei ist kaputt; sie wird nicht überschrieben.
    DateiKaputt(String),
    /// Eingabe ungültig (Name leer, Koordinate falsch …).
    Ungueltig(&'static str),
    /// Nicht gefunden.
    NichtGefunden,
    /// Zu viele Orte.
    ZuViele,
    /// Schreiben fehlgeschlagen.
    Schreiben(String),
}

/// Bereinigt einen Text: Steuerzeichen raus (in Notizen bleiben Zeilenumbrüche),
/// Leerraum an den Enden weg, auf `max` Zeichen gekürzt.
pub fn bereinigen(s: &str, max: usize, zeilen: bool) -> String {
    let t: String = s
        .chars()
        .filter(|c| !c.is_control() || (zeilen && *c == '\n'))
        .filter(|c| !matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'))
        .collect();
    t.trim()
        .chars()
        .take(max)
        .collect::<String>()
        .trim()
        .to_string()
}

fn koordinate_ok(lat: f64, lon: f64) -> bool {
    lat.is_finite() && lon.is_finite() && lat.abs() <= 90.0 && lon.abs() <= 180.0
}

/// Der Bestand (thread-sicher).
pub struct EigeneOrte {
    datei: Option<PathBuf>,
    zustand: Mutex<Zustand>,
}

struct Zustand {
    orte: Vec<Ort>,
    naechste_id: u64,
    kaputt: Option<String>,
}

impl EigeneOrte {
    /// Öffnet den Bestand im Datenordner (ohne Ordner: nicht verfügbar).
    pub fn oeffnen(daten: Option<&Path>) -> Self {
        let datei = daten.map(|d| d.join(DATEI));
        let mut z = Zustand {
            orte: Vec::new(),
            naechste_id: 1,
            kaputt: None,
        };
        if let Some(p) = &datei {
            match fs::read(p) {
                Ok(b) => match lesen_geojson(&b) {
                    Ok(orte) => {
                        z.naechste_id = orte.iter().map(|o| o.id).max().unwrap_or(0) + 1;
                        z.orte = orte;
                    }
                    Err(e) => z.kaputt = Some(e),
                },
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => z.kaputt = Some(e.to_string()),
            }
        }
        EigeneOrte {
            datei,
            zustand: Mutex::new(z),
        }
    }

    /// Gibt es einen Datenordner?
    pub fn verfuegbar(&self) -> bool {
        self.datei.is_some()
    }

    fn sperre(&self) -> std::sync::MutexGuard<'_, Zustand> {
        self.zustand.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Alle Orte (Kopie) und ggf. der Grund, warum die Datei nicht lesbar ist.
    pub fn alle(&self) -> (Vec<Ort>, Option<String>) {
        let z = self.sperre();
        (z.orte.clone(), z.kaputt.clone())
    }

    /// Orte, deren Name (oder Notiz) den Suchtext enthält (ohne Groß/klein).
    pub fn suchen(&self, q: &str, max: usize) -> Vec<Ort> {
        let q = q.trim().to_lowercase();
        if q.chars().count() < 2 {
            return Vec::new();
        }
        let z = self.sperre();
        let mut v: Vec<(u8, &Ort)> = z
            .orte
            .iter()
            .filter_map(|o| {
                let n = o.name.to_lowercase();
                if n.starts_with(&q) {
                    Some((0, o))
                } else if n.contains(&q) {
                    Some((1, o))
                } else if o.notiz.to_lowercase().contains(&q) {
                    Some((2, o))
                } else {
                    None
                }
            })
            .collect();
        v.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));
        v.into_iter().take(max).map(|(_, o)| o.clone()).collect()
    }

    fn pruefen_schreiben(&self, z: &Zustand) -> Result<PathBuf, Fehler> {
        let Some(p) = &self.datei else {
            return Err(Fehler::KeinOrdner);
        };
        if let Some(k) = &z.kaputt {
            return Err(Fehler::DateiKaputt(k.clone()));
        }
        Ok(p.clone())
    }

    /// Neuer Ort; gibt ihn zurück.
    pub fn neu(&self, name: &str, notiz: &str, lat: f64, lon: f64) -> Result<Ort, Fehler> {
        let mut z = self.sperre();
        let p = self.pruefen_schreiben(&z)?;
        let o = neuer_ort(&mut z, name, notiz, lat, lon)?;
        speichern(&p, &z.orte).map_err(|e| {
            z.orte.pop();
            Fehler::Schreiben(e.to_string())
        })?;
        Ok(o)
    }

    /// Name und Notiz ändern (Umbenennen).
    pub fn aendern(&self, id: u64, name: &str, notiz: &str) -> Result<Ort, Fehler> {
        let mut z = self.sperre();
        let p = self.pruefen_schreiben(&z)?;
        let name = bereinigen(name, MAX_NAME, false);
        if name.is_empty() {
            return Err(Fehler::Ungueltig("name"));
        }
        let notiz = bereinigen(notiz, MAX_NOTIZ, true);
        let i = z
            .orte
            .iter()
            .position(|o| o.id == id)
            .ok_or(Fehler::NichtGefunden)?;
        let alt = z.orte[i].clone();
        z.orte[i].name = name;
        z.orte[i].notiz = notiz;
        if let Err(e) = speichern(&p, &z.orte) {
            z.orte[i] = alt;
            return Err(Fehler::Schreiben(e.to_string()));
        }
        Ok(z.orte[i].clone())
    }

    /// Ort entfernen.
    pub fn entfernen(&self, id: u64) -> Result<(), Fehler> {
        let mut z = self.sperre();
        let p = self.pruefen_schreiben(&z)?;
        let i = z
            .orte
            .iter()
            .position(|o| o.id == id)
            .ok_or(Fehler::NichtGefunden)?;
        let alt = z.orte.remove(i);
        if let Err(e) = speichern(&p, &z.orte) {
            z.orte.insert(i, alt);
            return Err(Fehler::Schreiben(e.to_string()));
        }
        Ok(())
    }

    /// GPX-Wegpunkte übernehmen. Gleicher Name an gleicher Stelle (auf
    /// ~1 m) wird übersprungen. Gibt (übernommen, übersprungen) zurück.
    pub fn importieren(&self, wpts: &[Ort]) -> Result<(usize, usize), Fehler> {
        let mut z = self.sperre();
        let p = self.pruefen_schreiben(&z)?;
        let vorher = z.orte.len();
        let id_vorher = z.naechste_id;
        let mut neu = 0;
        let mut weg = 0;
        for w in wpts {
            let doppelt = z.orte.iter().any(|o| {
                o.name == bereinigen(&w.name, MAX_NAME, false)
                    && (o.lat - w.lat).abs() < 1e-5
                    && (o.lon - w.lon).abs() < 1e-5
            });
            if doppelt {
                weg += 1;
                continue;
            }
            match neuer_ort(&mut z, &w.name, &w.notiz, w.lat, w.lon) {
                Ok(_) => neu += 1,
                Err(Fehler::ZuViele) => {
                    z.orte.truncate(vorher);
                    z.naechste_id = id_vorher;
                    return Err(Fehler::ZuViele);
                }
                Err(_) => weg += 1,
            }
        }
        if neu > 0 {
            if let Err(e) = speichern(&p, &z.orte) {
                z.orte.truncate(vorher);
                z.naechste_id = id_vorher;
                return Err(Fehler::Schreiben(e.to_string()));
            }
        }
        Ok((neu, weg))
    }
}

fn neuer_ort(z: &mut Zustand, name: &str, notiz: &str, lat: f64, lon: f64) -> Result<Ort, Fehler> {
    let name = bereinigen(name, MAX_NAME, false);
    if name.is_empty() {
        return Err(Fehler::Ungueltig("name"));
    }
    if !koordinate_ok(lat, lon) {
        return Err(Fehler::Ungueltig("koordinate"));
    }
    if z.orte.len() >= MAX_ORTE {
        return Err(Fehler::ZuViele);
    }
    let r = |x: f64| (x * 1e7).round() / 1e7;
    let o = Ort {
        id: z.naechste_id,
        name,
        notiz: bereinigen(notiz, MAX_NOTIZ, true),
        lat: r(lat),
        lon: r(lon),
    };
    z.naechste_id += 1;
    z.orte.push(o.clone());
    Ok(o)
}

/// GeoJSON-Datei lesen. Unbekannte Felder werden ignoriert; ein Eintrag ohne
/// gültige Koordinate oder Namen macht die Datei „kaputt“ (lieber melden als
/// beim nächsten Speichern still verlieren).
pub fn lesen_geojson(b: &[u8]) -> Result<Vec<Ort>, String> {
    let v: Value = serde_json::from_slice(b).map_err(|e| format!("kein gültiges JSON: {e}"))?;
    if v["type"] != "FeatureCollection" {
        return Err("keine FeatureCollection".into());
    }
    let features = v["features"].as_array().ok_or("„features“ fehlt")?;
    let mut out = Vec::new();
    let mut ids = std::collections::HashSet::new();
    let mut naechste = 1;
    for (i, f) in features.iter().enumerate() {
        let c = &f["geometry"]["coordinates"];
        let (Some(lon), Some(lat)) = (c[0].as_f64(), c[1].as_f64()) else {
            return Err(format!("Eintrag {}: Koordinaten fehlen", i + 1));
        };
        if f["geometry"]["type"] != "Point" || !koordinate_ok(lat, lon) {
            return Err(format!("Eintrag {}: kein gültiger Punkt", i + 1));
        }
        let p = &f["properties"];
        let name = bereinigen(p["name"].as_str().unwrap_or(""), MAX_NAME, false);
        if name.is_empty() {
            return Err(format!("Eintrag {}: Name fehlt", i + 1));
        }
        // Von Hand ergänzte Einträge ohne (oder mit doppelter) Kennung bekommen eine neue.
        let id = match p["id"].as_u64() {
            Some(id) if id > 0 && !ids.contains(&id) => id,
            _ => 0,
        };
        ids.insert(id);
        out.push(Ort {
            id,
            name,
            notiz: bereinigen(p["notiz"].as_str().unwrap_or(""), MAX_NOTIZ, true),
            lat,
            lon,
        });
        naechste = naechste.max(id + 1);
    }
    for o in out.iter_mut().filter(|o| o.id == 0) {
        o.id = naechste;
        naechste += 1;
    }
    if out.len() > MAX_ORTE {
        return Err(format!("mehr als {MAX_ORTE} Einträge"));
    }
    Ok(out)
}

/// GeoJSON-Text (eingerückt, eine Zeile je Wert – gut von Hand zu lesen).
pub fn geojson(orte: &[Ort]) -> String {
    let features: Vec<Value> = orte
        .iter()
        .map(|o| {
            json!({
                "type": "Feature",
                "geometry": { "type": "Point", "coordinates": [o.lon, o.lat] },
                "properties": { "id": o.id, "name": o.name, "notiz": o.notiz },
            })
        })
        .collect();
    let mut s = serde_json::to_string_pretty(&json!({
        "type": "FeatureCollection",
        "features": features,
    }))
    .expect("JSON");
    s.push('\n');
    s
}

static ZAEHLER: AtomicU64 = AtomicU64::new(0);

/// Atomar speichern (Temp-Datei im selben Ordner, dann umbenennen).
fn speichern(ziel: &Path, orte: &[Ort]) -> io::Result<()> {
    let ordner = ziel.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(ordner)?;
    let n = ZAEHLER.fetch_add(1, Ordering::Relaxed);
    let tmp = ordner.join(format!(".eigene-orte-{}-{n}.tmp", std::process::id()));
    let r = (|| {
        let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(geojson(orte).as_bytes())?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, ziel)
    })();
    if r.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    r
}

// ---------------------------------------------------------------------------
// GPX

/// Text für XML maskieren.
fn xml(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            c => o.push(c),
        }
    }
    o
}

/// GPX 1.1 mit allen eigenen Orten als Wegpunkte.
pub fn gpx(orte: &[Ort]) -> String {
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<gpx version=\"1.1\" creator=\"Funkloch Karte\" xmlns=\"http://www.topografix.com/GPX/1/1\">\n",
    );
    for o in orte {
        s.push_str(&format!(
            "  <wpt lat=\"{:.7}\" lon=\"{:.7}\">\n    <name>{}</name>\n",
            o.lat,
            o.lon,
            xml(&o.name)
        ));
        if !o.notiz.is_empty() {
            s.push_str(&format!("    <desc>{}</desc>\n", xml(&o.notiz)));
        }
        s.push_str("  </wpt>\n");
    }
    s.push_str("</gpx>\n");
    s
}

/// Warum eine GPX-Datei nicht gelesen wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpxFehler {
    /// Größer als [`MAX_GPX`].
    ZuGross,
    /// Kein UTF-8 oder kein `<gpx`.
    KeinGpx,
    /// DOCTYPE/ENTITY-Deklarationen (werden grundsätzlich abgelehnt).
    Deklaration,
    /// Mehr Wegpunkte als [`MAX_ORTE`].
    ZuViele,
}

/// Ersetzt die fünf vordefinierten XML-Entitäten und Zeichenreferenzen;
/// CDATA-Abschnitte werden unverändert übernommen. Unbekanntes `&…;` bleibt stehen.
fn xml_text(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix("<![CDATA[") {
            let (inhalt, danach) = r.split_once("]]>").unwrap_or((r, ""));
            out.push_str(inhalt);
            rest = danach;
        } else if rest.starts_with('&') {
            let ende = rest.find(';').filter(|&i| i <= 10);
            let ersatz = ende.and_then(|i| {
                let e = &rest[1..i];
                let c = match e {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    _ => {
                        let n = if let Some(h) =
                            e.strip_prefix("#x").or_else(|| e.strip_prefix("#X"))
                        {
                            u32::from_str_radix(h, 16).ok()
                        } else {
                            e.strip_prefix('#').and_then(|d| d.parse().ok())
                        };
                        n.and_then(char::from_u32)
                    }
                }?;
                Some((c, i + 1))
            });
            match ersatz {
                Some((c, len)) => {
                    out.push(c);
                    rest = &rest[len..];
                }
                None => {
                    out.push('&');
                    rest = &rest[1..];
                }
            }
        } else if rest.starts_with('<') {
            // Eingebettete Tags (z. B. <b>) fallen weg.
            match rest.find('>') {
                Some(i) => rest = &rest[i + 1..],
                None => rest = "",
            }
        } else {
            let i = rest.find(['&', '<']).unwrap_or(rest.len());
            out.push_str(&rest[..i]);
            rest = &rest[i..];
        }
    }
    out
}

/// Wert eines Attributs in einem Start-Tag (`lat="52.1"` oder `lat='52.1'`).
fn attribut(tag: &str, name: &str) -> Option<String> {
    let mut rest = tag;
    while let Some(i) = rest.find(name) {
        let vorher = rest[..i].chars().last();
        let danach = rest[i + name.len()..].trim_start();
        rest = &rest[i + name.len()..];
        if !vorher.is_some_and(char::is_whitespace) {
            continue;
        }
        let Some(wert) = danach.strip_prefix('=') else {
            continue;
        };
        let wert = wert.trim_start();
        let q = wert.chars().next()?;
        if q != '"' && q != '\'' {
            return None;
        }
        let ende = wert[1..].find(q)?;
        return Some(wert[1..1 + ende].to_string());
    }
    None
}

/// Inhalt des ersten Elements `<name>…</name>` (ohne Namensraum-Präfix).
fn element(inhalt: &str, name: &str) -> Option<String> {
    let start = format!("<{name}>");
    let ende = format!("</{name}>");
    let a = inhalt.find(&start)? + start.len();
    let b = inhalt[a..].find(&ende)? + a;
    Some(xml_text(&inhalt[a..b]))
}

/// Liest Wegpunkte (`<wpt lat lon>` mit `<name>` und `<desc>`, sonst nichts)
/// aus einer GPX-Datei. Wegpunkte ohne gültige Koordinate werden übersprungen,
/// ohne Namen heißen sie „Wegpunkt N“.
pub fn gpx_lesen(b: &[u8]) -> Result<Vec<Ort>, GpxFehler> {
    if b.len() > MAX_GPX {
        return Err(GpxFehler::ZuGross);
    }
    let s = std::str::from_utf8(b).map_err(|_| GpxFehler::KeinGpx)?;
    let s = s.strip_prefix('\u{FEFF}').unwrap_or(s);
    let gross = s.to_ascii_uppercase();
    if gross.contains("<!DOCTYPE") || gross.contains("<!ENTITY") {
        return Err(GpxFehler::Deklaration);
    }
    if !s.contains("<gpx") {
        return Err(GpxFehler::KeinGpx);
    }
    let mut out = Vec::new();
    let mut rest = s;
    let mut nr = 0;
    while let Some(i) = rest.find("<wpt") {
        rest = &rest[i + 4..];
        // „<wpt“ gefolgt von Leerraum, „>“ oder „/“ (nicht „<wptx“).
        if !rest.starts_with(|c: char| c.is_whitespace() || c == '>' || c == '/') {
            continue;
        }
        let Some(tag_ende) = rest.find('>') else {
            break;
        };
        let tag = &rest[..tag_ende];
        let leer = tag.ends_with('/');
        rest = &rest[tag_ende + 1..];
        let inhalt = if leer {
            ""
        } else {
            let e = rest.find("</wpt>").unwrap_or(rest.len());
            let inh = &rest[..e];
            rest = &rest[e..];
            inh
        };
        nr += 1;
        let zahl =
            |n: &str| attribut(&format!(" {tag}"), n).and_then(|v| v.trim().parse::<f64>().ok());
        let (Some(lat), Some(lon)) = (zahl("lat"), zahl("lon")) else {
            continue;
        };
        if !koordinate_ok(lat, lon) {
            continue;
        }
        if out.len() >= MAX_ORTE {
            return Err(GpxFehler::ZuViele);
        }
        let name = element(inhalt, "name")
            .map(|n| bereinigen(&n, MAX_NAME, false))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| format!("Wegpunkt {nr}"));
        let notiz = element(inhalt, "desc")
            .or_else(|| element(inhalt, "cmt"))
            .map(|n| bereinigen(&n, MAX_NOTIZ, true))
            .unwrap_or_default();
        out.push(Ort {
            id: 0,
            name,
            notiz,
            lat,
            lon,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anlegen_aendern_entfernen_und_datei() {
        let d = tempfile::tempdir().unwrap();
        let e = EigeneOrte::oeffnen(Some(d.path()));
        let a = e
            .neu(
                "  Treffpunkt\u{202E} ",
                "Am Brunnen\nhinter der Kirche\u{7}",
                52.02,
                8.53,
            )
            .unwrap();
        assert_eq!(a.name, "Treffpunkt");
        assert_eq!(a.notiz, "Am Brunnen\nhinter der Kirche");
        let b = e.neu("Wasserstelle", "", -33.5, 151.0).unwrap();
        assert_ne!(a.id, b.id);
        assert_eq!(e.neu("   ", "", 1.0, 1.0), Err(Fehler::Ungueltig("name")));
        assert_eq!(
            e.neu("x", "", 91.0, 1.0),
            Err(Fehler::Ungueltig("koordinate"))
        );
        let lang = "x".repeat(500);
        assert_eq!(
            e.neu(&lang, &lang.repeat(3), 1.0, 1.0).unwrap().name.len(),
            MAX_NAME
        );
        e.aendern(a.id, "Sammelplatz", "neu").unwrap();
        assert_eq!(e.aendern(999, "x", ""), Err(Fehler::NichtGefunden));
        e.entfernen(b.id).unwrap();
        assert_eq!(e.entfernen(b.id), Err(Fehler::NichtGefunden));
        // Datei von Hand lesbar und nach Neustart gleich
        let text = fs::read_to_string(d.path().join(DATEI)).unwrap();
        assert!(text.contains("\"name\": \"Sammelplatz\""), "{text}");
        let e2 = EigeneOrte::oeffnen(Some(d.path()));
        assert_eq!(e2.alle().0, e.alle().0);
        // Neue Kennung nach Neustart nicht doppelt
        let c = e2.neu("Lager", "", 50.0, 8.0).unwrap();
        assert!(e2.alle().0.iter().filter(|o| o.id == c.id).count() == 1);
        assert_eq!(e2.suchen("samm", 10)[0].name, "Sammelplatz");
        assert_eq!(e2.suchen("LAG", 10)[0].name, "Lager");
        assert!(e2.suchen("s", 10).is_empty());
    }

    #[test]
    fn kaputte_datei_wird_nicht_ueberschrieben() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join(DATEI);
        fs::write(&p, b"{ kaputt").unwrap();
        let e = EigeneOrte::oeffnen(Some(d.path()));
        assert!(e.alle().1.is_some());
        assert!(matches!(
            e.neu("x", "", 1.0, 1.0),
            Err(Fehler::DateiKaputt(_))
        ));
        assert!(matches!(e.importieren(&[]), Err(Fehler::DateiKaputt(_))));
        assert_eq!(fs::read(&p).unwrap(), b"{ kaputt");
        // Eintrag ohne Namen gilt auch als kaputt
        fs::write(&p, br#"{"type":"FeatureCollection","features":[{"type":"Feature","geometry":{"type":"Point","coordinates":[8,52]},"properties":{}}]}"#).unwrap();
        assert!(EigeneOrte::oeffnen(Some(d.path())).alle().1.is_some());
        // Von Hand ergänzt ohne Kennung: wird nummeriert
        fs::write(&p, br#"{"type":"FeatureCollection","features":[{"type":"Feature","geometry":{"type":"Point","coordinates":[8,52]},"properties":{"name":"A","id":3}},{"type":"Feature","geometry":{"type":"Point","coordinates":[9,53]},"properties":{"name":"B"}}]}"#).unwrap();
        let (orte, k) = EigeneOrte::oeffnen(Some(d.path())).alle();
        assert!(k.is_none());
        assert_eq!(orte.iter().map(|o| o.id).collect::<Vec<_>>(), vec![3, 4]);
        // Ohne Datenordner
        assert_eq!(
            EigeneOrte::oeffnen(None).neu("x", "", 1.0, 1.0),
            Err(Fehler::KeinOrdner)
        );
    }

    #[test]
    fn gpx_hin_und_zurueck() {
        let orte = vec![
            Ort {
                id: 1,
                name: "Brunnen <\"&'>".into(),
                notiz: "Zeile 1\nZeile 2".into(),
                lat: 52.0215,
                lon: 8.535,
            },
            Ort {
                id: 2,
                name: "Süd".into(),
                notiz: String::new(),
                lat: -33.5,
                lon: -70.25,
            },
        ];
        let g = gpx(&orte);
        assert!(g.contains("<name>Brunnen &lt;&quot;&amp;&apos;&gt;</name>"));
        let zurueck = gpx_lesen(g.as_bytes()).unwrap();
        assert_eq!(zurueck.len(), 2);
        assert_eq!(zurueck[0].name, orte[0].name);
        assert_eq!(zurueck[0].notiz, orte[0].notiz);
        assert_eq!((zurueck[1].lat, zurueck[1].lon), (-33.5, -70.25));
    }

    #[test]
    fn gpx_fremde_formen() {
        let g = r#"<?xml version="1.0"?>
<gpx xmlns="http://www.topografix.com/GPX/1/1" version="1.1">
 <metadata><name>Nicht ich</name></metadata>
 <wpt lon='8.5' lat='52.5'><ele>100</ele><name><![CDATA[Hütte <A>]]></name><cmt>Kommentar</cmt></wpt>
 <wpt lat="1" lon="2"/>
 <wpt lat="95" lon="2"><name>falsch</name></wpt>
 <wpt lat="x" lon="2"><name>auch falsch</name></wpt>
 <wptx lat="3" lon="3"><name>kein wpt</name></wptx>
 <wpt lat="3" lon="4"><name>A &#228; &#xE4; &unbekannt; <b>fett</b></name><desc>&lt;script&gt;</desc></wpt>
 <trk><name>Spur</name><trkseg><trkpt lat="1" lon="1"/></trkseg></trk>
</gpx>"#;
        let w = gpx_lesen(g.as_bytes()).unwrap();
        let namen: Vec<_> = w.iter().map(|o| o.name.as_str()).collect();
        assert_eq!(
            namen,
            vec!["Hütte <A>", "Wegpunkt 2", "A ä ä &unbekannt; fett"]
        );
        assert_eq!(w[0].notiz, "Kommentar");
        assert_eq!(w[2].notiz, "<script>");
    }

    #[test]
    fn gpx_boesartig_und_kaputt() {
        // Entity-Deklarationen (XXE, „Billion Laughs“) werden grundsätzlich abgelehnt.
        let xxe = br#"<?xml version="1.0"?><!DOCTYPE gpx [<!ENTITY x SYSTEM "file:///etc/passwd">]><gpx><wpt lat="1" lon="1"><name>&x;</name></wpt></gpx>"#;
        assert_eq!(gpx_lesen(xxe), Err(GpxFehler::Deklaration));
        let lol = br#"<!doctype gpx [<!entity a "aaaa"><!entity b "&a;&a;&a;">]><gpx/>"#;
        assert_eq!(gpx_lesen(lol), Err(GpxFehler::Deklaration));
        assert_eq!(gpx_lesen(&vec![b' '; MAX_GPX + 1]), Err(GpxFehler::ZuGross));
        assert_eq!(gpx_lesen(b"\xff\xfe<gpx>"), Err(GpxFehler::KeinGpx));
        assert_eq!(gpx_lesen(b"<html></html>"), Err(GpxFehler::KeinGpx));
        // Abgeschnittene Datei: kein Absturz
        assert_eq!(
            gpx_lesen(b"<gpx><wpt lat=\"1\" lon=\"2\"><name>A")
                .unwrap()
                .len(),
            1
        );
        assert_eq!(gpx_lesen(b"<gpx><wpt lat=\"1").unwrap().len(), 0);
        assert_eq!(
            gpx_lesen(b"<gpx><wpt lat=\"1\" lon=\"2\"><name>&#xFFFFFFFF;&#0;</name></wpt></gpx>")
                .unwrap()[0]
                .name,
            "&#xFFFFFFFF;"
        );
        // Zu viele Wegpunkte
        let viele = format!(
            "<gpx>{}</gpx>",
            "<wpt lat=\"1\" lon=\"1\"/>".repeat(MAX_ORTE + 1)
        );
        assert_eq!(gpx_lesen(viele.as_bytes()), Err(GpxFehler::ZuViele));
    }

    #[test]
    fn import_ueberspringt_doppelte() {
        let d = tempfile::tempdir().unwrap();
        let e = EigeneOrte::oeffnen(Some(d.path()));
        let w = gpx_lesen(b"<gpx><wpt lat=\"1\" lon=\"2\"><name>A</name></wpt><wpt lat=\"3\" lon=\"4\"><name>B</name></wpt></gpx>").unwrap();
        assert_eq!(e.importieren(&w).unwrap(), (2, 0));
        assert_eq!(e.importieren(&w).unwrap(), (0, 2));
        assert_eq!(e.alle().0.len(), 2);
    }
}
