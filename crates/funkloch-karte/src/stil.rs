//! Kartenstil (MapLibre Style JSON) für das Schichtschema der
//! Protomaps-Basemaps (Version 4), erzeugt zur Laufzeit aus `design/theme.toml`
//! und den wenigen Zusatzfarben in `kartenfarben.toml`.
//!
//! Wird das Design getauscht, färbt sich die Karte mit um. Der Stil ist
//! bewusst schlicht: Land, Wasser, Wald, Straßen, Bahn, Grenzen, Namen – keine
//! Symbole (POI-Icons).

use funkloch_core::theme::{Palette, Rgb, Theme};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::assets::{FONT_MEDIUM, FONT_REGULAR};
use crate::packs::Pack;

/// Die eingebettete Datei mit den Zusatzfarben.
pub const KARTENFARBEN_TOML: &str = include_str!("../kartenfarben.toml");

/// Zusatzfarben für einen Modus.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapColors {
    /// Fläche ohne Kartendaten.
    pub leer: Rgb,
    /// Wasserflächen und -linien.
    pub wasser: Rgb,
    /// Namen von Gewässern.
    pub wasser_text: Rgb,
    /// Wald.
    pub wald: Rgb,
    /// Parks, Wiesen.
    pub gruen: Rgb,
    /// Gebäude.
    pub gebaeude: Rgb,
    /// Straßenfüllung.
    pub strasse: Rgb,
    /// Straßenrand.
    pub strasse_rand: Rgb,
    /// Autobahn.
    pub autobahn: Rgb,
    /// Rand der Autobahn.
    pub autobahn_rand: Rgb,
    /// Bahnlinien.
    pub bahn: Rgb,
}

/// Zusatzfarben für hell und dunkel.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapColorSet {
    /// Heller Modus.
    pub hell: MapColors,
    /// Dunkler Modus.
    pub dunkel: MapColors,
}

impl MapColorSet {
    /// Liest die Zusatzfarben.
    pub fn parse(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|e| e.to_string())
    }

    /// Die eingebauten Zusatzfarben (in den Tests geprüft).
    pub fn builtin() -> Self {
        Self::parse(KARTENFARBEN_TOML).expect("kartenfarben.toml ist gültig (siehe Tests)")
    }
}

/// Hell oder dunkel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Heller Stil.
    Light,
    /// Dunkler Stil.
    Dark,
}

impl Mode {
    /// Aus dem Adressteil (`hell`/`dunkel`).
    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "hell" => Some(Self::Light),
            "dunkel" => Some(Self::Dark),
            _ => None,
        }
    }
}

fn c(rgb: Rgb) -> Value {
    Value::String(rgb.to_string())
}

/// Name: deutsch, sonst der Name vor Ort.
fn name() -> Value {
    json!(["coalesce", ["get", "name:de"], ["get", "name"]])
}

fn kind_in(kinds: &[&str]) -> Value {
    json!(["in", ["get", "kind"], ["literal", kinds]])
}

fn is_tunnel() -> Value {
    json!(["boolean", ["get", "is_tunnel"], false])
}

/// Linienbreite über die Zoomstufe (exponentiell wie bei Straßenkarten üblich).
fn width(stops: &[(f64, f64)]) -> Value {
    let mut v = vec![
        json!("interpolate"),
        json!(["exponential", 1.6]),
        json!(["zoom"]),
    ];
    for (z, w) in stops {
        v.push(json!(z));
        v.push(json!(w));
    }
    Value::Array(v)
}

