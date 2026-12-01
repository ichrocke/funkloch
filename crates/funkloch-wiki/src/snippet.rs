//! Kurzer Textauszug zu einem Volltext-Treffer, mit hervorgehobenen
//! Suchwörtern.
//!
//! Wie libzim aus dem Artikeltext erzeugt (der Index enthält keinen Text):
//! HTML wird in Klartext verwandelt (Skripte, Stile, Kopf, Überschrift und
//! Einzelnachweise weg, Entitäten aufgelöst, Leerraum zusammengefasst), dann
//! wird das Fenster mit den meisten verschiedenen Suchwörtern gewählt. Alles
//! ist begrenzt: höchstens [`MAX_HTML_BYTES`] HTML und [`MAX_TEXT_CHARS`]
//! Zeichen Text je Artikel.

use crate::volltext::normalize;
use crate::web::esc;

/// So viel HTML wird höchstens gelesen.
pub const MAX_HTML_BYTES: usize = 384 * 1024;
/// So viel Klartext wird höchstens durchsucht.
pub const MAX_TEXT_CHARS: usize = 60_000;
/// Länge eines Auszugs (Zeichen, ungefähr).
pub const EXCERPT_CHARS: usize = 220;

/// Teil eines Auszugs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// Text.
    pub text: String,
    /// Suchwort (hervorheben)?
    pub hit: bool,
}

/// Elemente, deren Inhalt nicht in den Auszug gehört.
const SKIP: &[&str] = &[
    "head", "script", "style", "noscript", "template", "title", "svg", "math", "h1", "button",
    "select",
];

/// Elemente, die einen Abstand bedeuten.
const BLOCK: &[&str] = &[
    "p",
    "div",
    "br",
    "li",
    "ul",
    "ol",
    "tr",
    "td",
    "th",
    "table",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "section",
    "dd",
    "dt",
    "dl",
    "blockquote",
    "figure",
    "figcaption",
    "caption",
    "article",
    "header",
    "footer",
    "aside",
    "nav",
    "hr",
    "pre",
];

/// Zusätzlich übersprungen, wenn nur Fließtext gewünscht ist (Infoboxen,
/// Tabellen, Bildunterschriften).
const NOT_PROSE: &[&str] = &["table", "figure"];

/// Klassen von Elementen, die nicht zum Fließtext gehören: Einzelnachweise
/// und der Lizenzfuß, den Kiwix unter jeden Artikel setzt.
const NOT_PROSE_CLASSES: &[&str] = &["references", "reflist", "zim-footer", "navbox"];

/// Wert des Attributs `class` (Tag in Kleinbuchstaben, ohne `<`/`>`).
fn class_of(tag: &str) -> &str {
    for q in ['"', '\''] {
        if let Some(p) = tag.find(&format!("class={q}")) {
            let rest = &tag[p + 7..];
            return rest.split(q).next().unwrap_or("");
        }
    }
    ""
}

