//! Baut xapian-core statisch und die schmale C-Schnittstelle (`src/glue.cc`).
//!
//! Woher Xapian kommt (siehe docs/volltext.md):
//!
//! 1. `FUNKLOCH_XAPIAN_DIR` gesetzt → fertig gebaute statische Bibliothek
//!    (`include/` und `lib/` darunter). So baut die CI unter Windows
//!    (packaging/xapian/windows-bauen.sh, MSVC über MSYS2).
//! 2. Sonst unter macOS und Linux: aus den mitgelieferten, per SHA-256
//!    geprüften Quellen (`vendor/xapian-core-<version>.tar.xz`) mit dem
//!    `configure`/`make` von Xapian, Ergebnis in `OUT_DIR`.
//! 3. Geht beides nicht (z. B. Windows ohne vorgebautes Xapian), baut das
//!    Crate ohne Xapian (`cfg(funkloch_xapian_fehlt)`): Funkloch Wiki zeigt
//!    dann nur die Titelsuche. Mit `FUNKLOCH_XAPIAN_PFLICHT=1` (CI und
//!    Release) ist das ein Fehler – so fehlt die Volltextsuche nie heimlich.

use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

/// Gepinnte Xapian-Version (Quellen in `vendor/`).
const XAPIAN_VERSION: &str = "1.4.32";
/// SHA-256 von `xapian-core-1.4.32.tar.xz` (oligarchy.co.uk/xapian, gleich
/// dem `orig`-Archiv von Debian).
const XAPIAN_SHA256: &str = "c4fd64e81127311756adf5579268d14a79f285ce8ac4ead0930c96195897aece";

/// Gefundenes bzw. gebautes Xapian.
struct Xapian {
    include: Vec<PathBuf>,
    lib_dir: PathBuf,
    /// Dateiname der statischen Bibliothek (z. B. `libxapian.a`).
    lib_file: String,
}

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=src/glue.cc");
    println!("cargo::rerun-if-changed=vendor");
    println!("cargo::rerun-if-env-changed=FUNKLOCH_XAPIAN_DIR");
    println!("cargo::rerun-if-env-changed=FUNKLOCH_XAPIAN_PFLICHT");
    println!("cargo::rustc-check-cfg=cfg(funkloch_xapian_fehlt)");

    let pflicht = env::var("FUNKLOCH_XAPIAN_PFLICHT").is_ok_and(|v| v == "1");
    let result = match env::var_os("FUNKLOCH_XAPIAN_DIR") {
        Some(dir) if !dir.is_empty() => prebuilt(Path::new(&dir)),
        _ if env::var("CARGO_CFG_TARGET_FAMILY").is_ok_and(|f| f == "unix") => build_from_source(),
        _ => Err(
            "unter Windows wird Xapian vorab gebaut (packaging/xapian/windows-bauen.sh) und \
             mit FUNKLOCH_XAPIAN_DIR=<ordner> angegeben"
                .to_string(),
        ),
    };
    match result.and_then(|x| link(&x)) {
        Ok(()) => {}
        Err(e) if pflicht => panic!(
            "\n\nfunkloch-xapian: Xapian konnte nicht eingebunden werden: {e}\n\
             (FUNKLOCH_XAPIAN_PFLICHT=1 ist gesetzt; ohne diese Variable baut Funkloch Wiki \
             ohne Volltextsuche.)\n\n"
        ),
        Err(e) => {
            println!(
                "cargo::warning=Funkloch Wiki ohne Volltextsuche gebaut (nur Titelsuche): {e}"
            );
            println!("cargo::rustc-cfg=funkloch_xapian_fehlt");
        }
    }
}

/// Vorab gebautes Xapian in `dir` (`include/xapian.h`, `lib/<bibliothek>`).
fn prebuilt(dir: &Path) -> Result<Xapian, String> {
    let include = dir.join("include");
    if !include.join("xapian.h").is_file() {
        return Err(format!("{} enthält kein include/xapian.h", dir.display()));
    }
    let lib_dir = dir.join("lib");
    let lib_file = ["xapian.lib", "libxapian.lib", "libxapian.a"]
        .into_iter()
        .find(|f| lib_dir.join(f).is_file())
        .ok_or_else(|| {
            format!(
                "{} enthält keine statische Xapian-Bibliothek",
                lib_dir.display()
            )
        })?;
    Ok(Xapian {
        include: vec![include],
        lib_dir,
        lib_file: lib_file.to_string(),
    })
}

