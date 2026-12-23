//! Zugriff auf das Netz: Katalog laden und Dateien herunterladen.
//!
//! - Nur `https://` (unverschlüsseltes `http://` nur, wenn ausdrücklich
//!   erlaubt, und dann nur zu `127.0.0.1`/`localhost` – für Tests).
//! - Blockierender Client ([`ureq`]) ohne tokio, TLS über rustls,
//!   Wurzelzertifikate aus `webpki-roots` (im Programm eingebaut).
//! - Weiterleitungen werden verfolgt (GitHub leitet
//!   `releases/latest/download/…` auf `releases/download/<tag>/…` und weiter
//!   auf ein CDN um), aber ebenfalls nur zu `https://`.
//! - Downloads werden gestreamt nach `downloads/dl-<sha>.part` geschrieben,
//!   SHA-256 wird dabei berechnet, die Größe aus dem Katalog ist eine harte
//!   Grenze. Bricht die Verbindung ab (oder wird abgebrochen), bleibt die
//!   `.part`-Datei liegen und wird beim nächsten Mal per HTTP-Range
//!   fortgesetzt. Kann der Server das nicht, wird sauber neu begonnen.
//!
//! Es gibt keine Telemetrie: Außer den angefragten Dateien wird nichts
//! gesendet. Als Programmkennung (`User-Agent`) wird nur `funkloch` geschickt.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};
use ureq::ResponseExt;
use url::Url;

use crate::catalog::FileRef;
use crate::error::{Error, Result};
use crate::install::Progress;

/// Blockgröße beim Herunterladen.
const BUF_SIZE: usize = 256 * 1024;

/// Einstellungen für den Netzzugriff.
#[derive(Debug, Clone)]
pub struct NetOptions {
    /// Unverschlüsseltes `http://` zu `127.0.0.1`/`localhost` erlauben
    /// (nur für Tests und lokale Entwicklung).
    pub allow_loopback_http: bool,
    /// Zeitlimit für Namensauflösung und Verbindungsaufbau.
    pub connect_timeout: Duration,
    /// Zeitlimit für jeden einzelnen Lesevorgang (erkennt hängende Verbindungen,
    /// ohne große Downloads zu begrenzen).
    pub read_timeout: Duration,
    /// Zeitlimit bis zum Eintreffen der Antwort-Kopfzeilen.
    pub response_timeout: Duration,
    /// Höchstzahl an Weiterleitungen.
    pub max_redirects: u32,
}

impl Default for NetOptions {
    fn default() -> Self {
        Self {
            allow_loopback_http: false,
            connect_timeout: Duration::from_secs(15),
            read_timeout: Duration::from_secs(30),
            response_timeout: Duration::from_secs(30),
            max_redirects: 10,
        }
    }
}

/// HTTPS-Client.
#[derive(Clone)]
pub struct Net {
    agent: ureq::Agent,
    allow_loopback_http: bool,
}

impl std::fmt::Debug for Net {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Net")
            .field("allow_loopback_http", &self.allow_loopback_http)
            .finish()
    }
}

impl Default for Net {
    fn default() -> Self {
        Self::new(NetOptions::default())
    }
}

