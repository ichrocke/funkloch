//! Kleine, sichere Markdown-Darstellung für Notizen.
//!
//! Unterstützt: Überschriften (`#` … `######`), Absätze (Zeilenumbrüche
//! bleiben erhalten), Listen (`-`, `*`, `+`, `1.`), verschachtelt per
//! Einrückung, Aufgaben (`- [ ]`, `- [x]`), Zitate (`>`), Trennlinien
//! (`---`), Codeblöcke (```` ``` ````), **fett**, *kursiv*, `Code` und Links.
//!
//! Sicherheit: **Jeder** Text aus der Notiz wird maskiert ausgegeben; rohes
//! HTML aus der Notiz erscheint nie als HTML. Links werden nur zu Links, wenn
//! der Aufrufer sie als intern erkennt (andere Notizen); alle anderen
//! (Internet, `javascript:` …) bleiben sichtbarer Text.

use std::collections::HashMap;

use crate::texte::html;

/// Bestimmt das Ziel eines Links: `Some(adresse)` für interne Links, sonst `None`.
pub type LinkZiel<'a> = &'a dyn Fn(&str) -> Option<String>;

/// Höchste Verschachtelung von Listen.
const MAX_LISTENTIEFE: usize = 6;
/// Höchste Verschachtelung von Hervorhebungen.
const MAX_INLINE_TIEFE: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Art {
    Punkte,
    Nummern,
}

struct Liste {
    art: Art,
    einzug: usize,
}

/// Wandelt Markdown in sicheres HTML.
pub fn rendern(text: &str, link: LinkZiel<'_>) -> String {
    let mut r = Renderer {
        out: String::with_capacity(text.len() + text.len() / 4),
        absatz: Vec::new(),
        zitat: Vec::new(),
        listen: Vec::new(),
        leerzeile: false,
        link,
    };
    let mut code: Option<(String, String)> = None; // (Zaun, Inhalt)
    for zeile in text.lines() {
        if let Some((zaun, inhalt)) = &mut code {
            if zeile.trim_start().starts_with(zaun.as_str())
                && zeile.trim().chars().all(|c| zaun.starts_with(c))
            {
                r.out.push_str("<pre><code>");
                r.out.push_str(&html(inhalt));
                r.out.push_str("</code></pre>\n");
                code = None;
            } else {
                inhalt.push_str(zeile);
                inhalt.push('\n');
            }
            continue;
        }
        let einzug = einzug(zeile);
        let t = zeile.trim();
        if t.starts_with("```") || t.starts_with("~~~") {
            r.alles_schliessen();
            let zaun: String = t
                .chars()
                .take_while(|c| *c == t.as_bytes()[0] as char)
                .collect();
            code = Some((zaun, String::new()));
        } else if t.is_empty() {
            r.absatz_schliessen();
            r.zitat_schliessen();
            r.leerzeile = true;
        } else if let Some((stufe, inhalt)) = ueberschrift(t) {
            r.alles_schliessen();
            // # ist der Seitentitel-Ebene untergeordnet: # → h2, ## → h3, …
            let h = (stufe + 1).min(6);
            r.out.push_str(&format!("<h{h}>"));
            r.inline(inhalt, 0);
            r.out.push_str(&format!("</h{h}>\n"));
        } else if trennlinie(t) {
            r.alles_schliessen();
            r.out.push_str("<hr>\n");
        } else if let Some(punkt) = listenpunkt(t) {
            r.absatz_schliessen();
            r.zitat_schliessen();
            r.listenpunkt(einzug, punkt);
        } else if let Some(rest) = t.strip_prefix('>') {
            r.absatz_schliessen();
            r.listen_schliessen(0);
            let rest = rest.strip_prefix(' ').unwrap_or(rest);
            r.zitat.push(rest.to_string());
        } else if !r.listen.is_empty() && !r.leerzeile && r.absatz.is_empty() {
            // Fortsetzungszeile eines Listenpunkts.
            r.out.push_str("<br>");
            r.inline(t, 0);
        } else {
            if r.leerzeile {
                r.listen_schliessen(0);
            }
            r.zitat_schliessen();
            r.absatz.push(t.to_string());
        }
        if !t.is_empty() {
            r.leerzeile = false;
        }
    }
    if let Some((_, inhalt)) = code {
        r.out.push_str("<pre><code>");
        r.out.push_str(&html(&inhalt));
        r.out.push_str("</code></pre>\n");
    }
    r.alles_schliessen();
    r.out
}

