//! Nachweise für GEO-001 (Distanz und Peilung) und GEO-002 (Missweisung) in
//! `docs/parity.md`.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Lcg, assert_close, course_difference, json, latlon, ll, number};
use ofd_geo::{DecimalYear, GeoError, LatLon, MagneticModel, bearing, direct, distance, inverse};
use ofd_units::{AltitudeAmsl, Distance, TrueCourse};

// ---------------------------------------------------------------------------
// GEO-001 Großkreisdistanz und Peilung
// ---------------------------------------------------------------------------

/// GEO-001: Distanz stimmt auf 1 m, Kurse auf 0,01° mit GeographicLib überein.
#[test]
fn geo_001_matches_geographiclib() {
    let fixture = json(fixture!("geodesic-geographiclib.json"));
    let cases = fixture["cases"].as_array().unwrap();
    assert!(cases.len() >= 200, "nur {} Fälle", cases.len());

    let mut worst_distance: f64 = 0.0;
    let mut worst_course: f64 = 0.0;
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let line = inverse(latlon(&case["from"]), latlon(&case["to"])).unwrap();

        let distance_error = (line.distance.as_m() - number(&case["distance_m"])).abs();
        let initial_error = course_difference(
            line.initial_course.as_degrees(),
            number(&case["initial_course_deg"]),
        );
        let final_error = course_difference(
            line.final_course.as_degrees(),
            number(&case["final_course_deg"]),
        );
        assert!(
            distance_error <= 1.0,
            "{name}: Distanz weicht {distance_error} m ab"
        );
        assert!(
            initial_error <= 0.01,
            "{name}: Anfangskurs weicht {initial_error}° ab"
        );
        assert!(
            final_error <= 0.01,
            "{name}: Endkurs weicht {final_error}° ab"
        );
        worst_distance = worst_distance.max(distance_error);
        worst_course = worst_course.max(initial_error).max(final_error);
    }
    // Die tatsächliche Übereinstimmung ist viel besser als gefordert; fällt
    // sie darunter, hat sich an der Rechnung etwas geändert.
    assert!(
        worst_distance < 1e-6,
        "größte Abweichung {worst_distance} m"
    );
    assert!(worst_course < 1e-9, "größte Abweichung {worst_course}°");
}

/// GEO-001: Bekannte Größen. Eine Bogenminute Breite ist rund eine Seemeile,
/// ein Viertel des Äquators ist 10 018,754 km lang.
#[test]
fn geo_001_known_values() {
    let minute = distance(ll(50.0, 8.0), ll(50.0 + 1.0 / 60.0, 8.0)).unwrap();
    assert_close(minute.as_nm(), 1.0, 0.002, "Bogenminute bei 50° Nord");

    let quarter = distance(ll(0.0, 0.0), ll(0.0, 90.0)).unwrap();
    assert_close(quarter.as_m(), 10_018_754.171, 0.01, "Viertel des Äquators");

    assert_close(
        bearing(ll(50.0, 8.0), ll(51.0, 8.0)).unwrap().as_degrees(),
        0.0,
        1e-9,
        "nach Norden",
    );
    assert_close(
        bearing(ll(51.0, 8.0), ll(50.0, 8.0)).unwrap().as_degrees(),
        180.0,
        1e-9,
        "nach Süden",
    );
    assert_close(
        bearing(ll(0.0, 8.0), ll(0.0, 9.0)).unwrap().as_degrees(),
        90.0,
        1e-9,
        "nach Osten",
    );
    assert_close(
        bearing(ll(0.0, 9.0), ll(0.0, 8.0)).unwrap().as_degrees(),
        270.0,
        1e-9,
        "nach Westen",
    );
}

/// GEO-001: Auf einem Breitenkreis nach Osten beginnt die kürzeste Verbindung
/// nördlich von Ost und endet südlich davon (Meridiankonvergenz).
#[test]
fn geo_001_course_changes_along_the_way() {
    let line = inverse(ll(52.0, 7.0), ll(52.0, 14.0)).unwrap();
    assert!(line.initial_course.as_degrees() < 90.0);
    assert!(line.final_course.as_degrees() > 90.0);
    let sum = line.initial_course.as_degrees() + line.final_course.as_degrees();
    assert_close(sum, 180.0, 1e-6, "symmetrisch um Ost");
}

