//! `funkloch-pack zim`: baut aus einem Ordner mit Markdown-Seiten ein ZIM-Archiv
//! für Funkloch Wiki (und auf Wunsch eine Druckfassung als HTML für ein PDF).
//!
//! Eingabe (siehe `docs/notfall.md`, Beispiel `inhalte/notfall/`):
//! - `paket.toml`: Metadaten und die Liste der Seiten (Reihenfolge, Titel für
//!   die Titelsuche, Weiterleitungen),
//! - je Seite eine `.md`-Datei, `stil.css` (Stylesheet).
//!
//! Markdown wird mit derselben sicheren Darstellung wie in Funkloch Notizen
//! umgewandelt (`crates/funkloch-notizen/src/markdown.rs`, hier eingebunden):
//! jeder Text wird maskiert, rohes HTML erscheint nie als HTML, Links nur auf
//! andere Seiten des Pakets (unbekannte Linkziele sind ein Fehler).
//!
//! Die Ausgabe ist reproduzierbar: feste Reihenfolge, Datum aus `paket.toml`.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::markdown;
use crate::texte::html;

/// Pfad des Stylesheets im Archiv.
const CSS_PFAD: &str = "_res_/notfall.css";
/// Name der Metadatei im Quellordner.
const PAKET_DATEI: &str = "paket.toml";
/// Dateien im Quellordner, die keine Seiten sind.
const KEINE_SEITEN: &[&str] = &["LIZENZ.md", "README.md"];
/// Symbol des Pakets (aus packaging/icon, 64×64 RGBA), wird auf 48×48 verkleinert.
const SYMBOL_RGBA_64: &[u8] = include_bytes!("../../../packaging/icon/funkloch-64.rgba");

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PaketDatei {
    paket: Paket,
    seite: Vec<SeiteDef>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Paket {
    name: String,
    titel: String,
    beschreibung: String,
    lange_beschreibung: Option<String>,
    sprache: String,
    ersteller: String,
    herausgeber: String,
    datum: String,
    flavour: Option<String>,
    tags: Option<String>,
    lizenz: String,
    quelle: Option<String>,
    hauptseite: String,
    quellenseite: String,
    hinweis: String,
    #[serde(default = "standard_stil")]
    stil: String,
    /// Adresse der Lizenz (nur als Text gezeigt, kein Link nach außen).
    #[serde(default = "standard_lizenz_url")]
    lizenz_url: String,
}

fn standard_stil() -> String {
    "stil.css".into()
}
fn standard_lizenz_url() -> String {
    "creativecommons.org/licenses/by/4.0/deed.de".into()
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SeiteDef {
    datei: String,
    titel: String,
    #[serde(default)]
    gruppe: Option<String>,
    #[serde(default)]
    weiterleitungen: Vec<String>,
}

/// Eine fertig gerenderte Seite.
#[derive(Debug)]
pub struct Seite {
    /// Pfad im Archiv (Dateiname ohne `.md`).
    pub pfad: String,
    /// Titel für die Titelsuche.
    pub titel: String,
    /// Überschrift (`# …` der Datei).
    pub ueberschrift: String,
    gruppe: Option<String>,
    weiterleitungen: Vec<String>,
    /// Inhalt (Abschnitte, ohne Rahmen).
    inhalt: String,
    /// Text nach der letzten Trennlinie (Hinweis), als HTML-Absätze.
    schluss: String,
}

/// Ein eingelesenes und gerendertes Paket.
#[derive(Debug)]
pub struct Inhaltspaket {
    paket: Paket,
    css: String,
    /// In der Reihenfolge aus `paket.toml`.
    pub seiten: Vec<Seite>,
}

/// Fehler mit verständlicher Meldung.
pub type Ergebnis<T> = Result<T, String>;

impl Inhaltspaket {
    /// Liest `paket.toml` und alle Seiten aus `quelle`.
    pub fn lesen(quelle: &Path) -> Ergebnis<Self> {
        let toml_pfad = quelle.join(PAKET_DATEI);
        let text = lies(&toml_pfad)?;
        let def: PaketDatei =
            toml::from_str(&text).map_err(|e| format!("{}: {e}", toml_pfad.display()))?;
        pruefe_metadaten(&def.paket)?;

        // Jede .md-Datei im Ordner muss genau einmal als Seite vorkommen –
        // so rutscht weder eine Seite heraus noch eine fremde Datei hinein.
        let mut im_ordner = BTreeSet::new();
        for e in std::fs::read_dir(quelle).map_err(|e| format!("{}: {e}", quelle.display()))? {
            let e = e.map_err(|e| format!("{}: {e}", quelle.display()))?;
            let name = e.file_name().to_string_lossy().into_owned();
            if name.ends_with(".md") && !KEINE_SEITEN.contains(&name.as_str()) {
                im_ordner.insert(name);
            }
        }
        let mut gelistet = BTreeSet::new();
        for s in &def.seite {
            if !gelistet.insert(s.datei.clone()) {
                return Err(format!("{PAKET_DATEI}: Seite {} doppelt", s.datei));
            }
            if !im_ordner.contains(&s.datei) {
                return Err(format!("{PAKET_DATEI}: Seite {} fehlt im Ordner", s.datei));
            }
        }
        if let Some(rest) = im_ordner.difference(&gelistet).next() {
            return Err(format!(
                "{rest} liegt im Ordner, steht aber nicht in {PAKET_DATEI} (Seite oder in KEINE_SEITEN)"
            ));
        }
        for p in [&def.paket.hauptseite, &def.paket.quellenseite] {
            if !gelistet.contains(p) {
                return Err(format!("{PAKET_DATEI}: {p} ist keine Seite"));
            }
        }

        let pfade: BTreeMap<String, String> = def
            .seite
            .iter()
            .map(|s| (s.datei.clone(), seitenpfad(&s.datei)))
            .collect();
        let mut seiten = Vec::with_capacity(def.seite.len());
        for s in def.seite {
            let md = lies(&quelle.join(&s.datei))?;
            let (ueberschrift, inhalt, schluss) = rendern(&md, &pfade)
                .map_err(|e| format!("{}: {e}", quelle.join(&s.datei).display()))?;
            seiten.push(Seite {
                pfad: pfade[&s.datei].clone(),
                titel: s.titel,
                ueberschrift,
                gruppe: s.gruppe,
                weiterleitungen: s.weiterleitungen,
                inhalt,
                schluss,
            });
        }
        let css = lies(&quelle.join(&def.paket.stil))?;
        Ok(Self {
            paket: def.paket,
            css,
            seiten,
        })
    }

    fn stand(&self) -> String {
        stand_text(&self.paket.datum)
    }

    fn hauptpfad(&self) -> String {
        seitenpfad(&self.paket.hauptseite)
    }

    fn quellenpfad(&self) -> String {
        seitenpfad(&self.paket.quellenseite)
    }

    fn hinweis_html(&self) -> String {
        inline(&self.paket.hinweis)
    }

    /// HTML einer Seite im Archiv.
    fn seite_html(&self, s: &Seite) -> String {
        let haupt = s.pfad == self.hauptpfad();
        let oben = if haupt {
            String::new()
        } else {
            format!(
                "<p class=\"oben\"><a href=\"{}\">← Übersicht</a></p>\n",
                html(&self.hauptpfad())
            )
        };
        format!(
            "<!doctype html>\n<html lang=\"de\"><head><meta charset=\"utf-8\">\n\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
<meta name=\"color-scheme\" content=\"light dark\">\n\
<title>{titel}</title>\n<link rel=\"stylesheet\" href=\"{css}\">\n</head>\n\
<body><div class=\"seite{klasse}\">\n{kasten}{oben}<main>\n<h1>{h1}</h1>\n{inhalt}</main>\n{fuss}</div></body></html>\n",
            titel = html(&s.titel),
            css = CSS_PFAD,
            klasse = if haupt { " uebersicht" } else { "" },
            kasten = self.kasten(),
            h1 = s.ueberschrift,
            inhalt = s.inhalt,
            fuss = self.fuss(s, &html(&self.quellenpfad())),
        )
    }

    /// Pflichthinweis oben.
    fn kasten(&self) -> String {
        format!(
            "<div class=\"entwurf\" role=\"note\"><p>{}</p><p class=\"stand\">Stand: {}</p></div>\n",
            self.hinweis_html(),
            html(&self.stand())
        )
    }

    /// Fuß mit Hinweis, Lizenz und Link zur Quellenseite.
    fn fuss(&self, s: &Seite, quellen_href: &str) -> String {
        let p = &self.paket;
        format!(
            "<footer class=\"fuss\">{schluss}<p>Texte: {ersteller}, Stand {stand} · Lizenz: {lizenz} ({url})</p>\
<p><a href=\"{quellen_href}\">Quellen – geprüft gegen</a></p></footer>\n",
            schluss = s.schluss,
            ersteller = html(&p.ersteller),
            stand = html(&self.stand()),
            lizenz = html(&p.lizenz),
            url = html(&p.lizenz_url),
        )
    }

    /// Baut das ZIM-Archiv.
    pub fn zim(&self) -> Ergebnis<Vec<u8>> {
        let p = &self.paket;
        let mut z = funkloch_zim::ZimWriter::new();
        let mut titel_gesehen = BTreeSet::new();
        for s in &self.seiten {
            if !titel_gesehen.insert(s.titel.to_lowercase()) {
                return Err(format!("Titel doppelt: {}", s.titel));
            }
            z.add_article(&s.pfad, &s.titel, self.seite_html(s));
        }
        let seitenpfade: BTreeSet<&str> = self.seiten.iter().map(|s| s.pfad.as_str()).collect();
        for s in &self.seiten {
            for w in &s.weiterleitungen {
                let pfad = w.replace(' ', "_");
                if seitenpfade.contains(pfad.as_str()) || !titel_gesehen.insert(w.to_lowercase()) {
                    return Err(format!(
                        "Weiterleitung {w:?} kollidiert mit einem anderen Titel"
                    ));
                }
                z.add_redirect(&pfad, w, &s.pfad);
            }
        }
        z.add_file(CSS_PFAD, "text/css", self.css.clone());
        z.add_metadata("Name", &p.name);
        z.add_metadata("Title", &p.titel);
        z.add_metadata("Description", &p.beschreibung);
        if let Some(l) = &p.lange_beschreibung {
            z.add_metadata("LongDescription", l);
        }
        z.add_metadata("Language", &p.sprache);
        z.add_metadata("Creator", &p.ersteller);
        z.add_metadata("Publisher", &p.herausgeber);
        z.add_metadata("Date", &p.datum);
        z.add_metadata("License", &p.lizenz);
        if let Some(f) = &p.flavour {
            z.add_metadata("Flavour", f);
        }
        if let Some(t) = &p.tags {
            z.add_metadata("Tags", t);
        }
        if let Some(q) = &p.quelle {
            z.add_metadata("Source", q);
        }
        z.add_metadata_bytes("Illustration_48x48@1", "image/png", symbol_png_48());
        z.set_main_page(&self.hauptpfad());
        z.finish().map_err(|e| e.to_string())
    }

    /// Druckfassung: alle Seiten hintereinander in einer HTML-Datei (für Chrome
    /// `--print-to-pdf`). `seiten_nr`: Seitenzahl je Seite (aus einem ersten
    /// Druck ermittelt, siehe scripts/notfall-bauen.sh) – sonst Platzhalter.
    pub fn druck_html(&self, seiten_nr: Option<&[u32]>) -> String {
        let p = &self.paket;
        let haupt = self.hauptpfad();
        let teile: Vec<&Seite> = self.seiten.iter().filter(|s| s.pfad != haupt).collect();
        let n = teile.len();
        let nummer: BTreeMap<&str, usize> = teile
            .iter()
            .enumerate()
            .map(|(i, s)| (s.pfad.as_str(), i))
            .collect();
        let seitenzahl = |pfad: &str| -> String {
            match (nummer.get(pfad), seiten_nr) {
                (Some(&i), Some(nr)) if i < nr.len() => format!("S. {}", nr[i]),
                (Some(_), _) => "S. ··".into(),
                (None, _) => String::new(),
            }
        };
        // Links zeigen im Druck auf Anker statt auf andere Dateien.
        let anker = |h: &str| -> String {
            let mut out = h.to_string();
            for s in &self.seiten {
                out = out.replace(
                    &format!("<a href=\"{}\">", html(&s.pfad)),
                    &format!("<a href=\"#s-{}\">", html(&s.pfad)),
                );
            }
            out
        };
        let mut b = String::new();
        let _ = write!(
            b,
            "<!doctype html>\n<html lang=\"de\"><head><meta charset=\"utf-8\">\n\
<title>{titel} – Druckfassung, Stand {stand}</title>\n<style>\n{css}\n{druck}</style>\n</head>\n<body>\n",
            titel = html("Funkloch Notfall-Paket"),
            stand = html(&self.stand()),
            css = self.css,
            druck = druck_css(&self.stand(), &p.lizenz, &p.ersteller),
        );

        // Titelblatt mit Übersicht (= Inhaltsverzeichnis mit Seitenzahlen).
        if let Some(h) = self.seiten.iter().find(|s| s.pfad == haupt) {
            let mut inhalt = anker(&h.inhalt);
            for s in &teile {
                let a = format!("<a href=\"#s-{}\">", html(&s.pfad));
                // Nur in Listenpunkten (Übersicht), nicht im Fließtext.
                let alt = format!("<li>{a}");
                if let Some(pos) = inhalt.find(&alt) {
                    if let Some(ende) = inhalt[pos..].find("</a>") {
                        let einf = pos + ende + 4;
                        inhalt.insert_str(
                            einf,
                            &format!(" <span class=\"sz\">{}</span>", seitenzahl(&s.pfad)),
                        );
                    }
                }
            }
            let _ = write!(
                b,
                "<article class=\"druckseite titelblatt uebersicht\" id=\"s-{pfad}\">\n{kasten}<h1>{h1}</h1>\n\
<p class=\"druckfassung\">Druckfassung zum Aufbewahren · Stand {stand}</p>\n{inhalt}{fuss}</article>\n",
                pfad = html(&h.pfad),
                kasten = self.kasten(),
                h1 = h.ueberschrift,
                stand = html(&self.stand()),
                fuss = self.fuss(h, &format!("#s-{}", html(&self.quellenpfad()))),
            );
        }
        for (i, s) in teile.iter().enumerate() {
            let gruppe = s
                .gruppe
                .as_deref()
                .map(|g| format!("{} · ", html(g)))
                .unwrap_or_default();
            let _ = write!(
                b,
                "<article class=\"druckseite\" id=\"s-{pfad}\">\n<p class=\"teil\">{gruppe}Teil {nr} von {n}</p>\n\
<h1>{h1}</h1>\n{inhalt}<footer class=\"fuss\">{schluss}</footer></article>\n",
                pfad = html(&s.pfad),
                nr = i + 1,
                h1 = s.ueberschrift,
                inhalt = anker(&s.inhalt),
                schluss = s.schluss,
            );
        }
        b.push_str("</body></html>\n");
        b
    }

    /// Marken, an denen das Skript die Seitenzahl jedes Teils im ersten Druck findet.
    pub fn druck_marken(&self) -> Vec<String> {
        let haupt = self.hauptpfad();
        let n = self.seiten.iter().filter(|s| s.pfad != haupt).count();
        (1..=n).map(|i| format!("Teil {i} von {n}")).collect()
    }
}

/// Zusätzliche Regeln nur für die Druckfassung (Seitenränder, Kopf- und Fußzeile).
fn druck_css(stand: &str, lizenz: &str, ersteller: &str) -> String {
    let q = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        "@page {{ size: A4; margin: 16mm 15mm 17mm 15mm;\n\
  @top-center {{ content: \"ENTWURF – fachlich noch nicht geprüft · Ersetzt keinen Erste-Hilfe-Kurs · Im Notfall: 112\"; font: 700 8.5pt Helvetica, Arial, sans-serif; }}\n\
  @bottom-left {{ content: \"Funkloch Notfall-Paket · Stand {stand} · {ersteller} · {lizenz}\"; font: 8pt Helvetica, Arial, sans-serif; }}\n\
  @bottom-right {{ content: \"Seite \" counter(page) \" von \" counter(pages); font: 8pt Helvetica, Arial, sans-serif; }} }}\n\
body {{ padding: 0; }}\n\
.druckseite {{ break-before: page; page-break-before: always; }}\n\
.druckseite:first-child {{ break-before: auto; page-break-before: auto; }}\n\
.teil {{ font-size: 9pt; margin: 0 0 2pt; text-transform: uppercase; letter-spacing: 0.04em; }}\n\
.druckfassung {{ font-weight: 700; }}\n\
.sz {{ font-variant-numeric: tabular-nums; white-space: nowrap; }}\n\
.oben {{ display: none; }}\n",
        stand = q(stand),
        lizenz = q(lizenz),
        ersteller = q(ersteller),
    )
}

/// Pfad im Archiv für eine Markdown-Datei.
fn seitenpfad(datei: &str) -> String {
    datei.trim_end_matches(".md").to_string()
}

/// `2026-12-01` → `01.12.2026`.
fn stand_text(datum: &str) -> String {
    let t: Vec<&str> = datum.split('-').collect();
    match t.as_slice() {
        [j, m, d] => format!("{d}.{m}.{j}"),
        _ => datum.to_string(),
    }
}

fn pruefe_metadaten(p: &Paket) -> Ergebnis<()> {
    let zeichen = |s: &str| s.chars().count();
    if zeichen(&p.titel) > 30 {
        return Err(format!("titel länger als 30 Zeichen: {}", p.titel));
    }
    if zeichen(&p.beschreibung) > 80 {
        return Err(format!(
            "beschreibung länger als 80 Zeichen ({})",
            zeichen(&p.beschreibung)
        ));
    }
    if p.lange_beschreibung
        .as_deref()
        .is_some_and(|l| zeichen(l) > 4000)
    {
        return Err("lange_beschreibung länger als 4000 Zeichen".into());
    }
    let d = p.datum.as_bytes();
    let datum_ok = d.len() == 10
        && d[4] == b'-'
        && d[7] == b'-'
        && d.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit());
    if !datum_ok {
        return Err(format!("datum muss JJJJ-MM-TT sein: {}", p.datum));
    }
    if p.sprache.len() != 3 || !p.sprache.bytes().all(|c| c.is_ascii_lowercase()) {
        return Err(format!(
            "sprache: ISO 639-3 (z. B. deu), nicht {}",
            p.sprache
        ));
    }
    if p.name.is_empty()
        || !p
            .name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
    {
        return Err(format!("name: nur a–z, 0–9, _ und -: {}", p.name));
    }
    Ok(())
}

