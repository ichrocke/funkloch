//! Gemeinsame HTTP-Bausteine (wie in `funkloch-notizen`): Antworten,
//! Kopfzeilen, Pfadpräfix, Sitzungs-Token, Symbol und die Anbindung an
//! `tiny_http`. Die Wege selbst stehen in `server.rs`.

use std::io::Read;

use funkloch_core::theme::Palette;

use crate::server::{App, MAX_KOERPER};

/// Zugriff auf Anfrage-Kopfzeilen (Name ohne Beachtung der Groß-/Kleinschreibung).
pub trait Headers {
    /// Wert der Kopfzeile `name`.
    fn get(&self, name: &str) -> Option<String>;
}

impl<const N: usize> Headers for [(&str, &str); N] {
    fn get(&self, name: &str) -> Option<String> {
        self.iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.to_string())
    }
}

/// Eine Antwort.
#[derive(Debug)]
pub struct Antwort {
    /// HTTP-Status.
    pub status: u16,
    /// Kopfzeilen.
    pub kopf: Vec<(&'static str, String)>,
    /// Inhalt.
    pub inhalt: Vec<u8>,
}

impl Antwort {
    pub fn neu(status: u16, mime: &str, inhalt: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            kopf: vec![("Content-Type", mime.to_string())],
            inhalt: inhalt.into(),
        }
    }

    pub fn html(status: u16, s: String) -> Self {
        Self::neu(status, "text/html; charset=utf-8", s).mit("Cache-Control", "no-store")
    }

    pub fn json(status: u16, v: &serde_json::Value) -> Self {
        Self::neu(
            status,
            "application/json",
            serde_json::to_vec(v).expect("JSON"),
        )
        .mit("Cache-Control", "no-store")
    }

    pub fn text(status: u16, s: &str) -> Self {
        Self::neu(status, "text/plain; charset=utf-8", s.as_bytes().to_vec())
    }

    pub fn weiter(ziel: String) -> Self {
        Self::neu(303, "text/plain; charset=utf-8", Vec::new()).mit("Location", ziel)
    }

    pub fn mit(mut self, name: &'static str, wert: impl Into<String>) -> Self {
        self.kopf.push((name, wert.into()));
        self
    }

    /// Wert einer Kopfzeile (für Tests).
    pub fn kopfzeile(&self, name: &str) -> Option<&str> {
        self.kopf
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// Normalisiert das Pfadpräfix: `/`, `/vorsorge` → `""`, `/vorsorge` (ohne
/// abschließenden Schrägstrich, leer = ohne Präfix).
pub fn normalize_base(base: &str) -> Result<String, String> {
    let trimmed = base.trim().trim_matches('/');
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    let ok = trimmed.split('/').all(|seg| {
        !seg.is_empty()
            && seg != "."
            && seg != ".."
            && seg
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~'))
    });
    if !ok {
        return Err(format!("--base-path: ungültiger Pfad: {base}"));
    }
    Ok(format!("/{trimmed}"))
}

/// Erzeugt ein zufälliges Sitzungs-Token.
pub fn neues_token() -> String {
    let mut b = [0u8; 24];
    getrandom::fill(&mut b).expect("Zufallszahlen des Betriebssystems");
    hex::encode(b)
}

/// Vergleich ohne frühen Abbruch (Token).
pub fn gleich(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

/// Symbol (wie das Funkloch-Logo) in den Farben des Designs.
pub fn favicon(l: &Palette, d: &Palette) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 64 64\"><style>.b{{fill:{lb}}}.s{{stroke:{la}}}.f{{fill:{la}}}.h{{stroke:{lb}}}.k{{stroke:{lt}}}@media (prefers-color-scheme:dark){{.b{{fill:{db}}}.s{{stroke:{da}}}.f{{fill:{da}}}.h{{stroke:{db}}}.k{{stroke:{dt}}}}}</style><rect class=\"b\" width=\"64\" height=\"64\" rx=\"4\"/><g fill=\"none\" stroke-width=\"4\" stroke-linecap=\"round\"><path class=\"s\" d=\"M12 28a28 28 0 0 1 40 0\"/><path class=\"s\" d=\"M20 37a16 16 0 0 1 24 0\"/></g><circle class=\"f\" cx=\"32\" cy=\"46\" r=\"3\"/><path class=\"h\" d=\"M10 56L54 8\" stroke-width=\"10\" stroke-linecap=\"round\"/><path class=\"k\" d=\"M10 56L54 8\" stroke-width=\"4\" stroke-linecap=\"round\"/></svg>",
        lb = l.bg,
        la = l.accent,
        lt = l.text,
        db = d.bg,
        da = d.accent,
        dt = d.text
    )
}

// ---------------------------------------------------------------------------
// Anbindung an tiny_http

struct TinyHeaders<'a>(&'a [tiny_http::Header]);

impl Headers for TinyHeaders<'_> {
    fn get(&self, name: &str) -> Option<String> {
        self.0
            .iter()
            .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name))
            .map(|h| h.value.as_str().to_string())
    }
}

/// Beantwortet Anfragen, bis der Server beendet wird (`unblock`).
pub fn serve(server: &tiny_http::Server, app: &App) {
    let t = app.texte();
    while let Ok(mut req) = server.recv() {
        let methode = req.method().as_str().to_ascii_uppercase();
        let laenge = req.body_length().unwrap_or(0);
        let antwort = if laenge > MAX_KOERPER {
            // Begrenzt verwerfen: Wird die Verbindung mit ungelesenem Körper
            // geschlossen, sieht der Browser unter Windows einen Abbruch (RST).
            let _ = std::io::copy(
                &mut req.as_reader().take(MAX_KOERPER as u64 * 2),
                &mut std::io::sink(),
            );
            Antwort::text(413, "Anfrage zu groß\n")
        } else {
            let mut koerper = Vec::new();
            let gelesen = req
                .as_reader()
                .take(MAX_KOERPER as u64 + 1)
                .read_to_end(&mut koerper);
            if gelesen.is_err() {
                continue;
            }
            if koerper.len() > MAX_KOERPER {
                Antwort::text(413, "Anfrage zu groß\n")
            } else {
                let url = req.url().to_string();
                app.handle(&t, &methode, &url, &TinyHeaders(req.headers()), &koerper)
            }
        };
        let kopf: Vec<tiny_http::Header> = antwort
            .kopf
            .iter()
            .filter_map(|(k, v)| tiny_http::Header::from_bytes(k.as_bytes(), v.as_bytes()).ok())
            .collect();
        let len = antwort.inhalt.len();
        let r = tiny_http::Response::new(
            tiny_http::StatusCode(antwort.status),
            kopf,
            std::io::Cursor::new(antwort.inhalt),
            Some(len),
            None,
        )
        .with_chunked_threshold(usize::MAX);
        if let Err(e) = req.respond(r) {
            if e.kind() != std::io::ErrorKind::BrokenPipe
                && e.kind() != std::io::ErrorKind::ConnectionReset
            {
                eprintln!("funkloch-vorsorge: Antwort fehlgeschlagen: {e}");
            }
        }
    }
}
