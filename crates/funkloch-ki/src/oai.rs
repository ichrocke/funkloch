//! Anbindung an einen OpenAI-kompatiblen Chat-Server (`llama-server`,
//! Ollama, LM Studio): `POST …/chat/completions` mit `"stream": true`.
//! Die Antwort kommt als Server-Sent Events (`data: {…}`), Token für Token.
//!
//! Es wird nur mit diesem Rechner bzw. dem lokalen Netz gesprochen; ein
//! Proxy aus der Umgebung (`HTTP_PROXY`) wird bewusst nicht benutzt.

use std::io::{BufRead, BufReader, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{json, Value};

/// Wohin die Anfrage geht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// Basisadresse mit `/v1`, z. B. `http://127.0.0.1:41234/v1`.
    pub base: String,
    /// Schlüssel für `Authorization: Bearer …` (nur beim eigenen llama-server).
    pub key: Option<String>,
    /// Modellname, wie ihn der Server erwartet.
    pub model: String,
    /// Eigener llama-server? Dann werden dessen Zusatzfelder mitgeschickt.
    pub own: bool,
}

/// Eine Nachricht im Verlauf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// `system`, `user` oder `assistant`.
    pub role: &'static str,
    /// Inhalt.
    pub content: String,
}

/// Einstellungen für eine Antwort.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Params {
    /// Höchstzahl erzeugter Token.
    pub max_tokens: u32,
    /// Temperatur (0 = immer gleich, 1 = sehr frei).
    pub temperature: f32,
}

/// Was beim Lesen der Antwort ankommt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Neuer Text.
    Text(String),
    /// Das Modell „denkt“ gerade (Gedankengang wird nicht angezeigt).
    Thinking,
}

/// Wie die Antwort endete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    /// Fertig.
    Done,
    /// Längenbegrenzung erreicht.
    Length,
    /// Abgebrochen (Knopf oder Verbindung zum Browser weg).
    Cancelled,
}

/// Fehler beim Abruf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Server nicht erreichbar.
    Connect(String),
    /// Server meldet einen Fehler (Status, Text).
    Server(u16, String),
    /// Verbindung brach mitten in der Antwort ab.
    Broken(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Connect(e) => write!(f, "nicht erreichbar: {e}"),
            Error::Server(s, e) => write!(f, "Status {s}: {e}"),
            Error::Broken(e) => write!(f, "Verbindung abgebrochen: {e}"),
        }
    }
}

/// HTTP-Agent ohne Proxy und ohne Weiterleitungen.
pub fn agent(recv_timeout: Duration) -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(5)))
        .timeout_recv_response(Some(recv_timeout))
        .build();
    ureq::Agent::new_with_config(config)
}

/// Anfrage-Inhalt.
pub fn body(target: &Target, messages: &[Message], p: Params) -> Value {
    let msgs: Vec<Value> = messages
        .iter()
        .map(|m| json!({ "role": m.role, "content": m.content }))
        .collect();
    let mut b = json!({
        "model": target.model,
        "messages": msgs,
        "stream": true,
        "max_tokens": p.max_tokens,
        "temperature": p.temperature,
    });
    if target.own {
        // Modelle mit „Denkmodus“ (z. B. Gemma 4) direkt antworten lassen.
        b["chat_template_kwargs"] = json!({ "enable_thinking": false });
        b["cache_prompt"] = json!(true);
    }
    b
}

/// Schickt den Verlauf und liefert die Antwort stückweise an `on`.
/// `on` gibt `false` zurück, wenn nicht weitergelesen werden soll.
pub fn chat(
    agent: &ureq::Agent,
    target: &Target,
    messages: &[Message],
    p: Params,
    cancel: &AtomicBool,
    mut on: impl FnMut(Event) -> bool,
) -> Result<End, Error> {
    let url = format!("{}/chat/completions", target.base.trim_end_matches('/'));
    let mut req = agent
        .post(&url)
        .header("Content-Type", "application/json")
        .header("Accept", "text/event-stream");
    if let Some(k) = &target.key {
        req = req.header("Authorization", &format!("Bearer {k}"));
    }
    let payload = serde_json::to_vec(&body(target, messages, p)).expect("JSON");
    let resp = req
        .send(&payload[..])
        .map_err(|e| Error::Connect(e.to_string()))?;
    let status = resp.status().as_u16();
    let mut reader = resp.into_body().into_reader();
    if status != 200 {
        let mut text = String::new();
        let _ = (&mut reader).take(64 * 1024).read_to_string(&mut text);
        return Err(Error::Server(status, error_text(&text)));
    }
    read_stream(BufReader::new(reader), cancel, &mut on)
}