fn lies(p: &Path) -> Ergebnis<String> {
    std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))
}

/// Inline-Markdown (fett, kursiv) einer Zeile als HTML ohne `<p>` (ohne Links).
fn inline(text: &str) -> String {
    inline_mit(text, &|_| None)
}

/// Art eines Abschnitts (aus seiner Überschrift).
fn art(ueberschrift: &str) -> (&'static str, &'static str) {
    let u = ueberschrift.trim_start();
    if u.starts_with("Sofort tun") {
        ("sofort", "➜")
    } else if u.starts_with("Nicht tun") {
        ("nicht", "✕")
    } else if u.starts_with("Erkennen") {
        ("erkennen", "")
    } else if u.starts_with("Hintergrund") {
        ("hintergrund", "")
    } else {
        ("", "")
    }
}

/// Markdown einer Seite → (Überschrift, Abschnitte, Schluss).
///
/// - `# Titel` (erste Zeile) wird zur Überschrift der Seite,
/// - `##`/`###` gliedern in Abschnitte; „Sofort tun“, „Nicht tun“, „Erkennen“
///   und „Hintergrund“ bekommen eigene Klassen (und Zeichen ➜ / ✕),
/// - was nach der letzten Trennlinie `---` steht, wandert in den Fuß.
fn rendern(md: &str, pfade: &BTreeMap<String, String>) -> Ergebnis<(String, String, String)> {
    let md = md.replace("\r\n", "\n");
    let unbekannt = RefCell::new(Vec::<String>::new());
    let link = |ziel: &str| -> Option<String> {
        let (datei, anker) = match ziel.split_once('#') {
            Some((d, a)) => (d, Some(a)),
            None => (ziel, None),
        };
        match pfade.get(datei) {
            Some(p) => Some(match anker {
                Some(a) => format!("{p}#{a}"),
                None => p.clone(),
            }),
            None => {
                unbekannt.borrow_mut().push(ziel.to_string());
                None
            }
        }
    };
    let mut zeilen: Vec<&str> = md.lines().collect();
    // Überschrift
    let erste = zeilen
        .iter()
        .position(|z| !z.trim().is_empty())
        .ok_or("leere Datei")?;
    let titel = zeilen[erste]
        .strip_prefix("# ")
        .ok_or("erste Zeile muss die Überschrift „# …“ sein")?;
    let ueberschrift = inline_mit(titel.trim(), &link);
    zeilen.drain(..=erste);
    // Schluss nach der letzten Trennlinie
    let mut schluss = String::new();
    if let Some(pos) = zeilen.iter().rposition(|z| z.trim() == "---") {
        let rest = zeilen[pos + 1..].join("\n");
        schluss = markdown::rendern(&rest, &link);
        zeilen.truncate(pos);
    }
    // Abschnitte
    let mut inhalt = String::new();
    let mut kopf: Option<(usize, &str)> = None;
    let mut koerper: Vec<&str> = Vec::new();
    let abschliessen = |inhalt: &mut String, kopf: Option<(usize, &str)>, koerper: &[&str]| {
        let text = koerper.join("\n");
        let body = kaestchen(&markdown::rendern(&text, &link));
        match kopf {
            None => inhalt.push_str(&body),
            Some((stufe, u)) => {
                let (klasse, zeichen) = art(u);
                let h = format!(
                    "<h{stufe}>{z}{t}</h{stufe}>",
                    z = if zeichen.is_empty() {
                        String::new()
                    } else {
                        format!("<span class=\"zeichen\" aria-hidden=\"true\">{zeichen}</span>")
                    },
                    t = inline_mit(u, &link),
                );
                if body.trim().is_empty() {
                    inhalt.push_str(&h);
                    inhalt.push('\n');
                } else {
                    let klein = if text.len() < 700 { " klein" } else { "" };
                    let _ = write!(
                        inhalt,
                        "<section class=\"abschnitt {klasse}{klein}\">\n{h}\n{body}</section>\n"
                    );
                }
            }
        }
    };
    for z in zeilen {
        let t = z.trim_end();
        let neu = if let Some(u) = t.strip_prefix("### ") {
            Some((3, u))
        } else if let Some(u) = t.strip_prefix("## ") {
            Some((2, u))
        } else if t.starts_with("# ") {
            return Err("nur eine Überschrift „# …“ je Seite".into());
        } else {
            None
        };
        match neu {
            Some(k) => {
                abschliessen(&mut inhalt, kopf, &koerper);
                kopf = Some((k.0, k.1.trim()));
                koerper.clear();
            }
            None => koerper.push(t),
        }
    }
    abschliessen(&mut inhalt, kopf, &koerper);
    let fehlt = unbekannt.into_inner();
    if !fehlt.is_empty() {
        return Err(format!("Links auf unbekannte Seiten: {}", fehlt.join(", ")));
    }
    Ok((ueberschrift, inhalt, schluss))
}

