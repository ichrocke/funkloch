//! Prüft `catalog/catalog.example.json` gegen `catalog/schema.json` und gegen
//! die Rust-Typen, außerdem die Auflösung relativer Adressen.

use std::path::Path;

use funkloch_core::catalog::{Catalog, CatalogLocation, Resolved};
use funkloch_core::Error;
use serde_json::Value;

fn repo_file(rel: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn schema_validator() -> jsonschema::Validator {
    let schema: Value = serde_json::from_str(&repo_file("catalog/schema.json")).unwrap();
    jsonschema::validator_for(&schema).expect("schema.json ist ein gültiges JSON-Schema")
}

fn example() -> Value {
    serde_json::from_str(&repo_file("catalog/catalog.example.json")).unwrap()
}

fn schema_errors(instance: &Value) -> Vec<String> {
    schema_validator()
        .iter_errors(instance)
        .map(|e| format!("{e} at {}", e.instance_path()))
        .collect()
}

#[test]
fn example_matches_schema() {
    let errors = schema_errors(&example());
    assert!(errors.is_empty(), "Schema-Fehler: {errors:#?}");
}

#[test]
fn example_parses_into_rust_types() {
    let raw = repo_file("catalog/catalog.example.json");
    let cat = Catalog::from_json(raw.as_bytes()).expect("Beispielkatalog ist gültig");
    assert_eq!(cat.schema, 1);
    assert!(cat.module("funkloch-wiki").is_some());
    let wiki = cat.pack("wikipedia-de-mini").unwrap();
    assert_eq!(wiki.license, "CC BY-SA 4.0");
    assert!(wiki.attribution.is_some());
    let launcher = cat.launcher.expect("Beispiel enthält den Launcher");
    assert_eq!(launcher.builds.len(), 4);
}

#[test]
fn launcher_field_is_optional_in_schema() {
    let mut without = example();
    without.as_object_mut().unwrap().remove("launcher");
    assert!(schema_errors(&without).is_empty());
    let raw = serde_json::to_string(&without).unwrap();
    assert!(Catalog::from_json(raw.as_bytes())
        .unwrap()
        .launcher
        .is_none());

    let mut bad = example();
    bad["launcher"]["builds"]["linux-x86_64"]["url"] = "funkloch.exe".into();
    assert!(!schema_errors(&bad).is_empty());
    let mut no_version = example();
    no_version["launcher"]
        .as_object_mut()
        .unwrap()
        .remove("version");
    assert!(!schema_errors(&no_version).is_empty());
}

#[test]
fn schema_rejects_bad_catalogs() {
    let mut no_license = example();
    no_license["packs"][0]
        .as_object_mut()
        .unwrap()
        .remove("license");
    assert!(!schema_errors(&no_license).is_empty());

    let mut bad_hash = example();
    bad_hash["packs"][0]["files"][0]["sha256"] = "…".into();
    assert!(!schema_errors(&bad_hash).is_empty());

    let mut bad_id = example();
    bad_id["modules"][0]["id"] = "../../etc".into();
    assert!(!schema_errors(&bad_id).is_empty());

    let mut bad_platform = example();
    let builds = bad_platform["modules"][0]["builds"]
        .as_object_mut()
        .unwrap();
    let b = builds.remove("linux-x86_64").unwrap();
    builds.insert("amiga-68k".into(), b);
    assert!(!schema_errors(&bad_platform).is_empty());

    let mut wrong_schema = example();
    wrong_schema["schema"] = 2.into();
    assert!(!schema_errors(&wrong_schema).is_empty());
}

#[test]
fn rust_validation_rejects_bad_catalogs() {
    let check = |v: &Value| Catalog::from_json(serde_json::to_string(v).unwrap().as_bytes());

    let mut bad_hash = example();
    bad_hash["packs"][0]["files"][0]["sha256"] = "…".into();
    assert!(matches!(
        check(&bad_hash),
        Err(Error::CatalogInvalid { .. })
    ));

    let mut bad_id = example();
    bad_id["packs"][0]["id"] = "../x".into();
    assert!(matches!(check(&bad_id), Err(Error::CatalogInvalid { .. })));

    let mut dup = example();
    let first = dup["packs"][0].clone();
    dup["packs"].as_array_mut().unwrap().push(first);
    assert!(matches!(check(&dup), Err(Error::CatalogInvalid { .. })));

    let mut newer = example();
    newer["schema"] = 2.into();
    assert!(matches!(
        check(&newer),
        Err(Error::CatalogSchemaUnsupported { found: 2, .. })
    ));

    assert!(matches!(
        Catalog::from_json(b"not json"),
        Err(Error::CatalogInvalid { .. })
    ));
}

/// Ältere Launcher kennen `group`, `order`, `group_note` und `contains` nicht:
/// Der Parser muss unbekannte Felder übergehen, sonst wäre jedes neue Feld
/// ein Kompatibilitätsbruch.
#[test]
fn unknown_pack_fields_are_ignored() {
    let mut future = example();
    future["packs"][0]["kommt-spaeter"] = serde_json::json!({ "x": 1 });
    future["kommt-spaeter"] = 1.into();
    let raw = serde_json::to_string(&future).unwrap();
    assert!(Catalog::from_json(raw.as_bytes()).is_ok());
}

/// Vulkan-Varianten (`<kennung>-vulkan`) nur bei Modulen und nur für Linux
/// und Windows x86_64. Der Parser (unverändert seit 0.1.0) nimmt beliebige
/// Kennungen an; die einfache Auswahl der alten Launcher (`select_build`)
/// übergeht die Variante und nimmt die normale.
#[test]
fn vulkan_variants_in_module_builds() {
    let mut cat = example();
    let plain = cat["modules"][0]["builds"]["linux-x86_64"].clone();
    for key in [
        "linux-x86_64-vulkan",
        "linux-aarch64-vulkan",
        "windows-x86_64-vulkan",
    ] {
        let mut b = plain.clone();
        b["url"] = format!("funkloch-wiki-{key}.tar.gz").into();
        cat["modules"][0]["builds"][key] = b;
    }
    let errors = schema_errors(&cat);
    assert!(errors.is_empty(), "Schema-Fehler: {errors:#?}");
    let raw = serde_json::to_string(&cat).unwrap();
    let parsed = Catalog::from_json(raw.as_bytes()).expect("Katalog mit Varianten ist gültig");
    let builds = &parsed.module("funkloch-wiki").unwrap().builds;
    if let Some((key, _)) = funkloch_core::platform::select_build(builds) {
        assert!(!key.ends_with("-vulkan"));
    }

    let mut mac = example();
    mac["modules"][0]["builds"]["macos-universal-vulkan"] = plain.clone();
    assert!(!schema_errors(&mac).is_empty());
    let mut launcher = example();
    launcher["launcher"]["builds"]["linux-x86_64-vulkan"] = plain;
    assert!(!schema_errors(&launcher).is_empty());
}

#[test]
fn group_fields_are_optional_and_checked() {
    let raw = repo_file("catalog/catalog.example.json");
    let cat = Catalog::from_json(raw.as_bytes()).unwrap();
    let wiki = cat.pack("wikipedia-de-mini").unwrap();
    assert_eq!(wiki.group.get("de").map(String::as_str), Some("Wikipedia"));
    assert_eq!(wiki.order, Some(10));
    // Unbekannte ID in `contains` ist kein Fehler.
    assert_eq!(wiki.contains, ["wikipedia-de-probe"]);
    assert!(cat.pack("karte-deutschland").unwrap().contains.is_empty());

    let mut own = example();
    own["packs"][0]["contains"] = serde_json::json!(["wikipedia-de-mini"]);
    assert!(Catalog::from_json(serde_json::to_string(&own).unwrap().as_bytes()).is_err());
    let mut cycle = example();
    cycle["packs"][0]["contains"] = serde_json::json!(["karte-deutschland"]);
    cycle["packs"][1]["contains"] = serde_json::json!(["wikipedia-de-mini"]);
    assert!(Catalog::from_json(serde_json::to_string(&cycle).unwrap().as_bytes()).is_err());
    let mut bad_group = example();
    bad_group["packs"][0]["group"] = "Wikipedia".into();
    assert!(!schema_errors(&bad_group).is_empty());
}

#[test]
fn relative_urls_resolve_against_local_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let stick = tmp.path().join("USB Stick").join("funkloch");
    let loc = CatalogLocation::local_dir(&stick).unwrap();
    assert!(loc.is_local());

    match loc.resolve("packs/wikipedia_de.zim").unwrap() {
        Resolved::Local(p) => {
            assert_eq!(p, stick.join("packs").join("wikipedia_de.zim"));
        }
        other => panic!("{other:?}"),
    }
    // Leerzeichen werden korrekt kodiert/dekodiert.
    match loc.resolve("packs/mit%20leerzeichen.zim").unwrap() {
        Resolved::Local(p) => assert!(p.ends_with("mit leerzeichen.zim")),
        other => panic!("{other:?}"),
    }
    // Absolute Adressen bleiben absolut.
    match loc.resolve("https://example.org/a.zim").unwrap() {
        Resolved::Remote(u) => assert_eq!(u.as_str(), "https://example.org/a.zim"),
        other => panic!("{other:?}"),
    }
    // Nicht unterstützte Schemata werden abgelehnt.
    assert!(matches!(
        loc.resolve("ftp://example.org/a.zim"),
        Err(Error::UrlUnsupported { .. })
    ));
}