/// GEO-001: Kurs und Strecke führen zum Ziel zurück, das die Umkehrrechnung
/// geliefert hat.
#[test]
fn geo_001_direct_inverts_inverse() {
    let mut rng = Lcg(1);
    for _ in 0..2_000 {
        let from = ll(rng.range(46.0, 56.0), rng.range(4.0, 16.0));
        let course = TrueCourse::from_degrees(rng.range(0.0, 360.0)).unwrap();
        let length = Distance::from_nm(rng.range(0.1, 400.0)).unwrap();
        let to = direct(from, course, length).unwrap();
        let line = inverse(from, to).unwrap();
        assert_close(line.distance.as_m(), length.as_m(), 1e-6, "Strecke");
        assert!(course.turn_to(line.initial_course).abs() < 1e-7);
    }
}

/// GEO-001: Über die Datumsgrenze und um die Erde bleibt die Länge im
/// zulässigen Bereich.
#[test]
fn geo_001_direct_wraps_longitude() {
    let east = TrueCourse::from_degrees(90.0).unwrap();
    let west = TrueCourse::from_degrees(270.0).unwrap();
    for (start, course) in [
        (ll(0.0, 179.0), east),
        (ll(0.0, -179.0), west),
        (ll(60.0, 170.0), east),
    ] {
        let mut position = start;
        for _ in 0..50 {
            position = direct(position, course, Distance::from_km(900.0).unwrap()).unwrap();
            assert!((-180.0..=180.0).contains(&position.lon()));
        }
    }
    let crossed = direct(ll(0.0, 179.5), east, Distance::from_km(111.0).unwrap()).unwrap();
    assert!(crossed.lon() < -179.0, "{crossed}");
}

/// GEO-001: Derselbe Punkt hat Distanz null, ungültige Koordinaten werden
/// abgelehnt.
#[test]
fn geo_001_degenerate_and_invalid_input() {
    let here = ll(52.0, 13.0);
    assert_eq!(distance(here, here).unwrap().as_m(), 0.0);
    let same = direct(here, TrueCourse::NORTH, Distance::ZERO).unwrap();
    assert_close(same.lat(), 52.0, 1e-12, "Breite");
    assert_close(same.lon(), 13.0, 1e-12, "Länge");

    for (lat, lon) in [
        (91.0, 0.0),
        (-90.1, 0.0),
        (0.0, 180.1),
        (0.0, -181.0),
        (f64::NAN, 0.0),
        (0.0, f64::INFINITY),
        (13.4, 520.0),
    ] {
        assert!(
            matches!(
                LatLon::new(lat, lon),
                Err(GeoError::InvalidCoordinate { .. })
            ),
            "{lat}, {lon}"
        );
    }
    assert!(LatLon::new(90.0, 180.0).is_ok());
    assert!(LatLon::new(-90.0, -180.0).is_ok());
    assert_eq!(ll(52.5, 13.25).to_string(), "52.50000°N 13.25000°E");
    assert_eq!(ll(-33.5, -70.25).to_string(), "33.50000°S 70.25000°W");
}

// ---------------------------------------------------------------------------
// GEO-002 Missweisung
// ---------------------------------------------------------------------------

