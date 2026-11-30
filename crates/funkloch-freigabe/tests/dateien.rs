//! Ende-zu-Ende: Dateiordner nur lesend unter /dateien/.

mod common;

use common::*;

fn ordner() -> (tempfile::TempDir, std::path::PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let w = tmp.path().join("frei");
    std::fs::create_dir_all(w.join("Unterordner")).unwrap();
    std::fs::write(w.join("notiz.txt"), "Hallo Funkloch").unwrap();
    std::fs::write(w.join("seite.html"), "<script>alert(1)</script>").unwrap();
    std::fs::write(
        w.join("bild.svg"),
        "<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
    )
    .unwrap();
    std::fs::write(w.join(".versteckt"), "geheim").unwrap();
    std::fs::write(w.join("Unterordner/groß.bin"), muster(0, 300_000)).unwrap();
    std::fs::write(tmp.path().join("draussen.txt"), "nicht freigegeben").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(tmp.path().join("draussen.txt"), w.join("link.txt")).unwrap();
    (tmp, w)
}

#[test]
fn listing_and_files() {
    let (_tmp, w) = ordner();
    let f = Freigabe::start(&["--ordner", w.to_str().unwrap()]);
    let start = f.get("/").text();
    assert!(start.contains("href=\"/dateien/\""));

    let r = f.get("/dateien/");
    assert_eq!(r.status, 200);
    let html = r.text();
    assert!(html.contains("Unterordner/") && html.contains("notiz.txt"));
    assert!(!html.contains("versteckt"));
    assert!(
        !html.contains("link.txt"),
        "Link nach draußen nicht anzeigen"
    );
    assert!(r
        .header("Content-Security-Policy")
        .unwrap()
        .contains("default-src 'none'"));

    let r = f.get("/dateien");
    assert_eq!((r.status, r.header("Location")), (308, Some("/dateien/")));
    let r = f.get("/dateien/Unterordner");
    assert_eq!(
        (r.status, r.header("Location")),
        (308, Some("Unterordner/"))
    );
    let r = f.get("/dateien/Unterordner/");
    assert!(r.text().contains("gro%C3%9F.bin") && r.text().contains("300 KB"));

    let r = f.get("/dateien/notiz.txt");
    assert_eq!(r.status, 200);
    assert_eq!(r.text(), "Hallo Funkloch");
    assert_eq!(r.header("Content-Type"), Some("text/plain; charset=utf-8"));
    assert_eq!(r.header("X-Content-Type-Options"), Some("nosniff"));
    assert!(r
        .header("Content-Security-Policy")
        .unwrap()
        .starts_with("sandbox"));
    let etag = r.header("ETag").unwrap().to_string();
    let r = f.anfrage(
        "GET",
        "/dateien/notiz.txt",
        &[("If-None-Match", &etag)],
        b"",
    );
    assert_eq!(r.status, 304);
    let r = f.anfrage("HEAD", "/dateien/notiz.txt", &[], b"");
    assert_eq!((r.status, r.header("Content-Length")), (200, Some("14")));

    // HTML nur als Download und in der Sandbox.
    let r = f.get("/dateien/seite.html");
    assert!(r
        .header("Content-Disposition")
        .unwrap()
        .starts_with("attachment"));
    assert!(r
        .header("Content-Security-Policy")
        .unwrap()
        .starts_with("sandbox"));
    let r = f.get("/dateien/bild.svg");
    assert_eq!(r.header("Content-Type"), Some("image/svg+xml"));
    assert!(r
        .header("Content-Security-Policy")
        .unwrap()
        .starts_with("sandbox"));
}

#[test]
fn ranges_on_files() {
    let (_tmp, w) = ordner();
    let f = Freigabe::start(&["--ordner", w.to_str().unwrap()]);
    let p = "/dateien/Unterordner/gro%C3%9F.bin";
    let r = f.anfrage("GET", p, &[("Range", "bytes=1000-1999")], b"");
    assert_eq!(r.status, 206);
    assert_eq!(r.header("Content-Range"), Some("bytes 1000-1999/300000"));
    assert_eq!(r.body, muster(1000, 2000));
    let r = f.anfrage("GET", p, &[("Range", "bytes=-10")], b"");
    assert_eq!(r.body, muster(299_990, 300_000));
    let r = f.anfrage("GET", p, &[("Range", "bytes=400000-")], b"");
    assert_eq!(r.status, 416);
    let r = f.get(p);
    assert_eq!((r.status, r.body.len()), (200, 300_000));
    assert_eq!(r.header("Accept-Ranges"), Some("bytes"));
}

#[test]
fn no_escape_and_read_only() {
    let (_tmp, w) = ordner();
    let f = Freigabe::start(&["--ordner", w.to_str().unwrap()]);
    for p in [
        "/dateien/../draussen.txt",
        "/dateien/%2e%2e/draussen.txt",
        "/dateien/Unterordner/../../draussen.txt",
        "/dateien/..%2fdraussen.txt",
        "/dateien/%2Fetc%2Fpasswd",
        "/dateien//etc/passwd",
        "/dateien/.versteckt",
        "/dateien/link.txt",
        "/dateien/gibtsnicht.txt",
        "/dateien/notiz.txt%00.html",
    ] {
        let r = f.get(p);
        assert!(r.status == 404 || r.status == 400, "{p}: {}", r.status);
        assert!(
            !r.text().contains("nicht freigegeben") && !r.text().contains("geheim"),
            "{p}"
        );
    }
    for m in ["POST", "PUT", "DELETE"] {
        let r = f.anfrage(m, "/dateien/notiz.txt", &[], b"x");
        assert_eq!(r.status, 405, "{m}");
        assert_eq!(r.header("Allow"), Some("GET, HEAD"));
    }
    assert_eq!(
        std::fs::read_to_string(w.join("notiz.txt")).unwrap(),
        "Hallo Funkloch"
    );
}

#[test]
fn missing_folder_is_an_error() {
    let out = std::process::Command::new(EXE)
        .args([
            "--bind",
            "127.0.0.1",
            "--port",
            "0",
            "--ordner",
            "/gibt/es/nicht",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
}
