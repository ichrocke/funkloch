//! Ein Ordner, der nur lesend unter `/dateien/` angeboten wird.
//!
//! Sicherheit: nur GET/HEAD (prüft der Aufrufer); kein Pfad außerhalb des
//! Ordners (`..`, absolute Pfade, symbolische Links nach draußen); versteckte
//! Dateien (Name beginnt mit `.`) sind unsichtbar und nicht abrufbar; nur
//! normale Dateien und Ordner. Inhalte, die im Browser Skripte ausführen
//! könnten (HTML, SVG, XML), laufen in einer Sandbox ohne Ursprung bzw. werden
//! nur heruntergeladen.

use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use funkloch_core::i18n::Localizer;

use crate::seiten::{self, html};

/// Der freigegebene Ordner.
#[derive(Debug, Clone)]
pub struct Ordner {
    wurzel: PathBuf,
}

/// Ein Eintrag der Verzeichnisliste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Eintrag {
    /// Dateiname.
    pub name: String,
    /// Ordner?
    pub ordner: bool,
    /// Größe in Bytes (bei Ordnern 0).
    pub groesse: u64,
    /// Änderungszeit (Sekunden seit 1970, UTC).
    pub geaendert: Option<u64>,
}

/// Was unter einer Adresse liegt.
#[derive(Debug)]
pub enum Fund {
    /// Ein Ordner.
    Ordner(PathBuf),
    /// Eine Datei.
    Datei(PathBuf),
}

impl Ordner {
    /// Prüft den Ordner (muss existieren und ein Ordner sein).
    pub fn neu(p: &Path) -> Result<Self, String> {
        let wurzel = p
            .canonicalize()
            .map_err(|e| format!("--ordner {}: {e}", p.display()))?;
        if !wurzel.is_dir() {
            return Err(format!("--ordner {}: ist kein Ordner", p.display()));
        }
        Ok(Ordner { wurzel })
    }

    /// Sucht, was unter dem (noch prozentkodierten) Pfad nach `/dateien/`
    /// liegt. `None`, wenn es nicht existiert oder nicht erlaubt ist.
    pub fn finden(&self, roh: &str) -> Option<Fund> {
        let teile = pfad_teile(roh)?;
        let mut p = self.wurzel.clone();
        for t in &teile {
            p.push(t);
        }
        let echt = self.drinnen(&p)?;
        let meta = std::fs::metadata(&echt).ok()?;
        if meta.is_dir() {
            Some(Fund::Ordner(echt))
        } else if meta.is_file() {
            Some(Fund::Datei(echt))
        } else {
            None
        }
    }

    /// Löst symbolische Links auf und prüft, dass das Ziel im Ordner liegt
    /// und auf dem Weg dorthin nichts Verstecktes ist.
    fn drinnen(&self, p: &Path) -> Option<PathBuf> {
        let echt = p.canonicalize().ok()?;
        let rest = echt.strip_prefix(&self.wurzel).ok()?;
        for c in rest.components() {
            match c {
                Component::Normal(n) => {
                    if n.to_str().is_none_or(versteckt) {
                        return None;
                    }
                }
                _ => return None,
            }
        }
        Some(echt)
    }

    /// Inhalt eines Ordners: Ordner zuerst, dann nach Namen.
    pub fn liste(&self, ordner: &Path) -> Vec<Eintrag> {
        let mut out = Vec::new();
        let Ok(rd) = std::fs::read_dir(ordner) else {
            return out;
        };
        for e in rd.flatten() {
            let Some(name) = e.file_name().to_str().map(str::to_string) else {
                continue;
            };
            if versteckt(&name) || !name_ok(&name) {
                continue;
            }
            let Some(echt) = self.drinnen(&e.path()) else {
                continue;
            };
            let Ok(meta) = std::fs::metadata(&echt) else {
                continue;
            };
            if !meta.is_dir() && !meta.is_file() {
                continue;
            }
            out.push(Eintrag {
                name,
                ordner: meta.is_dir(),
                groesse: if meta.is_file() { meta.len() } else { 0 },
                geaendert: meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs()),
            });
        }
        out.sort_by(|a, b| {
            b.ordner
                .cmp(&a.ordner)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                .then_with(|| a.name.cmp(&b.name))
        });
        out
    }
}

