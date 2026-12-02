//! Tests des HTTP-Teils: Adressen, Sicherheit, Range, ready-Zeile, Beenden.

mod common;

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::{sample_zim, Options};
use funkloch_wiki::library::Library;
use funkloch_wiki::server::{App, Req, CSP_CONTENT};

const PORT: u16 = 4711;
const HOST: &str = "127.0.0.1:4711";

fn app(o: &Options) -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("testlexikon.zim");
    sample_zim(&p, o);
    let lib = Library::open(&[dir.path().to_path_buf()]);
    assert_eq!(lib.books.len(), 1);
    (dir, App::new(lib, "de", PORT, false))
}

fn get<'a>(url: &'a str) -> Req<'a> {
    Req {
        method: "GET",
        url,
        host: Some(HOST),
        ..Default::default()
    }
}

fn text(r: funkloch_wiki::server::Reply) -> (u16, String) {
    (r.status, String::from_utf8(r.body.to_vec()).unwrap())
}

#[test]
fn health_and_home() {
    let (_d, app) = app(&Options::default());
    let r = app.handle(&get("/health"));
    assert_eq!(r.status, 200);
    assert_eq!(r.get("Content-Type"), Some("application/json"));
    let v: serde_json::Value = serde_json::from_slice(&r.body.to_vec()).unwrap();
    assert_eq!(v["status"], "ok");
    assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(v["suche"], 1, "Suchformat 1 (docs/suche.md)");

    let r = app.handle(&get("/"));
    assert!(r
        .get("Content-Security-Policy")
        .unwrap()
        .contains("default-src 'none'"));
    let (status, html) = text(r);
    assert_eq!(status, 200);
    assert!(html.contains("Testlexikon"));
    assert!(html.contains("Deutsch"));
    assert!(html.contains("CC BY-SA 4.0"));
    assert!(html.contains("Inhalte: Wikipedia-Autorinnen und -Autoren"));
    assert!(html.contains("/lesen/testlexikon_de/"));
    // Keine Adressen ins Internet in den eigenen Seiten.
    assert!(!html.contains("http://") && !html.contains("https://"));
}

#[test]
fn search_html_and_json() {
    let (_d, app) = app(&Options::default());
    let (status, html) = text(app.handle(&get("/suche?q=ber")));
    assert_eq!(status, 200);
    assert!(html.contains(">Berlin</a>") && html.contains(">Bern</a>"));
    // Genauer Treffer → direkt zum Artikel.
    let r = app.handle(&get("/suche?q=berlin"));
    assert_eq!(r.status, 302);
    assert_eq!(r.get("Location"), Some("/lesen/testlexikon_de/Berlin"));
    let r = app.handle(&get("/suche?q=berlin&liste=1"));
    assert_eq!(r.status, 200);
    // Umlaute (Formular kodiert UTF-8 und + für Leerzeichen).
    let (_, html) = text(app.handle(&get("/suche?q=%C3%A4r")));
    assert!(html.contains("Ärzte"));
    let (_, html) = text(app.handle(&get("/suche?q=%3Cscript%3E")));
    assert!(html.contains("&lt;script&gt;") && !html.contains("<script>alert"));

    let r = app.handle(&get("/api/search?q=ber"));
    let v: serde_json::Value = serde_json::from_slice(&r.body.to_vec()).unwrap();
    let list = v.as_array().unwrap();
    assert_eq!(list.len(), 3);
    assert_eq!(list[0]["title"], "Berlin");
    assert_eq!(list[0]["url"], "/lesen/testlexikon_de/Berlin");
    assert!(list[0]["snippet"].is_string());
    let r = app.handle(&get("/api/search?q=BRD"));
    let v: serde_json::Value = serde_json::from_slice(&r.body.to_vec()).unwrap();
    assert!(v[0]["snippet"].as_str().unwrap().contains("Deutschland"));
}

