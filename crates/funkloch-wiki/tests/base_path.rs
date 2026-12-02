//! Betrieb hinter einem Reverse-Proxy mit Pfadpräfix (`--base-path /wiki`).

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};

use common::{sample_zim, Options};
use funkloch_wiki::library::Library;
use funkloch_wiki::server::{App, Req};

/// Alle Adressen in `href`, `src` und `action`.
fn addresses(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    for attr in ["href=\"", "src=\"", "action=\""] {
        let mut rest = html;
        while let Some(p) = rest.find(attr) {
            rest = &rest[p + attr.len()..];
            if let Some(end) = rest.find('"') {
                out.push(rest[..end].to_string());
            }
        }
    }
    out
}

#[test]
fn every_generated_address_has_the_prefix() {
    let dir = tempfile::tempdir().unwrap();
    sample_zim(&dir.path().join("a.zim"), &Options::default());
    let app = App::new(
        Library::open(&[dir.path().to_path_buf()]),
        "de",
        4711,
        false,
    )
    .with_base_path("/wiki/");
    let get = |url: &'static str| {
        app.handle(&Req {
            method: "GET",
            url,
            host: Some("127.0.0.1:4711"),
            ..Default::default()
        })
    };
    for url in [
        "/",
        "/suche?q=ber",
        "/lesen/testlexikon_de/Berlin",
        "/gibtsnicht",
    ] {
        let html = String::from_utf8(get(url).body.to_vec()).unwrap();
        assert!(html.contains("data-base=\"/wiki\""), "{url}");
        for a in addresses(&html) {
            assert!(
                a.starts_with("/wiki/") || a.starts_with('#'),
                "{url}: Adresse ohne Präfix: {a}"
            );
        }
    }
    for (url, loc) in [
        ("/suche?q=berlin", "/wiki/lesen/testlexikon_de/Berlin"),
        ("/lesen/testlexikon_de/", "/wiki/lesen/testlexikon_de/Start"),
        (
            "/lesen/testlexikon_de/BRD",
            "/wiki/lesen/testlexikon_de/Deutschland",
        ),
        (
            "/inhalt/testlexikon_de/BRD",
            "/wiki/inhalt/testlexikon_de/Deutschland",
        ),
    ] {
        assert_eq!(get(url).get("Location"), Some(loc), "{url}");
    }
    assert!(get("/zufall")
        .get("Location")
        .unwrap()
        .starts_with("/wiki/lesen/"));
    let v: serde_json::Value =
        serde_json::from_slice(&get("/api/search?q=ber").body.to_vec()).unwrap();
    assert_eq!(v[0]["url"], "/wiki/lesen/testlexikon_de/Berlin");
    assert_eq!(v[0]["art"], "artikel");
    // /health bleibt unverändert.
    let v: serde_json::Value = serde_json::from_slice(&get("/health").body.to_vec()).unwrap();
    assert_eq!(v["status"], "ok");
}

/// Startet das Modul und gibt (Prozess, direkte Adresse) zurück.
fn spawn(args: &[&std::ffi::OsStr]) -> (Child, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_funkloch-wiki"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let v: serde_json::Value = serde_json::from_str(line.trim()).unwrap();
    (child, v["url"].as_str().unwrap().to_string())
}

/// Sehr einfacher Reverse-Proxy für Tests: `/wiki/…` → `<backend>/…`,
/// setzt den Host-Kopf auf das Ziel (wie das spätere Freigabe-Modul).
fn proxy(backend: String) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let backend = backend.clone();
            std::thread::spawn(move || forward(conn, &backend));
        }
    });
    format!("http://{addr}")
}