/// Baut Xapian mit seinem eigenen `configure` in `OUT_DIR` (macOS, Linux).
fn build_from_source() -> Result<Xapian, String> {
    let out = PathBuf::from(env::var("OUT_DIR").map_err(|e| e.to_string())?);
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").map_err(|e| e.to_string())?);
    let tarball = manifest.join(format!("vendor/xapian-core-{XAPIAN_VERSION}.tar.xz"));
    let src = out.join(format!("xapian-core-{XAPIAN_VERSION}"));
    let build = out.join("xapian-build");
    let lib_dir = build.join(".libs");
    let stamp = out.join("xapian-fertig");

    // Gleiche Compiler-Einstellungen wie für den Rest des Crates (Zielarchitektur,
    // macOS-Mindestversion, -fPIC …), aber immer optimiert und ohne Debug-Infos.
    let cxx = cc::Build::new().cpp(true).get_compiler();
    let c = cc::Build::new().get_compiler();
    let flags = |t: &cc::Tool| -> String {
        let mut v: Vec<String> = t
            .args()
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .filter(|a| !a.starts_with("-g") && !a.starts_with("-O"))
            .collect();
        v.push("-O2".into());
        v.join(" ")
    };
    let (cxxflags, cflags) = (flags(&cxx), flags(&c));
    let fingerprint = format!(
        "{XAPIAN_VERSION}\n{}\n{cxxflags}\n{}\n{cflags}\n",
        cxx.path().display(),
        c.path().display()
    );
    if fs::read_to_string(&stamp).is_ok_and(|s| s == fingerprint)
        && lib_dir.join("libxapian.a").is_file()
    {
        return Ok(Xapian {
            include: vec![src.join("include"), build.join("include")],
            lib_dir,
            lib_file: "libxapian.a".into(),
        });
    }

    verify_tarball(&tarball)?;
    let _ = fs::remove_dir_all(&src);
    let _ = fs::remove_dir_all(&build);
    fs::create_dir_all(&build).map_err(|e| e.to_string())?;
    // tar kann .xz auf macOS (bsdtar) und Linux (GNU tar + xz) entpacken.
    run(Command::new("tar")
        .arg("-xJf")
        .arg(&tarball)
        .arg("-C")
        .arg(&out))?;

    let mut configure = Command::new(src.join("configure"));
    configure
        .current_dir(&build)
        .args([
            "--disable-shared",
            "--enable-static",
            "--disable-backend-chert",
            "--disable-backend-remote",
            "--disable-backend-inmemory",
            "--disable-documentation",
            "--disable-dependency-tracking",
            "--disable-sse",
        ])
        .env("CXX", cxx.path())
        .env("CC", c.path())
        .env("CXXFLAGS", &cxxflags)
        .env("CFLAGS", &cflags);
    // zlib aus libz-sys (statisch, gleiche Quelle wie im fertigen Programm).
    if let Ok(inc) = env::var("DEP_Z_INCLUDE") {
        configure.env("CPPFLAGS", format!("-I{inc}"));
    }
    if let Ok(root) = env::var("DEP_Z_ROOT") {
        configure.env("LDFLAGS", format!("-L{root}/lib"));
    }
    let target = env::var("TARGET").map_err(|e| e.to_string())?;
    let host = env::var("HOST").map_err(|e| e.to_string())?;
    if target != host {
        configure.arg(format!("--host={}", autoconf_triple(&target)));
        configure.arg(format!("--build={}", autoconf_triple(&host)));
    }
    if env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "linux") {
        // Nicht gegen libuuid linken (wäre eine zusätzliche Laufzeitabhängigkeit);
        // Xapian liest UUIDs dann aus /proc/sys/kernel/random/uuid. Zum Lesen
        // braucht es ohnehin keine.
        configure
            .env("ac_cv_header_uuid_uuid_h", "no")
            .env("ac_cv_header_uuid_h", "no");
    }
    run(&mut configure)?;

    let jobs = env::var("NUM_JOBS").unwrap_or_else(|_| "4".into());
    run(Command::new("make")
        .current_dir(&build)
        .arg(format!("-j{jobs}"))
        .arg("libxapian.la"))?;

    // Welche weiteren Bibliotheken verlangt Xapian? Erwartet: nur zlib.
    let makefile = fs::read_to_string(build.join("Makefile")).map_err(|e| e.to_string())?;
    let libs = makefile
        .lines()
        .find_map(|l| l.strip_prefix("XAPIAN_LIBS ="))
        .unwrap_or("")
        .trim()
        .to_string();
    for l in libs.split_whitespace() {
        if l != "-lz" {
            return Err(format!(
                "Xapian verlangt die unerwartete Bibliothek {l} (XAPIAN_LIBS = {libs})"
            ));
        }
    }
    fs::write(&stamp, fingerprint).map_err(|e| e.to_string())?;
    Ok(Xapian {
        include: vec![src.join("include"), build.join("include")],
        lib_dir,
        lib_file: "libxapian.a".into(),
    })
}

