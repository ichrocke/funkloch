//! # Funkloch Freigabe
//!
//! Macht laufende Funkloch-Module im Heimnetz erreichbar: ein kleiner
//! Webserver mit Übersichtsseite, der Anfragen an `/<pfad>/…` an das
//! zugehörige Modul auf diesem Rechner weiterreicht (Reverse-Proxy).
//! Siehe `docs/freigabe.md`.
//!
//! Ablauf: Argumente lesen → Server binden → genau eine `ready`-Zeile auf
//! stdout → Anfragen beantworten, bis ein Wächter ([`wache`]) das Ende meldet.
//! Alle Meldungen gehen nach stderr.

mod args;
mod dateien;
mod grenzen;
mod http;
mod mdns;
mod netz;
mod proxy;
mod range;
mod seiten;
mod server;
mod wache;
mod zugang;

use std::io::Write;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn main() {
    let cmd = match args::parse_mit_umgebung(
        std::env::args_os().skip(1),
        std::env::var_os(args::CODE_UMGEBUNG),
    ) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("funkloch-freigabe: {e}\n\n{}", args::HELP);
            std::process::exit(2);
        }
    };
    let args = match cmd {
        args::Command::Help => {
            print!("{}", args::HELP);
            return;
        }
        args::Command::Version => {
            println!("funkloch-freigabe {}", server::VERSION);
            return;
        }
        args::Command::Run(a) => a,
    };

    let (_, warnung) = seiten::texte(&args.lang);
    if let Some(w) = warnung {
        eprintln!("funkloch-freigabe: {w}");
    }
    if args.alle_quellen {
        eprintln!(
            "funkloch-freigabe: Achtung: --alle-quellen – auch Geräte außerhalb des Heimnetzes werden bedient"
        );
    }

    let dateigrenze = mehr_offene_dateien();
    let addr = SocketAddr::new(args.bind, args.port);
    let listener = match TcpListener::bind(addr) {
        Ok(l) => l,
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
            eprintln!(
                "funkloch-freigabe: Port {} ist schon belegt. Beende das andere Programm, \
                 wähle mit --port einen anderen Port oder nimm --port 0 (freier Port).",
                args.port
            );
            std::process::exit(1);
        }
        Err(e) => {
            eprintln!("funkloch-freigabe: kann nicht auf {addr} lauschen: {e}");
            std::process::exit(1);
        }
    };
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(args.port);
    let mut grenzen = grenzen::Grenzen::default();
    if let Some(n) = dateigrenze {
        let voll = grenzen.verbindungen;
        grenzen = grenzen.an_dateigrenze(n);
        if grenzen.verbindungen < voll {
            eprintln!(
                "funkloch-freigabe: nur {n} offene Dateien erlaubt – höchstens {} Verbindungen zugleich",
                grenzen.verbindungen
            );
        }
    }
    if let Some(mb) = args.max_anfrage_mb {
        grenzen.max_anfrage = mb.saturating_mul(1024 * 1024);
    }
    if let Some(text) = std::env::var_os(grenzen::UMGEBUNG) {
        grenzen = match grenzen.mit(&text.to_string_lossy()) {
            Ok(g) => g,
            Err(e) => {
                eprintln!("funkloch-freigabe: {e}");
                std::process::exit(2);
            }
        };
    }

    let lan: Vec<String> = netz::lan_adressen(args.bind)
        .into_iter()
        .map(|ip| netz::url(ip, port))
        .collect();
    let lokal = if args.bind.is_ipv6() && (args.bind.is_loopback() || args.bind.is_unspecified()) {
        format!("http://[::1]:{port}/")
    } else {
        format!("http://127.0.0.1:{port}/")
    };
    let mut urls = lan.clone();
    if (args.bind.is_loopback() || args.bind.is_unspecified()) && !urls.contains(&lokal) {
        urls.push(lokal.clone());
    }
    let url = urls.first().cloned().unwrap_or(lokal);
    if lan.is_empty() || args.bind.is_loopback() {
        eprintln!("funkloch-freigabe: keine Adresse im Heimnetz gefunden – nur auf diesem Rechner erreichbar");
    }

    let mut app = server::App::new(args.dienste, &args.lang, args.alle_quellen);
    app.grenzen = grenzen;
    app.adressen = lan;
    app.rechner = netz::rechnername();
    if let Some(p) = &args.ordner {
        match dateien::Ordner::neu(p) {
            Ok(o) => {
                eprintln!("funkloch-freigabe: /dateien/ → {} (nur lesen)", p.display());
                app.ordner = Some(o);
            }
            Err(e) => {
                eprintln!("funkloch-freigabe: {e}");
                std::process::exit(2);
            }
        }
    }
    for d in &app.dienste {
        eprintln!(
            "funkloch-freigabe: /{}/ → {} (http://{}/)",
            d.pfad, d.name, d.host
        );
    }
    if let Some(code) = &args.code {
        app.zugang = Some(zugang::Zugang::neu(code, server::COOKIE));
        app.code_auch_lokal = args.code_auch_lokal;
        eprintln!(
            "funkloch-freigabe: Zugangscode ist gesetzt{}",
            if args.code_auch_lokal {
                ""
            } else {
                " (gilt nicht für Anfragen von diesem Rechner)"
            }
        );
    }

    // Name im Heimnetz (mDNS). Klappt das nicht, läuft die Freigabe mit der
    // IP-Adresse normal weiter; der Hinweis geht nur nach stderr.
    let mut anmeldung = None;
    if args.mdns && !app.adressen.is_empty() && !args.bind.is_loopback() {
        match mdns::anmelden(&args.name, port, args.bind) {
            Ok(a) => {
                if a.host != args.name {
                    eprintln!(
                        "funkloch-freigabe: Der Name {}.local ist schon vergeben, \
                         nehme stattdessen {}.local",
                        args.name, a.host
                    );
                }
                app.name_url = Some(mdns::name_url(&a.host, port));
                anmeldung = Some(a);
            }
            Err(e) => {
                eprintln!("funkloch-freigabe: Kein Name im Netz (nur die IP-Adresse geht): {e}")
            }
        }
    }
    let name_url = app.name_url.clone();
    let app = Arc::new(app);

    {
        let app = Arc::clone(&app);
        std::thread::spawn(move || annehmen(&listener, &app));
    }

    // Signalwache vor der Bereitmeldung: Wer auf „ready“ hin sofort SIGTERM schickt,
    // trifft sonst noch die Standardbehandlung (Abbruch statt sauberem Ende).
    let (tx, rx) = std::sync::mpsc::channel();
    wache::start(tx);
    {
        let mut out = std::io::stdout().lock();
        let mut line = serde_json::json!({ "event": "ready", "url": url, "urls": urls });
        if let Some(n) = &name_url {
            line["name_url"] = n.clone().into();
        }
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }
    eprintln!(
        "funkloch-freigabe: bereit unter {}{}",
        name_url.map(|n| format!("{n}, ")).unwrap_or_default(),
        urls.join(", ")
    );

    annahme_ueberwachen(args.bind, port);
    let grund = rx.recv().unwrap_or("Wächter beendet");
    eprintln!("funkloch-freigabe: beende ({grund})");
    // Goodbye-Pakete: Name und Dienst verschwinden sofort aus dem Netz.
    if let Some(a) = anmeldung {
        a.abmelden();
    }
    // Die Freigabe speichert nichts: Es gibt nichts zu sichern.
    std::process::exit(0);
}

