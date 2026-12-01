//! Anmeldung im lokalen Netz per mDNS: der Name `funkloch.local` (A-Einträge
//! auf die Heimnetz-Adressen dieses Rechners) und ein HTTP-Dienst
//! (`_http._tcp`, Instanzname „Funkloch“) auf dem Port der Freigabe.
//!
//! Das Crate `mdns-sd` spricht mDNS selbst (reines Rust, ohne tokio, ohne
//! Systemdienst). Es teilt sich Port 5353 mit Bonjour/Avahi (`SO_REUSEPORT`) und
//! prüft den Namen vor der Anmeldung (Probing, RFC 6762): Ist `funkloch.local`
//! schon vergeben, weicht es auf `funkloch-2.local` aus. Das melden wir über
//! [`Anmeldung::host`] zurück.

use std::net::IpAddr;
use std::time::{Duration, Instant};

use mdns_sd::{DaemonEvent, IfKind, IfPredicate, RRType, ServiceDaemon, ServiceInfo};

/// Standardname im Netz (`funkloch.local`).
pub const STANDARD_NAME: &str = "funkloch";

/// Instanzname des Dienstes (so zeigt ihn z. B. ein Netzwerk-Browser an).
const INSTANZ: &str = "Funkloch";

/// So lange warten wir auf die Bestätigung der Anmeldung (Probing dauert ~1 s).
const WARTEZEIT: Duration = Duration::from_secs(5);

/// Prüft einen Namen: nur `a–z`, `0–9` und Bindestrich, nicht am Anfang oder
/// Ende ein Bindestrich, höchstens 63 Zeichen (ein DNS-Label).
pub fn name_pruefen(name: &str) -> Result<(), String> {
    let ok = !name.is_empty()
        && name.len() <= 63
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if ok {
        Ok(())
    } else {
        Err(format!(
            "ungültiger Name „{name}“: nur Kleinbuchstaben a–z, Ziffern und Bindestrich \
             (nicht am Anfang oder Ende), höchstens 63 Zeichen"
        ))
    }
}

/// `http://funkloch.local:8080/` (Port 80 steht nicht in der Adresse).
pub fn name_url(host: &str, port: u16) -> String {
    if port == 80 {
        format!("http://{host}.local/")
    } else {
        format!("http://{host}.local:{port}/")
    }
}

/// Kommt die Schnittstelle für die Anmeldung in Frage? Nur Heimnetz-Adressen
/// (wie bei der Anzeige), IPv6 nur, wenn die Freigabe auch auf IPv6 lauscht.
fn schnittstelle_passt(ip: IpAddr, bind: IpAddr) -> bool {
    crate::netz::anbietbar(ip) && ip.is_ipv6() == bind.is_ipv6()
}

/// Die Anmeldung im Netz; [`Anmeldung::abmelden`] beendet sie mit Goodbye-Paketen.
pub struct Anmeldung {
    daemon: ServiceDaemon,
    dienst: String,
    /// Der tatsächliche Name ohne `.local` (kann vom gewünschten abweichen).
    pub host: String,
}

/// Meldet Name und Dienst an und wartet, bis der Name feststeht.
///
/// Fehler (Port 5353 nicht nutzbar, keine passende Schnittstelle, Zeitüberschreitung)
/// kommen als Text zurück; die Freigabe läuft dann ohne Namen weiter.
pub fn anmelden(name: &str, port: u16, bind: IpAddr) -> Result<Anmeldung, String> {
    let daemon = ServiceDaemon::new().map_err(|e| format!("mDNS startet nicht: {e}"))?;
    match registrieren(&daemon, name, port, bind) {
        Ok((dienst, host)) => Ok(Anmeldung {
            daemon,
            dienst,
            host,
        }),
        Err(e) => {
            let _ = daemon.shutdown();
            Err(e)
        }
    }
}