/// TLS über rustls mit ring (reines Rust und Assembler, ohne cmake). ureq
/// selbst würde ab 3.6 aws-lc nehmen. rustls rät von ring ab, weil ihm der
/// Schlüsseltausch gegen künftige Quantenrechner fehlt; hier werden nur
/// öffentliche Pakete geladen, deren Echtheit Signatur und Prüfsumme sichern.
#[allow(deprecated)]
fn tls_config() -> ureq::tls::TlsConfig {
    ureq::tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(std::sync::Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .build()
}

impl Net {
    /// Neuer Client.
    pub fn new(opts: NetOptions) -> Self {
        let config = ureq::Agent::config_builder()
            // Bei erlaubtem Loopback-http prüfen wir selbst (siehe `check_url`
            // und die Prüfung der Zieladresse nach Weiterleitungen).
            .https_only(!opts.allow_loopback_http)
            .http_status_as_error(false)
            .max_redirects(opts.max_redirects)
            .user_agent("funkloch")
            .timeout_resolve(Some(opts.connect_timeout))
            .timeout_connect(Some(opts.connect_timeout))
            .timeout_recv_response(Some(opts.response_timeout))
            .timeout_per_read(Some(opts.read_timeout))
            .tls_config(tls_config())
            .build();
        Self {
            agent: config.new_agent(),
            allow_loopback_http: opts.allow_loopback_http,
        }
    }

    /// Ist diese Adresse erlaubt? (`https://`, oder `http://` zu Loopback, falls erlaubt.)
    pub fn check_url(&self, url: &Url) -> Result<()> {
        match url.scheme() {
            "https" => Ok(()),
            "http" if self.allow_loopback_http && is_loopback(url) => Ok(()),
            "http" => Err(Error::UrlInsecure {
                url: url.to_string(),
            }),
            _ => Err(Error::UrlUnsupported {
                url: url.to_string(),
            }),
        }
    }

    /// Prüft die Zieladresse nach Weiterleitungen.
    fn check_final(
        &self,
        requested: &Url,
        response: &ureq::http::Response<ureq::Body>,
    ) -> Result<()> {
        let uri = response.get_uri();
        let ok = match uri.scheme_str() {
            Some("https") => true,
            Some("http") => {
                self.allow_loopback_http
                    && matches!(
                        uri.host(),
                        Some("127.0.0.1" | "localhost" | "[::1]" | "::1")
                    )
            }
            _ => false,
        };
        if ok {
            Ok(())
        } else {
            Err(Error::UrlInsecure {
                url: requested.to_string(),
            })
        }
    }

    fn get(&self, url: &Url, range_from: Option<u64>) -> Result<ureq::http::Response<ureq::Body>> {
        self.check_url(url)?;
        // Ein Fragment (z. B. `#datei=…`, siehe `catalog::FILE_NAME_FRAGMENT`) gehört
        // nicht in die Anfrage.
        let mut ohne_fragment = url.clone();
        ohne_fragment.set_fragment(None);
        let mut req = self.agent.get(ohne_fragment.as_str());
        if let Some(from) = range_from {
            req = req.header("Range", format!("bytes={from}-"));
        }
        let response = req.call().map_err(|e| map_ureq(url, e))?;
        self.check_final(url, &response)?;
        Ok(response)
    }

    /// Lädt eine kleine Datei (z. B. `catalog.json`) vollständig in den Speicher.
    /// Ist sie größer als `limit`, wird abgebrochen.
    pub fn fetch_bytes(&self, url: &Url, limit: u64) -> Result<Vec<u8>> {
        let response = self.get(url, None)?;
        let status = response.status().as_u16();
        if status != 200 {
            return Err(Error::HttpStatus {
                url: url.to_string(),
                status,
            });
        }
        if response.body().content_length().is_some_and(|l| l > limit) {
            return Err(Error::TooLarge {
                url: url.to_string(),
                limit,
            });
        }
        let mut reader = response.into_body().into_reader().take(limit + 1);
        let mut out = Vec::new();
        reader.read_to_end(&mut out).map_err(|e| map_io(url, e))?;
        if out.len() as u64 > limit {
            return Err(Error::TooLarge {
                url: url.to_string(),
                limit,
            });
        }
        Ok(out)
    }

    /// Lädt eine Datei nach `part` herunter (setzt eine vorhandene `.part`-Datei
    /// fort) und prüft Größe und SHA-256. Bei Erfolg liegt die vollständige,
    /// geprüfte Datei unter `part`.
    ///
    /// - Falsche Prüfsumme oder zu große Datei → `part` wird gelöscht.
    /// - Abbruch oder Verbindungsfehler → `part` bleibt für das Fortsetzen liegen.
    pub fn download(
        &self,
        url: &Url,
        expected: &FileRef,
        label: &str,
        part: &Path,
        progress: &mut dyn Progress,
    ) -> Result<()> {
        let result = self.download_inner(url, expected, label, part, progress);
        if let Err(e) = &result {
            if !keeps_part(e) {
                let _ = std::fs::remove_file(part);
            }
        }
        result
    }

    fn download_inner(
        &self,
        url: &Url,
        expected: &FileRef,
        label: &str,
        part: &Path,
        progress: &mut dyn Progress,
    ) -> Result<()> {
        self.check_url(url)?;
        let size = expected.size;
        let mut hasher = Sha256::new();
        let mut done = hash_existing(part, size, &mut hasher, progress)?;
        progress.update(done, size);

        // Höchstens zwei Durchläufe: Lehnt der Server das Fortsetzen ab,
        // beginnen wir einmal sauber von vorn.
        for _attempt in 0..2 {
            if done == size {
                break;
            }
            let response = self.get(url, (done > 0).then_some(done))?;
            let status = response.status().as_u16();
            let restart = match status {
                200 => done > 0,
                206 if done > 0 => {
                    let start = response
                        .headers()
                        .get("content-range")
                        .and_then(|v| v.to_str().ok())
                        .and_then(content_range_start);
                    start != Some(done)
                }
                416 if done > 0 => true,
                _ => {
                    return Err(Error::HttpStatus {
                        url: url.to_string(),
                        status,
                    })
                }
            };
            if restart {
                done = 0;
                hasher = Sha256::new();
                let _ = std::fs::remove_file(part);
                progress.update(0, size);
                if status != 200 {
                    // 416 / falscher Bereich: neue Anfrage ohne Range.
                    continue;
                }
            }
            let remaining = size - done;
            if response
                .body()
                .content_length()
                .is_some_and(|l| l > remaining)
            {
                return Err(Error::TooLarge {
                    url: url.to_string(),
                    limit: size,
                });
            }
            let mut out = OpenOptions::new()
                .create(true)
                .append(true)
                .open(part)
                .map_err(|e| Error::io(part, e))?;
            let mut reader = response.into_body().into_reader();
            let mut buf = vec![0u8; BUF_SIZE];
            loop {
                if progress.is_cancelled() {
                    let _ = out.sync_all();
                    return Err(Error::Cancelled);
                }
                let n = match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(e) => {
                        let _ = out.sync_all();
                        return Err(map_io(url, e));
                    }
                };
                if done + n as u64 > size {
                    return Err(Error::TooLarge {
                        url: url.to_string(),
                        limit: size,
                    });
                }
                out.write_all(&buf[..n]).map_err(|e| Error::io(part, e))?;
                hasher.update(&buf[..n]);
                done += n as u64;
                progress.update(done, size);
            }
            out.sync_all().map_err(|e| Error::io(part, e))?;
            break;
        }
        if done != size {
            // Verbindung vorzeitig beendet: beim nächsten Mal fortsetzen.
            return Err(Error::Offline {
                url: url.to_string(),
                detail: format!("incomplete: {done} of {size} bytes"),
            });
        }
        let actual = hex::encode(hasher.finalize());
        if !actual.eq_ignore_ascii_case(expected.sha256.trim()) {
            return Err(Error::HashMismatch {
                file: label.to_string(),
            });
        }
        Ok(())
    }
}