/// So lange darf die Annahme neuer Verbindungen ununterbrochen scheitern
/// (etwa: keine freie Datei mehr), bevor das Programm mit einer Meldung endet.
const ANNAHME_GEDULD: Duration = Duration::from_secs(5);

/// Nimmt Verbindungen an und bedient jede in einem eigenen Thread. Für jede
/// Verbindung muss ein Platz frei sein – insgesamt und für die Quelladresse
/// (siehe [`grenzen`]); sonst gibt es sofort eine kurze Antwort (429/503).
fn annehmen(listener: &TcpListener, app: &Arc<server::App>) {
    let abweiser = abweiser_starten();
    let mut fehler_seit: Option<Instant> = None;
    loop {
        let (strom, addr) = match listener.accept() {
            Ok(v) => v,
            Err(e) => {
                // Die Gegenstelle war schon wieder weg: kein Fehler der Annahme.
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::ConnectionAborted
                        | std::io::ErrorKind::ConnectionReset
                        | std::io::ErrorKind::Interrupted
                ) {
                    continue;
                }
                // Meist: keine freie Datei. Das gibt sich, sobald Verbindungen
                // enden; hält es an, lieber sichtbar enden als taub weiterlaufen.
                let seit = *fehler_seit.get_or_insert_with(Instant::now);
                if seit.elapsed() >= ANNAHME_GEDULD {
                    eprintln!("funkloch-freigabe: Server nimmt nichts mehr an ({e}); beende");
                    std::process::exit(1);
                }
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
        };
        fehler_seit = None;
        let quelle = grenzen::einheitlich(addr.ip());
        let platz = match app.zaehler.verbindung(quelle, &app.grenzen) {
            Ok(p) => p,
            Err(voll) => {
                // Nicht in diesem Thread antworten (er soll nie warten); ist
                // auch die Warteschlange voll, wird die Verbindung nur geschlossen.
                let _ = abweiser.try_send((strom, voll));
                continue;
            }
        };
        let app = Arc::clone(app);
        let gestartet = std::thread::Builder::new()
            .name("verbindung".into())
            .spawn(move || {
                http::bedienen(&app, &strom, quelle);
                drop(platz);
            });
        if let Err(e) = gestartet {
            eprintln!("funkloch-freigabe: Thread startet nicht: {e}");
        }
    }
}

