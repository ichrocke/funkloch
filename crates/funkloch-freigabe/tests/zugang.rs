//! Ende-zu-Ende: Zugangscode.

mod common;

use std::time::{Duration, Instant};

use common::*;

fn cookie(r: &Resp) -> String {
    let c = r.header("Set-Cookie").expect("Set-Cookie");
    assert!(
        c.contains("HttpOnly") && c.contains("SameSite=Strict"),
        "{c}"
    );
    c.split(';').next().unwrap().to_string()
}

#[test]
fn login_flow() {
    let d = TestDienst::start();
    // Die Tests laufen auf Loopback: der Code muss dort ausdrücklich verlangt werden.
    let f = Freigabe::start(&[
        "--dienst",
        &d.arg("t"),
        "--code",
        "Sonne 42",
        "--code-auch-lokal",
    ]);

    // Ohne Cookie: Anmeldeseite statt Inhalt – auch vor den Modulen.
    for p in ["/", "/t/geheim", "/t/range"] {
        let r = f.get(p);
        assert_eq!(r.status, 401, "{p}");
        let html = r.text();
        assert!(
            html.contains("Zugangscode") && html.contains("name=\"code\""),
            "{p}"
        );
        assert!(!html.contains("Test t"));
    }
    assert!(f.get("/t/geheim").text().contains("value=\"/t/geheim\""));
    // Offen bleiben /health und das Stylesheet.
    assert_eq!(f.get("/health").status, 200);
    assert_eq!(f.get("/_freigabe/stil.css").status, 200);

    let form = [("Content-Type", "application/x-www-form-urlencoded")];
    // Falscher Code: gebremst, keine Sitzung.
    let t = Instant::now();
    let r = f.anfrage(
        "POST",
        "/_freigabe/anmelden",
        &form,
        b"code=sonne+42&weiter=%2Ft%2Fgeheim",
    );
    assert_eq!(r.status, 401);
    assert!(t.elapsed() >= Duration::from_millis(900));
    assert!(r.header("Set-Cookie").is_none());
    assert!(r.text().contains("stimmt nicht"));

    // Richtiger Code: Weiterleitung zum Ziel, Cookie.
    let r = f.anfrage(
        "POST",
        "/_freigabe/anmelden",
        &form,
        b"code=Sonne+42&weiter=%2Ft%2Fgeheim",
    );
    assert_eq!((r.status, r.header("Location")), (303, Some("/t/geheim")));
    let c = cookie(&r);
    let mit = [("Cookie", c.as_str())];
    let r = f.anfrage("GET", "/t/geheim", &mit, b"");
    assert_eq!(r.status, 200);
    let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
    assert_eq!(v["ziel"], "/geheim");
    // Das Sitzungs-Cookie geht nicht ans Modul.
    assert!(!r.text().contains("funkloch_freigabe"));
    let r = f.anfrage("GET", "/", &mit, b"");
    assert_eq!(r.status, 200);
    assert!(r.text().contains("Test t") && r.text().contains("Abmelden"));

    // Fremdes Ziel nach der Anmeldung wird verworfen.
    let r = f.anfrage(
        "POST",
        "/_freigabe/anmelden",
        &form,
        b"code=Sonne+42&weiter=%2F%2Fevil.example%2F",
    );
    assert_eq!(r.header("Location"), Some("/"));

    // Abmelden.
    let r = f.anfrage("POST", "/_freigabe/abmelden", &mit, b"");
    assert_eq!((r.status, r.header("Location")), (303, Some("/")));
    assert!(r.header("Set-Cookie").unwrap().contains("Max-Age=0"));
    assert_eq!(f.anfrage("GET", "/", &mit, b"").status, 401);
}

#[test]
fn lockout_after_wrong_codes() {
    let f = Freigabe::start(&["--code", "richtig", "--code-auch-lokal"]);
    let form = [("Content-Type", "application/x-www-form-urlencoded")];
    for _ in 0..5 {
        let r = f.anfrage("POST", "/_freigabe/anmelden", &form, b"code=falsch");
        assert_eq!(r.status, 401);
    }
    let r = f.anfrage("POST", "/_freigabe/anmelden", &form, b"code=richtig");
    assert_eq!(r.status, 429);
    assert!(r.header("Retry-After").is_some());
    assert!(r.text().contains("Zu viele falsche Versuche"));
}

#[test]
fn without_code_everything_is_open() {
    let f = Freigabe::start(&[]);
    assert_eq!(f.get("/").status, 200);
    assert!(!f.get("/").text().contains("Abmelden"));
    let r = f.get("/_freigabe/anmelden");
    assert_eq!((r.status, r.header("Location")), (303, Some("/")));
}

#[test]
fn code_from_environment_variable() {
    let args = ["--code-auch-lokal"];
    let f = Freigabe::start_env(
        &["--bind", "127.0.0.1", "--port", "0"],
        &args,
        &[("FUNKLOCH_FREIGABE_CODE", "Umgebung 7")],
    );
    assert_eq!(f.get("/").status, 401);
    let form = [("Content-Type", "application/x-www-form-urlencoded")];
    let r = f.anfrage("POST", "/_freigabe/anmelden", &form, b"code=Umgebung+7");
    assert_eq!(r.status, 303);
    let c = cookie(&r);
    assert_eq!(
        f.anfrage("GET", "/", &[("Cookie", c.as_str())], b"").status,
        200
    );

    // --code hat Vorrang vor der Umgebungsvariable.
    let f = Freigabe::start_env(
        &["--bind", "127.0.0.1", "--port", "0"],
        &["--code", "Vorrang", "--code-auch-lokal"],
        &[("FUNKLOCH_FREIGABE_CODE", "Umgebung 7")],
    );
    let r = f.anfrage("POST", "/_freigabe/anmelden", &form, b"code=Vorrang");
    assert_eq!(r.status, 303);
}

#[test]
fn loopback_needs_no_code_by_default() {
    let d = TestDienst::start();
    let f = Freigabe::start(&["--dienst", &d.arg("t"), "--code", "Sonne 42"]);
    // Vom eigenen Rechner (Quelle und Host Loopback): ohne Code.
    let r = f.get("/");
    assert_eq!(r.status, 200);
    assert!(!r.text().contains("Abmelden"));
    assert_eq!(f.get("/t/x").status, 200);
    // Über einen Proxy auf diesem Rechner (Weiterleitungskopf): Code nötig.
    for k in ["X-Forwarded-For", "Forwarded", "X-Real-IP"] {
        let r = f.anfrage("GET", "/", &[(k, "192.168.1.50")], b"");
        assert_eq!(r.status, 401, "{k}");
    }
    // Host ist nicht Loopback (z. B. LAN-Adresse über Portweiterleitung): Code nötig.
    let r = f.anfrage("GET", "/", &[("Host", "192.168.1.20:8080")], b"");
    assert_eq!(r.status, 401);
    let r = f.anfrage("GET", "/t/x", &[("Host", "funkloch.local:8080")], b"");
    assert_eq!(r.status, 401);
}
