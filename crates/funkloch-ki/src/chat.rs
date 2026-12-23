//! Eine Chat-Anfrage: Verlauf prüfen und kürzen, an das Sprachmodell geben
//! und die Antwort Token für Token als NDJSON (eine JSON-Zeile je Ereignis)
//! zum Browser schicken.
//!
//! Ereignisse: `{"art":"text","t":"…"}`, `{"art":"denkt"}`,
//! `{"art":"hinweis","schluessel":"…"}`, `{"art":"quellen","liste":[…]}`,
//! `{"art":"ende","grund":"fertig|laenge|abgebrochen"}`,
//! `{"art":"fehler","text":"…","detail":"…"}`.

use std::io::Write;

use serde::Deserialize;
use serde_json::{json, Value};

use crate::oai::{Message, Params};

/// Eingebetteter Systemprompt.
pub const SYSTEM_PROMPT: &str = include_str!("../systemprompt.de.txt");

/// Höchstzahl an Nachrichten und Zeichen je Nachricht.
const MAX_MESSAGES: usize = 200;
const MAX_CHARS: usize = 32_000;

/// Anfrage aus dem Browser.
#[derive(Debug, Deserialize)]
pub struct Request {
    /// Modell-ID.
    pub modell: String,
    /// Verlauf, älteste zuerst; die letzte ist die neue Frage.
    pub nachrichten: Vec<Turn>,
    /// `knapp`, `normal` oder `kreativ`.
    #[serde(default)]
    pub stil: String,
    /// Mit Wikipedia nachschlagen?
    #[serde(default)]
    pub wiki: bool,
}

/// Ein Beitrag im Verlauf.
#[derive(Debug, Deserialize)]
pub struct Turn {
    /// `du` oder `ki`.
    pub rolle: String,
    /// Text.
    pub text: String,
}

impl Request {
    /// Liest und prüft die Anfrage.
    pub fn parse(body: &[u8]) -> Result<Request, String> {
        let r: Request = serde_json::from_slice(body).map_err(|e| e.to_string())?;
        if r.nachrichten.is_empty() || r.nachrichten.len() > MAX_MESSAGES {
            return Err("Anzahl der Nachrichten".into());
        }
        if r.nachrichten.last().map(|t| t.rolle.as_str()) != Some("du") {
            return Err("letzte Nachricht muss eine Frage sein".into());
        }
        for t in &r.nachrichten {
            if t.rolle != "du" && t.rolle != "ki" {
                return Err("unbekannte Rolle".into());
            }
            if t.text.chars().count() > MAX_CHARS {
                return Err("Nachricht zu lang".into());
            }
        }
        if r.nachrichten
            .last()
            .is_some_and(|t| t.text.trim().is_empty())
        {
            return Err("leere Frage".into());
        }
        Ok(r)
    }

    /// Antwortlänge und Kreativität.
    pub fn params(&self) -> Params {
        match self.stil.as_str() {
            "knapp" => Params {
                max_tokens: 400,
                temperature: 0.3,
            },
            "kreativ" => Params {
                max_tokens: 1200,
                temperature: 0.9,
            },
            _ => Params {
                max_tokens: 1200,
                temperature: 0.4,
            },
        }
    }
}

/// Baut die Nachrichten für das Modell: Systemprompt, so viel vom Verlauf, wie
/// in den Kontext passt, und die Frage (davor der Zusatz, z. B.
/// Wikipedia-Auszüge). Liefert außerdem, ob etwas weggelassen wurde.
///
/// llama-server rechnet nur neu, was sich seit der letzten Anfrage geändert
/// hat, verglichen vom Anfang her. Deshalb bleibt der Anfang möglichst gleich:
/// Der Zusatz steht bei der Frage und nicht im Systemprompt, und ein zu langer
/// Verlauf wird in großen Schritten gekürzt statt bei jeder Frage ein Stück.
pub fn messages(
    req: &Request,
    extra: Option<&str>,
    ctx_tokens: u64,
    max_tokens: u32,
) -> (Vec<Message>, bool) {
    let system = SYSTEM_PROMPT.trim().to_string();
    // Grobe Schätzung: ein Token ≈ 3 Zeichen (Deutsch, vorsichtig gerechnet).
    let budget_tokens = ctx_tokens
        .saturating_sub(u64::from(max_tokens))
        .saturating_sub(256);
    let budget = usize::try_from(budget_tokens.saturating_mul(3))
        .unwrap_or(usize::MAX)
        .saturating_sub(system.chars().count());
    let (question, history) = req
        .nachrichten
        .split_last()
        .map_or(("", &[][..]), |(q, h)| (q.text.as_str(), h));

    // Die Frage samt Zusatz geht vor; ist sie allein zu lang, hinten abschneiden.
    let extra_len = extra.map_or(0, |x| x.chars().count());
    let room = budget.saturating_sub(extra_len);
    let mut cut = question.chars().count() > room;
    let question: String = question.chars().take(room).collect();

    let from = history_start(history, budget, extra_len + question.chars().count());
    cut |= from > 0;

    let mut out = vec![Message {
        role: "system",
        content: system,
    }];
    out.extend(history[from..].iter().map(|t| Message {
        role: if t.rolle == "du" { "user" } else { "assistant" },
        content: t.text.clone(),
    }));
    out.push(Message {
        role: "user",
        content: match extra {
            Some(x) => format!("{x}\n\nFrage: {question}"),
            None => question,
        },
    });
    (out, cut)
}

