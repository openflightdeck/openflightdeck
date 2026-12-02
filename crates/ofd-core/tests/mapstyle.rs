//! Nachweise für MAP-006 (Kartenstil) in `docs/parity.md`, soweit sie sich
//! ohne Bildschirm prüfen lassen: Der Stil liest nur lokale Dateien, kennt
//! nur Layer und Felder, die es in den Kacheln gibt, benutzt nur die
//! Schriften und Bilder der App und lässt keinen Luftraum stillschweigend
//! weg. Wie die Karte aussieht, zeigt erst das Gerät.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::collections::BTreeSet;
use std::path::PathBuf;

use ofd_core::Theme;
use ofd_core::mapstyle::{
    AIRSPACES_NOT_DRAWN, FONTS, GLYPH_RANGES, ICONS, NOTAM_AREA_MIN_ZOOM, NOTAM_CIRCLE_MIN_ZOOM,
    NOTAM_OTHER, NOTAM_POINT_MIN_ZOOM, NOTAM_RESTRICTED, SOURCE_AERO, SOURCE_BASE, SOURCE_DRAFT,
    SOURCE_NOTAM, SOURCE_OVERLAY, SOURCE_RELIEF, SOURCE_WEATHER, StyleInputs, airspace_group,
    glyph_is_shipped, label_text, map_style,
};
use ofd_navdata::{AirspaceClass, AirspaceKind, map_layers};
use serde_json::{Value, json};

/// Layer der Basiskarte im Schema von OpenMapTiles, wie Planetiler sie für
/// das Paket vom 28.11.2026 geschrieben hat (abgelesen mit
/// `cargo run -p ofd-pipeline --example pmtiles_info`).
const BASE_LAYERS: [&str; 16] = [
    "aerodrome_label",
    "aeroway",
    "boundary",
    "building",
    "housenumber",
    "landcover",
    "landuse",
    "mountain_peak",
    "park",
    "place",
    "poi",
    "transportation",
    "transportation_name",
    "water",
    "water_name",
    "waterway",
];

/// Felder der Luftfahrtlayer, wie `ofd-pipeline layers` sie schreibt
/// (`pipeline/src/layers.rs`) und wie sie in der Datei des Pakets vom
/// 28.11.2026 stehen.
fn aero_fields(layer: &str) -> &'static [&'static str] {
    const COMMON: [&str; 3] = ["id", "source", "as_of"];
    let own: &[&str] = match layer {
        map_layers::AIRSPACES => &[
            "name",
            "class",
            "kind",
            "lower",
            "lower_ref",
            "lower_ft",
            "upper",
            "upper_ref",
            "upper_ft",
            "by_notam",
            "on_request",
            "on_demand",
            "active_from",
            "active_until",
        ],
        map_layers::AIRPORTS => &[
            "name",
            "icao",
            "kind",
            "elevation_ft",
            "ppr",
            "private",
            "runway_heading",
            "runway_length_m",
            "runway_surface",
        ],
        map_layers::NAVAIDS => &["ident", "name", "kind", "khz", "channel"],
        map_layers::OBSTACLES => &["name", "kind", "base_ft", "height_ft", "top_ft"],
        map_layers::REPORTING_POINTS => &["name", "compulsory"],
        other => panic!("unbekannter Layer {other}"),
    };
    Box::leak(
        COMMON
            .iter()
            .chain(own)
            .copied()
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    )
}

fn inputs(theme: Theme) -> StyleInputs {
    let packages = PathBuf::from("/var/mobile/Library/Pakete");
    StyleInputs {
        theme,
        base_map: Some(packages.join("karte-de-2026-11-28.1/germany.pmtiles")),
        aero_layer: Some(packages.join("luftfahrtlayer-de-2026-11-28.1/luftfahrt.pmtiles")),
        relief: Some(packages.join("schummerung-de-2026-11-29.1/schummerung.pmtiles")),
        glyphs_dir: Some(PathBuf::from("/var/containers/Bundle/App/Schriften")),
    }
}

fn layers(style: &Value) -> &Vec<Value> {
    style["layers"].as_array().unwrap()
}

fn ids(style: &Value) -> Vec<String> {
    layers(style)
        .iter()
        .map(|layer| layer["id"].as_str().unwrap().to_owned())
        .collect()
}

