//! „Mit Wikipedia nachschlagen“ über ein laufendes Funkloch Wiki.
//! (Noch nicht umgesetzt – siehe nächster Schritt.)

/// Ein gefundener Artikel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Article {
    /// Titel.
    pub title: String,
    /// Adresse im Wiki.
    pub url: String,
    /// Auszug.
    pub text: String,
}

/// Verbindung zum Funkloch Wiki.
pub struct Wiki {
    _base: String,
}

impl Wiki {
    /// Prüft die Adresse.
    pub fn new(base: &str) -> Result<Wiki, String> {
        Ok(Wiki {
            _base: base.to_string(),
        })
    }

    /// Sucht passende Artikel.
    pub fn lookup(&self, _question: &str) -> Vec<Article> {
        Vec::new()
    }
}

/// Zusatz für den Systemprompt.
pub fn context(articles: &[Article]) -> String {
    articles
        .iter()
        .map(|a| format!("{}\n{}", a.title, a.text))
        .collect::<Vec<_>>()
        .join("\n\n")
}
