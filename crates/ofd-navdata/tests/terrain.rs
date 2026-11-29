//! Nachweise für NAV-010 (Geländehöhe) in `docs/parity.md`. Alle Höhen hier
//! sind erfunden.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::fs;
use std::path::PathBuf;

use ofd_geo::{
    AirspaceVolume, GeoError, LatLon, Ring, TerrainModel, VerticalBounds, VerticalLimit,
    vertical_profile,
};
use ofd_navdata::{CalendarDate, NavdataError, TerrainBuilder, TerrainStore, TerrainTile};
use ofd_units::{AltitudeAmsl, Distance, HeightAgl, Qnh};

/// Zellgröße in den Tests: 900 Bogensekunden, also 4 mal 4 Zellen je Grad.
const CELL: u16 = 900;
/// Blöcke je Grad in den Tests: 2 mal 2, jeder Block also 2 mal 2 Zellen.
const BLOCKS: u16 = 2;

fn as_of() -> CalendarDate {
    CalendarDate::new(2026, 11, 29).unwrap()
}

fn ll(lat: f64, lon: f64) -> LatLon {
    LatLon::new(lat, lon).unwrap()
}

fn temp_file(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_file(&path);
    path
}

/// Höhen eines Gradfelds: Zeile `r` (von Süd), Spalte `c` (von West) hat die
/// Höhe `base + 10·r + c`.
fn ramp(base: i16) -> Vec<i16> {
    (0..4)
        .flat_map(|row| (0..4).map(move |col| base + 10 * row + col))
        .collect()
}

/// Abdeckung 50° bis 52° Nord, 9° bis 12° Ost:
///
/// ```text
/// 51°:  keine Daten | Höhen ab 500 | Höhen ab 700
/// 50°:  Höhen ab 100 | Meer        | Höhen ab −20
///        9°            10°           11°
/// ```
fn sample(name: &str) -> (PathBuf, TerrainStore) {
    let mut builder =
        TerrainBuilder::new(CELL, BLOCKS, 50, 9, 2, 3, "Erfundenes Höhenmodell", as_of()).unwrap();
    assert_eq!(builder.cells(), 4);
    builder
        .set_tile(50, 9, TerrainTile::Heights(ramp(100)))
        .unwrap();
    builder.set_tile(50, 10, TerrainTile::Sea).unwrap();
    builder
        .set_tile(50, 11, TerrainTile::Heights(ramp(-20)))
        .unwrap();
    builder
        .set_tile(51, 10, TerrainTile::Heights(ramp(500)))
        .unwrap();
    builder
        .set_tile(51, 11, TerrainTile::Heights(ramp(700)))
        .unwrap();
    let path = temp_file(name);
    builder.write(&path).unwrap();
    let store = TerrainStore::open(&path).unwrap();
    (path, store)
}

/// Höhe in Metern, auf Millimeter gerundet: Intern stehen Höhen in Fuß, die
/// Rückrechnung trifft ganze Meter nur bis auf die letzte Stelle.
fn whole(altitude: AltitudeAmsl) -> f64 {
    (altitude.as_m() * 1000.0).round() / 1000.0
}

fn meters(store: &TerrainStore, lat: f64, lon: f64) -> Option<f64> {
    store.elevation_at(ll(lat, lon)).unwrap().map(whole)
}