/// Alle Zeichenketten in einem JSON-Wert.
fn strings(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::String(text) => found.push(text.clone()),
        Value::Array(items) => items.iter().for_each(|item| strings(item, found)),
        Value::Object(map) => map.values().for_each(|item| strings(item, found)),
        _ => {}
    }
}

/// Alle Felder, die ein Ausdruck mit `get` oder `has` liest.
fn fields(value: &Value, found: &mut BTreeSet<String>) {
    match value {
        Value::Array(items) => {
            if let [Value::String(operator), Value::String(field)] = items.as_slice()
                && (operator == "get" || operator == "has")
            {
                found.insert(field.clone());
            }
            items.iter().for_each(|item| fields(item, found));
        }
        Value::Object(map) => map.values().for_each(|item| fields(item, found)),
        _ => {}
    }
}

/// Wertet einen Filter des Stils für ein Objekt mit den Feldern `properties`
/// aus. Kennt nur die Formen, die der Stil für Lufträume benutzt.
fn matches(filter: &Value, properties: &Value) -> bool {
    let items = filter.as_array().unwrap();
    match items[0].as_str().unwrap() {
        "all" => items[1..].iter().all(|part| matches(part, properties)),
        "!" => !matches(&items[1], properties),
        "match" => {
            let field = items[1][1].as_str().unwrap();
            assert_eq!(items[1][0], "get");
            assert_eq!((&items[3], &items[4]), (&json!(true), &json!(false)));
            items[2]
                .as_array()
                .unwrap()
                .iter()
                .any(|label| *label == properties[field])
        }
        other => panic!("Filterform {other} kennt der Test nicht"),
    }
}

/// MAP-006 und MAP-001: Der Stil liest nichts aus dem Netz. Karten und
/// Schriften kommen aus lokalen Dateien.
#[test]
fn map_006_style_is_offline() {
    for theme in [Theme::Day, Theme::Night] {
        let style = map_style(&inputs(theme));
        assert_eq!(style["version"], 8);
        let mut all = Vec::new();
        strings(&style, &mut all);
        for text in &all {
            assert!(
                !text.contains("http://")
                    && !text.contains("https://")
                    && !text.contains("mapbox://"),
                "{text}"
            );
        }
        assert_eq!(
            style["sources"][SOURCE_BASE],
            json!({
                "type": "vector",
                "url": "pmtiles://file:///var/mobile/Library/Pakete/karte-de-2026-11-28.1/germany.pmtiles"
            })
        );
        assert_eq!(
            style["sources"][SOURCE_AERO]["url"],
            "pmtiles://file:///var/mobile/Library/Pakete/luftfahrtlayer-de-2026-11-28.1/luftfahrt.pmtiles"
        );
        assert_eq!(
            style["sources"][SOURCE_RELIEF],
            json!({
                "type": "raster-dem",
                "url": "pmtiles://file:///var/mobile/Library/Pakete/schummerung-de-2026-11-29.1/schummerung.pmtiles",
                "encoding": "terrarium",
                "tileSize": 256
            })
        );
        assert_eq!(style["sources"][SOURCE_OVERLAY]["type"], "geojson");
        assert_eq!(
            style["glyphs"],
            "file:///var/containers/Bundle/App/Schriften/{fontstack}/{range}.pbf"
        );
        assert!(style.get("sprite").is_none());
    }
}