#[test]
fn relative_urls_resolve_against_remote_catalog() {
    let loc = CatalogLocation::url("https://example.org/funkloch/catalog.json").unwrap();
    assert!(!loc.is_local());
    match loc.resolve("packs/a.zim").unwrap() {
        Resolved::Remote(u) => assert_eq!(u.as_str(), "https://example.org/funkloch/packs/a.zim"),
        other => panic!("{other:?}"),
    }
    match loc.resolve("../other/b.zim").unwrap() {
        Resolved::Remote(u) => assert_eq!(u.as_str(), "https://example.org/other/b.zim"),
        other => panic!("{other:?}"),
    }
    // Ein Katalog aus dem Netz darf nicht auf lokale Dateien zeigen.
    assert!(loc.resolve("file:///etc/passwd").is_err());
    assert!(CatalogLocation::url("ftp://example.org/catalog.json").is_err());
}

fn localized_de(t: &funkloch_core::catalog::LocalizedText) -> &str {
    t.get("de").map(String::as_str).unwrap_or_default()
}

/// Die gepflegte Vorlage `catalog/catalog.base.json` (Pakete für das Release).
#[test]
fn base_template_is_valid() {
    let raw = repo_file("catalog/catalog.base.json");
    let value: Value = serde_json::from_str(&raw).unwrap();
    let errors = schema_errors(&value);
    assert!(errors.is_empty(), "Schema-Fehler: {errors:#?}");
    let cat = Catalog::from_json(raw.as_bytes()).expect("Vorlage ist gültig");
    assert!(!cat.packs.is_empty());
    let within = funkloch_core::catalog::containment(&cat.packs);
    assert!(within["wikipedia-de-alle"].contains("wikipedia-de-probe"));
    assert!(within["karte-nordrhein-westfalen"].contains("karte-bielefeld"));
    // Gröbere Karten „enthalten“ die genaueren nicht.
    assert!(!within.contains_key("karte-deutschland") && !within.contains_key("karte-dach"));
    for p in &cat.packs {
        for c in &p.contains {
            assert!(cat.pack(c).is_some(), "{}: unbekanntes {c}", p.id);
        }
        // Jedes Paket gehört zu einem bekannten Modul und trägt dessen Inhaltslizenz.
        match p.module.as_str() {
            // Einzige Ausnahme „nicht kommerziell“: iFixit (Entscheidung 2026-12-01,
            // Funkloch ist nicht kommerziell); der Eintrag muss das in der Beschreibung sagen.
            "funkloch-wiki" if p.id == "ifixit-de" => {
                assert_eq!(p.license, "CC BY-NC-SA 3.0");
                assert!(localized_de(&p.description).contains("nicht kommerzielle"));
            }
            "funkloch-wiki" => assert!(
                p.license == "CC BY-SA 4.0" || p.license == "CC BY 4.0",
                "{}",
                p.id
            ),
            "funkloch-karte" => assert_eq!(p.license, "ODbL 1.0", "{}", p.id),
            other => assert!(!p.license.trim().is_empty(), "{} ({other})", p.id),
        }
        assert!(p.attribution.is_some() && p.source.is_some());
        // Jeder Wiki- und Karten-Eintrag hat eine Gruppe (Sprachmodelle: nur drei, ohne).
        if p.module != "funkloch-ki" {
            assert!(!p.group.is_empty(), "{} ohne Gruppe", p.id);
        }
        for f in &p.files {
            // Inhalte liegen außerhalb unserer Releases (absolute https-Adressen).
            // Ausnahme: die Stimmen von Funkloch Sprache sind Dateien des Releases;
            // sie stehen hier nur als Dateiname, der Release-Workflow setzt die
            // Adresse des Releases davor (funkloch-pack packs --base-url).
            if p.module == "funkloch-sprache" && p.id.starts_with("stimme-") {
                assert!(
                    !f.url.contains('/') && !f.url.contains(':'),
                    "{}: nur Dateiname",
                    f.url
                );
            } else {
                assert!(f.url.starts_with("https://"), "{}", f.url);
            }
            assert!(f.size > 0);
        }
    }
}