/// NAV-010: Eine Abfrage liefert die Höhe der Zelle, in der der Punkt liegt.
#[test]
fn nav_010_elevation_is_the_value_of_the_cell() {
    let (_, store) = sample("nav-010-zelle.ofdterr");
    // Feld 50°/9°: Zeile und Spalte folgen aus der Lage im Feld.
    assert_eq!(meters(&store, 50.1, 9.1), Some(100.0));
    assert_eq!(meters(&store, 50.1, 9.3), Some(101.0));
    assert_eq!(meters(&store, 50.3, 9.6), Some(112.0));
    assert_eq!(meters(&store, 50.99, 9.99), Some(133.0));
    // Innerhalb einer Zelle ändert sich nichts, an ihrer Grenze springt der Wert.
    assert_eq!(meters(&store, 50.2499, 9.2499), Some(100.0));
    assert_eq!(meters(&store, 50.25, 9.2499), Some(110.0));
    assert_eq!(meters(&store, 50.2499, 9.25), Some(101.0));
    // Nachbarfelder.
    assert_eq!(meters(&store, 51.0, 10.0), Some(500.0));
    assert_eq!(meters(&store, 51.6, 11.8), Some(723.0));
    // Höhen unter dem Meeresspiegel bleiben erhalten.
    assert_eq!(meters(&store, 50.1, 11.1), Some(-20.0));
    assert_eq!(meters(&store, 50.1, 11.3), Some(-19.0));

    // Dasselbe über die Schnittstelle, die das Vertikalprofil nutzt.
    assert_eq!(
        store.elevation(ll(50.3, 9.6)),
        Some(AltitudeAmsl::from_m(112.0).unwrap())
    );
}

/// NAV-010: Meer ist 0 m; ohne Daten und außerhalb der Abdeckung gibt es
/// keine Angabe statt einer geratenen Null.
#[test]
fn nav_010_sea_no_data_and_outside() {
    let (_, store) = sample("nav-010-rand.ofdterr");
    assert_eq!(meters(&store, 50.5, 10.5), Some(0.0));
    assert_eq!(meters(&store, 51.5, 9.5), None);
    for (lat, lon) in [
        (49.999, 10.0),
        (52.001, 10.0),
        (51.0, 8.999),
        (51.0, 12.001),
        (0.0, 0.0),
        (-51.0, -10.0),
    ] {
        assert_eq!(meters(&store, lat, lon), None, "{lat}, {lon}");
        assert_eq!(store.elevation(ll(lat, lon)), None);
    }
    // Die Ränder der Abdeckung gehören dazu: Süd- und Westrand zum ersten,
    // Nord- und Ostrand zum letzten Feld.
    assert_eq!(meters(&store, 50.0, 9.0), Some(100.0));
    assert_eq!(meters(&store, 52.0, 12.0), Some(733.0));
    assert_eq!(meters(&store, 52.0, 10.0), Some(530.0));
    assert_eq!(meters(&store, 50.0, 12.0), Some(-17.0));
    assert_eq!(meters(&store, 52.0, 9.5), None);
}

/// NAV-010: Quelle und Datenstand stehen in der Datei.
#[test]
fn nav_010_source_and_date_are_stored() {
    let (path, store) = sample("nav-010-herkunft.ofdterr");
    assert_eq!(store.source(), "Erfundenes Höhenmodell");
    assert_eq!(store.as_of(), as_of());
    assert_eq!(store.cell_arcsec(), CELL);
    // Klein bleibt die Datei auch mit Verzeichnis: 6 Gradfelder zu je 4
    // Blöcken, davon 16 Blöcke mit je 4 gepackten Höhen.
    assert!(fs::metadata(&path).unwrap().len() < 700);
}

/// NAV-010: Viele Gradfelder nacheinander und wiederholt abzufragen liefert
/// dieselben Werte, auch wenn nicht alle gleichzeitig im Speicher bleiben.
#[test]
fn nav_010_many_tiles() {
    let mut builder = TerrainBuilder::new(CELL, BLOCKS, 40, 0, 5, 6, "Erfunden", as_of()).unwrap();
    for lat in 40..45 {
        for lon in 0..6 {
            builder
                .set_tile(lat, lon, TerrainTile::Heights(ramp(lat * 100 + lon * 10)))
                .unwrap();
        }
    }
    let path = temp_file("nav-010-viele.ofdterr");
    builder.write(&path).unwrap();
    let store = TerrainStore::open(&path).unwrap();
    for _ in 0..3 {
        for lat in 40..45_i16 {
            for lon in 0..6_i16 {
                let expected = f64::from(lat * 100 + lon * 10 + 21);
                let got = meters(&store, f64::from(lat) + 0.6, f64::from(lon) + 0.3);
                assert_eq!(got, Some(expected), "{lat}/{lon}");
            }
        }
    }
}