/// MAP-006: Jeder Layer des Stils liest aus einer Quelle, die es gibt, aus
/// einem Layer, den die Kacheln enthalten, und nur Felder, die dort stehen.
#[test]
fn map_006_style_only_reads_what_the_tiles_contain() {
    let style = map_style(&inputs(Theme::Day));
    let sources = style["sources"].as_object().unwrap();
    let mut seen_ids = BTreeSet::new();
    let mut used_sources = BTreeSet::new();
    for layer in layers(&style) {
        let id = layer["id"].as_str().unwrap();
        assert!(seen_ids.insert(id.to_owned()), "{id} doppelt");
        if layer["type"] == "background" {
            continue;
        }
        let source = layer["source"].as_str().unwrap();
        assert!(sources.contains_key(source), "{id}: {source}");
        used_sources.insert(source.to_owned());

        let mut read = BTreeSet::new();
        fields(layer, &mut read);
        match source {
            SOURCE_BASE => {
                let name = layer["source-layer"].as_str().unwrap();
                assert!(BASE_LAYERS.contains(&name), "{id}: {name}");
            }
            SOURCE_AERO => {
                let name = layer["source-layer"].as_str().unwrap();
                assert!(map_layers::ALL.contains(&name), "{id}: {name}");
                let known = aero_fields(name);
                for field in &read {
                    assert!(known.contains(&field.as_str()), "{id}: Feld {field}");
                }
            }
            SOURCE_RELIEF => {
                assert_eq!(layer["type"], "hillshade");
                assert!(layer.get("source-layer").is_none());
            }
            SOURCE_OVERLAY => {
                // Das GeoJSON der Anzeige trägt genau diese Felder.
                for field in &read {
                    assert!(
                        [
                            "kind",
                            "has_track",
                            "track",
                            "simulated",
                            "name",
                            "active",
                            "passed",
                            "level",
                            "acknowledged",
                            // Die Ziele des Verkehrsempfängers (TRF-007).
                            "height",
                            "alarm",
                            "on_ground"
                        ]
                        .contains(&field.as_str()),
                        "{id}: Feld {field}"
                    );
                }
            }
            SOURCE_WEATHER => {
                // Das GeoJSON der Wetterstationen (WX-007).
                for field in &read {
                    assert!(
                        ["category", "stale"].contains(&field.as_str()),
                        "{id}: Feld {field}"
                    );
                }
            }
            SOURCE_NOTAM => {
                // Das GeoJSON der NOTAMs (NTM-003).
                for field in &read {
                    assert!(
                        ["shape", "restricted", "active", "ifr"].contains(&field.as_str()),
                        "{id}: Feld {field}"
                    );
                }
            }
            SOURCE_DRAFT => {
                // Die Linie beim Ziehen am Gummiband hat keine Felder.
                assert!(read.is_empty(), "{id}: {read:?}");
            }
            other => panic!("{id}: Quelle {other}"),
        }
    }
    // Jede Quelle wird auch gezeichnet, und jeder Luftfahrtlayer kommt vor.
    assert_eq!(used_sources.len(), sources.len());
    for name in map_layers::ALL {
        assert!(
            layers(&style)
                .iter()
                .any(|layer| layer["source-layer"] == name),
            "{name} wird nicht gezeichnet"
        );
    }
}

/// MAP-006: Beschriftungen benutzen nur die Schriften der App, und nur die
/// Bilder, die die App anmeldet. Ohne Schriften gibt es keine Beschriftung
/// statt einer Karte, die nach Schriften im Netz fragt.
#[test]
fn map_006_fonts_and_icons_are_the_ones_the_app_ships() {
    assert_eq!(GLYPH_RANGES, ["0-255", "256-511", "8192-8447", "8448-8703"]);
    let style = map_style(&inputs(Theme::Day));
    let mut used_fonts = BTreeSet::new();
    let mut used_icons = BTreeSet::new();
    let mut labelled = 0;
    for layer in layers(&style) {
        let id = layer["id"].as_str().unwrap();
        let layout = &layer["layout"];
        if layout.get("text-field").is_some() {
            labelled += 1;
            let fonts = layout["text-font"].as_array().unwrap();
            // Genau eine Schrift je Layer: MapLibre sucht den Ordner mit dem
            // Namen der ganzen Liste.
            assert_eq!(fonts.len(), 1, "{id}");
            let font = fonts[0].as_str().unwrap();
            assert!(FONTS.contains(&font), "{id}: {font}");
            used_fonts.insert(font.to_owned());
        }
        if let Some(icon) = layout.get("icon-image") {
            let mut names = Vec::new();
            strings(icon, &mut names);
            for name in names {
                if ICONS.contains(&name.as_str()) {
                    used_icons.insert(name);
                } else {
                    // Alles andere in dem Ausdruck sind Operatoren, Felder
                    // und Werte aus den Daten, keine Bildnamen.
                    assert!(
                        !name.contains("airport-") && !name.contains("navaid-"),
                        "{id}: Bild {name} meldet die App nicht an"
                    );
                }
            }
        }
    }
    assert!(labelled >= 10, "{labelled}");
    assert_eq!(used_fonts.len(), FONTS.len(), "{used_fonts:?}");
    assert_eq!(used_icons.len(), ICONS.len(), "{used_icons:?}");

    let mut without = inputs(Theme::Day);
    without.glyphs_dir = None;
    let style = map_style(&without);
    assert!(style.get("glyphs").is_none());
    for layer in layers(&style) {
        assert!(
            layer["layout"].get("text-field").is_none(),
            "{}",
            layer["id"]
        );
    }
    // Symbole und Flächen bleiben.
    assert!(ids(&style).contains(&"flugplatz".to_owned()));
    assert!(ids(&style).contains(&"luftraum-ctr-grenze".to_owned()));
}