/// Darf die `.part`-Datei nach diesem Fehler für ein späteres Fortsetzen bleiben?
fn keeps_part(e: &Error) -> bool {
    matches!(
        e,
        Error::Cancelled | Error::Offline { .. } | Error::Network { .. }
    ) || matches!(e, Error::HttpStatus { status, .. } if *status >= 500)
}

/// Rechnet den SHA-256 einer vorhandenen `.part`-Datei nach. Ist sie größer als
/// erwartet, wird sie gelöscht. Liefert die Anzahl schon vorhandener Bytes.
fn hash_existing(
    part: &Path,
    size: u64,
    hasher: &mut Sha256,
    progress: &mut dyn Progress,
) -> Result<u64> {
    let mut f = match File::open(part) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(Error::io(part, e)),
    };
    let len = f.metadata().map_err(|e| Error::io(part, e))?.len();
    if len > size {
        drop(f);
        std::fs::remove_file(part).map_err(|e| Error::io(part, e))?;
        return Ok(0);
    }
    f.seek(SeekFrom::Start(0)).map_err(|e| Error::io(part, e))?;
    let mut buf = vec![0u8; BUF_SIZE];
    let mut done = 0u64;
    while done < len {
        if progress.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let n = f.read(&mut buf).map_err(|e| Error::io(part, e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        done += n as u64;
        progress.update(done, size);
    }
    Ok(done)
}

/// Name der `.part`-Datei für eine erwartete Datei (abhängig vom Inhalt,
/// damit nie Teile verschiedener Dateien vermischt werden).
pub fn part_file_name(expected: &FileRef) -> String {
    let sha = expected.sha256.trim().to_ascii_lowercase();
    format!("dl-{}.part", &sha[..sha.len().min(32)])
}

/// Vorsilbe der Zwischendateien, die das Schreiben auf einen FAT-Stick zum
/// Aufteilen braucht (`stick-<sha>.part`). Anders als `dl-*.part` räumt
/// [`crate::Installer::clean_downloads`] sie nach einer Frist auf.
pub const SPLIT_TEMP_PREFIX: &str = "stick-";

/// Pfad der Zwischendatei zum Aufteilen für einen Stick in einem Download-Ordner.
pub fn split_temp_path(downloads: &Path, expected: &FileRef) -> PathBuf {
    let name = part_file_name(expected);
    downloads.join(format!(
        "{SPLIT_TEMP_PREFIX}{}",
        name.strip_prefix("dl-").unwrap_or(&name)
    ))
}

/// Pfad der `.part`-Datei in einem Download-Ordner.
pub fn part_path(downloads: &Path, expected: &FileRef) -> PathBuf {
    downloads.join(part_file_name(expected))
}

/// Liest den Anfang aus `Content-Range: bytes 100-199/200`.
fn content_range_start(value: &str) -> Option<u64> {
    let rest = value.trim().strip_prefix("bytes")?.trim_start();
    let (range, _total) = rest.split_once('/')?;
    let (start, _end) = range.split_once('-')?;
    start.trim().parse().ok()
}

fn is_loopback(url: &Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

fn map_io(url: &Url, e: std::io::Error) -> Error {
    // ureq verpackt eigene Fehler (z. B. Zeitlimits) beim Lesen in io::Error.
    let detail = e.to_string();
    match e.downcast::<ureq::Error>() {
        Ok(inner) => map_ureq(url, inner),
        Err(_) => Error::Offline {
            url: url.to_string(),
            detail,
        },
    }
}

fn map_ureq(url: &Url, e: ureq::Error) -> Error {
    let url_s = url.to_string();
    let detail = e.to_string();
    match e {
        ureq::Error::StatusCode(status) => Error::HttpStatus { url: url_s, status },
        ureq::Error::RequireHttpsOnly(_) => Error::UrlInsecure { url: url_s },
        ureq::Error::BadUri(_) => Error::UrlInvalid { url: url_s },
        ureq::Error::HostNotFound
        | ureq::Error::ConnectionFailed
        | ureq::Error::Timeout(_)
        | ureq::Error::BodyStalled
        | ureq::Error::Io(_) => Error::Offline { url: url_s, detail },
        _ => Error::Network { url: url_s, detail },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_content_range() {
        assert_eq!(content_range_start("bytes 100-199/200"), Some(100));
        assert_eq!(content_range_start("bytes 0-0/1"), Some(0));
        assert_eq!(content_range_start("bytes */200"), None);
        assert_eq!(content_range_start("items 1-2/3"), None);
    }

    #[test]
    fn only_https_or_loopback_http() {
        let strict = Net::default();
        let u = |s: &str| Url::parse(s).unwrap();
        assert!(strict.check_url(&u("https://example.org/x")).is_ok());
        assert!(matches!(
            strict.check_url(&u("http://example.org/x")),
            Err(Error::UrlInsecure { .. })
        ));
        assert!(strict.check_url(&u("http://127.0.0.1:8080/x")).is_err());
        assert!(strict.check_url(&u("ftp://example.org/x")).is_err());
        let test = Net::new(NetOptions {
            allow_loopback_http: true,
            ..Default::default()
        });
        assert!(test.check_url(&u("http://127.0.0.1:8080/x")).is_ok());
        assert!(test.check_url(&u("http://localhost/x")).is_ok());
        assert!(test.check_url(&u("http://example.org/x")).is_err());
    }

    #[test]
    fn part_names_depend_on_content() {
        let f = FileRef {
            url: "a.zip".into(),
            sha256: "AB".repeat(32),
            size: 1,
        };
        assert_eq!(part_file_name(&f), format!("dl-{}.part", "ab".repeat(16)));
    }
}