/// Erzeugt den Stil für ein oder mehrere Pakete (leer: nur Hintergrund).
///
/// Mehrere Pakete werden übereinander gezeichnet: Pakete mit geringer
/// Zoomstufe (Übersicht, z. B. Welt bis Zoom 6) zuerst, Detailpakete darüber.
/// Jedes Paket bekommt eigene Schichten (`<paket>:<schicht>`); die Landfläche
/// eines Detailpakets verdeckt in seinem Gebiet die Übersicht darunter.
pub fn build(theme: &Theme, colors: &MapColorSet, mode: Mode, packs: &[&Pack]) -> Value {
    let (p, k): (&Palette, &MapColors) = match mode {
        Mode::Light => (&theme.light, &colors.hell),
        Mode::Dark => (&theme.dark, &colors.dunkel),
    };
    let mut sources = serde_json::Map::new();
    let mut layers = vec![json!({
        "id": "hintergrund", "type": "background",
        "paint": { "background-color": c(k.leer) }
    })];

    let mut ordered: Vec<&Pack> = packs.to_vec();
    ordered.sort_by(|a, b| {
        let area = |p: &Pack| {
            let [w, s, e, n] = p.header.bounds;
            (e - w) * (n - s)
        };
        a.header
            .max_zoom
            .cmp(&b.header.max_zoom)
            .then(area(b).total_cmp(&area(a)))
    });
    let mut frames = Vec::new();
    // Höchste Zoomstufe der bereits gezeichneten (gröberen) Pakete: Ein
    // Detailpaket erscheint erst darüber. Sonst würden seine groben Kacheln
    // (bei Ausschnitten weit über das Gebiet hinaus) die Übersicht verdecken.
    let mut below_max: Option<u8> = None;
    for pack in ordered {
        let h = &pack.header;
        let cut = below_max
            .map(|z| z.saturating_add(1))
            .filter(|z| *z <= h.max_zoom && *z > h.min_zoom);
        below_max = Some(below_max.map_or(h.max_zoom, |z| z.max(h.max_zoom)));
        let src = format!("karte-{}", pack.id);
        let url = format!("pmtiles://karten/{}.pmtiles", pack.id);
        let group = if h.tile_type.is_raster() {
            sources.insert(
                src.clone(),
                json!({ "type": "raster", "url": url, "tileSize": 256 }),
            );
            vec![json!({ "id": "bild", "type": "raster", "source": "karte" })]
        } else {
            sources.insert(src.clone(), json!({ "type": "vector", "url": url }));
            vector_layers(p, k)
        };
        for mut l in group {
            let id = format!("{}:{}", pack.id, l["id"].as_str().unwrap_or(""));
            l["id"] = Value::String(id);
            l["source"] = Value::String(src.clone());
            if let Some(cut) = cut {
                let own = l["minzoom"].as_u64().unwrap_or(0);
                l["minzoom"] = json!(own.max(u64::from(cut)));
            }
            layers.push(l);
        }
        if !h.is_world() {
            let [w, s, e, n] = h.bounds;
            frames.push(json!({ "type": "Feature", "properties": {},
                "geometry": { "type": "LineString",
                    "coordinates": [[w, s], [e, s], [e, n], [w, n], [w, s]] } }));
        }
    }
    if !frames.is_empty() {
        sources.insert(
            "rand".into(),
            json!({ "type": "geojson", "data": { "type": "FeatureCollection", "features": frames } }),
        );
        // Rahmen der Pakete: feine gestrichelte Linie unter den Namen.
        let first_label = layers
            .iter()
            .rposition(|l| l["type"] != "symbol")
            .map_or(layers.len(), |i| i + 1);
        layers.insert(
            first_label,
            json!({
                "id": "paket-rand", "type": "line", "source": "rand",
                "paint": { "line-color": c(p.muted), "line-width": 1, "line-dasharray": [4, 3] }
            }),
        );
    }

    json!({
        "version": 8,
        "name": format!("Funkloch {} ({})", theme.name, if mode == Mode::Light { "hell" } else { "dunkel" }),
        "glyphs": "schriften/{fontstack}/{range}.pbf",
        "sources": sources,
        "layers": layers,
    })
}