#[test]
fn article_viewer_and_content() {
    let (_d, app) = app(&Options::default());
    let r = app.handle(&get("/lesen/testlexikon_de/"));
    assert_eq!(r.get("Location"), Some("/lesen/testlexikon_de/Start"));
    let (status, html) = text(app.handle(&get("/lesen/testlexikon_de/Berlin")));
    assert_eq!(status, 200);
    assert!(html.contains("<iframe class=\"article\" src=\"/inhalt/testlexikon_de/Berlin\""));
    assert!(html.contains("sandbox=\""));
    assert!(!html.contains("allow-scripts"));
    assert!(html.contains("CC BY-SA 4.0"));

    let r = app.handle(&get("/inhalt/testlexikon_de/Berlin"));
    assert_eq!(r.status, 200);
    assert_eq!(r.get("Content-Type"), Some("text/html"));
    assert_eq!(r.get("Content-Security-Policy"), Some(CSP_CONTENT));
    assert!(
        CSP_CONTENT.contains("script-src 'none'") && CSP_CONTENT.contains("default-src 'none'")
    );
    assert!(!CSP_CONTENT.contains("http"));
    assert_eq!(r.get("X-Content-Type-Options"), Some("nosniff"));
    let etag = r.get("ETag").unwrap().to_string();
    assert!(String::from_utf8(r.body.to_vec())
        .unwrap()
        .contains("Hauptstadt"));

    // ETag → 304.
    let r = app.handle(&Req {
        if_none_match: Some(&etag),
        ..get("/inhalt/testlexikon_de/Berlin")
    });
    assert_eq!(r.status, 304);
    assert!(r.body.is_empty());

    // Weiterleitung im Archiv → HTTP-Weiterleitung (relative Links bleiben richtig).
    let r = app.handle(&get("/inhalt/testlexikon_de/BRD"));
    assert_eq!(r.status, 302);
    assert_eq!(
        r.get("Location"),
        Some("/inhalt/testlexikon_de/Deutschland")
    );
    let r = app.handle(&get("/lesen/testlexikon_de/BRD"));
    assert_eq!(r.get("Location"), Some("/lesen/testlexikon_de/Deutschland"));

    // Direkt im Browser geöffnet → mit Kopfleiste.
    let r = app.handle(&Req {
        fetch_dest: Some("document"),
        ..get("/inhalt/testlexikon_de/Berlin")
    });
    assert_eq!(r.get("Location"), Some("/lesen/testlexikon_de/Berlin"));

    // Prozentkodierte Pfade.
    let r = app.handle(&get("/inhalt/testlexikon_de/M%C3%BCnchen"));
    assert_eq!(r.status, 200);
}

#[test]
fn old_namespace_archive() {
    let (_d, app) = app(&Options {
        new_ns: false,
        ..Default::default()
    });
    let r = app.handle(&get("/lesen/testlexikon_de/"));
    assert_eq!(r.get("Location"), Some("/lesen/testlexikon_de/A/Start"));
    let r = app.handle(&get("/inhalt/testlexikon_de/I/bild.png"));
    assert_eq!(r.status, 200);
    assert_eq!(r.get("Content-Type"), Some("image/png"));
    let r = app.handle(&get("/inhalt/testlexikon_de/-/s/style.css"));
    assert_eq!(r.get("Content-Type"), Some("text/css"));
    let r = app.handle(&get("/inhalt/testlexikon_de/Berlin"));
    assert_eq!(r.status, 404);
}

#[test]
fn ranges() {
    let (_d, app) = app(&Options::default());
    let url = "/inhalt/testlexikon_de/_res_/bild.png";
    let r = app.handle(&get(url));
    assert_eq!(r.get("Accept-Ranges"), Some("bytes"));
    assert_eq!(r.body.len(), 14);
    let r = app.handle(&Req {
        range: Some("bytes=1-3"),
        ..get(url)
    });
    assert_eq!(r.status, 206);
    assert_eq!(r.get("Content-Range"), Some("bytes 1-3/14"));
    assert_eq!(r.body.to_vec(), b"PNG");
    let r = app.handle(&Req {
        range: Some("bytes=-2"),
        ..get(url)
    });
    assert_eq!(r.body.to_vec(), [9, 10]);
    let r = app.handle(&Req {
        range: Some("bytes=50-"),
        ..get(url)
    });
    assert_eq!(r.status, 416);
    assert_eq!(r.get("Content-Range"), Some("bytes */14"));
    // Range auch für Inhalte aus komprimierten Clustern.
    let r = app.handle(&Req {
        range: Some("bytes=0-5"),
        ..get("/inhalt/testlexikon_de/Berlin")
    });
    assert_eq!(r.status, 206);
    assert_eq!(r.body.to_vec(), b"<html>");
}