/// Ein Thread, der abgewiesenen Verbindungen eine kurze Antwort schickt.
fn abweiser_starten() -> SyncSender<(TcpStream, grenzen::Voll)> {
    let (tx, rx) = sync_channel::<(TcpStream, grenzen::Voll)>(grenzen::ABWEISER_SCHLANGE);
    let gestartet = std::thread::Builder::new()
        .name("abweiser".into())
        .spawn(move || {
            for (strom, voll) in rx {
                http::abweisen(&strom, voll);
            }
        });
    if let Err(e) = gestartet {
        eprintln!("funkloch-freigabe: Thread startet nicht: {e}");
    }
    tx
}

/// Hebt die Grenze für offene Dateien an (macOS gibt Programmen sonst nur 256):
/// Jede Verbindung braucht eine, jede weitergereichte Anfrage eine zweite
/// (512 Verbindungen + 256 Anfragen bleiben weit unter 2048). Ohne das
/// reichten gut hundert offene Verbindungen eines Geräts im Netz, damit der
/// Server nichts mehr annimmt. Gibt die Grenze zurück, die jetzt gilt; reicht
/// sie nicht für alle Plätze, werden diese verkleinert
/// ([`grenzen::Grenzen::an_dateigrenze`]).
#[cfg(unix)]
fn mehr_offene_dateien() -> Option<u64> {
    const ZIEL: libc::rlim_t = 2048;
    let mut g = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: `g` ist ein gültiger, beschreibbarer `rlimit`.
    if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut g) } != 0 {
        return None;
    }
    let alt = g.rlim_cur;
    let neu = ZIEL.min(g.rlim_max);
    if alt < neu {
        g.rlim_cur = neu;
        // SAFETY: `g` ist gültig; ein Fehlschlag ändert nichts.
        if unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &g) } != 0 {
            g.rlim_cur = alt;
        }
    }
    // `rlim_t` ist je nach System u64 oder kleiner.
    #[allow(clippy::useless_conversion)]
    let jetzt = u64::try_from(g.rlim_cur).unwrap_or(u64::MAX);
    Some(jetzt)
}

/// Windows kennt keine vergleichbar kleine Grenze je Programm.
#[cfg(not(unix))]
fn mehr_offene_dateien() -> Option<u64> {
    None
}

/// Prüft regelmäßig, ob der eigene Port noch Verbindungen annimmt. Endet die
/// Annahme-Schleife unerwartet (Absturz des Threads), liefe das Programm sonst
/// weiter, ohne erreichbar zu sein. Dann lieber mit einer Meldung enden – der
/// Launcher sieht, dass es nicht läuft. (Anhaltende Fehler bei der Annahme
/// behandelt [`annehmen`] selbst.)
fn annahme_ueberwachen(bind: std::net::IpAddr, port: u16) {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
    let ip = match bind {
        IpAddr::V4(v4) if v4.is_unspecified() => IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(v6) if v6.is_unspecified() => IpAddr::V6(Ipv6Addr::LOCALHOST),
        ip => ip,
    };
    let addr = SocketAddr::new(ip, port);
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(3));
        let versuch = TcpStream::connect_timeout(&addr, Duration::from_secs(2));
        // Nur „abgelehnt“ heißt: Niemand lauscht mehr. Andere Fehler (z. B. selbst
        // gerade keine freie Datei) sagen darüber nichts.
        if versuch.is_err_and(|e| e.kind() == std::io::ErrorKind::ConnectionRefused) {
            eprintln!("funkloch-freigabe: Server nimmt nichts mehr an; beende");
            std::process::exit(1);
        }
    });
}
