//! Nachweise für NAV-008 (Luftfahrtlayer) in `docs/parity.md`.
//!
//! Die Eingabedateien sind erfunden, siehe `tests/data/README.md`.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use ofd_geo::{LatLon, Ring};
use ofd_navdata::{CalendarDate, NavData, NavStore, openaip};
use ofd_pipeline::PipelineError;
use ofd_pipeline::layers::{
    AIRPORTS, AIRSPACES, LAYER_EXTENSION, LAYER_NAMES, NAVAIDS, OBSTACLES, REPORTING_POINTS,
    write_layers,
};
use serde_json::Value;

fn as_of() -> CalendarDate {
    CalendarDate::parse("2026-11-28").unwrap()
}

fn sample() -> NavData {
    let read = |kind: &str| {
        fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("tests/data/gut_{kind}.json")),
        )
        .unwrap()
    };
    NavData {
        airspaces: openaip::airspaces(&read("asp"), as_of()).unwrap().records,
        airports: openaip::airports(&read("apt"), as_of()).unwrap().records,
        navaids: openaip::navaids(&read("nav"), as_of()).unwrap().records,
        obstacles: openaip::obstacles(&read("obs"), as_of()).unwrap().records,
        reporting_points: openaip::reporting_points(&read("rpp"), as_of())
            .unwrap()
            .records,
    }
}

