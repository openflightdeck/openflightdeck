//! Nachweise für NAV-019 (Vollständigkeit des Luftfahrtlayers) in
//! `docs/parity.md`.
//!
//! Die Kacheln sind für den Test geschrieben und tragen nur Kennungen. Gegen
//! echte Kacheln von tippecanoe ist die Prüfung von Hand gelaufen, siehe
//! `docs/decisions/0014-luftfahrtdaten-im-takt.md`.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::{gzip, id_tile, write_tiles};
use ofd_navdata::{CalendarDate, NavData, openaip};
use ofd_pipeline::layercheck::check_layers;
use ofd_pipeline::layers::{LAYER_EXTENSION, LAYER_NAMES, OBSTACLES, write_layers};
use serde_json::Value;

fn sample() -> NavData {
    let as_of = CalendarDate::parse("2026-11-28").unwrap();
    let read = |kind: &str| {
        fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("tests/data/gut_{kind}.json")),
        )
        .unwrap()
    };
    NavData {
        airspaces: openaip::airspaces(&read("asp"), as_of).unwrap().records,
        airports: openaip::airports(&read("apt"), as_of).unwrap().records,
        navaids: openaip::navaids(&read("nav"), as_of).unwrap().records,
        obstacles: openaip::obstacles(&read("obs"), as_of).unwrap().records,
        reporting_points: openaip::reporting_points(&read("rpp"), as_of)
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

/// Die Kennungen jeder Layer-Datei, in der Reihenfolge der Layer.
fn layer_ids(directory: &Path) -> Vec<(&'static str, Vec<String>)> {
    LAYER_NAMES
        .iter()
        .map(|name| {
            let ids = fs::read_to_string(directory.join(format!("{name}.{LAYER_EXTENSION}")))
                .unwrap()
                .lines()
                .map(|line| {
                    let feature: Value = serde_json::from_str(line).unwrap();
                    feature["properties"]["id"].as_str().unwrap().to_owned()
                })
                .collect();
            (*name, ids)
        })
        .collect()
}

/// Schreibt die Layer-Dateien des Beispiels und gibt Ordner und Kennungen
/// zurück.
fn layers(workspace: &Path) -> (PathBuf, Vec<(&'static str, Vec<String>)>) {
    let directory = workspace.join("layer");
    write_layers(&sample(), &directory).unwrap();
    let ids = layer_ids(&directory);
    assert!(ids.iter().all(|(_, ids)| !ids.is_empty()), "{ids:?}");
    (directory, ids)
}

/// NAV-019: Stehen alle Objekte in der höchsten Zoomstufe, ist die Datei
/// vollständig, auch wenn sie über mehrere Kacheln verteilt sind, eine
/// Kachel gepackt ist und kleinere Zoomstufen weniger zeigen.
#[test]
fn nav_019_complete_tiles_pass() {
    let workspace = workspace("nav019-vollstaendig");
    let (directory, ids) = layers(&workspace);
    // Zwei Kacheln bei Zoom 12: die eine trägt je Layer das erste Objekt, die
    // andere alle (ein Objekt an der Kachelgrenze steht in beiden).
    let first: Vec<(&str, Vec<String>)> = ids
        .iter()
        .map(|(name, ids)| (*name, ids[..1].to_vec()))
        .collect();
    let tiles = workspace.join("luftfahrt.pmtiles");
    write_tiles(
        &tiles,
        vec![
            (5, 16, 10, id_tile(&first)),
            (12, 2150, 1340, id_tile(&first)),
            (12, 2151, 1340, gzip(&id_tile(&ids))),
        ],
    );

    let check = check_layers(&directory, &tiles).unwrap();
    assert_eq!(check.zoom, 12);
    assert!(check.complete(), "{check:?}");
    let names: Vec<&str> = check.layers.iter().map(|l| l.layer.as_str()).collect();
    assert_eq!(names, LAYER_NAMES);
    for (count, (_, ids)) in check.layers.iter().zip(&ids) {
        assert_eq!(count.expected, ids.len());
    }
}

/// NAV-019: Fehlt ein Objekt in der höchsten Zoomstufe, nennt die Prüfung
/// es. Dass es in einer kleineren Zoomstufe oder in einem anderen Layer
/// steht, zählt nicht.
#[test]
fn nav_019_missing_object_is_named() {
    let workspace = workspace("nav019-fehlt");
    let (directory, ids) = layers(&workspace);
    let lost = ids
        .iter()
        .find(|(name, _)| *name == OBSTACLES)
        .unwrap()
        .1[0]
        .clone();
    let mut thinned = ids.clone();
    for (name, ids) in &mut thinned {
        if *name == OBSTACLES {
            ids.retain(|id| *id != lost);
        } else if *name == LAYER_NAMES[0] {
            // Im falschen Layer hilft die Kennung nicht.
            ids.push(lost.clone());
        }
    }
    let tiles = workspace.join("luftfahrt.pmtiles");
    write_tiles(
        &tiles,
        vec![
            (11, 1075, 670, id_tile(&ids)),
            (12, 2151, 1340, id_tile(&thinned)),
        ],
    );

    let check = check_layers(&directory, &tiles).unwrap();
    assert!(!check.complete());
    for count in &check.layers {
        if count.layer == OBSTACLES {
            assert_eq!(count.missing, vec![lost.clone()]);
        } else {
            assert!(count.missing.is_empty(), "{count:?}");
        }
    }
}

/// NAV-019: Eine Kachel, die sich nicht lesen lässt, ist ein Fehler und
/// kein „vollständig“.
#[test]
fn nav_019_unreadable_tile_is_an_error() {
    let workspace = workspace("nav019-unlesbar");
    let (directory, ids) = layers(&workspace);
    let mut broken = id_tile(&ids);
    broken.truncate(broken.len() - 3);
    let tiles = workspace.join("luftfahrt.pmtiles");
    write_tiles(&tiles, vec![(12, 2151, 1340, broken)]);
    assert!(check_layers(&directory, &tiles).is_err());
}

/// NAV-019: Das Programm endet mit 2 und nennt Zahl und Kennung, wenn ein
/// Objekt fehlt, und mit 0, wenn alles da ist.
#[test]
fn nav_019_command_line() {
    let workspace = workspace("nav019-programm");
    let (directory, ids) = layers(&workspace);
    let mut thinned = ids.clone();
    let lost = thinned[1].1.remove(0);
    let good = workspace.join("gut.pmtiles");
    let bad = workspace.join("schlecht.pmtiles");
    write_tiles(&good, vec![(12, 2151, 1340, id_tile(&ids))]);
    write_tiles(&bad, vec![(12, 2151, 1340, id_tile(&thinned))]);

    let run = |tiles: &Path| {
        Command::new(env!("CARGO_BIN_EXE_ofd-pipeline"))
            .arg("layer-check")
            .arg("--layers")
            .arg(&directory)
            .arg("--tiles")
            .arg(tiles)
            .output()
            .unwrap()
    };
    let output = run(&good);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("Vollständig"));

    let output = run(&bad);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("STOPP"), "{text}");
    assert!(text.contains(&format!("fehlt: {lost}")), "{text}");
    let expected = ids[1].1.len();
    assert!(
        text.contains(&format!(
            "{}: {} von {expected} Objekten",
            ids[1].0,
            expected - 1
        )),
        "{text}"
    );
}