struct Punkt<'a> {
    art: Art,
    start: u64,
    aufgabe: Option<bool>,
    text: &'a str,
}

fn einzug(zeile: &str) -> usize {
    let mut n = 0;
    for c in zeile.chars() {
        match c {
            ' ' => n += 1,
            '\t' => n += 4,
            _ => break,
        }
    }
    n
}

fn ueberschrift(t: &str) -> Option<(usize, &str)> {
    let stufe = t.chars().take_while(|c| *c == '#').count();
    if !(1..=6).contains(&stufe) {
        return None;
    }
    let rest = &t[stufe..];
    if rest.is_empty() {
        return None;
    }
    let inhalt = rest.strip_prefix([' ', '\t'])?;
    Some((stufe, inhalt.trim().trim_end_matches('#').trim_end()))
}

fn trennlinie(t: &str) -> bool {
    let ohne: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    ohne.len() >= 3
        && ["-", "*", "_"]
            .iter()
            .any(|z| ohne.chars().all(|c| c.to_string() == *z))
}

fn listenpunkt(t: &str) -> Option<Punkt<'_>> {
    let (art, start, rest) = if let Some(r) = t
        .strip_prefix("- ")
        .or_else(|| t.strip_prefix("* "))
        .or_else(|| t.strip_prefix("+ "))
    {
        (Art::Punkte, 1, r)
    } else if matches!(t, "-" | "*" | "+") {
        (Art::Punkte, 1, "")
    } else {
        let ziffern = t.chars().take_while(char::is_ascii_digit).count();
        if ziffern == 0 || ziffern > 9 {
            return None;
        }
        let rest = &t[ziffern..];
        let rest = rest
            .strip_prefix(". ")
            .or_else(|| rest.strip_prefix(") "))?;
        (Art::Nummern, t[..ziffern].parse().ok()?, rest)
    };
    let (aufgabe, text) = if let Some(r) = rest.strip_prefix("[ ]") {
        (Some(false), r)
    } else if let Some(r) = rest
        .strip_prefix("[x]")
        .or_else(|| rest.strip_prefix("[X]"))
    {
        (Some(true), r)
    } else {
        (None, rest)
    };
    // `[ ]` nur als Kästchen, wenn danach Leerraum oder Zeilenende kommt.
    if aufgabe.is_some() && !(text.is_empty() || text.starts_with(' ')) {
        return Some(Punkt {
            art,
            start,
            aufgabe: None,
            text: rest,
        });
    }
    Some(Punkt {
        art,
        start,
        aufgabe,
        text: text.trim_start(),
    })
}

struct Renderer<'a> {
    out: String,
    absatz: Vec<String>,
    zitat: Vec<String>,
    listen: Vec<Liste>,
    leerzeile: bool,
    link: LinkZiel<'a>,
}

