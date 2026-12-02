//! WX-004 an der echten Antwort von Open-Meteo (Modell ICON des Deutschen
//! Wetterdienstes) vom 2.12.2026 aus `fixtures/wx/open-meteo-2026-12-02/`
//! (CC BY 4.0). Die erwarteten Winde sind von Hand aus den Zahlen der Datei
//! gerechnet; sie stehen bei jedem Nachweis.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::PathBuf;

use ofd_units::AltitudeAmsl;
use ofd_wx::{AloftGap, UnixTime, WindsAloft};

fn fixture() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/wx/open-meteo-2026-12-02/winds.json");
    std::fs::read_to_string(path).unwrap()
}

/// 3.12.2026, 10:00 UTC: die zweite Stunde der Datei.
const TEN: i64 = 1_796_292_000;

fn meters(value: f64) -> AltitudeAmsl {
    AltitudeAmsl::from_m(value).unwrap()
}

/// WX-004: Die echte Antwort wird ganz gelesen: drei Orte, zehn
/// Druckflächen, sieben Stunden.
#[test]
fn wx_004_reads_the_real_answer() {
    let winds = WindsAloft::parse(&fixture()).unwrap();
    assert_eq!(winds.columns.len(), 3);
    assert_eq!(
        winds.time_span(),
        Some((
            UnixTime::from_seconds(TEN - 3600),
            UnixTime::from_seconds(TEN + 5 * 3600)
        ))
    );
    for column in &winds.columns {
        assert_eq!(
            column.pressures_hpa(),
            vec![1000, 975, 950, 925, 900, 850, 800, 700, 600, 500]
        );
    }
    // Der erste Ort ist der Gitterpunkt des Modells neben dem verlangten
    // Punkt 51,980° N 13,262° E, mit seiner Geländehöhe.
    let first = &winds.columns[0];
    assert!((first.latitude - 51.973_595).abs() < 1e-6);
    assert!((first.longitude - 13.273_244).abs() < 1e-6);
    assert!((first.elevation_m - 119.0).abs() < 1e-9);
}

/// WX-004: Der Wind in einer Höhe, von Hand aus den Zahlen der Datei für
/// den ersten Ort um 10:00 UTC:
///
/// | Fläche | Höhe | Wind |
/// | --- | --- | --- |
/// | 925 hPa | 922,51 m | 314° 8,9 kt |
/// | 900 hPa | 1146,85 m | 317° 9,6 kt |
/// | 500 hPa | 5748 m | 282° 25,8 kt |
///
/// Auf der Fläche gilt ihr Wind. In der Mitte zwischen 925 und 900 hPa
/// (1034,68 m) ist es das Mittel der Komponenten: 315,56° mit 9,247 kt.
#[test]
fn wx_004_wind_at_altitude_by_hand() {
    let winds = WindsAloft::parse(&fixture()).unwrap();
    let column = &winds.columns[0];
    let at = UnixTime::from_seconds(TEN);

    let on_level = column.wind_at(meters(1146.85), at).unwrap();
    assert!((on_level.speed.as_kt() - 9.6).abs() < 0.01, "{on_level:?}");
    assert!(
        (on_level.from.as_degrees() - 317.0).abs() < 0.05,
        "{on_level:?}"
    );

    let between = column.wind_at(meters(1034.68), at).unwrap();
    assert!((between.speed.as_kt() - 9.247).abs() < 0.01, "{between:?}");
    assert!(
        (between.from.as_degrees() - 315.56).abs() < 0.05,
        "{between:?}"
    );

    let top = column.wind_at(meters(5748.0), at).unwrap();
    assert!((top.speed.as_kt() - 25.8).abs() < 0.01, "{top:?}");
    // Darüber nennt die Datei nichts, und davor und danach auch nicht.
    assert_eq!(column.wind_at(meters(5800.0), at), Err(AloftGap::AboveTop));
    assert_eq!(
        column.wind_at(meters(1000.0), UnixTime::from_seconds(TEN - 3601)),
        Err(AloftGap::OutsideTime)
    );
    assert_eq!(
        column.wind_at(meters(1000.0), UnixTime::from_seconds(TEN + 5 * 3600 + 1)),
        Err(AloftGap::OutsideTime)
    );
}