/// MAP-006: Ein Text, den der Kern auf die Karte schreibt, enthält nur
/// Zeichen aus den Bereichen, die die App mitbringt. Ein Zeichen aus einem
/// fehlenden Bereich hielte sonst alle Symbole der Quelle an, auch das eigene
/// Flugzeug.
#[test]
fn map_006_label_text_keeps_to_shipped_glyphs() {
    // Was die Schriften können, bleibt, wie es ist.
    for text in ["EDAZ Schönhagen", "Łódź", "N52°12′ E013°09′", "+800 ft ↓"] {
        assert_eq!(label_text(text), text);
    }
    // Minus und „ungefähr“ gibt es in der Schrift der Karte nicht.
    assert_eq!(label_text("−400 ft ↑"), "–400 ft ↑");
    assert_eq!(label_text("≈+800 ft"), "ca. +800 ft");
    // Alles andere außerhalb der Bereiche wird zum Fragezeichen.
    assert_eq!(label_text("Hof 🏠 Ёж"), "Hof ? ??");
    assert!(label_text("Hof 🏠 Ёж ≈ − →").chars().all(glyph_is_shipped));
    assert!(glyph_is_shipped('ß') && glyph_is_shipped('–') && glyph_is_shipped('↓'));
    assert!(!glyph_is_shipped('−') && !glyph_is_shipped('≈'));
}

/// MAP-006: Jede Schrift und jeder Zeichenbereich, den der Stil verlangt,
/// liegt im Ordner der App, zusammen mit dem Wortlaut der Lizenz.
#[test]
fn map_006_the_app_ships_every_font_the_style_asks_for() {
    let fonts =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apps/ios/App/Resources/Schriften");
    for font in FONTS {
        for range in GLYPH_RANGES {
            let file = fonts.join(font).join(format!("{range}.pbf"));
            let bytes =
                std::fs::read(&file).unwrap_or_else(|err| panic!("{}: {err}", file.display()));
            // Eine Glyphendatei beginnt mit dem Feld 1 (der Schrift) als
            // eingebettete Nachricht und ist nie nur ein paar Byte groß.
            assert!(bytes.len() > 10_000, "{}", file.display());
            assert_eq!(bytes[0], 0x0a, "{}", file.display());
        }
    }
    let licence = std::fs::read_to_string(fonts.join("OFL.txt")).unwrap();
    assert!(licence.contains("SIL Open Font License, Version 1.1"));
    assert!(licence.contains("Noto Project Authors"));
}

/// MAP-002: Beschriftungen bleiben lesbar, wenn sich die Karte dreht. Texte
/// an Punkten stehen immer waagerecht zum Bildschirm; Texte entlang einer
/// Linie stellt MapLibre selbst aufrecht.
#[test]
fn map_002_labels_stay_readable_when_the_map_turns() {
    let style = map_style(&inputs(Theme::Day));
    let mut along_lines = 0;
    for layer in layers(&style) {
        let layout = &layer["layout"];
        if layout.get("text-field").is_none() {
            continue;
        }
        let id = &layer["id"];
        assert!(layout.get("text-rotate").is_none(), "{id}");
        assert!(layout.get("text-pitch-alignment").is_none(), "{id}");
        assert_ne!(layout["text-keep-upright"], json!(false), "{id}");
        if layout["symbol-placement"] == "line" {
            along_lines += 1;
        } else {
            assert!(layout.get("text-rotation-alignment").is_none(), "{id}");
        }
    }
    assert!(along_lines >= 5);

    // Flugzeug und Pisten drehen sich dagegen mit der Karte: Ihre Richtung
    // ist eine Himmelsrichtung.
    for id in ["flugzeug", "flugplatz"] {
        let layer = layers(&style)
            .iter()
            .find(|layer| layer["id"] == id)
            .unwrap();
        assert_eq!(layer["layout"]["icon-rotation-alignment"], "map", "{id}");
    }
}