/// Ab welchem Beitrag der Verlauf mitgeschickt wird (0 = ganz).
///
/// Weggelassen wird vorn, und zwar in Schritten von einem Drittel des Platzes:
/// So bleibt der Schnitt über mehrere Fragen an derselben Stelle.
fn history_start(history: &[Turn], budget: usize, question: usize) -> usize {
    let lens: Vec<usize> = history.iter().map(|t| t.text.chars().count()).collect();
    let total: usize = lens.iter().sum();
    let over = (total + question).saturating_sub(budget);
    let mut from = 0;
    if over > 0 {
        let step = (budget / 3).max(1);
        let drop = over.div_ceil(step) * step;
        let mut dropped = 0;
        while from < lens.len() && dropped < drop {
            dropped += lens[from];
            from += 1;
        }
    }
    // Manche Chat-Vorlagen verlangen, dass nach „system“ ein „user“ kommt.
    while history.get(from).is_some_and(|t| t.rolle != "du") {
        from += 1;
    }
    from
}

/// Schreibt eine Antwort mit `Transfer-Encoding: chunked` direkt auf die
/// Verbindung (tiny_http würde sonst puffern) – jede Zeile sofort.
pub struct Stream<W: Write> {
    w: W,
    broken: bool,
}

impl<W: Write> Stream<W> {
    /// Schickt Status und Kopfzeilen.
    pub fn start(mut w: W, headers: &[(&str, &str)]) -> Stream<W> {
        let mut head = String::from(
            "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson; charset=utf-8\r\nTransfer-Encoding: chunked\r\nCache-Control: no-store\r\nX-Accel-Buffering: no\r\n",
        );
        for (k, v) in headers {
            head.push_str(k);
            head.push_str(": ");
            head.push_str(v);
            head.push_str("\r\n");
        }
        head.push_str("\r\n");
        let broken = w
            .write_all(head.as_bytes())
            .and_then(|()| w.flush())
            .is_err();
        Stream { w, broken }
    }

    /// Schickt ein Ereignis. `false`, wenn der Browser nicht mehr zuhört.
    pub fn send(&mut self, v: &Value) -> bool {
        if self.broken {
            return false;
        }
        let mut line = serde_json::to_vec(v).expect("JSON");
        line.push(b'\n');
        let r = write!(self.w, "{:x}\r\n", line.len())
            .and_then(|()| self.w.write_all(&line))
            .and_then(|()| self.w.write_all(b"\r\n"))
            .and_then(|()| self.w.flush());
        self.broken = r.is_err();
        !self.broken
    }

    /// Abschluss der Antwort.
    pub fn finish(mut self) {
        if !self.broken {
            let _ = self.w.write_all(b"0\r\n\r\n").and_then(|()| self.w.flush());
        }
    }
}

