//! Text in Sätze und Teilsätze zerlegen (fürs Vorlesen).
//!
//! Wie Piper: Jeder Satz wird einzeln gesprochen; innerhalb eines Satzes geht
//! jeder Teilsatz einzeln an eSpeak, das Satzzeichen bleibt als Token stehen
//! (Pausen). Satzende: `. ! ? …` und die chinesischen Zeichen `。！？`, wenn
//! danach Leerraum oder das Ende kommt (nicht in `3.5` oder `www.x.de`) und das
//! Wort davor keine Abkürzung ist (`z. B.`, `Dr.`, einzelne Buchstaben).
//! Teilsatz-Ende: `, ; :` (gefolgt von Leerraum) und `，、；：`.
//! Sehr lange Sätze werden an Leerzeichen in Stücke von höchstens
//! [`MAX_SATZ`] Zeichen geteilt.

/// Höchstlänge eines Satzes in Zeichen (längere werden geteilt).
pub const MAX_SATZ: usize = 400;

/// Ein Teilsatz und das Satzzeichen danach (in ASCII-Form).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Teil {
    /// Text ohne das abschließende Satzzeichen.
    pub text: String,
    /// `,` `;` `:` `.` `!` `?` oder nichts.
    pub zeichen: Option<char>,
}

/// Ein Satz aus Teilsätzen.
pub type Satz = Vec<Teil>;

/// Abkürzungen, nach denen kein Satz endet (klein geschrieben, ohne Punkt).
const ABKUERZUNGEN: &[&str] = &[
    "bzw", "ca", "dr", "etc", "evtl", "ggf", "inkl", "max", "min", "mio", "mr", "mrs", "nr",
    "prof", "str", "tel", "usw", "vgl", "z", "zb", "zzgl", "st", "jh", "sog", "bspw", "u", "s",
    "d", "o",
];

fn satzende(c: char) -> bool {
    matches!(c, '.' | '!' | '?' | '…' | '。' | '！' | '？')
}

fn teilende(c: char) -> bool {
    matches!(c, ',' | ';' | ':' | '，' | '、' | '；' | '：')
}

/// ASCII-Form eines Satzzeichens (so steht es in den Token-Listen).
fn ascii(c: char) -> char {
    match c {
        '。' | '…' => '.',
        '！' => '!',
        '？' => '?',
        '，' | '、' => ',',
        '；' => ';',
        '：' => ':',
        c => c,
    }
}

/// Endet `vorher` mit einer Abkürzung (oder einem einzelnen Buchstaben)?
fn abkuerzung(vorher: &[char]) -> bool {
    let wort: String = vorher
        .iter()
        .rev()
        .take_while(|c| c.is_alphabetic())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<String>()
        .to_lowercase();
    !wort.is_empty() && (wort.chars().count() == 1 || ABKUERZUNGEN.contains(&wort.as_str()))
}

/// Zerlegt Text in Sätze aus Teilsätzen. Leere Teile fallen weg.
pub fn zerlege(text: &str) -> Vec<Satz> {
    let z: Vec<char> = text.chars().collect();
    let mut saetze = Vec::new();
    let mut satz: Satz = Vec::new();
    let mut aktuell = String::new();
    let mut i = 0;
    let weiter = |j: usize| j + 1 >= z.len() || z[j + 1].is_whitespace();
    while i < z.len() {
        let c = z[i];
        let cjk = matches!(c, '。' | '！' | '？' | '，' | '、' | '；' | '：');
        // Folgen wie „?!“ oder „...“ zählen als ein Satzende.
        let mut j = i;
        while satzende(c) && j + 1 < z.len() && satzende(z[j + 1]) {
            j += 1;
        }
        if satzende(c) && (cjk || weiter(j)) && !(c == '.' && j == i && abkuerzung(&z[..i])) {
            fertig(&mut satz, &mut aktuell, Some(ascii(c)));
            if !satz.is_empty() {
                saetze.push(std::mem::take(&mut satz));
            }
            i = j + 1;
            continue;
        }
        if teilende(c) && (cjk || weiter(i)) {
            fertig(&mut satz, &mut aktuell, Some(ascii(c)));
            i += 1;
            continue;
        }
        if c.is_whitespace() {
            if !aktuell.is_empty() && !aktuell.ends_with(' ') {
                aktuell.push(' ');
            }
        } else {
            aktuell.push(c);
        }
        i += 1;
    }
    fertig(&mut satz, &mut aktuell, None);
    if !satz.is_empty() {
        saetze.push(satz);
    }
    saetze.into_iter().flat_map(teilen).collect()
}