/// Prüft die SHA-256 der mitgelieferten Quellen.
fn verify_tarball(path: &Path) -> Result<(), String> {
    let mut f = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != XAPIAN_SHA256 {
        return Err(format!(
            "Prüfsumme von {} stimmt nicht: {got} statt {XAPIAN_SHA256}",
            path.display()
        ));
    }
    Ok(())
}

/// Rust-Zieltripel → autoconf-Schreibweise.
fn autoconf_triple(t: &str) -> String {
    t.replace("-unknown-linux-gnu", "-pc-linux-gnu")
}

fn run(cmd: &mut Command) -> Result<(), String> {
    let status = cmd
        .status()
        .map_err(|e| format!("{:?} lässt sich nicht starten: {e}", cmd.get_program()))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "{:?} ist fehlgeschlagen ({status})",
            cmd.get_program()
        ))
    }
}

/// Baut die C-Schnittstelle und linkt alles statisch.
fn link(x: &Xapian) -> Result<(), String> {
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let features = env::var("CARGO_CFG_TARGET_FEATURE").unwrap_or_default();
    if target_env == "msvc" && !features.split(',').any(|f| f == "crt-static") {
        // Xapian ist mit -MT gebaut (statische C++-Laufzeit, kein MSVCP140.dll
        // beim Nutzer). Gemischt mit /MD bricht das Linken ab.
        return Err("unter Windows nur mit statischer C-Laufzeit: \
             RUSTFLAGS=\"-C target-feature=+crt-static\""
            .into());
    }

    // Erst alles prüfen, dann bauen und Linkanweisungen ausgeben (sonst
    // stünden bei einem späten Fehler halbe Anweisungen im Build).
    let stdcxx_dir = if target_os == "linux" {
        // libstdc++ statisch: Nutzer brauchen keine passende libstdc++.so.
        let gxx = cc::Build::new().cpp(true).get_compiler();
        let out = Command::new(gxx.path())
            .arg("-print-file-name=libstdc++.a")
            .output()
            .map_err(|e| format!("libstdc++.a nicht gefunden: {e}"))?;
        let p = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
        let dir = p
            .parent()
            .filter(|_| p.is_absolute() && p.is_file())
            .ok_or_else(|| {
                "libstdc++.a nicht gefunden (Paket libstdc++-<version>-dev installieren)"
                    .to_string()
            })?;
        Some(dir.to_path_buf())
    } else {
        None
    };

    let mut glue = cc::Build::new();
    glue.cpp(true)
        .file("src/glue.cc")
        .cpp_link_stdlib(None)
        .warnings(false);
    for i in &x.include {
        glue.include(i);
    }
    if target_env == "msvc" {
        glue.flag("/EHsc").flag("/std:c++14");
    } else {
        glue.flag("-std=c++11");
    }
    glue.try_compile("funkloch_xapian_glue")
        .map_err(|e| format!("src/glue.cc: {e}"))?;

    println!("cargo::rustc-link-search=native={}", x.lib_dir.display());
    // libxapian.a → xapian (Unix), libxapian.lib → libxapian, xapian.lib → xapian (MSVC).
    let name = if target_env == "msvc" {
        x.lib_file.trim_end_matches(".lib")
    } else {
        x.lib_file.trim_start_matches("lib").trim_end_matches(".a")
    };
    println!("cargo::rustc-link-lib=static={name}");
    if target_env == "msvc" {
        // Xapian erzeugt UUIDs über die Windows-RPC-Laufzeit (UuidCreate) und
        // nutzt Winsock; beides sind Systembibliotheken.
        println!("cargo::rustc-link-lib=rpcrt4");
        println!("cargo::rustc-link-lib=ws2_32");
    }
    if let Some(dir) = stdcxx_dir {
        println!("cargo::rustc-link-search=native={}", dir.display());
        println!("cargo::rustc-link-lib=static:-bundle=stdc++");
    } else if target_os == "macos" {
        // libc++ gehört zu macOS (seit 10.7) und wird dynamisch gelinkt.
        println!("cargo::rustc-link-lib=c++");
    }
    // MSVC: Die statische Laufzeit (-MT) kommt über die Standardbibliotheken.
    Ok(())
}
