//! „Mit Wikipedia nachschlagen“ über ein laufendes Funkloch Wiki
//! (`--wiki-url`, vom Launcher gesetzt).
//!
//! Ablauf: Aus der Frage werden Suchbegriffe gewonnen (Namen aus mehreren
//! großgeschriebenen Wörtern zuerst, dann lange Wörter ohne Füllwörter).
//! Das Wiki sucht per `GET /api/search?q=…` in den Titeln (FUNKLOCH.md §6).
//! Von bis zu drei passenden Artikeln holt `funkloch-ki` den Inhalt
//! (`/inhalt/…` statt `/lesen/…`), nimmt die ersten Absätze als Auszug und
//! gibt sie dem Sprachmodell mit. Die Artikel erscheinen als Quellen unter
//! der Antwort.

use std::io::Read;
use std::time::Duration;

/// Höchstzahl Artikel je Frage.
const MAX_ARTICLES: usize = 3;
/// Höchstlänge eines Auszugs (Zeichen) – der Kontext ist knapp.
const MAX_EXCERPT: usize = 1500;
/// Höchstzahl Suchanfragen je Frage.
const MAX_SEARCHES: usize = 4;

/// Ein gefundener Artikel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Article {
    /// Titel.
    pub title: String,
    /// Adresse zum Lesen im Wiki (absolut, z. B. `http://127.0.0.1:5000/lesen/…`).
    pub url: String,
    /// Auszug (Klartext).
    pub text: String,
}

/// Verbindung zum Funkloch Wiki.
pub struct Wiki {
    base: String,
    agent: ureq::Agent,
}

impl Wiki {
    /// `base` ist bereits geprüft (nur eigenes Netz) und ohne `/` am Ende.
    pub fn new(base: &str) -> Result<Wiki, String> {
        Ok(Wiki {
            base: base.trim_end_matches('/').to_string(),
            agent: crate::oai::agent(Duration::from_secs(5)),
        })
    }

    /// Sucht passende Artikel. Fehler (Wiki nicht erreichbar) ergeben eine leere Liste.
    pub fn lookup(&self, question: &str) -> Vec<Article> {
        let mut found: Vec<(String, String)> = Vec::new();
        for term in terms(question).into_iter().take(MAX_SEARCHES) {
            if found.len() >= MAX_ARTICLES {
                break;
            }
            let Ok(hits) = self.search(&term) else {
                eprintln!(
                    "funkloch-ki: Funkloch Wiki unter {} antwortet nicht",
                    self.base
                );
                return Vec::new();
            };
            let wanted = fold(&term);
            for (title, path) in hits {
                if found.len() >= MAX_ARTICLES {
                    break;
                }
                let t = fold(&title);
                // Nur der Artikel mit genau diesem Titel (ggf. mit Klammerzusatz),
                // nicht alles, was mit dem Begriff anfängt.
                let fits = t == wanted || t.starts_with(&format!("{wanted} ("));
                if fits && !found.iter().any(|(_, p)| *p == path) {
                    found.push((title, path));
                }
            }
        }
        found
            .into_iter()
            .filter_map(|(title, path)| {
                let text = self.excerpt(&path)?;
                Some(Article {
                    title,
                    url: format!("{}{path}", self.base),
                    text,
                })
            })
            .collect()
    }