impl Renderer<'_> {
    fn absatz_schliessen(&mut self) {
        if self.absatz.is_empty() {
            return;
        }
        let zeilen = std::mem::take(&mut self.absatz);
        self.out.push_str("<p>");
        for (i, z) in zeilen.iter().enumerate() {
            if i > 0 {
                self.out.push_str("<br>\n");
            }
            self.inline(z, 0);
        }
        self.out.push_str("</p>\n");
    }

    fn zitat_schliessen(&mut self) {
        if self.zitat.is_empty() {
            return;
        }
        let zeilen = std::mem::take(&mut self.zitat);
        self.out.push_str("<blockquote><p>");
        for (i, z) in zeilen.iter().enumerate() {
            if i > 0 {
                self.out.push_str("<br>\n");
            }
            self.inline(z, 0);
        }
        self.out.push_str("</p></blockquote>\n");
    }

    /// Schließt Listen, bis höchstens `bleiben` offen sind.
    fn listen_schliessen(&mut self, bleiben: usize) {
        while self.listen.len() > bleiben {
            let l = self.listen.pop().expect("nicht leer");
            self.out.push_str(match l.art {
                Art::Punkte => "</li></ul>\n",
                Art::Nummern => "</li></ol>\n",
            });
        }
    }

    fn alles_schliessen(&mut self) {
        self.absatz_schliessen();
        self.zitat_schliessen();
        self.listen_schliessen(0);
    }

    fn liste_oeffnen(&mut self, p: &Punkt<'_>, einzug: usize) {
        match p.art {
            Art::Punkte => self.out.push_str("<ul>"),
            Art::Nummern if p.start != 1 => {
                self.out.push_str(&format!("<ol start=\"{}\">", p.start))
            }
            Art::Nummern => self.out.push_str("<ol>"),
        }
        self.listen.push(Liste { art: p.art, einzug });
    }

    fn listenpunkt(&mut self, einzug: usize, p: Punkt<'_>) {
        // Tiefere Listen schließen.
        while self.listen.last().is_some_and(|l| l.einzug > einzug) {
            self.listen_schliessen(self.listen.len() - 1);
        }
        match self.listen.last() {
            Some(l) if l.einzug == einzug || self.listen.len() >= MAX_LISTENTIEFE => {
                if l.art == p.art {
                    self.out.push_str("</li>\n");
                } else {
                    self.listen_schliessen(self.listen.len() - 1);
                    self.liste_oeffnen(&p, einzug);
                }
            }
            _ => self.liste_oeffnen(&p, einzug),
        }
        match p.aufgabe {
            Some(erledigt) => {
                self.out.push_str(if erledigt {
                    "<li class=\"aufgabe erledigt\"><input type=\"checkbox\" disabled checked> "
                } else {
                    "<li class=\"aufgabe\"><input type=\"checkbox\" disabled> "
                });
            }
            None => self.out.push_str("<li>"),
        }
        self.inline(p.text, 0);
    }

    /// Hervorhebungen, Code und Links innerhalb einer Zeile.
    fn inline(&mut self, s: &str, tiefe: usize) {
        let mut f = Finder::new(s);
        let b = s.as_bytes();
        let mut i = 0;
        while i < s.len() {
            let c = b[i];
            match c {
                b'\\' if i + 1 < s.len() && b[i + 1].is_ascii_punctuation() => {
                    self.out.push_str(&html(&s[i + 1..i + 2]));
                    i += 2;
                    continue;
                }
                b'`' => {
                    let n = s[i..].bytes().take_while(|c| *c == b'`').count();
                    let zaun = &s[i..i + n];
                    if let Some(ende) = f.finde(zaun, i + n) {
                        let inhalt = &s[i + n..ende];
                        let inhalt =
                            if inhalt.len() > 2 && inhalt.starts_with(' ') && inhalt.ends_with(' ')
                            {
                                &inhalt[1..inhalt.len() - 1]
                            } else {
                                inhalt
                            };
                        self.out.push_str("<code>");
                        self.out.push_str(&html(inhalt));
                        self.out.push_str("</code>");
                        i = ende + n;
                    } else {
                        self.out.push_str(zaun);
                        i += n;
                    }
                    continue;
                }
                b'*' | b'_' if tiefe < MAX_INLINE_TIEFE => {
                    let doppelt = s[i..].len() > 1 && b[i + 1] == c;
                    let zeichen = if doppelt { &s[i..i + 2] } else { &s[i..i + 1] };
                    let start = i + zeichen.len();
                    let vorher_wort = i > 0 && wortzeichen(s, i, true);
                    let passt = |ende: usize| {
                        ende > start
                            && !s[start..].starts_with(char::is_whitespace)
                            && !s[..ende].ends_with(char::is_whitespace)
                            && (c == b'*' || !wortzeichen(s, ende + zeichen.len(), false))
                    };
                    if !(c == b'_' && vorher_wort) {
                        if let Some(ende) = f.finde(zeichen, start).filter(|e| passt(*e)) {
                            let tag = if doppelt { "strong" } else { "em" };
                            self.out.push_str(&format!("<{tag}>"));
                            self.inline(&s[start..ende], tiefe + 1);
                            self.out.push_str(&format!("</{tag}>"));
                            i = ende + zeichen.len();
                            continue;
                        }
                    }
                    self.out.push_str(zeichen);
                    i += zeichen.len();
                    continue;
                }
                b'!' if s[i + 1..].starts_with('[') => {
                    // Bilder gibt es nicht: nur der Beschreibungstext bleibt.
                    if let Some((text, _ziel, ende)) = link_teile(&mut f, s, i + 1) {
                        self.out.push_str(&html(text));
                        i = ende;
                        continue;
                    }
                }
                b'[' if tiefe < MAX_INLINE_TIEFE => {
                    if let Some((text, ziel, ende)) = link_teile(&mut f, s, i) {
                        match (self.link)(ziel.trim()) {
                            Some(href) => {
                                self.out.push_str(&format!("<a href=\"{}\">", html(&href)));
                                self.inline(text, tiefe + 1);
                                self.out.push_str("</a>");
                            }
                            None => {
                                self.inline(text, tiefe + 1);
                                if ziel.trim() != text.trim() && !ziel.trim().is_empty() {
                                    self.out.push_str(" <span class=\"link-ziel\">(");
                                    self.out.push_str(&html(ziel.trim()));
                                    self.out.push_str(")</span>");
                                }
                            }
                        }
                        i = ende;
                        continue;
                    }
                }
                _ => {}
            }
            // Ein ganzes Zeichen (UTF-8) maskiert ausgeben.
            let len = s[i..].chars().next().map_or(1, char::len_utf8);
            self.out.push_str(&html(&s[i..i + len]));
            i += len;
        }
    }
}