/// HTML → Klartext (höchstens `max_chars` Zeichen). `prose_only`: ohne
/// Tabellen und Abbildungen (Infoboxen stehen bei Wikipedia ganz vorn und
/// geben schlechte Auszüge).
pub fn html_to_text(html: &[u8], max_chars: usize, prose_only: bool) -> String {
    let html = String::from_utf8_lossy(&html[..html.len().min(MAX_HTML_BYTES)]);
    let s = html.as_ref();
    let lower = s.to_ascii_lowercase();
    let mut out = String::new();
    let mut chars = 0usize;
    let mut space = true;
    let mut i = 0usize;
    let push = |out: &mut String, chars: &mut usize, space: &mut bool, c: char| {
        if c.is_whitespace() || c == '\u{a0}' {
            if !*space {
                out.push(' ');
                *chars += 1;
                *space = true;
            }
        } else if c != '\u{ad}' {
            out.push(c);
            *chars += 1;
            *space = false;
        }
    };
    while i < s.len() && chars < max_chars {
        let rest = &s[i..];
        if rest.starts_with("<!--") {
            i += rest.find("-->").map(|p| p + 3).unwrap_or(rest.len());
            continue;
        }
        let tag_start = rest
            .as_bytes()
            .get(1)
            .is_some_and(|b| b.is_ascii_alphabetic() || matches!(b, b'/' | b'!' | b'?'));
        if rest.starts_with('<') && tag_start {
            let Some(end) = tag_end(rest) else {
                break;
            };
            let tag = &lower[i + 1..i + end];
            let closing = tag.starts_with('/');
            let name: String = tag
                .trim_start_matches('/')
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect();
            i += end + 1;
            let self_closing = tag.ends_with('/');
            // Einzelnachweise ([1], [2] …) überspringen, ebenso Kopf, Skripte …
            let skip = !closing
                && !self_closing
                && (SKIP.contains(&name.as_str())
                    || (prose_only && NOT_PROSE.contains(&name.as_str()))
                    || (prose_only
                        && class_of(tag)
                            .split_whitespace()
                            .any(|c| NOT_PROSE_CLASSES.contains(&c)))
                    || (name == "sup" && tag.contains("reference")));
            if skip {
                match skip_element(&lower, i, &name) {
                    Some(end) => i = end,
                    None => break,
                }
                // Einzelnachweise kleben am Wort davor; sonst ein Abstand.
                if name != "sup" {
                    push(&mut out, &mut chars, &mut space, ' ');
                }
            } else if BLOCK.contains(&name.as_str()) {
                push(&mut out, &mut chars, &mut space, ' ');
            }
            continue;
        }
        if rest.starts_with('&') {
            if let Some((c, len)) = entity(rest) {
                for ch in c.chars() {
                    push(&mut out, &mut chars, &mut space, ch);
                }
                i += len;
                continue;
            }
        }
        let c = rest.chars().next().unwrap_or(' ');
        push(&mut out, &mut chars, &mut space, c);
        i += c.len_utf8();
    }
    out.trim().to_string()
}

/// Überspringt den Rest des Elements `name` ab `from` (nach dem öffnenden
/// Tag), auch verschachtelt. Liefert die Position hinter dem schließenden Tag.
fn skip_element(lower: &str, from: usize, name: &str) -> Option<usize> {
    let open = format!("<{name}");
    let close = format!("</{name}");
    let mut depth = 1usize;
    let mut i = from;
    while depth > 0 {
        let next_close = i + lower[i..].find(&close)?;
        let mut j = i;
        while let Some(p) = lower[j..next_close].find(&open) {
            let at = j + p;
            let after = lower.as_bytes().get(at + open.len());
            if after.is_some_and(|b| !b.is_ascii_alphanumeric()) {
                depth += 1;
            }
            j = at + open.len();
        }
        depth -= 1;
        i = next_close
            + tag_end(&lower[next_close..])
                .map(|e| e + 1)
                .unwrap_or(lower.len() - next_close);
    }
    Some(i)
}

/// Ende eines Tags (Position des `>`), Anführungszeichen in Attributen beachtet.
fn tag_end(s: &str) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (i, b) in s.bytes().enumerate().skip(1) {
        match (quote, b) {
            (None, b'"' | b'\'') => quote = Some(b),
            (Some(q), _) if q == b => quote = None,
            (None, b'>') => return Some(i),
            _ => {}
        }
    }
    None
}