/// GEO-002: Für Orte in Deutschland weicht die Missweisung höchstens 0,1° vom
/// NOAA-Rechner ab.
#[test]
fn geo_002_matches_noaa_calculator_in_germany() {
    let model = MagneticModel::wmm2025().unwrap();
    let fixture = json(fixture!("magvar-noaa-de.json"));
    let cases = fixture["cases"].as_array().unwrap();
    assert!(cases.len() >= 40, "nur {} Fälle", cases.len());

    let mut worst: f64 = 0.0;
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let date = &case["date"];
        let year = date[0].as_i64().unwrap() as i32;
        let month = date[1].as_u64().unwrap() as u32;
        let day = date[2].as_u64().unwrap() as u32;
        let decimal_year = DecimalYear::from_ymd(year, month, day).unwrap();
        assert_close(
            decimal_year.value(),
            number(&case["decimal_year"]),
            0.002,
            "Dezimaljahr",
        );
        assert_eq!(number(&case["elevation_km"]), 0.0);

        let variation = model
            .variation(
                latlon(&case["position"]),
                AltitudeAmsl::SEA_LEVEL,
                decimal_year,
            )
            .unwrap();
        let error = (variation.as_degrees_east() - number(&case["declination_deg_east"])).abs();
        assert!(
            error <= 0.1,
            "{name} {year}-{month}-{day}: Abweichung {error}°"
        );
        worst = worst.max(error);
    }
    // Tatsächlich stimmen die Werte auf wenige Tausendstel Grad überein.
    assert!(worst < 0.01, "größte Abweichung {worst}°");
}

/// GEO-002: Die amtlichen Prüfwerte zum WMM2025 (weltweit, 2025.0 bis 2029.5,
/// bis 98 km Höhe) werden getroffen: Feldkomponenten auf 0,05 nT, Missweisung
/// auf die veröffentlichten zwei Nachkommastellen.
#[test]
fn geo_002_matches_official_wmm_test_values() {
    let model = MagneticModel::wmm2025().unwrap();
    let mut rows = 0;
    let mut with_variation = 0;
    for line in fixture!("wmm2025-testvalues.txt").lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let fields: Vec<f64> = line
            .split_whitespace()
            .map(|field| field.parse().unwrap())
            .collect();
        let (year, height_km, lat, lon) = (fields[0], fields[1], fields[2], fields[3]);
        let (declination, north, east, down) = (fields[4], fields[7], fields[8], fields[9]);
        let what = format!("{year} {height_km} km {lat} {lon}");

        let field = model
            .field(
                ll(lat, lon),
                AltitudeAmsl::from_m(height_km * 1000.0).unwrap(),
                DecimalYear::new(year).unwrap(),
            )
            .unwrap();
        assert_close(field.north_nt, north, 0.05, &format!("{what}: Nord"));
        assert_close(field.east_nt, east, 0.05, &format!("{what}: Ost"));
        assert_close(field.down_nt, down, 0.05, &format!("{what}: unten"));
        assert_close(
            field.horizontal_nt(),
            fields[6],
            0.05,
            &format!("{what}: H"),
        );

        match field.variation() {
            Ok(variation) => {
                assert_close(
                    variation.as_degrees_east(),
                    declination,
                    0.005 + 1e-9,
                    &format!("{what}: Missweisung"),
                );
                with_variation += 1;
            }
            Err(err) => {
                assert_eq!(err, GeoError::MagneticVariationUnreliable);
                assert!(fields[6] < 2000.0, "{what}: H = {} nT", fields[6]);
            }
        }
        rows += 1;
    }
    assert_eq!(rows, 100);
    assert!(with_variation >= 95, "{with_variation}");
}

/// GEO-002: Größenordnung und Richtung in Deutschland Ende 2026: wenige Grad
/// Ost, im Osten mehr als im Westen, und von Jahr zu Jahr zunehmend.
#[test]
fn geo_002_plausible_for_germany() {
    let model = MagneticModel::wmm2025().unwrap();
    let date = DecimalYear::from_ymd(2026, 11, 28).unwrap();
    let at = |lat, lon, when| {
        model
            .variation(ll(lat, lon), AltitudeAmsl::SEA_LEVEL, when)
            .unwrap()
            .as_degrees_east()
    };
    let west = at(50.9, 6.1, date);
    let east = at(51.2, 14.9, date);
    assert!((1.0..5.0).contains(&west), "Aachen {west}");
    assert!((4.0..8.0).contains(&east), "Görlitz {east}");
    assert!(east > west);
    let later = at(51.2, 14.9, DecimalYear::from_ymd(2028, 11, 28).unwrap());
    assert!(later > east);

    // Die Flughöhe ändert die Missweisung praktisch nicht.
    let high = model
        .variation(
            ll(51.2, 14.9),
            AltitudeAmsl::from_ft(10_000.0).unwrap(),
            date,
        )
        .unwrap()
        .as_degrees_east();
    assert_close(high, east, 0.01, "in FL100");
}