/// `[text](ziel)` ab Position `i` (dort steht `[`): (Text, Ziel, Ende).
fn link_teile<'s>(f: &mut Finder<'s>, s: &'s str, i: usize) -> Option<(&'s str, &'s str, usize)> {
    let mitte = f.finde("](", i + 1)?;
    let ende = f.finde(")", mitte + 2)?;
    let text = &s[i + 1..mitte];
    if text.contains('[') && f.finde("[", i + 1).is_some_and(|p| p < mitte) {
        // Verschachtelte Klammern: nicht als Link deuten.
        return None;
    }
    Some((text, &s[mitte + 2..ende], ende + 1))
}

/// Ist das Zeichen vor (`vorher`) bzw. an Position `i` ein Buchstabe/eine Ziffer?
fn wortzeichen(s: &str, i: usize, vorher: bool) -> bool {
    let c = if vorher {
        s[..i].chars().next_back()
    } else {
        s.get(i..).and_then(|r| r.chars().next())
    };
    c.is_some_and(char::is_alphanumeric)
}

/// Sucht Teiltexte vorwärts und merkt sich Ergebnisse, damit lange Zeilen
/// mit vielen öffnenden Zeichen nicht quadratisch viel Zeit kosten.
struct Finder<'s> {
    s: &'s str,
    /// Nadel → (gesucht ab, gefunden bei)
    memo: HashMap<&'s str, (usize, Option<usize>)>,
}

impl<'s> Finder<'s> {
    fn new(s: &'s str) -> Self {
        Self {
            s,
            memo: HashMap::new(),
        }
    }