fn workspace(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

/// Liest eine Layer-Datei: ein GeoJSON-Objekt je Zeile.
fn features(directory: &Path, layer: &str) -> Vec<Value> {
    fs::read_to_string(directory.join(format!("{layer}.{LAYER_EXTENSION}")))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// NAV-008: Jedes Objekt steht mit Kennung, Quelle und Datenstand in seiner
/// Layer-Datei.
#[test]
fn nav_008_every_object_with_origin() {
    let data = sample();
    let directory = workspace("nav-008-herkunft").join("layer");
    write_layers(&data, &directory).unwrap();

    let expected = [
        (AIRSPACES, data.airspaces.len()),
        (AIRPORTS, data.airports.len()),
        (NAVAIDS, data.navaids.len()),
        (OBSTACLES, data.obstacles.len()),
        (REPORTING_POINTS, data.reporting_points.len()),
    ];
    assert_eq!(expected.map(|(name, _)| name), LAYER_NAMES);
    for (layer, count) in expected {
        let features = features(&directory, layer);
        assert_eq!(features.len(), count, "{layer}");
        assert!(count > 0, "{layer}");
        for feature in &features {
            assert_eq!(feature["type"], "Feature");
            let properties = &feature["properties"];
            assert!(
                properties["id"].as_str().unwrap().starts_with("bau-"),
                "{layer}"
            );
            assert_eq!(properties["source"], "openaip", "{layer}");
            assert_eq!(properties["as_of"], "2026-11-28", "{layer}");
            assert!(
                feature["tippecanoe"]["minzoom"].as_u64().unwrap() <= 12,
                "{layer}"
            );
        }
    }
    let ids: Vec<String> = LAYER_NAMES
        .iter()
        .flat_map(|layer| features(&directory, layer))
        .map(|feature| feature["properties"]["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        ids,
        [
            "bau-asp-1",
            "bau-asp-2",
            "bau-apt-1",
            "bau-nav-1",
            "bau-obs-1",
            "bau-obs-2",
            "bau-rpp-1"
        ]
    );

    // Ein vorhandener Ordner wird nicht überschrieben.
    assert_eq!(
        write_layers(&data, &directory),
        Err(PipelineError::OutputExists {
            path: directory.clone()
        })
    );
}

/// NAV-008: Luftraumflächen sind geschlossen, nennen die Länge zuerst und
/// folgen der Grenze, gegen die der Kern rechnet.
#[test]
fn nav_008_airspace_polygons_match_the_computed_boundary() {
    let data = sample();
    let directory = workspace("nav-008-flaechen").join("layer");
    write_layers(&data, &directory).unwrap();
    let features = features(&directory, AIRSPACES);

    for (feature, airspace) in features.iter().zip(&data.airspaces) {
        assert_eq!(feature["geometry"]["type"], "Polygon");
        let rings = feature["geometry"]["coordinates"].as_array().unwrap();
        assert_eq!(rings.len(), 1);
        let ring = rings[0].as_array().unwrap();
        assert!(ring.len() >= 4);
        assert_eq!(ring.first(), ring.last(), "geschlossen");

        let vertices = airspace.shape.volume().boundary().vertices();
        assert_eq!(ring.len(), vertices.len() + 1);
        for (pair, vertex) in ring.iter().zip(vertices) {
            assert_eq!(pair[0].as_f64().unwrap(), vertex.lon());
            assert_eq!(pair[1].as_f64().unwrap(), vertex.lat());
        }

        // Aus den geschriebenen Ecken entsteht wieder dieselbe Fläche.
        let corners: Vec<LatLon> = ring
            .iter()
            .map(|pair| LatLon::new(pair[1].as_f64().unwrap(), pair[0].as_f64().unwrap()).unwrap())
            .collect();
        let rebuilt = Ring::polygon(&corners).unwrap();
        for probe in [
            (51.05, 9.1),
            (51.02, 9.01),
            (51.2, 9.35),
            (50.9, 9.1),
            (51.3, 9.2),
        ] {
            let position = LatLon::new(probe.0, probe.1).unwrap();
            assert_eq!(
                rebuilt.contains(position),
                airspace.shape.volume().contains_lateral(position),
                "{probe:?}"
            );
        }
    }

    let ctr = &features[0]["properties"];
    assert_eq!(ctr["name"], "BAU CTR EINS");
    assert_eq!(ctr["class"], "D");
    assert_eq!(ctr["kind"], "ctr");
    assert_eq!(ctr["lower"], "GND");
    assert_eq!(ctr["lower_ref"], "gnd");
    assert_eq!(ctr["lower_ft"], Value::Null);
    assert_eq!(ctr["upper"], "2500 ft AMSL");
    assert_eq!(ctr["upper_ref"], "amsl");
    assert_eq!(ctr["upper_ft"], 2500.0);
    assert_eq!(ctr["active_until"], Value::Null);
    assert_eq!(ctr["by_notam"], false);

    let tmz = &features[1]["properties"];
    assert_eq!(tmz["kind"], "tmz");
    assert_eq!(tmz["class"], "E");
    assert_eq!(tmz["lower"], "1000 ft AGL");
    assert_eq!(tmz["lower_ref"], "agl");
    assert_eq!(tmz["lower_ft"], 1000.0);
    assert_eq!(tmz["upper"], "FL100");
    assert_eq!(tmz["upper_ref"], "fl");
    assert_eq!(tmz["upper_ft"], 10_000.0);
    assert_eq!(tmz["active_until"], "2027-12-31T23:59:00Z");
}

/// NAV-008: Punkte mit den Angaben, die ein Kartenstil braucht. Eine
/// unbekannte Hindernishöhe bleibt unbekannt.
#[test]
fn nav_008_point_layers() {
    let data = sample();
    let directory = workspace("nav-008-punkte").join("layer");
    write_layers(&data, &directory).unwrap();

    let airport = &features(&directory, AIRPORTS)[0];
    assert_eq!(airport["geometry"]["type"], "Point");
    assert_eq!(
        airport["geometry"]["coordinates"],
        serde_json::json!([9.1, 51.05])
    );
    let properties = &airport["properties"];
    assert_eq!(properties["name"], "BAUFELD");
    assert_eq!(properties["icao"], "XXBA");
    assert_eq!(properties["kind"], "airfield");
    assert_eq!(properties["elevation_ft"], 689.0);
    assert_eq!(properties["runway_heading"], 92.0);
    assert_eq!(properties["runway_length_m"], 700.0);
    assert_eq!(properties["runway_surface"], "grass");
    assert_eq!(properties["ppr"], false);

    let navaid = &features(&directory, NAVAIDS)[0]["properties"];
    assert_eq!(navaid["ident"], "BAU");
    assert_eq!(navaid["kind"], "vor-dme");
    assert_eq!(navaid["khz"], 113_200);
    assert_eq!(navaid["channel"], "79X");

    let obstacles = features(&directory, OBSTACLES);
    let turbine = &obstacles[0]["properties"];
    assert_eq!(turbine["kind"], "wind-turbine");
    assert_eq!(turbine["base_ft"], 820.0);
    assert_eq!(turbine["height_ft"], 459.0);
    assert_eq!(turbine["top_ft"], 1280.0);
    let unknown = &obstacles[1]["properties"];
    assert_eq!(unknown["height_ft"], Value::Null);
    assert_eq!(unknown["top_ft"], Value::Null);
    assert_eq!(unknown["base_ft"], 837.0);

    let point = &features(&directory, REPORTING_POINTS)[0];
    assert_eq!(point["properties"]["name"], "SIERRA");
    assert_eq!(point["properties"]["compulsory"], true);
    assert_eq!(
        point["geometry"]["coordinates"],
        serde_json::json!([9.1, 51.0])
    );
}

/// NAV-008: Das Programm schreibt die Layer aus der Datenbank eines Pakets.
#[test]
fn nav_008_command_line() {
    let workspace = workspace("nav-008-programm");
    let database = workspace.join("navdata.sqlite");
    NavStore::create(&database, &sample()).unwrap();
    let out = workspace.join("layer");
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_ofd-pipeline"))
            .args(["layers", "--database", database.to_str().unwrap()])
            .args(["--out", out.to_str().unwrap()])
            .output()
            .unwrap()
    };
    let first = run();
    assert_eq!(
        first.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert!(String::from_utf8_lossy(&first.stdout).contains("2 Lufträume, 1 Flugplätze"));
    for layer in LAYER_NAMES {
        assert!(!features(&out, layer).is_empty(), "{layer}");
    }
    // Aus der Datenbank kommt dasselbe wie direkt aus dem Bestand.
    let direct = workspace.join("direkt");
    write_layers(&sample(), &direct).unwrap();
    for layer in LAYER_NAMES {
        assert_eq!(features(&out, layer), features(&direct, layer), "{layer}");
    }

    let again = run();
    assert_eq!(again.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&again.stderr).contains("existiert bereits"));
}