fn forward(mut client: TcpStream, backend: &str) {
    let mut reader = BufReader::new(client.try_clone().unwrap());
    let mut head = Vec::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
            break;
        }
        head.push(line);
    }
    let Some(first) = head.first() else { return };
    let mut parts = first.split_whitespace();
    let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let Some(rest) = path.strip_prefix("/wiki") else {
        let _ = client
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    };
    let rest = if rest.is_empty() { "/" } else { rest };
    let host = backend.trim_start_matches("http://").trim_end_matches('/');
    let mut upstream = TcpStream::connect(host).unwrap();
    let mut req = format!("{method} {rest} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n");
    for h in &head[1..] {
        let lower = h.to_ascii_lowercase();
        if !lower.starts_with("host:") && !lower.starts_with("connection:") {
            req.push_str(h);
        }
    }
    req.push_str("\r\n");
    upstream.write_all(req.as_bytes()).unwrap();
    let mut resp = Vec::new();
    let _ = upstream.read_to_end(&mut resp);
    // Der Proxy schließt nach jeder Antwort. Das muss der Client erfahren,
    // sonst hebt er die Verbindung auf und schickt die nächste Anfrage auf
    // eine schon geschlossene (tiny_http nennt `Connection: close` nicht
    // selbst): sporadisch „Peer disconnected“.
    if let Some(end) = resp.windows(4).position(|w| w == b"\r\n\r\n") {
        resp.splice(end..end, b"\r\nConnection: close".iter().copied());
    }
    let _ = client.write_all(&resp);
    let _ = client.shutdown(std::net::Shutdown::Write);
}

fn fetch(agent: &ureq::Agent, url: &str) -> (u16, String, String) {
    let mut r = agent.get(url).call().unwrap();
    let ct = r
        .headers()
        .get("content-type")
        .map(|v| v.to_str().unwrap_or("").to_string())
        .unwrap_or_default();
    let status = r.status().as_u16();
    let body = String::from_utf8_lossy(&r.body_mut().read_to_vec().unwrap()).into_owned();
    (status, ct, body)
}

/// Klickpfad über den Proxy: Startseite → Archiv → Artikel im Rahmen →
/// relativer Link und Bild im Artikel → Suche mit Weiterleitung.
pub fn click_path_through_proxy(zim: &std::path::Path, article_hint: &str) {
    let (mut child, direct) = spawn(&[
        "--port".as_ref(),
        "0".as_ref(),
        "--pack".as_ref(),
        zim.as_os_str(),
        "--base-path".as_ref(),
        "/wiki".as_ref(),
    ]);
    // ready-Zeile zeigt weiter auf die direkte Adresse.
    assert!(direct.starts_with("http://127.0.0.1:") && direct.ends_with('/'));
    let front = proxy(direct.clone());
    let agent = ureq::Agent::new_with_defaults();

    let (status, _, home) = fetch(&agent, &format!("{front}/wiki/"));
    assert_eq!(status, 200);
    let css = addresses(&home)
        .into_iter()
        .find(|a| a.contains("wiki.css"))
        .unwrap();
    assert_eq!(fetch(&agent, &format!("{front}{css}")).0, 200);
    let book = addresses(&home)
        .into_iter()
        .find(|a| a.starts_with("/wiki/lesen/"))
        .unwrap();
    // Hauptseite (Weiterleitung wird über den Proxy verfolgt).
    let (status, _, viewer) = fetch(&agent, &format!("{front}{book}"));
    assert_eq!(status, 200);
    let frame = addresses(&viewer)
        .into_iter()
        .find(|a| a.starts_with("/wiki/inhalt/"))
        .unwrap();
    let (status, ct, article) = fetch(&agent, &format!("{front}{frame}"));
    assert_eq!(status, 200);
    assert!(ct.starts_with("text/html"));
    // Relative Links und Bilder des Artikels gegen die Rahmen-Adresse auflösen.
    let base = url::Url::parse(&format!("{front}{frame}")).unwrap();
    // Eingehängtes eigenes Stylesheet: absolute Adresse mit Präfix, über den Proxy erreichbar.
    let own = "/wiki/_/artikel.css";
    assert!(addresses(&article).iter().any(|a| a == own));
    assert_eq!(fetch(&agent, &format!("{front}{own}")).0, 200);
    let mut checked = 0;
    for a in addresses(&article).into_iter().filter(|a| a != own) {
        if a.starts_with("http")
            || a.starts_with('#')
            || a.starts_with("data:")
            || a.starts_with("//")
        {
            continue;
        }
        assert!(!a.starts_with('/'), "absolute Adresse im Archiv: {a}");
        let target = base.join(&a).unwrap();
        assert!(target.path().starts_with("/wiki/inhalt/"), "{target}");
        let target = target.as_str().split('#').next().unwrap().to_string();
        let r = agent.get(&target).call().unwrap();
        assert!(r.status() == 200, "{target}: {}", r.status());
        checked += 1;
        if checked >= 25 {
            break;
        }
    }
    assert!(checked > 0);
    // Suche mit genauem Treffer → Weiterleitung über den Proxy.
    let (status, _, page) = fetch(
        &agent,
        &format!(
            "{front}/wiki/suche?q={}",
            funkloch_wiki::web::encode_query(article_hint)
        ),
    );
    assert_eq!(status, 200);
    assert!(page.contains("<iframe"), "Suche führt zum Artikel");
    // Direkt (ohne Proxy) antwortet das Modul weiter unter /.
    assert_eq!(fetch(&agent, &format!("{direct}health")).0, 200);
    drop(child.stdin.take());
    let _ = child.wait();
}