fn registrieren(
    daemon: &ServiceDaemon,
    name: &str,
    port: u16,
    bind: IpAddr,
) -> Result<(String, String), String> {
    let fehler = |e: mdns_sd::Error| format!("mDNS-Anmeldung fehlgeschlagen: {e}");
    // Nur Heimnetz-Schnittstellen (keine VPN-/Docker-/Loopback-Adressen).
    daemon.disable_interface(IfKind::All).map_err(fehler)?;
    daemon
        .enable_interface(IfKind::Predicate(IfPredicate::new(move |i| {
            schnittstelle_passt(i.ip(), bind)
        })))
        .map_err(fehler)?;
    let ereignisse = daemon.monitor().map_err(fehler)?;
    let host_voll = format!("{name}.local.");
    // Adressen leer + automatisch: folgt dem Netzwechsel (WLAN gewechselt, DHCP).
    let info = ServiceInfo::new("_http._tcp.local.", INSTANZ, &host_voll, "", port, None)
        .map_err(fehler)?
        .enable_addr_auto();
    let dienst = info.get_fullname().to_string();
    daemon.register(info).map_err(fehler)?;

    let ende = Instant::now() + WARTEZEIT;
    let mut host = name.to_string();
    let mut letzter_fehler = None;
    loop {
        let rest = ende.saturating_duration_since(Instant::now());
        match ereignisse.recv_timeout(rest) {
            Ok(DaemonEvent::Announce(..)) => return Ok((dienst, host)),
            // Name vergeben: das Crate hängt `-2`, `-3` … an und prüft erneut.
            Ok(DaemonEvent::NameChange(c)) if matches!(c.rr_type, RRType::A | RRType::AAAA) => {
                if let Some(neu) = c.new_name.strip_suffix(".local.") {
                    host = neu.to_string();
                }
            }
            Ok(DaemonEvent::Error(e)) => letzter_fehler = Some(e.to_string()),
            Ok(_) => {}
            Err(_) => {
                let _ = daemon.unregister(&dienst);
                return Err(match letzter_fehler {
                    Some(e) => format!("mDNS-Anmeldung nicht bestätigt: {e}"),
                    None => "mDNS-Anmeldung nicht bestätigt (keine Netzwerkschnittstelle mit \
                             Multicast, Port 5353 gesperrt oder Firewall?)"
                        .into(),
                });
            }
        }
    }
}

impl Anmeldung {
    /// Meldet Dienst und Name ab (Goodbye-Pakete) und beendet den mDNS-Hintergrundthread.
    /// Wartet höchstens kurz, damit das Beenden nie hängt.
    pub fn abmelden(self) {
        let kurz = Duration::from_millis(1500);
        if let Ok(r) = self.daemon.unregister(&self.dienst) {
            let _ = r.recv_timeout(kurz);
        }
        if let Ok(r) = self.daemon.shutdown() {
            let _ = r.recv_timeout(kurz);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn namen() {
        for ok in [
            "funkloch",
            "funkloch-2",
            "a",
            "k1",
            "a-b-c",
            &"x".repeat(63),
        ] {
            assert!(name_pruefen(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "-a",
            "a-",
            "Funkloch",
            "fun_kloch",
            "fun.kloch",
            "funkloch.local",
            "küche",
            "a b",
            &"x".repeat(64),
        ] {
            assert!(name_pruefen(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn adresse() {
        assert_eq!(name_url("funkloch", 8080), "http://funkloch.local:8080/");
        assert_eq!(name_url("funkloch-2", 80), "http://funkloch-2.local/");
    }

    #[test]
    fn schnittstellen() {
        let v4: IpAddr = [0, 0, 0, 0].into();
        let v6: IpAddr = "::".parse().unwrap();
        assert!(schnittstelle_passt([192, 168, 1, 5].into(), v4));
        assert!(!schnittstelle_passt([8, 8, 8, 8].into(), v4));
        assert!(!schnittstelle_passt([127, 0, 0, 1].into(), v4));
        assert!(!schnittstelle_passt("fd00::5".parse().unwrap(), v4));
        assert!(schnittstelle_passt("fd00::5".parse().unwrap(), v6));
        assert!(!schnittstelle_passt([192, 168, 1, 5].into(), v6));
    }
}
