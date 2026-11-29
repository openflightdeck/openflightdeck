//! Nachweis für GEO-004 in `docs/parity.md`: Schnitt Route–Luftraum gegen 20
//! unabhängig gerechnete Fälle aus `fixtures/geo/route-airspace.json`.
//!
//! Die Fälle sind erfunden und von keinem Menschen gegen eine Karte geprüft
//! (`human_verified: false`). Sie weisen nach, dass die Rechnung stimmt, nicht,
//! dass echte Lufträume stimmen.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{json, latlon, number};
use ofd_geo::{ArcDirection, BoundaryElement, Ring, Traversal, TraversalPoint, distance};
use ofd_units::Distance;
use serde_json::Value;

/// Geforderte Genauigkeit laut Akzeptanzkriterium.
const REQUIRED_M: f64 = 50.0;
/// Erwartete Genauigkeit: Sehnen statt Bögen (1 m) und Kugel statt Ellipsoid
/// (Zentimeter), bei flachen Schnitten entlang der Route etwas vergrößert.
const EXPECTED_M: f64 = 5.0;

fn boundary(value: &Value) -> Ring {
    if let Some(circle) = value.get("circle") {
        let radius = Distance::from_m(number(&circle["radius_m"])).unwrap();
        return Ring::circle(latlon(&circle["center"]), radius).unwrap();
    }
    let elements: Vec<BoundaryElement> = value["elements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|element| {
            if let Some(point) = element.get("point") {
                BoundaryElement::Point(latlon(point))
            } else {
                let arc = &element["arc"];
                BoundaryElement::Arc {
                    center: latlon(&arc["center"]),
                    start: latlon(&arc["start"]),
                    end: latlon(&arc["end"]),
                    direction: match arc["direction"].as_str().unwrap() {
                        "cw" => ArcDirection::Clockwise,
                        "ccw" => ArcDirection::CounterClockwise,
                        other => panic!("unbekannter Drehsinn {other}"),
                    },
                }
            }
        })
        .collect();
    Ring::from_elements(&elements).unwrap()
}

/// Vergleicht einen Punkt mit der Erwartung und liefert die größte Abweichung
/// in Metern (Lage oder Strecke ab Routenbeginn).
fn compare(name: &str, which: &str, actual: &TraversalPoint, expected: &Value) -> f64 {
    assert_eq!(
        actual.crosses_boundary,
        expected["crosses_boundary"].as_bool().unwrap(),
        "{name}: {which} kreuzt die Grenze?"
    );
    assert_eq!(
        actual.leg as u64,
        expected["leg"].as_u64().unwrap(),
        "{name}: {which} auf welchem Leg?"
    );
    let off_position = distance(actual.position, latlon(&expected["position"]))
        .unwrap()
        .as_m();
    let off_distance = (actual.distance.as_m() - number(&expected["distance_m"])).abs();
    let worst = off_position.max(off_distance);
    assert!(
        worst <= REQUIRED_M,
        "{name}: {which} weicht {off_position:.2} m in der Lage und {off_distance:.2} m in der Strecke ab"
    );
    worst
}

/// GEO-004: 20 Fixture-Fälle liefern Eintritts- und Austrittspunkte auf 50 m
/// genau.
#[test]
fn geo_004_route_airspace_fixtures() {
    let fixture = json(fixture!("route-airspace.json"));
    assert_eq!(fixture["id"], "GEO-004");
    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 20);

    let mut worst: f64 = 0.0;
    let mut points = 0;
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let ring = boundary(&case["boundary"]);
        let route: Vec<_> = case["route"]
            .as_array()
            .unwrap()
            .iter()
            .map(latlon)
            .collect();
        let actual: Vec<Traversal> = ring.traversals(&route).unwrap();
        let expected = case["traversals"].as_array().unwrap();
        assert_eq!(actual.len(), expected.len(), "{name}: Zahl der Abschnitte");

        for (got, want) in actual.iter().zip(expected) {
            worst = worst.max(compare(name, "Eintritt", &got.entry, &want["entry"]));
            worst = worst.max(compare(name, "Austritt", &got.exit, &want["exit"]));
            points += 2;
            let length = number(&want["exit"]["distance_m"]) - number(&want["entry"]["distance_m"]);
            assert!(
                (got.length().as_m() - length).abs() <= 2.0 * REQUIRED_M,
                "{name}: Länge"
            );
        }
    }
    assert!(points >= 40, "nur {points} Punkte verglichen");
    assert!(
        worst <= EXPECTED_M,
        "größte Abweichung {worst:.2} m, erwartet höchstens {EXPECTED_M} m"
    );
}

/// GEO-004: Die Fixture-Datei ist als ungeprüft markiert. Erst ein Mensch
/// setzt `human_verified`, und zwar für Fälle mit Quelle und Stand.
#[test]
fn geo_004_fixtures_are_not_marked_verified_by_default() {
    let fixture = json(fixture!("route-airspace.json"));
    assert_eq!(fixture["human_verified"], false);
}

/// GEO-004: 20 Fälle mit echten Lufträumen und Flugplätzen in Deutschland
/// (openAIP, Stand 28.11.2026) liefern Eintritts- und Austrittspunkte auf
/// 50 m genau gegenüber der unabhängigen Rechnung.
///
/// Ob die Lufträume selbst stimmen, prüft ein Mensch gegen die ICAO-Karte;
/// der Stand dieser Prüfung steht in der Fixture-Datei.
#[test]
fn geo_004_real_airspaces_in_germany() {
    let fixture = json(fixture!("route-airspace-de.json"));
    assert_eq!(fixture["id"], "GEO-004");
    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 20);

    let mut worst: f64 = 0.0;
    let mut kinds = std::collections::BTreeSet::new();
    for case in cases {
        let name = case["name"].as_str().unwrap();
        kinds.insert(case["airspace"]["kind"].as_str().unwrap());
        let ring = boundary(&case["boundary"]);
        let route: Vec<_> = case["route"]
            .as_array()
            .unwrap()
            .iter()
            .map(latlon)
            .collect();
        let actual: Vec<Traversal> = ring.traversals(&route).unwrap();
        let expected = case["traversals"].as_array().unwrap();
        assert!(
            !expected.is_empty(),
            "{name}: Route kreuzt den Luftraum nicht"
        );
        assert_eq!(actual.len(), expected.len(), "{name}: Zahl der Abschnitte");
        for (got, want) in actual.iter().zip(expected) {
            worst = worst.max(compare(name, "Eintritt", &got.entry, &want["entry"]));
            worst = worst.max(compare(name, "Austritt", &got.exit, &want["exit"]));
        }
    }
    // Kontrollzonen, RMZ, TMZ, Beschränkungsgebiete und Nahverkehrsbereiche.
    assert_eq!(kinds.len(), 5, "{kinds:?}");
    // Vielecke ohne Bögen: Hier bleibt nur der Unterschied zwischen Kugel und
    // Ellipsoid, also Zentimeter.
    assert!(worst <= 0.5, "größte Abweichung {worst:.3} m");
}