fn versteckt(name: &str) -> bool {
    name.starts_with('.')
}

/// Erlaubte Namen: keine Steuerzeichen, keine Trenner, keine Laufwerks-
/// oder Stream-Angaben (Windows).
fn name_ok(n: &str) -> bool {
    !n.is_empty()
        && n != "."
        && n != ".."
        && !n
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | ':'))
}

/// Zerlegt den prozentkodierten Pfad in geprüfte Teile. Ein abschließender
/// `/` ist erlaubt, leere Teile sonst nicht.
pub fn pfad_teile(roh: &str) -> Option<Vec<String>> {
    let roh = roh.strip_suffix('/').unwrap_or(roh);
    if roh.is_empty() {
        return Some(Vec::new());
    }
    let mut out = Vec::new();
    for teil in roh.split('/') {
        let t = prozent_dekodieren(teil)?;
        if versteckt(&t) || !name_ok(&t) {
            return None;
        }
        out.push(t);
    }
    Some(out)
}

fn prozent_dekodieren(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Kodiert einen Namen für eine Adresse.
pub fn prozent_kodieren(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Wie eine Datei ausgeliefert wird.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Art {
    /// Medientyp.
    pub mime: &'static str,
    /// Nur herunterladen (nie im Browser öffnen).
    pub herunterladen: bool,
    /// In einer Sandbox ohne Skripte und ohne Ursprung anzeigen.
    pub sandbox: bool,
}

/// Bestimmt Medientyp und Auslieferung nach der Dateiendung.
pub fn art(name: &str) -> Art {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    let (mime, herunterladen) = match ext.as_str() {
        // Könnten im Browser Skripte ausführen: nur als Download.
        "html" | "htm" | "xhtml" | "shtml" => ("text/html; charset=utf-8", true),
        "xml" | "xsl" | "xslt" | "gpx" | "kml" => ("application/xml", true),
        "svg" | "svgz" => ("image/svg+xml", false),
        // Skripte und Stile nur als Text (nosniff verhindert Ausführung).
        "js" | "mjs" | "css" | "txt" | "md" | "csv" | "log" | "ini" | "toml" | "yaml" | "yml"
        | "rs" | "py" | "sh" => ("text/plain; charset=utf-8", false),
        "json" => ("application/json", false),
        "pdf" => ("application/pdf", false),
        "png" => ("image/png", false),
        "jpg" | "jpeg" => ("image/jpeg", false),
        "gif" => ("image/gif", false),
        "webp" => ("image/webp", false),
        "avif" => ("image/avif", false),
        "bmp" => ("image/bmp", false),
        "mp3" => ("audio/mpeg", false),
        "ogg" | "oga" | "opus" => ("audio/ogg", false),
        "wav" => ("audio/wav", false),
        "flac" => ("audio/flac", false),
        "m4a" => ("audio/mp4", false),
        "mp4" | "m4v" => ("video/mp4", false),
        "webm" => ("video/webm", false),
        "ogv" => ("video/ogg", false),
        "epub" => ("application/epub+zip", true),
        "zip" => ("application/zip", true),
        "gz" => ("application/gzip", true),
        "odt" => ("application/vnd.oasis.opendocument.text", true),
        "ods" => ("application/vnd.oasis.opendocument.spreadsheet", true),
        "docx" => (
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            true,
        ),
        "xlsx" => (
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            true,
        ),
        _ => ("application/octet-stream", true),
    };
    // PDF-Betrachter der Browser laufen nicht in einer Sandbox ohne Ursprung.
    let sandbox = mime != "application/pdf";
    Art {
        mime,
        herunterladen,
        sandbox,
    }
}

/// CSP für Dateien aus dem Ordner: eigener, leerer Ursprung, keine Skripte.
pub const CSP_DATEI: &str = "sandbox; default-src 'none'; img-src 'self' data:; \
media-src 'self'; style-src 'unsafe-inline'";

/// `Content-Disposition` für einen Download.
pub fn download_kopf(name: &str) -> String {
    let ascii: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() && c != '"' && c != '\\' || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!(
        "attachment; filename=\"{ascii}\"; filename*=UTF-8''{}",
        prozent_kodieren(name)
    )
}

/// ETag aus Größe und Änderungszeit.
pub fn etag(meta: &std::fs::Metadata) -> String {
    let t = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    format!("\"{:x}-{t:x}\"", meta.len())
}

/// Datum (UTC) als `JJJJ-MM-TT`.
pub fn datum(sekunden: u64) -> String {
    let tage = i64::try_from(sekunden / 86_400).unwrap_or(0);
    // Howard Hinnant, „civil_from_days“.
    let z = tage + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Verzeichnisliste als Seite. `pfad`: angezeigter Pfad ab `/dateien/`.
pub fn liste_html(t: &Localizer, pfad: &str, eintraege: &[Eintrag], abmelden: bool) -> String {
    let titel = t.tr("dateien-titel");
    let mut inhalt = format!("<h1>{}</h1>\n", html(&titel));
    let anzeige = format!("/dateien/{pfad}");
    inhalt.push_str(&format!("<p class=\"wert\">{}</p>\n", html(&anzeige)));
    let oben = if pfad.is_empty() {
        format!(
            "<p><a href=\"/\">{}</a></p>\n",
            html(&t.tr("zur-uebersicht"))
        )
    } else {
        format!(
            "<p><a href=\"../\">{}</a></p>\n",
            html(&t.tr("dateien-hoch"))
        )
    };
    inhalt.push_str(&oben);
    if eintraege.is_empty() {
        inhalt.push_str(&format!("<p>{}</p>\n", html(&t.tr("dateien-leer"))));
    } else {
        inhalt.push_str(&format!(
            "<table class=\"tabelle\">\n<thead><tr><th>{}</th><th class=\"zahl\">{}</th><th class=\"zahl datum\">{}</th></tr></thead>\n<tbody>\n",
            html(&t.tr("dateien-name")),
            html(&t.tr("dateien-groesse")),
            html(&t.tr("dateien-datum"))
        ));
        for e in eintraege {
            let (href, klasse, groesse) = if e.ordner {
                (
                    format!("{}/", prozent_kodieren(&e.name)),
                    " class=\"ordner\"",
                    t.tr("dateien-ordner"),
                )
            } else {
                (prozent_kodieren(&e.name), "", seiten::groesse(t, e.groesse))
            };
            let name = if e.ordner {
                format!("{}/", e.name)
            } else {
                e.name.clone()
            };
            inhalt.push_str(&format!(
                "<tr{klasse}><td><a href=\"./{}\">{}</a></td><td class=\"zahl\">{}</td><td class=\"zahl datum\">{}</td></tr>\n",
                html(&href),
                html(&name),
                html(&groesse),
                e.geaendert.map(datum).unwrap_or_default()
            ));
        }
        inhalt.push_str("</tbody>\n</table>\n");
    }
    seiten::seite(t, &titel, &inhalt, abmelden)
}

/// Jetzt (für Tests der Datumsanzeige).
#[cfg(test)]
fn jetzt() -> u64 {
    std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_parts() {
        assert_eq!(pfad_teile("").unwrap(), Vec::<String>::new());
        assert_eq!(pfad_teile("a/b%20c/").unwrap(), ["a", "b c"]);
        assert_eq!(pfad_teile("K%C3%BCche.txt").unwrap(), ["Küche.txt"]);
        for bad in [
            "..",
            "a/../b",
            "%2e%2e",
            "a/%2E%2E/b",
            ".git/config",
            "a/.versteckt",
            "%2Fetc%2Fpasswd",
            "a//b",
            "/abs",
            "a%5C..%5Cb",
            "C%3A%5Cwindows",
            "datei%00.txt",
            "%zz",
            "%ff",
            ".",
            "a/./b",
        ] {
            assert!(pfad_teile(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn folder_stays_inside() {
        let tmp = tempfile::tempdir().unwrap();
        let wurzel = tmp.path().join("frei");
        std::fs::create_dir_all(wurzel.join("unter")).unwrap();
        std::fs::write(wurzel.join("a.txt"), "hallo").unwrap();
        std::fs::write(wurzel.join(".geheim"), "x").unwrap();
        std::fs::write(wurzel.join("unter/b.pdf"), "pdf").unwrap();
        std::fs::write(tmp.path().join("draussen.txt"), "nein").unwrap();
        let o = Ordner::neu(&wurzel).unwrap();
        assert!(matches!(o.finden(""), Some(Fund::Ordner(_))));
        assert!(matches!(o.finden("a.txt"), Some(Fund::Datei(_))));
        assert!(matches!(o.finden("unter/"), Some(Fund::Ordner(_))));
        assert!(matches!(o.finden("unter/b.pdf"), Some(Fund::Datei(_))));
        assert!(o.finden(".geheim").is_none());
        assert!(o.finden("../draussen.txt").is_none());
        assert!(o.finden("gibtsnicht").is_none());
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            symlink(tmp.path().join("draussen.txt"), wurzel.join("raus.txt")).unwrap();
            symlink(tmp.path(), wurzel.join("rausordner")).unwrap();
            symlink(wurzel.join("a.txt"), wurzel.join("drin.txt")).unwrap();
            symlink(wurzel.join(".geheim"), wurzel.join("versteckt.txt")).unwrap();
            assert!(o.finden("raus.txt").is_none());
            assert!(o.finden("rausordner/draussen.txt").is_none());
            assert!(o.finden("rausordner/").is_none());
            assert!(o.finden("versteckt.txt").is_none());
            assert!(matches!(o.finden("drin.txt"), Some(Fund::Datei(_))));
        }
        let Some(Fund::Ordner(p)) = o.finden("") else {
            panic!()
        };
        let namen: Vec<String> = o.liste(&p).into_iter().map(|e| e.name).collect();
        #[cfg(unix)]
        assert_eq!(namen, ["unter", "a.txt", "drin.txt"]);
        #[cfg(not(unix))]
        assert_eq!(namen, ["unter", "a.txt"]);
        assert!(Ordner::neu(&wurzel.join("a.txt")).is_err());
        assert!(Ordner::neu(&tmp.path().join("fehlt")).is_err());
    }

    #[test]
    fn types() {
        let h = art("Seite.HTML");
        assert!(h.herunterladen && h.sandbox && h.mime.starts_with("text/html"));
        let s = art("bild.svg");
        assert!(!s.herunterladen && s.sandbox);
        assert_eq!(art("x.js").mime, "text/plain; charset=utf-8");
        let p = art("doku.pdf");
        assert!(!p.herunterladen && !p.sandbox);
        assert_eq!(art("film.mp4").mime, "video/mp4");
        assert!(art("ohne-endung").herunterladen);
        assert!(CSP_DATEI.starts_with("sandbox"));
        assert_eq!(
            download_kopf("Käse \"x\".html"),
            "attachment; filename=\"K_se _x_.html\"; filename*=UTF-8''K%C3%A4se%20%22x%22.html"
        );
    }

    #[test]
    fn dates() {
        assert_eq!(datum(0), "1970-01-01");
        assert_eq!(datum(951_782_400), "2000-02-29");
        assert_eq!(datum(1_795_910_400), "2026-11-29");
        assert!(datum(jetzt()).starts_with("20"));
    }

    #[test]
    fn listing_page() {
        let (t, _) = seiten::texte("de");
        let e = [
            Eintrag {
                name: "Ordner <x>".into(),
                ordner: true,
                groesse: 0,
                geaendert: None,
            },
            Eintrag {
                name: "a b.txt".into(),
                ordner: false,
                groesse: 1500,
                geaendert: Some(0),
            },
        ];
        let s = liste_html(&t, "unter/", &e, false);
        assert!(s.contains("href=\"./Ordner%20%3Cx%3E/\""));
        assert!(s.contains("Ordner &lt;x&gt;/"));
        assert!(s.contains("href=\"./a%20b.txt\""));
        assert!(s.contains("1,5 KB") && s.contains("1970-01-01"));
        assert!(s.contains("href=\"../\""));
        assert!(liste_html(&t, "", &[], false).contains(&t.tr("dateien-leer")));
    }
}