/// Liest eine Entität am Anfang von `s` → (Text, Länge).
fn entity(s: &str) -> Option<(String, usize)> {
    // Byteweise suchen: Die ersten 12 Bytes können mitten in einem Zeichen enden.
    let end = s.bytes().take(12).position(|b| b == b';')?;
    let name = &s[1..end];
    let text = if let Some(num) = name.strip_prefix('#') {
        let n = match num.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => num.parse().ok()?,
        };
        char::from_u32(n)
            .filter(|c| !c.is_control() || c.is_whitespace())?
            .to_string()
    } else {
        let c = match name {
            "amp" => "&",
            "lt" => "<",
            "gt" => ">",
            "quot" => "\"",
            "apos" => "'",
            "nbsp" | "ensp" | "emsp" | "thinsp" => " ",
            "shy" | "zwnj" | "zwj" | "lrm" | "rlm" => "",
            "ndash" => "–",
            "mdash" => "—",
            "hellip" => "…",
            "laquo" => "«",
            "raquo" => "»",
            "bdquo" => "„",
            "ldquo" => "“",
            "rdquo" => "”",
            "sbquo" => "‚",
            "lsquo" => "‘",
            "rsquo" => "’",
            "middot" => "·",
            "times" => "×",
            "deg" => "°",
            "euro" => "€",
            "copy" => "©",
            "reg" => "®",
            "sect" => "§",
            "auml" => "ä",
            "ouml" => "ö",
            "uuml" => "ü",
            "Auml" => "Ä",
            "Ouml" => "Ö",
            "Uuml" => "Ü",
            "szlig" => "ß",
            "eacute" => "é",
            "egrave" => "è",
            "aacute" => "á",
            "agrave" => "à",
            _ => return None,
        };
        c.to_string()
    };
    Some((text, end + 1))
}

/// Passt ein Wort (normalisiert) zu einem Suchbegriff (Wortstamm)?
/// Gleich, oder der Stamm ist ein Anfang des Wortes (ab drei Zeichen):
/// „hauptstadt“ passt zu „Hauptstädte“, „fotosynthes“ zu „Fotosynthese“.
pub fn matches_term(word_normalized: &str, term: &str) -> bool {
    !term.is_empty()
        && (word_normalized == term
            || (term.chars().count() >= 3 && word_normalized.starts_with(term)))
}

/// Auszug aus `text` mit den meisten verschiedenen Suchbegriffen (`terms`
/// wie aus dem Index: klein, ohne Akzente, Wortstamm).
pub fn excerpt(text: &str, terms: &[String], max_chars: usize) -> Vec<Piece> {
    let chars: Vec<char> = text.chars().take(MAX_TEXT_CHARS).collect();
    // Wörter: (Anfang, Ende) in Zeichen, und welcher Begriff passt.
    let mut words: Vec<(usize, usize, Option<usize>)> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_alphanumeric() {
            let start = i;
            while i < chars.len() && chars[i].is_alphanumeric() {
                i += 1;
            }
            let w: String = chars[start..i].iter().collect();
            let n = normalize(&w);
            let t = terms.iter().position(|t| matches_term(&n, t));
            words.push((start, i, t));
        } else {
            i += 1;
        }
    }
    let hits: Vec<usize> = (0..words.len()).filter(|&w| words[w].2.is_some()).collect();
    let lead = max_chars / 5;
    // Bestes Fenster: meiste verschiedene Begriffe, dann meiste Treffer, dann früh.
    let mut best = (0usize, 0usize, 0usize); // (Begriffe, Treffer, Anfang)
    for &h in hits.iter().take(200) {
        let start = snap_start(&chars, words[h].0.saturating_sub(lead));
        let end = start + max_chars;
        let mut seen = vec![false; terms.len()];
        let mut count = 0;
        for &k in &hits {
            let (ws, we, t) = words[k];
            if ws >= start && we <= end {
                count += 1;
                if let Some(t) = t {
                    seen[t] = true;
                }
            }
        }
        let distinct = seen.iter().filter(|&&s| s).count();
        if (distinct, count) > (best.0, best.1) {
            best = (distinct, count, start);
        }
    }
    let start = snap_start(&chars, best.2);
    let mut end = (start + max_chars).min(chars.len());
    if end < chars.len() {
        // Am Wortende aufhören.
        while end > start && chars[end - 1].is_alphanumeric() && chars[end].is_alphanumeric() {
            end -= 1;
        }
    }
    let mut pieces = Vec::new();
    let mut plain = String::new();
    if start > 0 {
        plain.push_str("… ");
    }
    let mut pos = start;
    for &(ws, we, t) in words.iter().filter(|w| w.0 >= start && w.1 <= end) {
        if t.is_none() {
            continue;
        }
        plain.extend(&chars[pos..ws]);
        if !plain.is_empty() {
            pieces.push(Piece {
                text: std::mem::take(&mut plain),
                hit: false,
            });
        }
        pieces.push(Piece {
            text: chars[ws..we].iter().collect(),
            hit: true,
        });
        pos = we;
    }
    plain.extend(&chars[pos..end]);
    let trimmed = plain.trim_end().to_string();
    let mut plain = trimmed;
    if end < chars.len() {
        plain.push_str(" …");
    }
    if !plain.is_empty() {
        pieces.push(Piece {
            text: plain,
            hit: false,
        });
    }
    pieces
}