/// NTM-003: Die Gebiete der NOTAMs liegen über den Lufträumen und unter
/// Schrift und Symbolen, die Punkte über den Symbolen. Ein gemeldetes
/// Sperr- oder Beschränkungsgebiet ist rot, alles andere orange; der grobe
/// Kreis der Q-Zeile ist nur ein gestrichelter Rand ohne Fläche.
#[test]
fn ntm_003_notam_layers() {
    let style = map_style(&inputs(Theme::Day));
    let order = ids(&style);
    let at = |id: &str| {
        order
            .iter()
            .position(|found| found == id)
            .unwrap_or_else(|| panic!("{id} fehlt"))
    };
    let last_airspace = layers(&style)
        .iter()
        .rposition(|layer| {
            layer["source"] == SOURCE_AERO
                && layer["source-layer"] == map_layers::AIRSPACES
                && layer["type"] != "symbol"
        })
        .unwrap();
    assert!(at("notam-flaeche") > last_airspace);
    assert!(at("notam-flaeche") < at("notam-rand"));
    assert!(at("notam-rand") < at("notam-kreis"));
    assert!(at("notam-kreis") < at("wetter-stationen"));
    assert!(at("notam-punkt") > at("wetter-stationen"));
    assert!(at("notam-punkt") < at("route"));

    let layer = |id: &str| layers(&style)[at(id)].clone();
    for id in ["notam-flaeche", "notam-rand", "notam-kreis", "notam-punkt"] {
        assert_eq!(layer(id)["source"], SOURCE_NOTAM, "{id}");
    }
    let colour = json!([
        "case",
        ["==", ["get", "restricted"], true],
        NOTAM_RESTRICTED,
        NOTAM_OTHER
    ]);
    // Sperr- und Beschränkungsgebiete stehen in jeder Zoomstufe, andere
    // Gebiete erst beim Hineinzoomen.
    let area = json!([
        "all",
        ["==", ["get", "shape"], "area"],
        [
            "any",
            ["==", ["get", "restricted"], true],
            [">=", ["zoom"], NOTAM_AREA_MIN_ZOOM]
        ]
    ]);
    assert_eq!(layer("notam-flaeche")["type"], "fill");
    assert_eq!(layer("notam-flaeche")["filter"], area);
    assert!(layer("notam-flaeche").get("minzoom").is_none());
    assert_eq!(layer("notam-flaeche")["paint"]["fill-color"], colour);
    assert_eq!(layer("notam-rand")["filter"], area);
    assert_eq!(
        layer("notam-kreis")["minzoom"],
        json!(NOTAM_CIRCLE_MIN_ZOOM)
    );
    assert_eq!(layer("notam-punkt")["minzoom"], json!(NOTAM_POINT_MIN_ZOOM));
    assert_eq!(layer("notam-rand")["paint"]["line-color"], colour);
    assert!(layer("notam-rand")["paint"].get("line-dasharray").is_none());
    assert_eq!(layer("notam-kreis")["type"], "line");
    assert_eq!(
        layer("notam-kreis")["filter"],
        json!(["==", ["get", "shape"], "circle"])
    );
    assert_eq!(
        layer("notam-kreis")["paint"]["line-dasharray"],
        json!([3, 3])
    );
    assert_eq!(layer("notam-punkt")["type"], "circle");
    assert_eq!(
        layer("notam-punkt")["filter"],
        json!(["==", ["get", "shape"], "point"])
    );
    assert_eq!(layer("notam-punkt")["paint"]["circle-color"], NOTAM_OTHER);
    // Was nicht wirkt oder nur für Instrumentenflüge gilt, tritt zurück.
    assert_eq!(
        layer("notam-flaeche")["paint"]["fill-opacity"],
        json!([
            "case",
            [
                "any",
                ["==", ["get", "active"], false],
                ["==", ["get", "ifr"], true]
            ],
            0.06,
            0.2
        ])
    );
    assert_ne!(NOTAM_RESTRICTED, NOTAM_OTHER);
}