    fn search(&self, term: &str) -> Result<Vec<(String, String)>, String> {
        let url = format!("{}/api/search?limit=5&q={}", self.base, encode(term));
        let resp = self.agent.get(&url).call().map_err(|e| e.to_string())?;
        if resp.status().as_u16() != 200 {
            return Err(format!("Status {}", resp.status()));
        }
        let mut body = String::new();
        resp.into_body()
            .into_reader()
            .take(256 * 1024)
            .read_to_string(&mut body)
            .map_err(|e| e.to_string())?;
        let v: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
        Ok(v.as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|h| {
                        let t = h["title"].as_str()?;
                        let u = h["url"].as_str()?;
                        u.starts_with('/').then(|| (t.to_string(), u.to_string()))
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    /// Erste Absätze eines Artikels als Klartext.
    fn excerpt(&self, read_path: &str) -> Option<String> {
        // /lesen/<archiv>/<pfad> zeigt Kopfleiste + Rahmen; den Inhalt gibt es
        // unter /inhalt/<archiv>/<pfad> (gilt auch mit Pfadpräfix davor).
        let content = read_path.replacen("/lesen/", "/inhalt/", 1);
        let resp = self
            .agent
            .get(&format!("{}{content}", self.base))
            .call()
            .ok()?;
        if resp.status().as_u16() != 200 {
            return None;
        }
        let mut html = String::new();
        resp.into_body()
            .into_reader()
            .take(4 * 1024 * 1024)
            .read_to_string(&mut html)
            .ok()?;
        let text = paragraphs(&html, MAX_EXCERPT);
        (!text.is_empty()).then_some(text)
    }
}

/// Zusatz für den Systemprompt.
pub fn context(articles: &[Article]) -> String {
    let mut s = String::from(
        "Hier sind Auszüge aus Wikipedia (offline, Funkloch Wiki). Stütze dich darauf, \
wenn sie zur Frage passen, und sag, wenn sie die Frage nicht beantworten. \
Erfinde keine Quellen.\n",
    );
    for (i, a) in articles.iter().enumerate() {
        s.push_str(&format!("\n[{}] {}\n{}\n", i + 1, a.title, a.text));
    }
    s
}

/// Füllwörter (klein geschrieben), die keine Suchbegriffe sind.
const STOP: &[&str] = &[
    "aber",
    "alle",
    "allem",
    "also",
    "auch",
    "auf",
    "aus",
    "bei",
    "beim",
    "bin",
    "bis",
    "bitte",
    "das",
    "dass",
    "dein",
    "deine",
    "dem",
    "den",
    "denn",
    "der",
    "des",
    "die",
    "dies",
    "diese",
    "dieser",
    "dir",
    "doch",
    "dort",
    "durch",
    "ein",
    "eine",
    "einem",
    "einen",
    "einer",
    "eines",
    "erkläre",
    "erklär",
    "erzähl",
    "erzähle",
    "für",
    "gibt",
    "gib",
    "hat",
    "hatte",
    "habe",
    "haben",
    "hast",
    "heißt",
    "hier",
    "ich",
    "ihr",
    "ihre",
    "im",
    "in",
    "ist",
    "jetzt",
    "kann",
    "kannst",
    "kein",
    "keine",
    "kurz",
    "lange",
    "machen",
    "mache",
    "man",
    "mein",
    "meine",
    "mich",
    "mir",
    "mit",
    "muss",
    "musst",
    "nach",
    "nenne",
    "nicht",
    "noch",
    "nur",
    "oder",
    "ohne",
    "sagen",
    "sag",
    "schon",
    "sehr",
    "sein",
    "seine",
    "sich",
    "sie",
    "sind",
    "soll",
    "sollte",
    "über",
    "um",
    "und",
    "uns",
    "unter",
    "viel",
    "viele",
    "vom",
    "von",
    "vor",
    "war",
    "waren",
    "warum",
    "was",
    "weil",
    "welche",
    "welcher",
    "welches",
    "wenn",
    "wer",
    "werden",
    "wie",
    "wieso",
    "wir",
    "wird",
    "wo",
    "woher",
    "wohin",
    "zu",
    "zum",
    "zur",
    "the",
    "what",
    "who",
    "how",
    "why",
    "is",
    "are",
    "was",
    "were",
    "of",
    "and",
    "for",
    "with",
    "about",
    "tell",
    "explain",
    "please",
    "hoch",
    "groß",
    "alt",
    "weit",
    "schwer",
    "funktioniert",
    "einfach",
];

/// Suchbegriffe aus einer Frage: zuerst Folgen großgeschriebener Wörter
/// (Namen wie „Konrad Adenauer“), dann einzelne Wörter, die längsten zuerst.
pub fn terms(question: &str) -> Vec<String> {
    let split_words = |s: &'_ str| -> Vec<String> {
        s.split(|c: char| !(c.is_alphanumeric() || c == '-'))
            .map(|w| w.trim_matches('-').to_string())
            .filter(|w| !w.is_empty())
            .collect()
    };
    let useful = |w: &str| w.chars().count() >= 3 && !STOP.contains(&w.to_lowercase().as_str());
    let capital = |w: &str| w.chars().next().is_some_and(char::is_uppercase);
    let mut out: Vec<String> = Vec::new();
    let mut words: Vec<String> = Vec::new();
    // Namen aus mehreren Wörtern nur innerhalb eines Satzteils.
    for part in question.split(['.', '?', '!', ';', ':', ',', '\n']) {
        let ws = split_words(part);
        let mut run: Vec<&str> = Vec::new();
        for w in ws.iter().map(String::as_str).chain(std::iter::once("")) {
            if !w.is_empty() && capital(w) && useful(w) {
                run.push(w);
            } else {
                if run.len() >= 2 {
                    out.push(run.join(" "));
                }
                run.clear();
            }
        }
        words.extend(ws);
    }
    let mut single: Vec<&str> = words
        .iter()
        .map(String::as_str)
        .filter(|w| useful(w))
        .collect();
    single.sort_by_key(|w| (!capital(w), std::cmp::Reverse(w.chars().count())));
    for w in single {
        if !out.iter().any(|o| o.eq_ignore_ascii_case(w)) {
            out.push(w.to_string());
        }
    }
    out
}

/// Vergleichsform: klein, Leerraum vereinheitlicht.
fn fold(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
        .replace('_', " ")
}

/// Prozent-Kodierung für einen Suchparameter.
fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Text der ersten `<p>`-Absätze (ohne Tags, Entitäten aufgelöst), höchstens `max` Zeichen.
pub fn paragraphs(html: &str, max: usize) -> String {
    let mut out = String::new();
    let lower = html.to_ascii_lowercase();
    let mut pos = 0;
    while out.chars().count() < max {
        let Some(start) = find_tag(&lower, "<p", pos) else {
            break;
        };
        let Some(open_end) = lower[start..].find('>').map(|i| start + i + 1) else {
            break;
        };
        let end = lower[open_end..]
            .find("</p")
            .map_or(lower.len(), |i| open_end + i);
        let text = plain(&html[open_end..end]);
        if text.chars().count() > 30 {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&text);
        }
        pos = end;
    }
    if out.chars().count() > max {
        let cut: String = out.chars().take(max).collect();
        // Am letzten Satzende abschneiden, wenn möglich.
        match cut.rfind(". ") {
            Some(i) if i > max / 2 => cut[..=i].to_string(),
            _ => format!("{cut} …"),
        }
    } else {
        out
    }
}

/// Findet `<p` als ganzes Tag (nicht `<pre`, `<param` …).
fn find_tag(lower: &str, tag: &str, from: usize) -> Option<usize> {
    let mut i = from;
    while let Some(off) = lower[i..].find(tag) {
        let at = i + off;
        let next = lower.as_bytes().get(at + tag.len()).copied();
        if matches!(next, Some(b'>' | b' ' | b'\t' | b'\n' | b'\r' | b'/')) {
            return Some(at);
        }
        i = at + tag.len();
    }
    None
}

/// Entfernt Tags (auch Fußnoten-Verweise `<sup>`), löst einfache Entitäten auf.
fn plain(fragment: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    let mut skip_depth = 0usize;
    let mut tag = String::new();
    for c in fragment.chars() {
        if in_tag {
            if c == '>' {
                in_tag = false;
                let t = tag.trim().to_ascii_lowercase();
                if t.starts_with("sup") || t.starts_with("style") || t.starts_with("script") {
                    skip_depth += 1;
                } else if (t.starts_with("/sup")
                    || t.starts_with("/style")
                    || t.starts_with("/script"))
                    && skip_depth > 0
                {
                    skip_depth -= 1;
                }
                tag.clear();
            } else {
                tag.push(c);
            }
        } else if c == '<' {
            in_tag = true;
        } else if skip_depth == 0 {
            out.push(c);
        }
    }
    let decoded = out
        .replace("&nbsp;", " ")
        .replace("&#160;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&");
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_search_terms() {
        assert_eq!(terms("Wie hoch ist die Zugspitze?"), vec!["Zugspitze"]);
        let t = terms("Wer war Konrad Adenauer? Antworte kurz.");
        assert_eq!(t[0], "Konrad Adenauer");
        assert!(t.contains(&"Adenauer".to_string()));
        let t = terms("Erkläre einfach, wie eine Wärmepumpe funktioniert.");
        assert_eq!(t[0], "Wärmepumpe");
        assert!(terms("Was ist das?").is_empty());
    }

    #[test]
    fn extracts_paragraphs() {
        let html = "<html><head><style>p{}</style></head><body><table><tr><td>Infobox</td></tr></table>\
<p>Die <b>Zugspitze</b> ist mit 2962&nbsp;m der höchste Berg Deutschlands.<sup>[1]</sup></p>\
<pre>code</pre><p class=\"x\">Kurz.</p><p>Sie liegt im Wettersteingebirge &amp; gehört zu Bayern und Tirol.</p></body></html>";
        assert_eq!(
            paragraphs(html, 1000),
            "Die Zugspitze ist mit 2962 m der höchste Berg Deutschlands.\nSie liegt im Wettersteingebirge & gehört zu Bayern und Tirol."
        );
        let short = paragraphs(html, 70);
        assert!(short.chars().count() <= 72, "{short}");
    }

    #[test]
    fn encodes_query() {
        assert_eq!(encode("Konrad Adenauer"), "Konrad%20Adenauer");
        assert_eq!(encode("Wärme&x"), "W%C3%A4rme%26x");
    }

    /// Kleines Schein-Wiki: Suche und Inhalt.
    #[test]
    fn looks_up_articles_in_a_wiki() {
        let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            use std::io::{BufRead, BufReader, Write};
            for mut c in l.incoming().flatten() {
                let mut first = String::new();
                let mut r = BufReader::new(c.try_clone().unwrap());
                r.read_line(&mut first).unwrap();
                loop {
                    let mut x = String::new();
                    r.read_line(&mut x).unwrap();
                    if x == "\r\n" || x.is_empty() {
                        break;
                    }
                }
                let path = first.split(' ').nth(1).unwrap().to_string();
                let body = if path.starts_with("/api/search") && path.contains("q=Zugspitze") {
                    "[{\"title\":\"Zugspitze\",\"snippet\":\"Wikipedia\",\"url\":\"/lesen/wp/A/Zugspitze\"},{\"title\":\"Zugspitzbahn\",\"snippet\":\"\",\"url\":\"/lesen/wp/A/Zugspitzbahn\"}]".to_string()
                } else if path.starts_with("/api/search") {
                    "[]".to_string()
                } else if path == "/inhalt/wp/A/Zugspitze" {
                    "<p>Die Zugspitze ist mit 2962 m der höchste Berg Deutschlands.</p>".to_string()
                } else {
                    String::new()
                };
                let status = if body.is_empty() {
                    "404 Not Found"
                } else {
                    "200 OK"
                };
                let _ = write!(
                    c,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        let w = Wiki::new(&format!("http://127.0.0.1:{port}/")).unwrap();
        let a = w.lookup("Wie hoch ist die Zugspitze?");
        assert_eq!(a.len(), 1, "{a:?}");
        assert_eq!(a[0].title, "Zugspitze");
        assert_eq!(
            a[0].url,
            format!("http://127.0.0.1:{port}/lesen/wp/A/Zugspitze")
        );
        assert!(a[0].text.contains("2962 m"));
        assert!(context(&a).contains("[1] Zugspitze"));
        // Nicht erreichbar: leer statt Fehler.
        assert!(Wiki::new("http://127.0.0.1:9")
            .unwrap()
            .lookup("Zugspitze")
            .is_empty());
    }
}
