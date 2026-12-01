//! Netzwerk: Wer darf zugreifen (Quelladresse, `Host`-Kopf), unter welchen
//! Adressen ist dieser Rechner im Heimnetz erreichbar, wie heißt er.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};

/// Liegt die Adresse im Heimnetz (privat, Link-lokal) oder auf diesem Rechner?
///
/// Erlaubt: 127.0.0.0/8, 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16,
/// 169.254.0.0/16, ::1, fc00::/7, fe80::/10 (auch als IPv4-in-IPv6).
pub fn quelle_im_heimnetz(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4_heimnetz(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return v4_heimnetz(v4);
            }
            let s = v6.segments()[0];
            v6.is_loopback() || (s & 0xfe00) == 0xfc00 || (s & 0xffc0) == 0xfe80
        }
    }
}

/// Ist die Adresse Loopback (auch als IPv4-in-IPv6)?
pub fn ist_loopback(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback(),
        IpAddr::V6(v6) => v6.is_loopback() || v6.to_ipv4_mapped().is_some_and(|v| v.is_loopback()),
    }
}

/// Ist der `Host`-Kopf eine Loopback-Adresse (`127.x`, `[::1]`, `localhost`)?
pub fn host_ist_loopback(host: Option<&str>) -> bool {
    let Some(host) = host.map(str::trim).filter(|h| !h.is_empty()) else {
        return false;
    };
    let name = if let Some(rest) = host.strip_prefix('[') {
        match rest.split_once(']') {
            Some((addr, _)) => addr,
            None => return false,
        }
    } else {
        host.rsplit_once(':').map_or(host, |(n, _)| n)
    };
    let name = name.to_ascii_lowercase();
    name == "localhost" || name.parse::<IpAddr>().is_ok_and(ist_loopback)
}

fn v4_heimnetz(v4: Ipv4Addr) -> bool {
    v4.is_loopback() || v4.is_private() || v4.is_link_local()
}

/// Ist der `Host`-Kopf erlaubt? Schutz vor DNS-Rebinding: Eine Webseite aus
/// dem Internet kann ihren eigenen Namen auf eine Heimnetz-Adresse zeigen
/// lassen; der Browser schickt dann aber diesen fremden Namen als `Host`.
/// Erlaubt sind IP-Adressen, `localhost` und Namen auf `.local` (mDNS).
pub fn host_erlaubt(host: Option<&str>) -> bool {
    let Some(host) = host.map(str::trim).filter(|h| !h.is_empty()) else {
        return false;
    };
    let name = if let Some(rest) = host.strip_prefix('[') {
        let Some((addr, after)) = rest.split_once(']') else {
            return false;
        };
        if !(after.is_empty() || port_ok(after.strip_prefix(':'))) {
            return false;
        }
        return addr.parse::<Ipv6Addr>().is_ok();
    } else {
        match host.rsplit_once(':') {
            Some((n, p)) => {
                if !port_ok(Some(p)) {
                    return false;
                }
                n
            }
            None => host,
        }
    };
    if name.parse::<Ipv4Addr>().is_ok() {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    let lower = lower.strip_suffix('.').unwrap_or(&lower);
    if lower == "localhost" {
        return true;
    }
    match lower.strip_suffix(".local") {
        Some(label) => {
            !label.is_empty()
                && label.split('.').all(|l| {
                    !l.is_empty()
                        && l.len() <= 63
                        && !l.starts_with('-')
                        && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                })
        }
        None => false,
    }
}

fn port_ok(p: Option<&str>) -> bool {
    p.is_some_and(|p| !p.is_empty() && p.parse::<u16>().is_ok())
}

/// Die Adressen, unter denen andere Geräte im Heimnetz diesen Rechner
/// erreichen – die Hauptadresse (Weg ins Netz) zuerst.
pub fn lan_adressen(bind: IpAddr) -> Vec<IpAddr> {
    if !bind.is_unspecified() {
        return vec![bind];
    }
    let v6 = bind.is_ipv6();
    let mut out: Vec<IpAddr> = Vec::new();
    if let Some(haupt) = hauptadresse(v6) {
        out.push(haupt);
    }
    match if_addrs::get_if_addrs() {
        Ok(ifs) => {
            for i in ifs {
                let ip = i.ip();
                if ip.is_ipv6() == v6 && anbietbar(ip) && !out.contains(&ip) {
                    out.push(ip);
                }
            }
        }
        Err(e) => eprintln!("funkloch-freigabe: Netzwerkschnittstellen nicht lesbar: {e}"),
    }
    out.retain(|ip| anbietbar(*ip));
    out
}

/// Kommt die Adresse für andere Geräte in Frage? Nur Heimnetz, kein Loopback,
/// keine IPv6-Link-lokalen Adressen (brauchen eine Zonenangabe, die Browser nicht können).
pub fn anbietbar(ip: IpAddr) -> bool {
    if ip.is_loopback() || ip.is_unspecified() || !quelle_im_heimnetz(ip) {
        return false;
    }
    match ip {
        IpAddr::V6(v6) => (v6.segments()[0] & 0xffc0) != 0xfe80,
        IpAddr::V4(_) => true,
    }
}

/// Die Adresse, über die dieser Rechner ins Netz geht. Trick: Ein UDP-Socket
/// wird mit einer Adresse „verbunden“; dabei wird nichts gesendet, aber das
/// Betriebssystem wählt die Schnittstelle aus.
fn hauptadresse(v6: bool) -> Option<IpAddr> {
    let (bind, ziel): (SocketAddr, SocketAddr) = if v6 {
        (
            (Ipv6Addr::UNSPECIFIED, 0).into(),
            (Ipv6Addr::new(0xfd00, 0, 0, 0, 0, 0, 0, 1), 9).into(),
        )
    } else {
        // Private Zieladresse: wählt auch ohne Internet die Heimnetz-Schnittstelle.
        (
            (Ipv4Addr::UNSPECIFIED, 0).into(),
            ([10, 255, 255, 1], 9).into(),
        )
    };
    let s = UdpSocket::bind(bind).ok()?;
    s.connect(ziel).ok()?;
    let ip = s.local_addr().ok()?.ip();
    anbietbar(ip).then_some(ip)
}

/// Adresse als URL-Teil (`[…]` bei IPv6).
pub fn url(ip: IpAddr, port: u16) -> String {
    match ip {
        IpAddr::V6(v6) => format!("http://[{v6}]:{port}/"),
        IpAddr::V4(v4) => format!("http://{v4}:{port}/"),
    }
}

/// Name dieses Rechners (für den Hinweis auf der Startseite), ohne `.local`.
pub fn rechnername() -> Option<String> {
    let name = roher_rechnername()?;
    let name = name.trim();
    let name = name.strip_suffix(".local").unwrap_or(name);
    (!name.is_empty() && !name.chars().any(char::is_control)).then(|| name.to_string())
}

#[cfg(unix)]
fn roher_rechnername() -> Option<String> {
    let mut buf = [0u8; 256];
    // SAFETY: Der Puffer ist gültig und so lang wie angegeben.
    let r = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) };
    if r != 0 {
        return None;
    }
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8(buf[..end].to_vec()).ok()
}