#[test]
fn article_stylesheet_and_original_toggle() {
    let (_d, app) = app(&Options::default());
    let tag = "<link rel=\"stylesheet\" href=\"/_/artikel.css\" data-funkloch=\"angleichung\">";
    // HTML aus dem Archiv: eigenes Stylesheet vor </head>, gleiche strenge CSP.
    let r = app.handle(&get("/inhalt/testlexikon_de/Berlin"));
    assert_eq!(r.get("Content-Security-Policy"), Some(CSP_CONTENT));
    let etag = r.get("ETag").unwrap().to_string();
    let (_, html) = text(r);
    assert!(html.contains(&format!("{tag}</head>")), "{html}");
    // Ohne <head>: vor <body.
    let (_, html) = text(app.handle(&get("/inhalt/testlexikon_de/Bern")));
    assert!(html.starts_with(&format!("<html>{tag}<body>")), "{html}");
    // Bilder bleiben unverändert.
    let r = app.handle(&get("/inhalt/testlexikon_de/_res_/bild.png"));
    assert_eq!(r.body.len(), 14);

    // Original-Darstellung (Cookie): unverändert, anderes ETag.
    let original = Req {
        cookie: Some("x=1; funkloch_wiki_original=1"),
        ..get("/inhalt/testlexikon_de/Berlin")
    };
    let r = app.handle(&original);
    assert_ne!(r.get("ETag"), Some(etag.as_str()));
    let (_, html) = text(r);
    assert!(!html.contains("artikel.css"));
    let r = app.handle(&Req {
        if_none_match: Some(&etag),
        ..original
    });
    assert_eq!(r.status, 200);

    // Das Stylesheet selbst: Farben aus dem Design, nur Farben und Schriften.
    let r = app.handle(&get("/_/artikel.css"));
    assert_eq!(r.get("Content-Type"), Some("text/css; charset=utf-8"));
    let (_, css) = text(r);
    let theme = funkloch_core::theme::builtin();
    assert!(css.contains(&format!("--fl-bg: {}", theme.light.bg)));
    assert!(css.contains(&format!("--fl-bg: {}", theme.dark.bg)));
    assert!(!css.contains("http"));
    // Nur Farben, Schriften und Variablen – keine Layout-Eigenschaften.
    let mut code = String::new();
    for (i, part) in css.split("/*").enumerate() {
        code.push_str(if i == 0 {
            part
        } else {
            part.split_once("*/").map_or("", |(_, rest)| rest)
        });
    }
    let allowed = [
        "color",
        "background-color",
        "font-family",
        "color-scheme",
        "font-style",
        "font-weight",
        "font-display",
        "src",
    ];
    // Stücke, die auf `{` enden, sind Selektoren; der Rest Deklarationen.
    for decl in code.split_inclusive(['{', ';', '}']) {
        if decl.ends_with('{') {
            continue;
        }
        let Some((prop, _)) = decl.split_once(':') else {
            continue;
        };
        let prop = prop.trim();
        if prop.starts_with("--") {
            continue;
        }
        assert!(
            allowed.contains(&prop),
            "Eigenschaft {prop} im Artikel-Stylesheet"
        );
    }

    // Umschalter in der Artikelansicht und der Weg zurück.
    let (_, viewer) = text(app.handle(&get("/lesen/testlexikon_de/Berlin")));
    assert!(viewer.contains(
        "href=\"/_/darstellung?original=1&amp;zurueck=%2Flesen%2Ftestlexikon_de%2FBerlin\""
    ));
    let r = app.handle(&get(
        "/_/darstellung?original=1&zurueck=%2Flesen%2Ftestlexikon_de%2FBerlin",
    ));
    assert_eq!(r.status, 302);
    assert_eq!(r.get("Location"), Some("/lesen/testlexikon_de/Berlin"));
    let cookie = r.get("Set-Cookie").unwrap();
    assert!(cookie.starts_with("funkloch_wiki_original=1; Path=/;"));
    assert!(cookie.contains("SameSite=Strict"));
    let (_, viewer) = text(app.handle(&Req {
        cookie: Some("funkloch_wiki_original=1"),
        ..get("/lesen/testlexikon_de/Berlin")
    }));
    assert!(viewer.contains("/_/darstellung?original=0&amp;"));
    let r = app.handle(&get("/_/darstellung?original=0&zurueck=%2Flesen%2Fx"));
    assert!(r.get("Set-Cookie").unwrap().contains("Max-Age=0"));
    // Keine offene Weiterleitung.
    for z in [
        "https%3A%2F%2Fexample.org%2F",
        "%2F%2Fexample.org",
        "%2Flesen%2F%0D%0Ax",
    ] {
        let r = app.handle(&get(&format!("/_/darstellung?original=1&zurueck={z}")));
        assert_eq!(r.get("Location"), Some("/"), "{z}");
    }
}