    fn finde(&mut self, nadel: &'s str, ab: usize) -> Option<usize> {
        if ab > self.s.len() {
            return None;
        }
        if let Some(&(von, treffer)) = self.memo.get(nadel) {
            match treffer {
                None if ab >= von => return None,
                Some(t) if ab >= von && ab <= t => return Some(t),
                _ => {}
            }
        }
        let treffer = self.s.get(ab..)?.find(nadel).map(|p| p + ab);
        self.memo.insert(nadel, (ab, treffer));
        treffer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn md(s: &str) -> String {
        rendern(s, &|ziel: &str| {
            ziel.ends_with(".md")
                .then(|| format!("/notiz/{}", ziel.replace(' ', "%20")))
        })
    }

    #[test]
    fn grundformen() {
        assert_eq!(md("# Titel"), "<h2>Titel</h2>\n");
        assert_eq!(md("### Klein ###"), "<h4>Klein</h4>\n");
        assert_eq!(md("#kein Titel"), "<p>#kein Titel</p>\n");
        assert_eq!(
            md("Zeile 1\nZeile 2\n\nNeu"),
            "<p>Zeile 1<br>\nZeile 2</p>\n<p>Neu</p>\n"
        );
        assert_eq!(
            md("**fett** und *kursiv* und _auch_"),
            "<p><strong>fett</strong> und <em>kursiv</em> und <em>auch</em></p>\n"
        );
        assert_eq!(md("snake_case_name"), "<p>snake_case_name</p>\n");
        assert_eq!(md("2 * 3 * 4"), "<p>2 * 3 * 4</p>\n");
        assert_eq!(md("`a < b`"), "<p><code>a &lt; b</code></p>\n");
        assert_eq!(
            md("``code mit ` drin``"),
            "<p><code>code mit ` drin</code></p>\n"
        );
        assert_eq!(md("\\*kein\\*"), "<p>*kein*</p>\n");
        assert_eq!(md("---"), "<hr>\n");
        assert_eq!(
            md("> Zitat\n> weiter"),
            "<blockquote><p>Zitat<br>\nweiter</p></blockquote>\n"
        );
        assert_eq!(
            md("```\n<b>x</b>\n  y\n```"),
            "<pre><code>&lt;b&gt;x&lt;/b&gt;\n  y\n</code></pre>\n"
        );
        assert_eq!(md("```\noffen"), "<pre><code>offen\n</code></pre>\n");
    }

    #[test]
    fn listen_und_aufgaben() {
        assert_eq!(md("- a\n- b"), "<ul><li>a</li>\n<li>b</li></ul>\n");
        assert_eq!(
            md("3. drei\n4. vier"),
            "<ol start=\"3\"><li>drei</li>\n<li>vier</li></ol>\n"
        );
        assert_eq!(
            md("- [ ] Brot\n- [x] Milch"),
            "<ul><li class=\"aufgabe\"><input type=\"checkbox\" disabled> Brot</li>\n\
<li class=\"aufgabe erledigt\"><input type=\"checkbox\" disabled checked> Milch</li></ul>\n"
        );
        assert_eq!(
            md("- a\n  - b\n  - c\n- d"),
            "<ul><li>a<ul><li>b</li>\n<li>c</li></ul>\n</li>\n<li>d</li></ul>\n"
        );
        assert_eq!(md("- a\n  weiter"), "<ul><li>a<br>weiter</li></ul>\n");
        assert_eq!(md("- a\n\n- b"), "<ul><li>a</li>\n<li>b</li></ul>\n");
        assert_eq!(md("- a\n\nText"), "<ul><li>a</li></ul>\n<p>Text</p>\n");
        assert_eq!(
            md("- a\n1. b"),
            "<ul><li>a</li></ul>\n<ol><li>b</li></ol>\n"
        );
        // Tiefe begrenzt
        let tief: String = (0..30)
            .map(|i| format!("{}- x\n", "  ".repeat(i)))
            .collect();
        let h = md(&tief);
        assert!(h.matches("<ul>").count() <= MAX_LISTENTIEFE);
        assert_eq!(h.matches("<ul>").count(), h.matches("</ul>").count());
    }

    #[test]
    fn links_nur_intern() {
        assert_eq!(
            md("[Einkauf](Einkauf Woche.md)"),
            "<p><a href=\"/notiz/Einkauf%20Woche.md\">Einkauf</a></p>\n"
        );
        assert_eq!(
            md("[Wetter](https://example.org/)"),
            "<p>Wetter <span class=\"link-ziel\">(https://example.org/)</span></p>\n"
        );
        assert_eq!(md("![Bild](x.png)"), "<p>Bild</p>\n");
        assert_eq!(
            md("<https://example.org>"),
            "<p>&lt;https://example.org&gt;</p>\n"
        );
    }

    #[test]
    fn xss_bleibt_text() {
        for (ein, verboten) in [
            ("<script>alert(1)</script>", "<script"),
            ("<img src=x onerror=alert(1)>", "<img"),
            ("[klick](javascript:alert(1))", "href"),
            ("[klick](JaVaScRiPt:alert(1).md)", "<a "),
            ("**<iframe src=x>**", "<iframe"),
            ("# <svg onload=alert(1)>", "<svg"),
            ("- [ ] <a href=x>", "<a "),
            ("> <style>*{}</style>", "<style"),
            ("`</code><script>`", "<script"),
            ("```\n</pre><script>\n```", "<script"),
            ("[x](\" onmouseover=\"alert(1).md)", "\" onmouseover"),
            ("&lt;script&gt;", "&lt;script&gt;x"),
        ] {
            let h = md(ein);
            assert!(!h.to_ascii_lowercase().contains(verboten), "{ein} → {h}");
        }
        // Bereits maskierter Text wird nicht entmaskiert.
        assert_eq!(md("&lt;b&gt;"), "<p>&amp;lt;b&amp;gt;</p>\n");
        // Der interne Link bekommt maskierte Anführungszeichen im Attribut.
        let h = md("[x](a\"b.md)");
        assert!(h.contains("href=\"/notiz/a&quot;b.md\""), "{h}");
    }

    #[test]
    fn lange_boese_zeilen_sind_schnell() {
        let start = std::time::Instant::now();
        for muster in ["[", "*", "_a", "`", "](", "**", "[a](", "\\"] {
            let s = muster.repeat(100_000);
            let _ = md(&s);
        }
        assert!(start.elapsed() < std::time::Duration::from_secs(5));
    }
}