/// Ereignis „Text“.
pub fn text(t: &str) -> Value {
    json!({ "art": "text", "t": t })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(turns: &[(&str, &str)]) -> Request {
        let v = json!({
            "modell": "m",
            "nachrichten": turns.iter().map(|(r, t)| json!({"rolle": r, "text": t})).collect::<Vec<_>>(),
        });
        Request::parse(&serde_json::to_vec(&v).unwrap()).unwrap()
    }

    #[test]
    fn validates() {
        let bad = |v: Value| Request::parse(&serde_json::to_vec(&v).unwrap()).is_err();
        assert!(bad(json!({"modell":"m","nachrichten":[]})));
        assert!(bad(
            json!({"modell":"m","nachrichten":[{"rolle":"ki","text":"x"}]})
        ));
        assert!(bad(
            json!({"modell":"m","nachrichten":[{"rolle":"system","text":"x"}]})
        ));
        assert!(bad(
            json!({"modell":"m","nachrichten":[{"rolle":"du","text":"  "}]})
        ));
        assert!(Request::parse(b"{kaputt").is_err());
        let r = req(&[("du", "Hallo")]);
        assert_eq!(r.params().max_tokens, 1200);
    }

    #[test]
    fn builds_messages_and_cuts_old_turns() {
        let r = req(&[
            ("du", &"a".repeat(3000)),
            ("ki", &"b".repeat(3000)),
            ("du", "Und jetzt?"),
        ]);
        let (m, cut) = messages(&r, None, 8192, 400);
        assert!(!cut);
        assert_eq!(m.len(), 4);
        assert_eq!(m[0].role, "system");
        assert!(m[0].content.contains("Funkloch KI"));
        assert_eq!(m[3].role, "user");
        // Kleiner Kontext: nur die letzte Frage passt.
        let (m, cut) = messages(&r, Some("Zusatz"), 2048, 400);
        assert!(cut);
        assert_eq!(m.len(), 2);
        assert_eq!(m[1].content, "Zusatz\n\nFrage: Und jetzt?");
    }

    /// Der Anfang bleibt gleich, damit llama-server ihn nicht neu rechnet.
    #[test]
    fn extra_text_does_not_change_the_beginning() {
        let r = req(&[("du", "Hallo"), ("ki", "Hallo!"), ("du", "Zugspitze?")]);
        let (ohne, _) = messages(&r, None, 8192, 400);
        let (mit, _) = messages(&r, Some("Auszug"), 8192, 400);
        assert_eq!(ohne[..3], mit[..3]);
        assert_eq!(mit[3].content, "Auszug\n\nFrage: Zugspitze?");
    }

    #[test]
    fn cuts_in_large_steps() {
        // Lange Unterhaltung, die Frage für Frage wächst.
        let mut turns: Vec<(&str, String)> = Vec::new();
        let mut starts = Vec::new();
        for i in 0..40 {
            turns.push(("du", format!("Frage {i:02} {}", "a".repeat(290))));
            let t: Vec<(&str, &str)> = turns.iter().map(|(r, t)| (*r, t.as_str())).collect();
            let (m, cut) = messages(&req(&t), None, 4096, 400);
            let chars: usize = m.iter().map(|m| m.content.chars().count()).sum();
            assert!(chars <= (4096 - 400 - 256) * 3, "passt in den Kontext");
            assert_eq!(m[1].role, "user");
            assert_eq!(cut, m.len() < turns.len() + 1);
            starts.push(m[1].content[..8].to_string());
            turns.push(("ki", "b".repeat(300)));
        }
        starts.dedup();
        assert!(
            (2..=8).contains(&starts.len()),
            "Schnitt wandert selten: {starts:?}"
        );
    }

    #[test]
    fn cuts_a_question_that_is_too_long() {
        let r = req(&[("du", "Hallo"), ("ki", "Hallo!"), ("du", &"ä".repeat(9000))]);
        let (m, cut) = messages(&r, Some("Zusatz"), 2048, 400);
        assert!(cut);
        assert_eq!(m.len(), 2);
        let chars: usize = m.iter().map(|m| m.content.chars().count()).sum();
        assert!(chars <= (2048 - 400 - 256) * 3 + 20);
    }

    #[test]
    fn stream_is_chunked() {
        let mut out = Vec::new();
        let mut s = Stream::start(&mut out, &[("X-Test", "1")]);
        assert!(s.send(&text("<b>Hallo</b>")));
        s.finish();
        let t = String::from_utf8(out).unwrap();
        assert!(t.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(t.contains("X-Test: 1\r\n"));
        let body = t.split_once("\r\n\r\n").unwrap().1;
        let line = "{\"art\":\"text\",\"t\":\"<b>Hallo</b>\"}\n";
        assert_eq!(body, format!("{:x}\r\n{line}\r\n0\r\n\r\n", line.len()));
        assert!(t.ends_with("0\r\n\r\n"));
    }
}