#[test]
fn article_link_colors_have_contrast() {
    use funkloch_core::theme::Rgb;
    let theme = funkloch_core::theme::builtin();
    for (palette, (link, visited)) in [&theme.light, &theme.dark]
        .into_iter()
        .zip(funkloch_wiki::server::LINK_COLORS)
    {
        for c in [link, visited] {
            let c = Rgb::parse(c).unwrap();
            for bg in [palette.bg, palette.surface] {
                assert!(c.contrast(bg) >= 4.5, "{c} auf {bg}: {}", c.contrast(bg));
            }
        }
    }
}

#[test]
fn not_found_and_bad_requests() {
    let (_d, app) = app(&Options::default());
    for url in [
        "/inhalt/testlexikon_de/Gibtsnicht",
        "/inhalt/unbekannt/Berlin",
        "/lesen/testlexikon_de/Gibtsnicht",
        "/irgendwas",
        "/inhalt/testlexikon_de/../../etc/passwd",
    ] {
        assert_eq!(app.handle(&get(url)).status, 404, "{url}");
    }
    assert_eq!(app.handle(&get("/inhalt/%FF")).status, 400);
    let r = app.handle(&Req {
        method: "POST",
        ..get("/health")
    });
    assert_eq!(r.status, 405);
    let r = app.handle(&Req {
        method: "HEAD",
        ..get("/health")
    });
    assert_eq!(r.status, 200);
}

#[test]
fn host_header_is_checked() {
    let (_d, app) = app(&Options::default());
    for (host, ok) in [
        (Some("127.0.0.1:4711"), true),
        (Some("localhost:4711"), true),
        (Some("[::1]:4711"), true),
        (Some("evil.example:4711"), false),
        (Some("127.0.0.1:9999"), false),
        (Some("192.168.1.10:4711"), false),
        (None, false),
    ] {
        let r = app.handle(&Req {
            host,
            ..get("/health")
        });
        assert_eq!(r.status == 200, ok, "{host:?}");
    }
    // Im lokalen Netz freigegeben: IP-Adressen ja, Namen weiter nein.
    let dir = tempfile::tempdir().unwrap();
    sample_zim(&dir.path().join("a.zim"), &Options::default());
    let lan = App::new(Library::open(&[dir.path().to_path_buf()]), "de", PORT, true);
    let status = |h| {
        lan.handle(&Req {
            host: Some(h),
            ..get("/health")
        })
        .status
    };
    assert_eq!(status("192.168.1.10:4711"), 200);
    assert_eq!(status("evil.example:4711"), 403);
}