/// GEO-002: Name und Gültigkeit des Modells sind abrufbar, außerhalb der
/// Gültigkeit gibt es keinen Wert.
#[test]
fn geo_002_model_validity_is_enforced() {
    let model = MagneticModel::wmm2025().unwrap();
    assert_eq!(model.name(), "WMM-2025");
    assert_eq!(model.valid_from().value(), 2025.0);
    assert_eq!(model.valid_until().value(), 2030.0);

    let here = ll(52.0, 13.0);
    for year in [2024.99, 2030.01, 1999.0, 2100.0] {
        let result = model.variation(
            here,
            AltitudeAmsl::SEA_LEVEL,
            DecimalYear::new(year).unwrap(),
        );
        assert!(
            matches!(result, Err(GeoError::MagneticModelOutOfDate { .. })),
            "{year}: {result:?}"
        );
    }
    for year in [2025.0, 2030.0] {
        assert!(
            model
                .variation(
                    here,
                    AltitudeAmsl::SEA_LEVEL,
                    DecimalYear::new(year).unwrap()
                )
                .is_ok()
        );
    }
}

/// GEO-002: An den Polen und am Magnetpol gibt es keine Missweisung.
#[test]
fn geo_002_unreliable_near_poles() {
    let model = MagneticModel::wmm2025().unwrap();
    let date = DecimalYear::new(2026.0).unwrap();
    for position in [ll(90.0, 0.0), ll(-90.0, 0.0), ll(89.995, 100.0)] {
        assert_eq!(
            model.variation(position, AltitudeAmsl::SEA_LEVEL, date),
            Err(GeoError::MagneticVariationUnreliable)
        );
    }
    // Nahe am magnetischen Nordpol (2025 bei etwa 86° N, 139° O) steht das
    // Feld fast senkrecht.
    let near_dip_pole = model
        .field(ll(85.8, 139.0), AltitudeAmsl::SEA_LEVEL, date)
        .unwrap();
    assert!(
        near_dip_pole.horizontal_nt() < 2000.0,
        "{}",
        near_dip_pole.horizontal_nt()
    );
    assert_eq!(
        near_dip_pole.variation(),
        Err(GeoError::MagneticVariationUnreliable)
    );
}

/// GEO-002: Kalenderdatum als Dezimaljahr.
#[test]
fn geo_002_decimal_year() {
    assert_eq!(DecimalYear::from_ymd(2026, 1, 1).unwrap().value(), 2026.0);
    assert_close(
        DecimalYear::from_ymd(2026, 7, 2).unwrap().value(),
        2026.0 + 182.0 / 365.0,
        1e-12,
        "2. Juli",
    );
    assert_close(
        DecimalYear::from_ymd(2028, 12, 31).unwrap().value(),
        2028.0 + 365.0 / 366.0,
        1e-12,
        "Schaltjahr",
    );
    assert!(DecimalYear::from_ymd(2028, 2, 29).is_ok());
    assert!(DecimalYear::from_ymd(2100, 2, 29).is_err());
    assert!(DecimalYear::from_ymd(2000, 2, 29).is_ok());
    for (year, month, day) in [
        (2026, 2, 29),
        (2026, 0, 1),
        (2026, 13, 1),
        (2026, 4, 31),
        (2026, 1, 0),
    ] {
        assert_eq!(
            DecimalYear::from_ymd(year, month, day),
            Err(GeoError::InvalidDate)
        );
    }
    assert_eq!(DecimalYear::new(f64::NAN), Err(GeoError::InvalidDate));
    assert!(DecimalYear::new(2026.5).unwrap() > DecimalYear::new(2026.0).unwrap());
}