fn fertig(satz: &mut Satz, aktuell: &mut String, zeichen: Option<char>) {
    let t = aktuell.trim();
    if t.chars().any(char::is_alphanumeric) {
        satz.push(Teil {
            text: t.to_string(),
            zeichen,
        });
    } else if let (Some(z), Some(letzter)) = (zeichen, satz.last_mut()) {
        // Satzzeichen ohne Text davor gehört zum vorigen Teil („Ja – , nein“).
        if matches!(z, '.' | '!' | '?') {
            letzter.zeichen = Some(z);
        }
    }
    aktuell.clear();
}

/// Teilt zu lange Sätze an Leerzeichen (höchstens [`MAX_SATZ`] Zeichen je Satz).
fn teilen(satz: Satz) -> Vec<Satz> {
    let laenge = |s: &Satz| s.iter().map(|t| t.text.chars().count() + 2).sum::<usize>();
    if laenge(&satz) <= MAX_SATZ {
        return vec![satz];
    }
    let mut out: Vec<Satz> = Vec::new();
    let mut neu: Satz = Vec::new();
    for teil in satz {
        let mut rest = teil.text.as_str();
        let zeichen = teil.zeichen;
        // ein Teilsatz, der allein zu lang ist, wird an Wortgrenzen zerschnitten
        while rest.chars().count() > MAX_SATZ {
            let grenze = rest
                .char_indices()
                .take(MAX_SATZ)
                .filter(|(_, c)| c.is_whitespace())
                .map(|(i, _)| i)
                .last()
                .unwrap_or_else(|| {
                    rest.char_indices()
                        .nth(MAX_SATZ)
                        .map_or(rest.len(), |x| x.0)
                });
            let (a, b) = rest.split_at(grenze);
            if !neu.is_empty() {
                out.push(std::mem::take(&mut neu));
            }
            out.push(vec![Teil {
                text: a.trim().to_string(),
                zeichen: None,
            }]);
            rest = b.trim_start();
        }
        let t = Teil {
            text: rest.to_string(),
            zeichen,
        };
        if !neu.is_empty() && laenge(&neu) + t.text.chars().count() + 2 > MAX_SATZ {
            out.push(std::mem::take(&mut neu));
        }
        if !t.text.is_empty() {
            neu.push(t);
        }
    }
    if !neu.is_empty() {
        out.push(neu);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zeige(t: &str) -> Vec<String> {
        zerlege(t)
            .iter()
            .map(|s| {
                s.iter()
                    .map(|p| {
                        format!(
                            "{}{}",
                            p.text,
                            p.zeichen.map(String::from).unwrap_or_default()
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("|")
            })
            .collect()
    }

    #[test]
    fn saetze_und_teilsaetze() {
        assert_eq!(
            zeige("Hallo, wie geht es dir? Gut.  Danke!"),
            ["Hallo,|wie geht es dir?", "Gut.", "Danke!"]
        );
        assert_eq!(
            zeige("Die Notrufnummer ist 112; bitte merken: danke"),
            ["Die Notrufnummer ist 112;|bitte merken:|danke"]
        );
        // Zahlen, Adressen und Abkürzungen beenden keinen Satz
        assert_eq!(
            zeige("Es kostet 3,50 Euro, z. B. bei Dr. Meier. Siehe www.example.org."),
            [
                "Es kostet 3,50 Euro,|z. B. bei Dr. Meier.",
                "Siehe www.example.org."
            ]
        );
        assert_eq!(zeige("Was?! Nein..."), ["Was?", "Nein."]);
        assert_eq!(
            zeige("今天停电。请带水，谢谢！"),
            ["今天停电.", "请带水,|谢谢!"]
        );
        assert_eq!(zeige("  \n "), Vec::<String>::new());
        assert_eq!(zeige("– ... !"), Vec::<String>::new());
        assert_eq!(zeige("Zeile eins\nZeile zwei"), ["Zeile eins Zeile zwei"]);
    }

    #[test]
    fn lange_saetze_werden_geteilt() {
        let wort = "Wasser ";
        let lang = wort.repeat(150); // 1050 Zeichen ohne Satzzeichen
        let s = zerlege(&lang);
        assert!(s.len() >= 3, "{}", s.len());
        for satz in &s {
            let n: usize = satz.iter().map(|t| t.text.chars().count()).sum();
            assert!(n <= MAX_SATZ, "{n}");
        }
        let alles: String = s
            .iter()
            .flatten()
            .map(|t| t.text.clone())
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(alles.split_whitespace().count(), 150);
        // ohne Leerzeichen (z. B. Chinesisch ohne Satzzeichen): hart geteilt
        let s = zerlege(&"水".repeat(1000));
        assert_eq!(s.len(), 3);
        // viele kurze Teilsätze werden zu mehreren Sätzen gebündelt
        let s = zerlege(&"eins, ".repeat(200));
        assert!(s.len() >= 2);
        assert_eq!(s.iter().map(Vec::len).sum::<usize>(), 200);
    }
}