/// MAP-006: Tag und Nacht haben dieselben Layer in derselben Reihenfolge und
/// unterscheiden sich in den Farben.
#[test]
fn map_006_day_and_night_differ_only_in_colours() {
    let day = map_style(&inputs(Theme::Day));
    let night = map_style(&inputs(Theme::Night));
    assert_eq!(ids(&day), ids(&night));
    assert_eq!(day["sources"], night["sources"]);
    assert_ne!(day["name"], night["name"]);
    assert_ne!(
        day["layers"][0]["paint"]["background-color"],
        night["layers"][0]["paint"]["background-color"]
    );
    for (a, b) in layers(&day).iter().zip(layers(&night)) {
        assert_eq!(a["type"], b["type"]);
        assert_eq!(a.get("filter"), b.get("filter"));
        assert_eq!(a.get("layout"), b.get("layout"));
        assert_eq!(a.get("minzoom"), b.get("minzoom"));
    }
    // Die Nachtkarte ist dunkel: Der Hintergrund hat wenig Helligkeit.
    let brightness = |style: &Value| {
        let colour = style["layers"][0]["paint"]["background-color"]
            .as_str()
            .unwrap();
        (1..7)
            .step_by(2)
            .map(|at| u32::from_str_radix(&colour[at..at + 2], 16).unwrap())
            .sum::<u32>()
    };
    assert!(brightness(&day) > 600);
    assert!(brightness(&night) < 120);
}

/// MAP-006: Kein Luftraum fällt stillschweigend von der Karte. Jede Art und
/// jede Klasse wird von genau einer Gruppe gezeichnet; ausgenommen sind nur
/// die Arten, die der Stil ausdrücklich weglässt.
#[test]
fn map_006_every_airspace_is_drawn_exactly_once() {
    let style = map_style(&inputs(Theme::Day));
    let borders: Vec<&Value> = layers(&style)
        .iter()
        .filter(|layer| layer["source-layer"] == map_layers::AIRSPACES && layer["type"] == "line")
        .collect();
    assert_eq!(borders.len(), 10);

    let mut groups_used = BTreeSet::new();
    for kind in AirspaceKind::ALL {
        for class in AirspaceClass::ALL {
            let airspace = json!({ "kind": kind.code(), "class": class.code() });
            let drawn_by: Vec<String> = borders
                .iter()
                .filter(|layer| matches(&layer["filter"], &airspace))
                .map(|layer| {
                    layer["id"]
                        .as_str()
                        .unwrap()
                        .trim_end_matches("-grenze")
                        .to_owned()
                })
                .collect();
            match airspace_group(*kind, *class) {
                None => {
                    assert!(AIRSPACES_NOT_DRAWN.contains(kind));
                    assert!(drawn_by.is_empty(), "{kind:?} {class:?}: {drawn_by:?}");
                }
                Some(group) => {
                    assert_eq!(drawn_by, [group], "{kind:?} {class:?}");
                    groups_used.insert(group);
                }
            }
        }
    }
    assert_eq!(groups_used.len(), 10);

    // Stichproben, wie ein Pilot sie erwartet.
    let group = |kind, class| airspace_group(kind, class).unwrap();
    assert_eq!(group(AirspaceKind::Ctr, AirspaceClass::D), "luftraum-ctr");
    assert_eq!(group(AirspaceKind::Tma, AirspaceClass::C), "luftraum-c");
    assert_eq!(group(AirspaceKind::Other, AirspaceClass::D), "luftraum-d");
    assert_eq!(
        group(AirspaceKind::Other, AirspaceClass::E),
        "luftraum-allgemein"
    );
    assert_eq!(
        group(AirspaceKind::Rmz, AirspaceClass::Unclassified),
        "luftraum-rmz"
    );
    assert_eq!(
        group(AirspaceKind::Tmz, AirspaceClass::Unclassified),
        "luftraum-tmz"
    );
    assert_eq!(
        group(AirspaceKind::Restricted, AirspaceClass::Unclassified),
        "luftraum-beschraenkung"
    );
    assert_eq!(
        group(AirspaceKind::Unknown, AirspaceClass::Unknown),
        "luftraum-sonstige"
    );
    assert_eq!(
        airspace_group(AirspaceKind::FisSector, AirspaceClass::Unclassified),
        None
    );

    // Eine Art, die die Daten später neu bringen, kennt kein Filter beim
    // Namen: Sie landet in der Auffanggruppe.
    let unheard_of = json!({ "kind": "neu-erfunden", "class": "E" });
    let drawn_by: Vec<&str> = borders
        .iter()
        .filter(|layer| matches(&layer["filter"], &unheard_of))
        .map(|layer| layer["id"].as_str().unwrap())
        .collect();
    assert_eq!(drawn_by, ["luftraum-sonstige-grenze"]);
}