#[test]
fn behind_proxy_with_generated_zim() {
    let dir = tempfile::tempdir().unwrap();
    let zim = dir.path().join("a.zim");
    sample_zim(&zim, &Options::default());
    click_path_through_proxy(&zim, "Berlin");
}

/// Von Hand mit einer echten Datei (optional `FUNKLOCH_TEST_QUERY=<Titel>`):
/// `FUNKLOCH_TEST_ZIM=<datei.zim> cargo test
/// -p funkloch-wiki --test base_path -- --ignored`.
#[test]
#[ignore]
fn behind_proxy_with_real_zim() {
    let zim = std::env::var_os("FUNKLOCH_TEST_ZIM").expect("FUNKLOCH_TEST_ZIM setzen");
    let query = std::env::var("FUNKLOCH_TEST_QUERY").unwrap_or_else(|_| "Berlin".into());
    click_path_through_proxy(std::path::Path::new(&zim), &query);
}

/// Mit `--base-path` direkt (ohne Proxy) geöffnet: Die eigenen Links mit
/// Präfix funktionieren, ebenso die ready-Adresse ohne Präfix.
#[test]
fn base_path_directly_without_proxy() {
    let dir = tempfile::tempdir().unwrap();
    let zim = dir.path().join("a.zim");
    sample_zim(&zim, &Options::default());
    let (mut child, direct) = spawn(&[
        "--port".as_ref(),
        "0".as_ref(),
        "--pack".as_ref(),
        zim.as_os_str(),
        "--base-path".as_ref(),
        "/wiki".as_ref(),
    ]);
    let agent = ureq::Agent::new_with_defaults();
    let root = direct.trim_end_matches('/').to_string();
    // ready-Adresse und Präfix-Adresse liefern beide die Startseite.
    assert_eq!(fetch(&agent, &direct).0, 200);
    let (status, _, home) = fetch(&agent, &format!("{root}/wiki/"));
    assert_eq!(status, 200);
    assert_eq!(fetch(&agent, &format!("{root}/wiki")).0, 200);
    // Alle Adressen der Startseite (Stylesheet, Archiv) sind erreichbar.
    let book = addresses(&home)
        .into_iter()
        .find(|a| a.starts_with("/wiki/lesen/"))
        .unwrap();
    for a in addresses(&home)
        .into_iter()
        .filter(|a| a.starts_with("/wiki/"))
    {
        let r = agent.get(&format!("{root}{a}")).call();
        assert!(r.is_ok(), "{a}");
    }
    // Suche, dann dem Artikel-Link folgen.
    let (status, _, page) = fetch(&agent, &format!("{root}/wiki/suche?q=Berlin"));
    assert_eq!(status, 200);
    let frame = addresses(&page)
        .into_iter()
        .find(|a| a.starts_with("/wiki/inhalt/"))
        .expect("Artikelrahmen");
    let (status, ct, _) = fetch(&agent, &format!("{root}{frame}"));
    assert_eq!(status, 200);
    assert!(ct.starts_with("text/html"));
    let (status, _, _) = fetch(&agent, &format!("{root}{book}"));
    assert_eq!(status, 200);
    drop(child.stdin.take());
    let _ = child.wait();
}