/// Liest Server-Sent Events. Getrennt von [`chat`], damit es ohne Server testbar ist.
pub fn read_stream(
    mut r: impl BufRead,
    cancel: &AtomicBool,
    on: &mut impl FnMut(Event) -> bool,
) -> Result<End, Error> {
    let mut line = String::new();
    let mut end = None;
    let mut saw_done = false;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(End::Cancelled);
        }
        line.clear();
        match r.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(e) => return Err(Error::Broken(e.to_string())),
        }
        let Some(data) = line.trim_end().strip_prefix("data:") else {
            continue;
        };
        let data = data.trim();
        if data == "[DONE]" {
            saw_done = true;
            break;
        }
        let Ok(v) = serde_json::from_str::<Value>(data) else {
            continue;
        };
        if let Some(e) = v.get("error") {
            return Err(Error::Server(500, error_text(&e.to_string())));
        }
        let choice = &v["choices"][0];
        let delta = &choice["delta"];
        if let Some(t) = delta["content"].as_str() {
            if !t.is_empty() && !on(Event::Text(t.to_string())) {
                return Ok(End::Cancelled);
            }
        }
        let thinking = delta["reasoning_content"]
            .as_str()
            .or_else(|| delta["reasoning"].as_str())
            .is_some_and(|t| !t.is_empty());
        if thinking && !on(Event::Thinking) {
            return Ok(End::Cancelled);
        }
        match choice["finish_reason"].as_str() {
            Some("length") => end = Some(End::Length),
            Some(_) => end = Some(End::Done),
            None => {}
        }
    }
    match end {
        Some(e) => Ok(e),
        None if saw_done => Ok(End::Done),
        // Ohne Abschluss und ohne [DONE]: Der Server ist mittendrin verschwunden.
        None => Err(Error::Broken("Antwort unvollständig".into())),
    }
}

/// Fehlermeldung aus einer JSON-Antwort (`{"error":{"message":…}}`) oder Rohtext.
fn error_text(text: &str) -> String {
    let msg = serde_json::from_str::<Value>(text).ok().and_then(|v| {
        let e = v.get("error").unwrap_or(&v);
        e.get("message")
            .and_then(Value::as_str)
            .or_else(|| e.as_str())
            .map(str::to_string)
    });
    let s = msg.unwrap_or_else(|| text.trim().to_string());
    s.chars().take(300).collect()
}

/// Modelle eines fremden Servers (`GET …/models`).
pub fn models(agent: &ureq::Agent, base: &str) -> Result<Vec<String>, Error> {
    let url = format!("{}/models", base.trim_end_matches('/'));
    let resp = agent
        .get(&url)
        .call()
        .map_err(|e| Error::Connect(e.to_string()))?;
    let status = resp.status().as_u16();
    let mut text = String::new();
    let _ = resp
        .into_body()
        .into_reader()
        .take(1024 * 1024)
        .read_to_string(&mut text);
    if status != 200 {
        return Err(Error::Server(status, error_text(&text)));
    }
    let v: Value = serde_json::from_str(&text).map_err(|e| Error::Broken(e.to_string()))?;
    Ok(v["data"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|m| m["id"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(input: &str) -> (Result<End, Error>, Vec<Event>) {
        let mut got = Vec::new();
        let cancel = AtomicBool::new(false);
        let r = read_stream(input.as_bytes(), &cancel, &mut |e| {
            got.push(e);
            true
        });
        (r, got)
    }

    #[test]
    fn parses_stream() {
        let (r, got) = run(concat!(
            "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"hm\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"Hal\"}}]}\n\n",
            ": Kommentar\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"lo <b>\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
            "data: [DONE]\n\n",
        ));
        assert_eq!(r, Ok(End::Done));
        assert_eq!(
            got,
            vec![
                Event::Thinking,
                Event::Text("Hal".into()),
                Event::Text("lo <b>".into())
            ]
        );
        let (r, _) = run("data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"length\"}]}\n");
        assert_eq!(r, Ok(End::Length));
    }

    #[test]
    fn broken_and_errors() {
        let (r, _) = run("data: {\"choices\":[{\"delta\":{\"content\":\"Ha\"}}]}\n");
        assert!(matches!(r, Err(Error::Broken(_))));
        let (r, _) = run("data: {\"error\":{\"message\":\"Kontext voll\"}}\n");
        assert_eq!(r, Err(Error::Server(500, "Kontext voll".into())));
        assert_eq!(error_text("{\"error\":{\"message\":\"x\"}}"), "x");
        assert_eq!(error_text("kaputt"), "kaputt");
    }

    #[test]
    fn cancel_stops_reading() {
        let cancel = AtomicBool::new(true);
        let r = read_stream("data: [DONE]\n".as_bytes(), &cancel, &mut |_| true);
        assert_eq!(r, Ok(End::Cancelled));
        let cancel = AtomicBool::new(false);
        let r = read_stream(
            "data: {\"choices\":[{\"delta\":{\"content\":\"a\"}}]}\n".as_bytes(),
            &cancel,
            &mut |_| false,
        );
        assert_eq!(r, Ok(End::Cancelled));
    }

    #[test]
    fn own_server_gets_extra_fields() {
        let t = Target {
            base: "http://127.0.0.1:1/v1".into(),
            key: None,
            model: "m".into(),
            own: true,
        };
        let msgs = [Message {
            role: "user",
            content: "Hallo".into(),
        }];
        let p = Params {
            max_tokens: 10,
            temperature: 0.5,
        };
        let b = body(&t, &msgs, p);
        assert_eq!(b["chat_template_kwargs"]["enable_thinking"], false);
        assert_eq!(b["messages"][0]["content"], "Hallo");
        let fremd = Target { own: false, ..t };
        assert!(body(&fremd, &msgs, p).get("chat_template_kwargs").is_none());
    }
}