fn vector_layers(p: &Palette, k: &MapColors) -> Vec<Value> {
    let src = "karte";
    let label_halo = c(p.bg);
    let tunnel_opacity = json!(["case", is_tunnel(), 0.4, 1]);
    let road = |kind: &str| json!(["==", ["get", "kind"], kind]);

    // Breiten der Straßenklassen (Füllung) – der Rand ist etwas breiter.
    let minor = [(12.0, 0.4), (14.0, 1.6), (16.0, 4.0), (18.0, 10.0)];
    let minor_casing = [(12.0, 0.6), (14.0, 2.6), (16.0, 6.0), (18.0, 13.0)];
    let major = [
        (7.0, 0.4),
        (10.0, 1.0),
        (13.0, 2.6),
        (16.0, 7.0),
        (18.0, 16.0),
    ];
    let major_casing = [
        (7.0, 0.6),
        (10.0, 1.6),
        (13.0, 3.8),
        (16.0, 9.0),
        (18.0, 19.0),
    ];
    let highway = [
        (5.0, 0.6),
        (10.0, 1.6),
        (13.0, 3.4),
        (16.0, 8.0),
        (18.0, 18.0),
    ];
    let highway_casing = [
        (5.0, 0.8),
        (10.0, 2.4),
        (13.0, 4.8),
        (16.0, 10.5),
        (18.0, 22.0),
    ];

    let mut v = vec![
        json!({ "id": "land", "type": "fill", "source": src, "source-layer": "earth",
            "filter": ["==", ["geometry-type"], "Polygon"],
            "paint": { "fill-color": c(p.bg) } }),
        json!({ "id": "bewuchs-weit", "type": "fill", "source": src, "source-layer": "landcover",
            "maxzoom": 8,
            "filter": kind_in(&["forest", "grassland", "scrub", "glacier"]),
            "paint": {
                "fill-color": ["match", ["get", "kind"], "forest", c(k.wald), "glacier", c(p.surface), c(k.gruen)],
                "fill-opacity": ["interpolate", ["linear"], ["zoom"], 5, 1, 7, 0]
            } }),
        json!({ "id": "wald", "type": "fill", "source": src, "source-layer": "landuse",
            "filter": kind_in(&["wood", "forest"]),
            "paint": { "fill-color": c(k.wald),
                "fill-opacity": ["interpolate", ["linear"], ["zoom"], 6, 0, 9, 1] } }),
        json!({ "id": "gruen", "type": "fill", "source": src, "source-layer": "landuse",
            "filter": kind_in(&["park", "cemetery", "grass", "grassland", "scrub", "golf_course",
                "village_green", "allotments", "playground", "garden", "recreation_ground",
                "meadow", "nature_reserve"]),
            "paint": { "fill-color": c(k.gruen),
                "fill-opacity": ["interpolate", ["linear"], ["zoom"], 9, 0, 11, 1] } }),
        json!({ "id": "wasser", "type": "fill", "source": src, "source-layer": "water",
            "filter": ["==", ["geometry-type"], "Polygon"],
            "paint": { "fill-color": c(k.wasser) } }),
        json!({ "id": "wasser-linien", "type": "line", "source": src, "source-layer": "water",
            "filter": ["all", ["==", ["geometry-type"], "LineString"],
                kind_in(&["river", "canal", "stream", "ditch", "drain"])],
            "layout": { "line-cap": "round", "line-join": "round" },
            "paint": { "line-color": c(k.wasser),
                "line-width": ["interpolate", ["exponential", 1.6], ["zoom"],
                    9, ["match", ["get", "kind"], ["river", "canal"], 0.8, 0],
                    13, ["match", ["get", "kind"], ["river", "canal"], 2, 0.6],
                    18, ["match", ["get", "kind"], ["river", "canal"], 12, 4]] } }),
        json!({ "id": "gebaeude", "type": "fill", "source": src, "source-layer": "buildings",
            "minzoom": 13,
            "paint": { "fill-color": c(k.gebaeude), "fill-outline-color": c(p.line),
                "fill-opacity": ["interpolate", ["linear"], ["zoom"], 13, 0, 14, 1] } }),
        // Straßenränder
        json!({ "id": "strasse-klein-rand", "type": "line", "source": src, "source-layer": "roads",
            "minzoom": 12, "filter": road("minor_road"),
            "layout": { "line-cap": "round", "line-join": "round" },
            "paint": { "line-color": c(k.strasse_rand), "line-width": width(&minor_casing),
                "line-opacity": tunnel_opacity } }),
        json!({ "id": "strasse-haupt-rand", "type": "line", "source": src, "source-layer": "roads",
            "minzoom": 7, "filter": road("major_road"),
            "layout": { "line-cap": "round", "line-join": "round" },
            "paint": { "line-color": c(k.strasse_rand), "line-width": width(&major_casing),
                "line-opacity": tunnel_opacity } }),
        json!({ "id": "autobahn-rand", "type": "line", "source": src, "source-layer": "roads",
            "minzoom": 5, "filter": road("highway"),
            "layout": { "line-cap": "round", "line-join": "round" },
            "paint": { "line-color": c(k.autobahn_rand), "line-width": width(&highway_casing),
                "line-opacity": tunnel_opacity } }),
        // Wege
        json!({ "id": "wege", "type": "line", "source": src, "source-layer": "roads",
            "minzoom": 14, "filter": kind_in(&["path", "other"]),
            "paint": { "line-color": c(p.muted), "line-opacity": 0.6,
                "line-dasharray": [2, 1.5],
                "line-width": ["interpolate", ["linear"], ["zoom"], 14, 0.6, 18, 1.6] } }),
        // Straßenfüllung
        json!({ "id": "strasse-klein", "type": "line", "source": src, "source-layer": "roads",
            "minzoom": 12, "filter": road("minor_road"),
            "layout": { "line-cap": "round", "line-join": "round" },
            "paint": { "line-color": c(k.strasse), "line-width": width(&minor),
                "line-opacity": tunnel_opacity } }),
        json!({ "id": "strasse-haupt", "type": "line", "source": src, "source-layer": "roads",
            "minzoom": 7, "filter": road("major_road"),
            "layout": { "line-cap": "round", "line-join": "round" },
            "paint": { "line-color": c(k.strasse), "line-width": width(&major),
                "line-opacity": tunnel_opacity } }),
        json!({ "id": "autobahn", "type": "line", "source": src, "source-layer": "roads",
            "minzoom": 5, "filter": road("highway"),
            "layout": { "line-cap": "round", "line-join": "round" },
            "paint": { "line-color": c(k.autobahn), "line-width": width(&highway),
                "line-opacity": tunnel_opacity } }),
        // Bahn: dunkle Linie mit hellen Abschnitten wie auf Wanderkarten –
        // nur für Hauptgleise; Nebengleise (Abstellgleise, Weichen) bleiben dünn.
        json!({ "id": "bahn", "type": "line", "source": src, "source-layer": "roads",
            "minzoom": 9, "filter": road("rail"),
            "paint": { "line-color": c(k.bahn), "line-opacity": tunnel_opacity,
                "line-width": ["interpolate", ["linear"], ["zoom"],
                    9, 0.5,
                    14, ["case", ["has", "service"], 0.5, 1.3],
                    18, ["case", ["has", "service"], 1, 3]] } }),
        json!({ "id": "bahn-streifen", "type": "line", "source": src, "source-layer": "roads",
            "minzoom": 15,
            "filter": ["all", road("rail"), ["!", is_tunnel()], ["!", ["has", "service"]]],
            "paint": { "line-color": c(p.bg), "line-dasharray": [3, 3],
                "line-width": ["interpolate", ["linear"], ["zoom"], 15, 0.6, 18, 1.6] } }),
        // Grenzen
        // Bundesländer (Stufe 4) ab Zoom 4, Kreise (Stufe 5–6) erst ab Zoom 9;
        // Gemeindegrenzen würden die Karte unruhig machen und fehlen bewusst.
        json!({ "id": "grenzen-region", "type": "line", "source": src, "source-layer": "boundaries",
            "minzoom": 4,
            "filter": ["any",
                ["all", [">", ["get", "kind_detail"], 2], ["<=", ["get", "kind_detail"], 4]],
                ["all", [">", ["get", "kind_detail"], 4], ["<=", ["get", "kind_detail"], 6], [">=", ["zoom"], 9]]],
            "paint": { "line-color": c(p.muted), "line-opacity": 0.7,
                "line-dasharray": [3, 2],
                "line-width": ["interpolate", ["linear"], ["zoom"], 4, 0.5, 12, 1] } }),
        json!({ "id": "grenzen-land", "type": "line", "source": src, "source-layer": "boundaries",
            "filter": ["<=", ["get", "kind_detail"], 2],
            "paint": { "line-color": c(p.muted), "line-dasharray": [6, 2, 1, 2],
                "line-width": ["interpolate", ["linear"], ["zoom"], 2, 0.6, 10, 2] } }),
    ];

    // Beschriftung: spätere Schichten werden zuerst platziert (haben Vorrang).
    let text_font = |font: &str| json!([font]);
    v.extend([
        json!({ "id": "strassen-namen", "type": "symbol", "source": src, "source-layer": "roads",
            "minzoom": 13,
            "filter": ["any",
                ["all", kind_in(&["major_road", "highway"]), [">=", ["zoom"], 13]],
                ["all", kind_in(&["minor_road"]), [">=", ["zoom"], 15]]],
            "layout": { "symbol-placement": "line", "text-field": name(),
                "text-font": text_font(FONT_REGULAR),
                "text-size": ["interpolate", ["linear"], ["zoom"], 13, 10, 18, 14] },
            "paint": { "text-color": c(p.muted), "text-halo-color": label_halo.clone(),
                "text-halo-width": 1.5 } }),
        json!({ "id": "wasser-namen-linie", "type": "symbol", "source": src, "source-layer": "water",
            "minzoom": 12,
            "filter": ["all", ["==", ["geometry-type"], "LineString"], kind_in(&["river", "canal", "stream"])],
            "layout": { "symbol-placement": "line", "text-field": name(),
                "text-font": text_font(FONT_REGULAR), "text-letter-spacing": 0.1,
                "text-size": ["interpolate", ["linear"], ["zoom"], 12, 10, 18, 14] },
            "paint": { "text-color": c(k.wasser_text), "text-halo-color": label_halo.clone(),
                "text-halo-width": 1.5 } }),
        json!({ "id": "wasser-namen", "type": "symbol", "source": src, "source-layer": "water",
            "filter": ["all", ["==", ["geometry-type"], "Point"],
                ["!=", ["get", "kind"], "fountain"]],
            "layout": { "text-field": name(), "text-font": text_font(FONT_REGULAR),
                "text-letter-spacing": 0.1, "text-max-width": 8,
                "text-size": ["interpolate", ["linear"], ["zoom"], 3, 10, 14, 13] },
            "paint": { "text-color": c(k.wasser_text), "text-halo-color": label_halo.clone(),
                "text-halo-width": 1.5 } }),
        json!({ "id": "ortsteile", "type": "symbol", "source": src, "source-layer": "places",
            "minzoom": 11, "filter": kind_in(&["neighbourhood", "macrohood", "suburb", "quarter"]),
            "layout": { "text-field": name(), "text-font": text_font(FONT_REGULAR),
                "text-transform": "uppercase", "text-letter-spacing": 0.1, "text-max-width": 7,
                "text-size": ["interpolate", ["linear"], ["zoom"], 11, 9, 16, 13],
                "symbol-sort-key": ["coalesce", ["get", "sort_key"], ["get", "min_zoom"]] },
            "paint": { "text-color": c(p.muted), "text-halo-color": label_halo.clone(),
                "text-halo-width": 1.5 } }),
        json!({ "id": "orte", "type": "symbol", "source": src, "source-layer": "places",
            "filter": ["==", ["get", "kind"], "locality"],
            "layout": { "text-field": name(),
                "text-font": ["case", [">=", ["coalesce", ["get", "population_rank"], 0], 10],
                    ["literal", [FONT_MEDIUM]], ["literal", [FONT_REGULAR]]],
                "text-max-width": 8,
                "text-size": ["interpolate", ["linear"], ["zoom"],
                    4, ["case", [">=", ["coalesce", ["get", "population_rank"], 0], 12], 13, 10],
                    9, ["case", [">=", ["coalesce", ["get", "population_rank"], 0], 11], 17,
                        [">=", ["coalesce", ["get", "population_rank"], 0], 8], 13, 11],
                    14, ["case", [">=", ["coalesce", ["get", "population_rank"], 0], 10], 22,
                        [">=", ["coalesce", ["get", "population_rank"], 0], 8], 16, 13]],
                "symbol-sort-key": ["coalesce", ["get", "sort_key"], ["get", "min_zoom"]],
                "text-padding": 4 },
            "paint": { "text-color": c(p.text), "text-halo-color": label_halo.clone(),
                "text-halo-width": 1.5 } }),
        json!({ "id": "regionen", "type": "symbol", "source": src, "source-layer": "places",
            "minzoom": 4, "maxzoom": 9, "filter": ["==", ["get", "kind"], "region"],
            "layout": { "text-field": name(), "text-font": text_font(FONT_REGULAR),
                "text-transform": "uppercase", "text-letter-spacing": 0.15,
                "text-size": ["interpolate", ["linear"], ["zoom"], 4, 10, 8, 14] },
            "paint": { "text-color": c(p.muted), "text-halo-color": label_halo.clone(),
                "text-halo-width": 1.5 } }),
        json!({ "id": "laender", "type": "symbol", "source": src, "source-layer": "places",
            "maxzoom": 9, "filter": ["==", ["get", "kind"], "country"],
            "layout": { "text-field": name(), "text-font": text_font(FONT_MEDIUM),
                "text-transform": "uppercase", "text-letter-spacing": 0.1, "text-max-width": 8,
                "text-size": ["interpolate", ["linear"], ["zoom"], 2, 10, 6, 16] },
            "paint": { "text-color": c(p.text), "text-halo-color": label_halo,
                "text-halo-width": 1.5 } }),
    ]);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use funkloch_core::theme::builtin;

    fn test_pack(tile_type: u8) -> Pack {
        pack_named(tile_type, "stadt", 14)
    }

    fn pack_named(tile_type: u8, id: &str, max_zoom: u8) -> Pack {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join(format!("{id}.pmtiles"));
        let mut data = crate::pmtiles::test_header(tile_type, 500);
        data[101] = max_zoom;
        data.resize(500, 0);
        std::fs::write(&p, data).unwrap();
        crate::packs::open(&p, id.into()).unwrap()
    }

    #[test]
    fn several_packs_overview_below_detail() {
        let k = MapColorSet::builtin();
        let detail = pack_named(1, "land", 14);
        let welt = pack_named(1, "welt", 6);
        let s = build(builtin(), &k, Mode::Light, &[&detail, &welt]);
        let ids: Vec<String> = s["layers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l["id"].as_str().unwrap().to_string())
            .collect();
        let pos = |id: &str| ids.iter().position(|i| i == id).unwrap();
        assert!(pos("welt:land") < pos("land:land"), "Übersicht unten");
        assert!(pos("welt:orte") < pos("land:land"));
        assert!(pos("paket-rand") > pos("land:bahn"));
        assert!(pos("paket-rand") < pos("land:orte"));
        assert_eq!(s["sources"].as_object().unwrap().len(), 3);
        // Das Detailpaket erscheint erst über der Übersicht (Zoom 7).
        let layer = |id: &str| {
            s["layers"]
                .as_array()
                .unwrap()
                .iter()
                .find(|l| l["id"] == id)
                .unwrap()
                .clone()
        };
        assert_eq!(layer("land:land")["minzoom"], 7);
        assert_eq!(layer("land:strasse-haupt")["minzoom"], 7);
        assert_eq!(layer("land:gebaeude")["minzoom"], 13);
        assert!(layer("welt:land").get("minzoom").is_none());
    }

    #[test]
    fn builtin_colors_parse() {
        let k = MapColorSet::builtin();
        assert_ne!(k.hell.wasser, k.dunkel.wasser);
        assert!(MapColorSet::parse("[hell]\nwasser = \"blau\"").is_err());
    }

    #[test]
    fn style_is_valid_json_and_follows_theme() {
        let theme = builtin();
        let k = MapColorSet::builtin();
        let pack = test_pack(1);
        for (mode, pal, kc) in [
            (Mode::Light, &theme.light, &k.hell),
            (Mode::Dark, &theme.dark, &k.dunkel),
        ] {
            let s = build(theme, &k, mode, &[&pack]);
            // Rundreise über Text: gültiges JSON.
            let text = serde_json::to_string(&s).unwrap();
            let s: Value = serde_json::from_str(&text).unwrap();
            assert_eq!(s["version"], 8);
            assert_eq!(s["sources"]["karte-stadt"]["type"], "vector");
            assert_eq!(
                s["sources"]["karte-stadt"]["url"],
                "pmtiles://karten/stadt.pmtiles"
            );
            // Adressen sind relativ, damit ein Pfadpräfix (Proxy) funktioniert.
            assert!(!s["glyphs"].as_str().unwrap().starts_with('/'));
            let layers = s["layers"].as_array().unwrap();
            let ids: Vec<&str> = layers.iter().map(|l| l["id"].as_str().unwrap()).collect();
            let mut unique = ids.clone();
            unique.sort();
            unique.dedup();
            assert_eq!(unique.len(), ids.len(), "Schicht-IDs eindeutig");
            let layer = |id: &str| {
                layers
                    .iter()
                    .find(|l| l["id"] == format!("stadt:{id}"))
                    .unwrap()
            };
            assert_eq!(
                layer("land")["paint"]["fill-color"],
                pal.bg.to_string(),
                "Land aus theme.toml"
            );
            assert_eq!(layer("orte")["paint"]["text-color"], pal.text.to_string());
            assert_eq!(
                layer("wasser")["paint"]["fill-color"],
                kc.wasser.to_string()
            );
            // Nur mitgelieferte Schriften.
            assert!(!text.contains("Noto Sans Italic"));
            assert!(!text.contains("http"));
        }
        let light = serde_json::to_string(&build(theme, &k, Mode::Light, &[&pack])).unwrap();
        let dark = serde_json::to_string(&build(theme, &k, Mode::Dark, &[&pack])).unwrap();
        assert_ne!(light, dark);
    }

    #[test]
    fn theme_change_recolors_map() {
        let mut theme = builtin().clone();
        theme.light.bg = Rgb::parse("#123456").unwrap();
        let pack = test_pack(1);
        let s = build(&theme, &MapColorSet::builtin(), Mode::Light, &[&pack]);
        assert!(serde_json::to_string(&s).unwrap().contains("#123456"));
    }

    #[test]
    fn raster_pack_and_no_pack() {
        let k = MapColorSet::builtin();
        let pack = test_pack(2);
        let s = build(builtin(), &k, Mode::Dark, &[&pack]);
        assert_eq!(s["sources"]["karte-stadt"]["type"], "raster");
        let s = build(builtin(), &k, Mode::Light, &[]);
        assert_eq!(s["layers"].as_array().unwrap().len(), 1);
    }
}