#[cfg(windows)]
fn roher_rechnername() -> Option<String> {
    std::env::var("COMPUTERNAME").ok()
}

#[cfg(not(any(unix, windows)))]
fn roher_rechnername() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn heimnetz_quellen() {
        for ok in [
            "127.0.0.1",
            "127.8.9.10",
            "10.0.0.1",
            "10.255.255.255",
            "172.16.0.1",
            "172.31.255.254",
            "192.168.0.1",
            "192.168.178.20",
            "169.254.10.10",
            "::1",
            "fc00::1",
            "fd12:3456::1",
            "fe80::1",
            "febf::1",
            "::ffff:192.168.1.2",
        ] {
            assert!(quelle_im_heimnetz(ip(ok)), "{ok}");
        }
        for bad in [
            "8.8.8.8",
            "172.15.255.255",
            "172.32.0.1",
            "192.169.0.1",
            "100.64.0.1",
            "1.1.1.1",
            "0.0.0.0",
            "255.255.255.255",
            "2001:db8::1",
            "2a00:1450::1",
            "fec0::1",
            "::",
            "::ffff:8.8.8.8",
        ] {
            assert!(!quelle_im_heimnetz(ip(bad)), "{bad}");
        }
    }

    #[test]
    fn host_kopf() {
        for ok in [
            "192.168.1.5:8080",
            "192.168.1.5",
            "127.0.0.1:1",
            "localhost:8080",
            "LOCALHOST",
            "localhost.:8080",
            "[::1]:8080",
            "[fe80::1]",
            "funkloch.local:8080",
            "Marcs-MacBook.local",
            "a.b.local",
            "8.8.8.8:80",
        ] {
            assert!(host_erlaubt(Some(ok)), "{ok}");
        }
        for bad in [
            "",
            "evil.example:8080",
            "funkloch.example",
            "localhost.evil.example",
            "local",
            ".local",
            "x..local",
            "-x.local",
            "funkloch.local.evil.example",
            "evil.example#.local",
            "192.168.1.5:",
            "192.168.1.5:99999",
            "[::1",
            "[::1]x",
            "[nicht]:80",
            "192.168.1.5.nip.io",
            "c0a80105.rbndr.us",
        ] {
            assert!(!host_erlaubt(Some(bad)), "{bad}");
        }
        assert!(!host_erlaubt(None));
    }

    #[test]
    fn adressen() {
        assert_eq!(lan_adressen(ip("192.168.1.9")), vec![ip("192.168.1.9")]);
        assert_eq!(lan_adressen(ip("127.0.0.1")), vec![ip("127.0.0.1")]);
        for a in lan_adressen(ip("0.0.0.0")) {
            assert!(
                a.is_ipv4() && !a.is_loopback() && quelle_im_heimnetz(a),
                "{a}"
            );
        }
        assert_eq!(url(ip("10.0.0.2"), 80), "http://10.0.0.2:80/");
        assert_eq!(url(ip("fd00::2"), 8080), "http://[fd00::2]:8080/");
        assert!(!anbietbar(ip("fe80::1")));
        assert!(anbietbar(ip("fd00::1")));
        assert!(!anbietbar(ip("8.8.8.8")));
    }
}