/// Nicht mitten in einem Wort beginnen.
fn snap_start(chars: &[char], mut start: usize) -> usize {
    start = start.min(chars.len());
    while start > 0 && start < chars.len() && chars[start - 1].is_alphanumeric() {
        start -= 1;
    }
    while start < chars.len() && chars[start].is_whitespace() {
        start += 1;
    }
    start
}

/// Auszug als HTML (`<mark>` um die Suchwörter, alles andere maskiert).
pub fn to_html(pieces: &[Piece]) -> String {
    pieces
        .iter()
        .map(|p| {
            if p.hit {
                format!("<mark>{}</mark>", esc(&p.text))
            } else {
                esc(&p.text)
            }
        })
        .collect()
}

/// Auszug als Klartext (für `/api/search`).
pub fn to_plain(pieces: &[Piece]) -> String {
    pieces.iter().map(|p| p.text.as_str()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terms(t: &[&str]) -> Vec<String> {
        t.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn html_is_stripped_safely() {
        let html = br##"<!doctype html><html><head><title>T</title><style>p{color:red}</style>
<script>alert("x<p>")</script></head><body><h1 class="t">Paris</h1>
<p>Paris ist die <b>Hauptstadt</b> von&nbsp;Frankreich<sup id="cite_ref-1" class="reference"><a href="#c">[1]</a></sup>.</p>
<!-- <p>versteckt</p> --><p>Fl&auml;che &amp; Einwohner: 2&#160;Mio. &#x2013; &unbekannt; <img alt="Bild" src="a.png"/>Ende</p>
<div title="a > b">Text &lt;script&gt;</div></body></html>"##;
        let t = html_to_text(html, 10_000, false);
        assert_eq!(
            t,
            "Paris ist die Hauptstadt von Frankreich. Fläche & Einwohner: 2 Mio. – &unbekannt; Ende Text <script>"
        );
    }

    #[test]
    fn html_limits_and_broken_input() {
        assert_eq!(html_to_text(b"<p>abc", 10, false), "abc");
        assert_eq!(html_to_text(b"abc <b", 10, false), "abc");
        assert_eq!(html_to_text(b"<script>never closed", 10, false), "");
        assert_eq!(
            html_to_text("äöü".repeat(100).as_bytes(), 5, false),
            "äöüäö"
        );
        let ok = html_to_text(&[0xff, 0xfe, b'a'], 10, false);
        assert!(ok.ends_with('a'));
    }

    #[test]
    fn prose_only_skips_nested_tables() {
        let html = b"<p>Vorher</p><div class='zim-footer'>Lizenz<div>x</div></div><ol class=\"mw-references references\"><li>Nachweis</li></ol><table class=\"infobox\"><tr><td>Staat<table><tr><td>innen</td></tr></table>noch Box</td></tr></table><p>Paris ist sch&ouml;n, 3 < 4.</p><figure>Bild</figure>";
        assert_eq!(
            html_to_text(html, 1000, true),
            "Vorher Paris ist schön, 3 < 4."
        );
        assert_eq!(
            html_to_text(html, 1000, false),
            "Vorher Lizenz x Nachweis Staat innen noch Box Paris ist schön, 3 < 4. Bild"
        );
    }

    /// Zufällige Eingaben (viele Mehrbyte-Zeichen, Tags, Entitäten): keine Panik.
    #[test]
    fn random_input_never_panics() {
        let parts = [
            "<",
            ">",
            "&",
            ";",
            "&#",
            "&#x",
            "“",
            "„",
            "ä",
            "€",
            "😀",
            "<p>",
            "</p>",
            "<table",
            "</table>",
            "<sup class=\"reference\">",
            "</sup>",
            "<!--",
            "-->",
            "\"",
            "'",
            "a",
            " ",
            "class='zim-footer'",
            "<div",
            "</div>",
            "&amp;",
            "&#8220;",
            "&#xD800;",
            "\u{0301}",
        ];
        let terms = vec!["a".to_string(), "aa".to_string(), "€".to_string()];
        let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
        for _ in 0..3000 {
            let mut s = String::new();
            let n = (seed % 40) as usize;
            for _ in 0..n {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                s.push_str(parts[(seed % parts.len() as u64) as usize]);
            }
            for prose in [true, false] {
                let t = html_to_text(s.as_bytes(), 1000, prose);
                let p = excerpt(&t, &terms, 20);
                let _ = to_html(&p);
            }
            // Auch abgeschnittene Bytes (ungültiges UTF-8).
            let b = s.as_bytes();
            let _ = html_to_text(&b[..b.len() / 2], 1000, true);
        }
    }

    #[test]
    fn matching_uses_stems_and_ignores_accents() {
        assert!(matches_term("hauptstadte", "hauptstadt"));
        assert!(matches_term(&normalize("Hauptstädte"), "hauptstadt"));
        assert!(matches_term(&normalize("Frankreichs"), "frankreich"));
        assert!(!matches_term("an", "a"));
        assert!(matches_term("a", "a"));
        assert!(!matches_term("x", ""));
    }

    #[test]
    fn excerpt_picks_window_with_most_terms() {
        let filler = "Lorem ipsum dolor sit amet. ".repeat(20);
        let text = format!(
            "{filler}Die Stadt liegt am Fluss. {filler}Paris ist die Hauptstadt von Frankreich und größte Stadt. {filler}"
        );
        let p = excerpt(&text, &terms(&["hauptstadt", "frankreich"]), 120);
        let html = to_html(&p);
        assert!(html.contains("<mark>Hauptstadt</mark>"), "{html}");
        assert!(html.contains("<mark>Frankreich</mark>"), "{html}");
        assert!(html.starts_with("… ") && html.ends_with(" …"), "{html}");
        let plain = to_plain(&p);
        assert!(plain.chars().count() <= 130, "{plain}");
        assert!(!plain.contains("<mark>"));
    }

    #[test]
    fn excerpt_without_hits_takes_beginning() {
        let p = excerpt("Ein kurzer Text.", &terms(&["xyz"]), 100);
        assert_eq!(to_plain(&p), "Ein kurzer Text.");
        assert!(p.iter().all(|x| !x.hit));
        let long = "wort ".repeat(100);
        let p = excerpt(&long, &[], 30);
        let s = to_plain(&p);
        assert!(s.starts_with("wort") && s.ends_with(" …"), "{s}");
        assert!(excerpt("", &terms(&["a"]), 10).is_empty());
    }

    #[test]
    fn excerpt_escapes_html() {
        let p = excerpt("a <b> & Umlaut-Übel", &terms(&["ubel"]), 100);
        assert_eq!(to_html(&p), "a &lt;b&gt; &amp; Umlaut-<mark>Übel</mark>");
    }
}