/// MAP-006: Fehlt ein Paket, fehlen seine Layer und nur sie. Das Flugzeug
/// wird immer gezeichnet, und zwar über allem anderen.
#[test]
fn map_006_missing_packages_remove_only_their_layers() {
    let full = map_style(&inputs(Theme::Day));
    assert_eq!(ids(&full).last().unwrap(), "flugzeug");
    assert_eq!(ids(&full)[0], "land");

    let mut nothing = inputs(Theme::Day);
    nothing.base_map = None;
    nothing.aero_layer = None;
    nothing.relief = None;
    let style = map_style(&nothing);
    // Auch ohne jedes Paket bleiben die Hervorhebung einer angetippten
    // Zeile (PLN-009), die Grenzen der Lufträume, vor denen gewarnt wird,
    // die Route, die Marken und das Flugzeug. Seit M8 kommen die Stelle für
    // das Niederschlagsradar, die Wetterstationen und der Verkehr dazu,
    // seit M10 die Gebiete und Punkte der NOTAMs: Sie brauchen kein Paket.
    assert_eq!(
        ids(&style),
        [
            "land",
            "radar-anker",
            "notam-flaeche",
            "notam-rand",
            "notam-kreis",
            "wetter-stationen",
            "notam-punkt",
            "hervorhebung-flaeche",
            "hervorhebung-rand",
            "hervorhebung-punkt",
            "warnung-luftraum-rand",
            "warnung-luftraum",
            "route-rand",
            "route",
            "gummiband",
            "route-wegpunkte",
            "route-namen",
            "marke",
            "letzte-position",
            "verkehr",
            "verkehr-hoehe",
            "verkehr-name",
            "flugzeug"
        ]
    );
    assert_eq!(style["sources"].as_object().unwrap().len(), 4);
    assert_eq!(style["sources"][SOURCE_WEATHER]["type"], "geojson");
    assert_eq!(style["sources"][SOURCE_NOTAM]["type"], "geojson");
    assert_eq!(style["sources"][SOURCE_DRAFT]["type"], "geojson");

    let mut no_aero = inputs(Theme::Day);
    no_aero.aero_layer = None;
    let style = map_style(&no_aero);
    assert!(style["sources"].get(SOURCE_AERO).is_none());
    assert!(
        layers(&style)
            .iter()
            .all(|layer| layer["source"] != SOURCE_AERO)
    );
    assert!(ids(&style).contains(&"schummerung".to_owned()));
    assert!(ids(&style).contains(&"autobahn".to_owned()));

    // Die Schummerung liegt über den Flächen und unter Wasser, Straßen und
    // Lufträumen.
    let order = ids(&full);
    let at = |id: &str| order.iter().position(|other| other == id).unwrap();
    assert!(at("wald") < at("schummerung"));
    assert!(at("schummerung") < at("wasser"));
    assert!(at("wasser") < at("luftraum-ctr-grenze"));
    assert!(at("luftraum-ctr-grenze") < at("flugplatz"));
    assert!(at("flugplatz") < at("flugzeug"));
    // PLN-003: Die Route liegt über der Karte und ihren Symbolen und unter
    // dem Flugzeug; ihre Wegpunkte liegen über ihrer Linie.
    assert!(at("flugplatz") < at("route-rand"));
    assert!(at("route-rand") < at("route"));
    assert!(at("route") < at("route-wegpunkte"));
    assert!(at("route-namen") < at("flugzeug"));
}