/// Inline-Markdown einer Zeile als HTML ohne `<p>`.
fn inline_mit(text: &str, link: markdown::LinkZiel<'_>) -> String {
    let h = markdown::rendern(text, link);
    h.trim_end()
        .strip_prefix("<p>")
        .and_then(|s| s.strip_suffix("</p>"))
        .unwrap_or(&h)
        .to_string()
}

/// Kästchen der Checklisten druckbar machen (statt Formularfeld).
fn kaestchen(h: &str) -> String {
    h.replace(
        "<input type=\"checkbox\" disabled checked> ",
        "<span class=\"kaestchen\" aria-hidden=\"true\">✓</span>",
    )
    .replace(
        "<input type=\"checkbox\" disabled> ",
        "<span class=\"kaestchen\" aria-hidden=\"true\"></span>",
    )
}

// ---------------------------------------------------------------------------
// Symbol (PNG 48×48), selbst erzeugt aus packaging/icon/funkloch-64.rgba

/// Verkleinert ein RGBA-Bild (Flächenmittel, vormultipliziertes Alpha).
fn verkleinern(rgba: &[u8], von: usize, nach: usize) -> Vec<u8> {
    let mut out = vec![0u8; nach * nach * 4];
    let f = von as f64 / nach as f64;
    for y in 0..nach {
        for x in 0..nach {
            let (x0, x1) = (x as f64 * f, (x + 1) as f64 * f);
            let (y0, y1) = (y as f64 * f, (y + 1) as f64 * f);
            let mut sum = [0f64; 4];
            let mut flaeche = 0f64;
            for sy in y0.floor() as usize..(y1.ceil() as usize).min(von) {
                let wy = (y1.min(sy as f64 + 1.0) - y0.max(sy as f64)).max(0.0);
                for sx in x0.floor() as usize..(x1.ceil() as usize).min(von) {
                    let wx = (x1.min(sx as f64 + 1.0) - x0.max(sx as f64)).max(0.0);
                    let w = wx * wy;
                    let i = (sy * von + sx) * 4;
                    let a = rgba[i + 3] as f64 / 255.0;
                    for c in 0..3 {
                        sum[c] += rgba[i + c] as f64 * a * w;
                    }
                    sum[3] += a * w;
                    flaeche += w;
                }
            }
            let o = (y * nach + x) * 4;
            let a = sum[3] / flaeche;
            for c in 0..3 {
                out[o + c] = if sum[3] > 0.0 {
                    (sum[c] / sum[3]).round().clamp(0.0, 255.0) as u8
                } else {
                    0
                };
            }
            out[o + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

/// Schreibt ein RGBA-Bild als PNG (8 Bit, Farbtyp 6, ohne Filter).
pub fn png(rgba: &[u8], breite: u32, hoehe: u32) -> Vec<u8> {
    use std::io::Write;
    fn chunk(out: &mut Vec<u8>, typ: &[u8; 4], daten: &[u8]) {
        out.extend_from_slice(&(daten.len() as u32).to_be_bytes());
        let mut crc = flate2::Crc::new();
        crc.update(typ);
        crc.update(daten);
        out.extend_from_slice(typ);
        out.extend_from_slice(daten);
        out.extend_from_slice(&crc.sum().to_be_bytes());
    }
    let mut roh = Vec::with_capacity((breite as usize * 4 + 1) * hoehe as usize);
    for zeile in rgba.chunks(breite as usize * 4) {
        roh.push(0);
        roh.extend_from_slice(zeile);
    }
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    z.write_all(&roh).expect("Speicher");
    let idat = z.finish().expect("Speicher");
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&breite.to_be_bytes());
    ihdr.extend_from_slice(&hoehe.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &idat);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// Das Funkloch-Symbol als PNG 48×48.
pub fn symbol_png_48() -> Vec<u8> {
    png(&verkleinern(SYMBOL_RGBA_64, 64, 48), 48, 48)
}

// ---------------------------------------------------------------------------
// Befehl

/// `funkloch-pack zim`.
pub fn befehl(
    quelle: &Path,
    aus: &Path,
    druck: Option<&Path>,
    druck_seiten: Option<&str>,
) -> Ergebnis<()> {
    let paket = Inhaltspaket::lesen(quelle)?;
    let bytes = paket.zim()?;
    schreiben(aus, &bytes)?;
    let (sha, size) =
        funkloch_core::install::hash_file(aus).map_err(|e| format!("{}: {e}", aus.display()))?;
    println!("ZIM:    {}", aus.display());
    println!("Seiten: {}", paket.seiten.len());
    println!(
        "Weiterleitungen: {}",
        paket
            .seiten
            .iter()
            .map(|s| s.weiterleitungen.len())
            .sum::<usize>()
    );
    println!("sha256 {sha}");
    println!("size   {size}");
    if let Some(d) = druck {
        let nr = match druck_seiten {
            Some(t) => Some(
                t.split(',')
                    .map(|x| {
                        x.trim()
                            .parse::<u32>()
                            .map_err(|_| format!("--druck-seiten: {x:?}"))
                    })
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            None => None,
        };
        schreiben(d, paket.druck_html(nr.as_deref()).as_bytes())?;
        println!("Druck:  {}", d.display());
        // Jede Seite (außer der Übersicht) beginnt im Druck mit „Teil i von n“;
        // daran findet scripts/notfall-bauen.sh die Seitenzahlen.
        println!("Teile:  {}", paket.druck_marken().len());
    }
    Ok(())
}

fn schreiben(p: &Path, bytes: &[u8]) -> Ergebnis<()> {
    if let Some(dir) = p.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let tmp: PathBuf = {
        let mut n = p.as_os_str().to_owned();
        n.push(".tmp");
        n.into()
    };
    std::fs::write(&tmp, bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, p).map_err(|e| format!("{}: {e}", p.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pfade() -> BTreeMap<String, String> {
        [("a.md", "a"), ("index.md", "index")]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn abschnitte_und_kaestchen() {
        let md = "# Titel\n\nEinleitung mit [Link](a.md).\n\n## Sofort tun\n\n1. **Eins**\n2. Zwei\n   - Unter\n3. Drei\n\n## Nicht tun\n\n- Nichts\n\n## Liste\n\n- [ ] Kästchen\n\n---\n\n*Hinweis*\n";
        let (h1, inhalt, schluss) = rendern(md, &pfade()).unwrap();
        assert_eq!(h1, "Titel");
        assert!(
            inhalt.starts_with("<p>Einleitung mit <a href=\"a\">Link</a>.</p>"),
            "{inhalt}"
        );
        assert!(inhalt.contains("<section class=\"abschnitt sofort klein\">\n<h2><span class=\"zeichen\" aria-hidden=\"true\">➜</span>Sofort tun</h2>"));
        assert!(inhalt.contains("<ol><li><strong>Eins</strong></li>\n<li>Zwei<ul><li>Unter</li></ul>\n</li>\n<li>Drei</li></ol>"), "{inhalt}");
        assert!(inhalt.contains("<section class=\"abschnitt nicht klein\">"));
        assert!(inhalt.contains("✕"));
        assert!(inhalt.contains("<li class=\"aufgabe\"><span class=\"kaestchen\" aria-hidden=\"true\"></span>Kästchen</li>"));
        assert!(!inhalt.contains("<input"));
        assert!(!inhalt.contains("<hr>"));
        assert_eq!(schluss, "<p><em>Hinweis</em></p>\n");
    }

    #[test]
    fn unbekannte_links_und_rohes_html() {
        let e = rendern("# T\n\n[x](offene-fragen.md)\n", &pfade()).unwrap_err();
        assert!(e.contains("offene-fragen.md"), "{e}");
        // Links nach außen gibt es nicht (keine externen Ressourcen).
        assert!(rendern("# T\n\n[x](https://example.org)\n", &pfade()).is_err());
        let (_, inhalt, _) = rendern("# T\n\n<script>alert(1)</script>\n", &pfade()).unwrap();
        assert!(!inhalt.contains("<script"), "{inhalt}");
        assert!(rendern("Kein Titel\n", &pfade()).is_err());
    }

    #[test]
    fn symbol_ist_png_48() {
        let p = symbol_png_48();
        assert_eq!(&p[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&p[16..24], &[0, 0, 0, 48, 0, 0, 0, 48]);
        assert_eq!(p, symbol_png_48());
    }

    #[test]
    fn stand() {
        assert_eq!(stand_text("2026-12-01"), "01.12.2026");
    }
}