/// NAV-010: Unbrauchbare Eingaben beim Bauen werden abgelehnt, eine Datei
/// wird nie überschrieben.
#[test]
fn nav_010_builder_validates() {
    let new = |cell, south, west, rows, cols, source: &str| {
        TerrainBuilder::new(cell, BLOCKS, south, west, rows, cols, source, as_of())
    };
    assert!(new(7, 50, 9, 1, 1, "x").is_err());
    assert!(new(0, 50, 9, 1, 1, "x").is_err());
    assert!(new(CELL, 50, 9, 0, 1, "x").is_err());
    assert!(new(CELL, 50, 9, 1, 0, "x").is_err());
    assert!(new(CELL, 89, 9, 2, 1, "x").is_err());
    assert!(new(CELL, -91, 9, 1, 1, "x").is_err());
    assert!(new(CELL, 50, 179, 1, 2, "x").is_err());
    assert!(new(CELL, 50, 9, 1, 1, " ").is_err());
    assert!(new(3, 50, 9, 1, 1, "x").is_ok());
    // Die Blöcke müssen die Zellen je Grad ohne Rest teilen.
    let blocks = |blocks| TerrainBuilder::new(CELL, blocks, 50, 9, 1, 1, "x", as_of());
    assert!(blocks(0).is_err());
    assert!(blocks(3).is_err());
    assert!(blocks(8).is_err());
    assert!(blocks(1).is_ok() && blocks(4).is_ok());

    let mut builder = new(CELL, 50, 9, 1, 2, "x").unwrap();
    assert!(
        builder
            .set_tile(50, 9, TerrainTile::Heights(vec![1; 15]))
            .is_err()
    );
    assert!(
        builder
            .set_tile(50, 9, TerrainTile::Heights(vec![1; 17]))
            .is_err()
    );
    for (lat, lon) in [(49, 9), (51, 9), (50, 8), (50, 11)] {
        assert!(
            builder.set_tile(lat, lon, TerrainTile::Sea).is_err(),
            "{lat}/{lon}"
        );
    }
    assert!(builder.set_tile(50, 10, TerrainTile::Sea).is_ok());

    let path = temp_file("nav-010-einmal.ofdterr");
    builder.write(&path).unwrap();
    assert!(matches!(
        builder.write(&path),
        Err(NavdataError::Store { .. })
    ));
}