#[test]
fn random_redirects_to_article() {
    let (_d, app) = app(&Options::default());
    for _ in 0..10 {
        let r = app.handle(&get("/zufall?archiv=testlexikon_de"));
        assert_eq!(r.status, 302);
        assert!(r
            .get("Location")
            .unwrap()
            .starts_with("/lesen/testlexikon_de/"));
    }
}

#[test]
fn damaged_archive_is_listed_not_fatal() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("kaputt.zim"), b"kein zim").unwrap();
    sample_zim(&dir.path().join("gut.zim"), &Options::default());
    let lib = Library::open(&[dir.path().to_path_buf()]);
    assert_eq!(lib.books.len(), 1);
    assert_eq!(lib.failures.len(), 1);
    let app = App::new(lib, "de", PORT, false);
    let (_, html) = text(app.handle(&get("/")));
    assert!(html.contains("kaputt.zim"));
    assert!(html.contains("beschädigt"));
}

#[test]
fn ftl_has_all_used_keys() {
    let loc = funkloch_wiki::localizer("de");
    let src = [
        include_str!("../src/pages.rs"),
        include_str!("../src/server.rs"),
    ];
    let mut n = 0;
    for s in src {
        for pat in [
            "tr(\"",
            "tr_args(\n",
            "tr_args(\"",
            "message(&self.loc(), \"",
            "message(loc, \"",
        ] {
            let mut rest = s;
            while let Some(p) = rest.find(pat) {
                rest = &rest[p + pat.len()..];
                let t = rest.trim_start().trim_start_matches('"');
                if let Some(end) = t.find('"') {
                    let key = &t[..end];
                    if key.chars().all(|c| c.is_ascii_lowercase() || c == '-') && !key.is_empty() {
                        n += 1;
                        assert!(loc.has(key), "Schlüssel {key} fehlt in i18n/wiki.de.ftl");
                    }
                }
            }
        }
    }
    assert!(n > 20, "{n}");
    for key in [
        "zim-error-io",
        "zim-error-not-zim",
        "zim-error-too-old",
        "zim-error-corrupt",
        "zim-error-not-found",
        "search-count",
        "search-count-many",
    ] {
        assert!(loc.has(key), "{key}");
    }
}

/// Echter Prozess: genau eine ready-Zeile, /health per HTTP, Ende wenn stdin schließt.
#[test]
fn process_ready_line_and_shutdown_on_stdin_close() {
    let dir = tempfile::tempdir().unwrap();
    let zim = dir.path().join("a.zim");
    sample_zim(&zim, &Options::default());
    let mut child = Command::new(env!("CARGO_BIN_EXE_funkloch-wiki"))
        .args(["--bind", "127.0.0.1", "--port", "0", "--pack"])
        .arg(&zim)
        .args(["--lang", "de"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    out.read_line(&mut line).unwrap();
    let v: serde_json::Value = serde_json::from_str(line.trim()).unwrap();
    assert_eq!(v["event"], "ready");
    let url = v["url"].as_str().unwrap().to_string();
    assert!(url.starts_with("http://127.0.0.1:") && url.ends_with('/'));

    let agent = ureq::Agent::new_with_defaults();
    let body = agent
        .get(&format!("{url}health"))
        .call()
        .unwrap()
        .into_body()
        .read_to_string()
        .unwrap();
    assert!(body.contains("\"ok\""));
    let mut resp = agent
        .get(&format!("{url}inhalt/testlexikon_de/_res_/bild.png"))
        .header("Range", "bytes=0-3")
        .call()
        .unwrap();
    assert_eq!(resp.status(), 206);
    assert_eq!(resp.body_mut().read_to_vec().unwrap(), b"\x89PNG");

    // stdin schließen → das Modul beendet sich selbst.
    drop(child.stdin.take());
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success());
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "Modul läuft weiter"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    // Danach kam nichts mehr auf stdout.
    let mut rest = String::new();
    std::io::Read::read_to_string(&mut out, &mut rest).unwrap();
    assert!(rest.is_empty(), "{rest}");
}

#[test]
fn bad_arguments_exit_with_error() {
    let out = Command::new(env!("CARGO_BIN_EXE_funkloch-wiki"))
        .args(["--port", "abc"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
}