/// NAV-010: Fremde, abgeschnittene und beschädigte Dateien führen zu einem
/// Fehler, nicht zu falschen Höhen und nicht zum Absturz.
#[test]
fn nav_010_rejects_foreign_and_damaged_files() {
    let (path, _) = sample("nav-010-gut.ofdterr");
    let good = fs::read(&path).unwrap();
    let broken = temp_file("nav-010-kaputt.ofdterr");
    let open = |bytes: &[u8]| {
        fs::write(&broken, bytes).unwrap();
        TerrainStore::open(&broken)
    };

    assert!(matches!(
        TerrainStore::open(&temp_file("nav-010-fehlt.ofdterr")),
        Err(NavdataError::Store { .. })
    ));
    assert!(open(b"").is_err());
    assert!(open(b"keine Gelaendedatei, nur Text, aber lang genug").is_err());
    // Jeder Abschnitt von Kopf und Verzeichnis, abgeschnitten.
    for length in [7, 8, 20, 30, 60, 100, 300] {
        assert!(open(&good[..length]).is_err(), "{length}");
    }
    // Höhen abgeschnitten: Das Verzeichnis zeigt hinter das Dateiende.
    assert!(open(&good[..good.len() - 5]).is_err());

    // Unbrauchbare Angaben im Kopf.
    let mut bad_cell = good.clone();
    bad_cell[8] = 7;
    bad_cell[9] = 0;
    assert!(open(&bad_cell).is_err());
    let mut bad_date = good.clone();
    bad_date[22] = 13;
    assert!(open(&bad_date).is_err());
    let mut bad_kind = good.clone();
    let directory = 26 + "Erfundenes Höhenmodell".len();
    bad_kind[directory] = 9;
    assert!(open(&bad_kind).is_err());

    // Gepackte Höhen durch Unsinn ersetzt: Öffnen geht, die Abfrage meldet den Fehler.
    let mut garbage = good.clone();
    let payload_start = directory + 6 * 4 * 13;
    for byte in &mut garbage[payload_start..] {
        *byte = 0xFF;
    }
    let store = open(&garbage).unwrap();
    assert!(matches!(
        store.elevation_at(ll(50.1, 9.1)),
        Err(NavdataError::StoreCorrupt {
            table: "terrain",
            ..
        })
    ));
    // Über die Schnittstelle des Profils wird daraus „keine Angabe“.
    assert_eq!(store.elevation(ll(50.1, 9.1)), None);
    // Felder ohne gepackte Höhen bleiben lesbar.
    assert_eq!(
        store.elevation_at(ll(50.5, 10.5)).unwrap(),
        Some(AltitudeAmsl::SEA_LEVEL)
    );
}

/// NAV-010: Das Vertikalprofil rechnet mit der Geländedatei; Grenzen in ft
/// AGL folgen dem Gelände, Lücken bleiben sichtbar.
#[test]
fn nav_010_vertical_profile_uses_the_terrain_file() {
    let (_, store) = sample("nav-010-profil.ofdterr");
    let layer = AirspaceVolume::new(
        Ring::circle(ll(50.5, 10.5), Distance::from_nm(150.0).unwrap()).unwrap(),
        VerticalBounds::new(
            VerticalLimit::Agl(HeightAgl::from_ft(1000.0).unwrap()),
            VerticalLimit::Amsl(AltitudeAmsl::from_ft(9500.0).unwrap()),
        )
        .unwrap(),
    );
    // Von West nach Ost durch Höhen, Meer und Höhen, dann nach Norden ins Feld ohne Daten.
    let route = [ll(50.6, 9.1), ll(50.6, 11.9), ll(51.5, 9.5)];
    let profile =
        vertical_profile(&route, &[layer], &store, Distance::from_nm(2.0).unwrap()).unwrap();

    for sample in profile.samples() {
        assert_eq!(sample.terrain, store.elevation(sample.position));
    }
    let terrain: Vec<Option<f64>> = profile
        .samples()
        .iter()
        .map(|s| s.terrain.map(whole))
        .collect();
    assert_eq!(terrain.first(), Some(&Some(120.0)));
    assert!(terrain.contains(&Some(0.0)), "Meer");
    assert!(terrain.contains(&Some(3.0)), "Feld 50/11, Zeile 2");
    assert!(
        terrain.iter().any(|t| t.is_some_and(|m| m >= 500.0)),
        "Feld 51/10"
    );
    assert_eq!(terrain.last(), Some(&None), "Feld ohne Daten");

    let section = profile.sections()[0];
    let at_start = profile
        .resolved_bounds(&section, Distance::ZERO, Qnh::STANDARD)
        .unwrap();
    let expected = HeightAgl::from_ft(1000.0)
        .unwrap()
        .to_amsl(AltitudeAmsl::from_m(120.0).unwrap());
    assert_eq!(at_start.lower, Some(expected));
    assert_eq!(
        profile.resolved_bounds(&section, profile.length(), Qnh::STANDARD),
        Err(GeoError::MissingTerrainElevation)
    );
}
