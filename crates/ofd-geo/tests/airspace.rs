//! Nachweise für GEO-003 (Punkt in Luftraum), weitere Fälle zu GEO-004
//! (Schnitt Route–Luftraum) und GEO-005 (Vertikalprofil) in `docs/parity.md`.
//!
//! Alle Lufträume hier sind erfunden.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Lcg, assert_close, ll};
use ofd_geo::{
    ARC_TOLERANCE_M, AirspaceVolume, ArcDirection, BoundaryElement, GeoError, LatLon, Ring,
    VerticalBounds, VerticalDatum, VerticalLimit, bearing, direct, distance, inverse,
    vertical_profile,
};
use ofd_units::{AltitudeAmsl, Distance, FlightLevel, HeightAgl, Qnh, TrueCourse};

fn nm(value: f64) -> Distance {
    Distance::from_nm(value).unwrap()
}

fn m(value: f64) -> Distance {
    Distance::from_m(value).unwrap()
}

fn course(degrees: f64) -> TrueCourse {
    TrueCourse::from_degrees(degrees).unwrap()
}

fn amsl(feet: f64) -> AltitudeAmsl {
    AltitudeAmsl::from_ft(feet).unwrap()
}

fn agl(feet: f64) -> HeightAgl {
    HeightAgl::from_ft(feet).unwrap()
}

/// Punkt `distance` von `from` in Richtung `degrees`.
fn offset(from: LatLon, degrees: f64, by: Distance) -> LatLon {
    direct(from, course(degrees), by).unwrap()
}

/// Rechteck um `center`: 12 NM in Ost-West-Richtung, 7 NM in Nord-Süd-Richtung.
fn rectangle(center: LatLon) -> Vec<LatLon> {
    let east = offset(center, 90.0, nm(6.0));
    let west = offset(center, 270.0, nm(6.0));
    vec![
        offset(east, 0.0, nm(3.5)),
        offset(east, 180.0, nm(3.5)),
        offset(west, 180.0, nm(3.5)),
        offset(west, 0.0, nm(3.5)),
    ]
}

fn standard_datum() -> VerticalDatum {
    VerticalDatum {
        qnh: Qnh::STANDARD,
        terrain_elevation: None,
    }
}

const CENTER: (f64, f64) = (52.4, 13.5);

fn center() -> LatLon {
    ll(CENTER.0, CENTER.1)
}

// ---------------------------------------------------------------------------
// GEO-003 Punkt in Luftraum: seitlich
// ---------------------------------------------------------------------------

/// GEO-003: Vieleck, innen und außen, Rand und Ecken zählen zur Fläche.
#[test]
fn geo_003_polygon_inside_outside_boundary() {
    let corners = rectangle(center());
    let ring = Ring::polygon(&corners).unwrap();

    assert!(ring.contains(center()));
    assert!(ring.contains(offset(center(), 90.0, nm(5.9))));
    assert!(!ring.contains(offset(center(), 90.0, nm(6.1))));
    assert!(ring.contains(offset(center(), 0.0, nm(3.4))));
    assert!(!ring.contains(offset(center(), 0.0, nm(3.6))));
    assert!(!ring.contains(offset(center(), 45.0, nm(20.0))));

    // Ecken und Punkte auf den Kanten gehören dazu.
    for (index, corner) in corners.iter().enumerate() {
        assert!(ring.contains(*corner), "Ecke {index}");
        let next = corners[(index + 1) % corners.len()];
        let line = inverse(*corner, next).unwrap();
        for fraction in [0.1, 0.5, 0.9] {
            let on_edge = direct(
                *corner,
                line.initial_course,
                line.distance.scaled(fraction).unwrap(),
            )
            .unwrap();
            assert!(ring.contains(on_edge), "Kante {index} bei {fraction}");
        }
    }
}

/// GEO-003: Die Umlaufrichtung und eine wiederholte erste Ecke ändern nichts.
#[test]
fn geo_003_winding_and_closing_vertex_do_not_matter() {
    let corners = rectangle(center());
    let mut reversed = corners.clone();
    reversed.reverse();
    let mut closed = corners.clone();
    closed.push(corners[0]);
    let mut doubled = corners.clone();
    doubled.insert(1, corners[0]);

    let reference = Ring::polygon(&corners).unwrap();
    assert_eq!(
        reference.vertices().len(),
        Ring::polygon(&closed).unwrap().vertices().len()
    );
    assert_eq!(
        reference.vertices().len(),
        Ring::polygon(&doubled).unwrap().vertices().len()
    );

    let mut rng = Lcg(31);
    for _ in 0..2_000 {
        let probe = offset(center(), rng.range(0.0, 360.0), nm(rng.range(0.0, 12.0)));
        let expected = reference.contains(probe);
        assert_eq!(Ring::polygon(&reversed).unwrap().contains(probe), expected);
        assert_eq!(Ring::polygon(&closed).unwrap().contains(probe), expected);
        assert_eq!(Ring::polygon(&doubled).unwrap().contains(probe), expected);
    }
}

/// GEO-003: Einspringende Ecke. Der Raum zwischen den Schenkeln eines L liegt
/// außen.
#[test]
fn geo_003_concave_polygon() {
    let origin = center();
    let north = |p, by| offset(p, 0.0, nm(by));
    let east = |p, by| offset(p, 90.0, nm(by));
    let corners = [
        origin,
        north(origin, 12.0),
        east(north(origin, 12.0), 4.0),
        east(north(origin, 4.0), 4.0),
        east(north(origin, 4.0), 12.0),
        east(origin, 12.0),
    ];
    let ring = Ring::polygon(&corners).unwrap();
    assert!(ring.contains(east(north(origin, 2.0), 2.0)));
    assert!(ring.contains(east(north(origin, 10.0), 2.0)));
    assert!(ring.contains(east(north(origin, 2.0), 10.0)));
    assert!(!ring.contains(east(north(origin, 8.0), 8.0)));
    assert!(!ring.contains(east(north(origin, 5.0), 5.0)));
    assert!(ring.contains(east(north(origin, 3.9), 3.9)));
}

/// GEO-003: Kreis. Punkte 2 m innerhalb des Radius liegen innen, 1 m
/// außerhalb liegen außen, rundum.
#[test]
fn geo_003_circle() {
    for radius_nm in [0.5, 2.0, 5.0, 10.0, 30.0] {
        let radius = nm(radius_nm);
        let ring = Ring::circle(center(), radius).unwrap();
        assert!(ring.contains(center()));
        let mut azimuth = 0.0;
        while azimuth < 360.0 {
            let inside = offset(center(), azimuth, radius - m(ARC_TOLERANCE_M + 1.0));
            let outside = offset(center(), azimuth, radius + m(1.0));
            assert!(ring.contains(inside), "{radius_nm} NM, {azimuth}° innen");
            assert!(!ring.contains(outside), "{radius_nm} NM, {azimuth}° außen");
            azimuth += 0.37;
        }
        // Jede Ecke der Zerlegung liegt genau auf dem Kreis.
        for vertex in ring.vertices() {
            let off = (distance(center(), *vertex).unwrap().as_m() - radius.as_m()).abs();
            assert!(off < 1e-6, "{off}");
        }
    }
}

/// GEO-003: Kreisbögen. Rechteck mit runden Enden: Die Rundung gehört dazu,
/// die Ecken des umschließenden Rechtecks nicht.
#[test]
fn geo_003_arcs_clockwise() {
    let end_east = offset(center(), 90.0, nm(5.0));
    let end_west = offset(center(), 270.0, nm(5.0));
    let ring = Ring::from_elements(&[
        BoundaryElement::Arc {
            center: end_east,
            start: offset(end_east, 0.0, nm(3.0)),
            end: offset(end_east, 180.0, nm(3.0)),
            direction: ArcDirection::Clockwise,
        },
        BoundaryElement::Arc {
            center: end_west,
            start: offset(end_west, 180.0, nm(3.0)),
            end: offset(end_west, 0.0, nm(3.0)),
            direction: ArcDirection::Clockwise,
        },
    ])
    .unwrap();

    assert!(ring.contains(center()));
    // In der östlichen Rundung, kurz vor dem Bogen und kurz dahinter.
    assert!(ring.contains(offset(end_east, 90.0, nm(3.0) - m(3.0))));
    assert!(!ring.contains(offset(end_east, 90.0, nm(3.0) + m(3.0))));
    assert!(ring.contains(offset(end_east, 45.0, nm(3.0) - m(3.0))));
    assert!(!ring.contains(offset(end_east, 45.0, nm(3.0) + m(3.0))));
    assert!(ring.contains(offset(end_west, 270.0, nm(2.9))));
    assert!(!ring.contains(offset(end_west, 270.0, nm(3.1))));
    // Die Ecke des umschließenden Rechtecks liegt außerhalb der Rundung.
    assert!(!ring.contains(offset(offset(end_east, 90.0, nm(2.9)), 0.0, nm(2.9))));
    // Die geraden Seiten liegen 3 NM nördlich und südlich der Achse.
    assert!(ring.contains(offset(center(), 0.0, nm(2.95))));
    assert!(!ring.contains(offset(center(), 0.0, nm(3.05))));
}

/// GEO-003: Der Drehsinn eines Bogens entscheidet, ob er nach außen wölbt
/// oder eine Bucht ausschneidet.
#[test]
fn geo_003_arc_direction_matters() {
    let corners = rectangle(center());
    let bite_center = offset(center(), 0.0, nm(3.5));
    let build = |direction| {
        Ring::from_elements(&[
            BoundaryElement::Point(corners[1]),
            BoundaryElement::Point(corners[2]),
            BoundaryElement::Point(corners[3]),
            // Auf der Nordkante von West nach Ost, mit einem Halbkreis dazwischen.
            BoundaryElement::Arc {
                center: bite_center,
                start: offset(bite_center, 270.0, nm(2.0)),
                end: offset(bite_center, 90.0, nm(2.0)),
                direction,
            },
            BoundaryElement::Point(corners[0]),
        ])
        .unwrap()
    };
    // Von West nach Ost im Uhrzeigersinn läuft der Bogen über Norden: Beule.
    let bulge = build(ArcDirection::Clockwise);
    // Gegen den Uhrzeigersinn läuft er über Süden: Bucht.
    let bay = build(ArcDirection::CounterClockwise);

    let north_of_edge = offset(bite_center, 0.0, nm(1.0));
    let south_of_edge = offset(bite_center, 180.0, nm(1.0));
    assert!(bulge.contains(north_of_edge));
    assert!(bulge.contains(south_of_edge));
    assert!(!bay.contains(north_of_edge));
    assert!(!bay.contains(south_of_edge));
    assert!(bay.contains(offset(bite_center, 180.0, nm(2.1))));
    assert!(!bulge.contains(offset(bite_center, 0.0, nm(2.1))));
    assert!(bulge.contains(center()) && bay.contains(center()));
}

/// GEO-003: Gerundete Koordinaten am Bogen werden ausgeglichen, grobe
/// Widersprüche abgelehnt.
#[test]
fn geo_003_arc_radius_mismatch() {
    let arc = |end_radius: Distance| {
        Ring::from_elements(&[
            BoundaryElement::Point(center()),
            BoundaryElement::Arc {
                center: center(),
                start: offset(center(), 30.0, nm(8.0)),
                end: offset(center(), 120.0, end_radius),
                direction: ArcDirection::Clockwise,
            },
        ])
    };
    // 60 m Unterschied: wird linear ausgeglichen, der Bogen trifft beide Enden.
    let ring = arc(nm(8.0) + m(60.0)).unwrap();
    assert!(ring.contains(offset(center(), 75.0, nm(8.0) + m(20.0))));
    assert!(!ring.contains(offset(center(), 75.0, nm(8.0) + m(40.0))));
    assert!(ring.contains(offset(center(), 119.0, nm(8.0) + m(50.0))));

    assert!(matches!(
        arc(nm(8.5)),
        Err(GeoError::ArcRadiusMismatch { .. })
    ));
}

/// GEO-003: Lange Kanten sind Geodäten, keine geraden Linien in Breite und
/// Länge. In der Mitte einer 480 km langen Ost-West-Kante liegt die Geodäte
/// knapp 6 km nördlich des Breitenkreises.
#[test]
fn geo_003_long_edges_are_geodesics() {
    let (west, east) = (ll(52.0, 7.0), ll(52.0, 14.0));
    let ring = Ring::polygon(&[west, east, ll(50.0, 14.0), ll(50.0, 7.0)]).unwrap();

    let line = inverse(west, east).unwrap();
    let middle = direct(
        west,
        line.initial_course,
        line.distance.scaled(0.5).unwrap(),
    )
    .unwrap();
    assert!(middle.lat() > 52.03, "{middle}");
    let heading = bearing(middle, east).unwrap().as_degrees();
    assert!(ring.contains(offset(middle, heading + 90.0, m(5.0))));
    assert!(!ring.contains(offset(middle, heading - 90.0, m(5.0))));
    // Ein Punkt auf dem Breitenkreis 52° liegt in der Mitte klar innen.
    assert!(ring.contains(ll(52.0, 10.5)));
    assert!(ring.contains(ll(52.02, 10.5)));
    assert!(ring.contains(ll(52.04, 10.5)));
    assert!(!ring.contains(ll(52.06, 10.5)));
    // Lange Kanten wurden unterteilt.
    assert!(ring.vertices().len() > 50);
}

/// GEO-003: Weit entfernte Punkte liegen außen, auch auf der anderen Seite
/// der Erde.
#[test]
fn geo_003_far_away_points_are_outside() {
    let ring = Ring::polygon(&rectangle(center())).unwrap();
    let circle = Ring::circle(center(), nm(10.0)).unwrap();
    for probe in [
        ll(-CENTER.0, CENTER.1 - 180.0),
        ll(-52.0, -166.0),
        ll(0.0, 0.0),
        ll(90.0, 0.0),
        ll(-90.0, 0.0),
        ll(52.4, -166.5),
    ] {
        assert!(!ring.contains(probe), "{probe}");
        assert!(!circle.contains(probe), "{probe}");
    }
}

/// GEO-003: Unbrauchbare Grenzen werden abgelehnt.
#[test]
fn geo_003_invalid_boundaries() {
    let a = center();
    let b = offset(a, 90.0, nm(5.0));
    assert_eq!(
        Ring::polygon(&[]),
        Err(GeoError::TooFewVertices { count: 0 })
    );
    assert_eq!(
        Ring::polygon(&[a, b]),
        Err(GeoError::TooFewVertices { count: 2 })
    );
    // Hin und zurück auf derselben Linie umschließt keine Fläche.
    assert_eq!(Ring::polygon(&[a, b, a, b, a]), Err(GeoError::ZeroArea));
    let c = offset(a, 90.0, nm(9.0));
    assert_eq!(Ring::polygon(&[a, b, c, b]), Err(GeoError::ZeroArea));
    assert_eq!(
        Ring::polygon(&[a, a, a, a]),
        Err(GeoError::TooFewVertices { count: 1 })
    );

    assert!(matches!(
        Ring::circle(a, Distance::ZERO),
        Err(GeoError::InvalidRadius { .. })
    ));
    assert!(matches!(
        Ring::circle(a, m(-5.0)),
        Err(GeoError::InvalidRadius { .. })
    ));
    assert!(matches!(
        Ring::circle(a, nm(2000.0)),
        Err(GeoError::InvalidRadius { .. })
    ));

    let degenerate = Ring::from_elements(&[
        BoundaryElement::Point(a),
        BoundaryElement::Arc {
            center: a,
            start: b,
            end: b,
            direction: ArcDirection::Clockwise,
        },
    ]);
    assert_eq!(degenerate, Err(GeoError::DegenerateArc));

    let huge = Ring::polygon(&[
        ll(60.0, -30.0),
        ll(60.0, 40.0),
        ll(20.0, 40.0),
        ll(20.0, -30.0),
    ]);
    assert!(
        matches!(huge, Err(GeoError::BoundaryTooLarge { .. })),
        "{huge:?}"
    );
}

// ---------------------------------------------------------------------------
// GEO-003 Punkt in Luftraum: Höhe
// ---------------------------------------------------------------------------

fn volume(lower: VerticalLimit, upper: VerticalLimit) -> AirspaceVolume {
    AirspaceVolume::new(
        Ring::polygon(&rectangle(center())).unwrap(),
        VerticalBounds::new(lower, upper).unwrap(),
    )
}

/// GEO-003: Untergrenze GND, Obergrenze in ft AMSL. Beide Grenzen zählen dazu.
#[test]
fn geo_003_ground_to_amsl() {
    let ctr = volume(VerticalLimit::Ground, VerticalLimit::Amsl(amsl(2500.0)));
    let datum = standard_datum();
    let inside = center();
    for (feet, expected) in [
        (0.0, true),
        (150.0, true),
        (2499.0, true),
        (2500.0, true),
        (2501.0, false),
        (9000.0, false),
    ] {
        assert_eq!(
            ctr.contains(inside, amsl(feet), &datum),
            Ok(expected),
            "{feet} ft"
        );
    }
    // GND heißt: nach unten offen. Eine Höhe unter null (Platz unter dem
    // Meeresspiegel, GNSS-Fehler am Boden) liegt nicht „unter dem Luftraum“.
    assert_eq!(ctr.contains(inside, amsl(-200.0), &datum), Ok(true));
    // Seitlich außen spielt die Höhe keine Rolle.
    let outside = offset(center(), 0.0, nm(10.0));
    assert_eq!(ctr.contains(outside, amsl(1000.0), &datum), Ok(false));
    assert!(ctr.contains_lateral(inside) && !ctr.contains_lateral(outside));
    assert_eq!(ctr.vertical().to_string(), "GND bis 2500 ft AMSL");
}

/// GEO-003: Grenzen als Flugfläche hängen vom QNH ab.
#[test]
fn geo_003_flight_level_limits_depend_on_qnh() {
    let layer = volume(
        VerticalLimit::FlightLevel(FlightLevel::new(65)),
        VerticalLimit::FlightLevel(FlightLevel::new(100)),
    );
    let at = |feet: f64, hpa: f64| {
        let datum = VerticalDatum {
            qnh: Qnh::from_hpa(hpa).unwrap(),
            terrain_elevation: None,
        };
        layer.contains(center(), amsl(feet), &datum).unwrap()
    };
    // Standarddruck: FL065 ist 6500 ft, FL100 ist 10 000 ft.
    assert!(!at(6499.0, 1013.25));
    assert!(at(6500.0, 1013.25));
    assert!(at(10_000.0, 1013.25));
    assert!(!at(10_001.0, 1013.25));
    // Tiefdruck 993 hPa: Die Flächen liegen rund 550 ft tiefer.
    assert!(at(6000.0, 993.0));
    assert!(!at(5900.0, 993.0));
    assert!(!at(9500.0, 993.0));
    // Hochdruck 1033 hPa: Die Flächen liegen rund 530 ft höher.
    assert!(!at(6900.0, 1033.0));
    assert!(at(7100.0, 1033.0));
    assert!(at(10_400.0, 1033.0));
}

/// GEO-003: Grenzen in ft AGL brauchen die Geländehöhe; fehlt sie, gibt es
/// einen Fehler statt einer geratenen Antwort.
#[test]
fn geo_003_agl_limits_need_terrain() {
    let layer = volume(VerticalLimit::Agl(agl(1000.0)), VerticalLimit::Unlimited);
    let with_terrain = VerticalDatum {
        qnh: Qnh::STANDARD,
        terrain_elevation: Some(amsl(1500.0)),
    };
    assert_eq!(
        layer.contains(center(), amsl(2499.0), &with_terrain),
        Ok(false)
    );
    assert_eq!(
        layer.contains(center(), amsl(2500.0), &with_terrain),
        Ok(true)
    );
    assert_eq!(
        layer.contains(center(), amsl(60_000.0), &with_terrain),
        Ok(true)
    );

    let without = standard_datum();
    assert_eq!(
        layer.contains(center(), amsl(3000.0), &without),
        Err(GeoError::MissingTerrainElevation)
    );
    // Seitlich außen ist die Antwort auch ohne Gelände eindeutig.
    let outside = offset(center(), 0.0, nm(10.0));
    assert_eq!(layer.contains(outside, amsl(3000.0), &without), Ok(false));
}

/// GEO-003: Gemischte Bezüge, z.B. 1000 ft AGL bis FL100, und der Fall, dass
/// hohes Gelände die Untergrenze über die Obergrenze hebt.
#[test]
fn geo_003_mixed_references() {
    let bounds = VerticalBounds::new(
        VerticalLimit::Agl(agl(1000.0)),
        VerticalLimit::FlightLevel(FlightLevel::new(100)),
    )
    .unwrap();
    let datum = VerticalDatum {
        qnh: Qnh::from_hpa(1003.0).unwrap(),
        terrain_elevation: Some(amsl(800.0)),
    };
    let resolved = bounds.resolve(&datum).unwrap();
    assert_close(resolved.lower.unwrap().as_ft(), 1800.0, 1e-9, "Untergrenze");
    assert_close(
        resolved.upper.unwrap().as_ft(),
        10_000.0 - 281.0,
        3.0,
        "Obergrenze",
    );
    assert!(!resolved.is_empty());
    assert_eq!(bounds.contains(amsl(1799.0), &datum), Ok(false));
    assert_eq!(bounds.contains(amsl(1800.0), &datum), Ok(true));
    assert_eq!(bounds.to_string(), "1000 ft AGL bis FL100");
    assert_eq!(bounds.lower(), VerticalLimit::Agl(agl(1000.0)));
    assert_eq!(
        bounds.upper(),
        VerticalLimit::FlightLevel(FlightLevel::new(100))
    );

    let low_ceiling = VerticalBounds::new(
        VerticalLimit::Agl(agl(1000.0)),
        VerticalLimit::Amsl(amsl(4500.0)),
    )
    .unwrap();
    let mountain = VerticalDatum {
        qnh: Qnh::STANDARD,
        terrain_elevation: Some(amsl(5000.0)),
    };
    let empty = low_ceiling.resolve(&mountain).unwrap();
    assert!(empty.is_empty());
    for feet in [4000.0, 4500.0, 5500.0, 6000.0, 7000.0] {
        assert_eq!(
            low_ceiling.contains(amsl(feet), &mountain),
            Ok(false),
            "{feet}"
        );
    }

    let open = VerticalBounds::new(VerticalLimit::Ground, VerticalLimit::Unlimited).unwrap();
    let resolved = open.resolve(&standard_datum()).unwrap();
    assert!(resolved.lower.is_none() && resolved.upper.is_none() && !resolved.is_empty());
    assert_eq!(open.to_string(), "GND bis UNL");
}

/// GEO-003: Unsinnige Höhengrenzen werden abgelehnt.
#[test]
fn geo_003_invalid_vertical_bounds() {
    let invalid = |lower, upper| {
        matches!(
            VerticalBounds::new(lower, upper),
            Err(GeoError::InvalidVerticalBounds { .. })
        )
    };
    assert!(invalid(VerticalLimit::Unlimited, VerticalLimit::Unlimited));
    assert!(invalid(VerticalLimit::Ground, VerticalLimit::Ground));
    assert!(invalid(
        VerticalLimit::Amsl(amsl(2500.0)),
        VerticalLimit::Ground
    ));
    assert!(invalid(
        VerticalLimit::Amsl(amsl(2500.0)),
        VerticalLimit::Amsl(amsl(2500.0))
    ));
    assert!(invalid(
        VerticalLimit::Amsl(amsl(3500.0)),
        VerticalLimit::Amsl(amsl(2500.0))
    ));
    assert!(invalid(
        VerticalLimit::Agl(agl(1500.0)),
        VerticalLimit::Agl(agl(1000.0))
    ));
    assert!(invalid(
        VerticalLimit::FlightLevel(FlightLevel::new(100)),
        VerticalLimit::FlightLevel(FlightLevel::new(65))
    ));
    assert!(
        VerticalBounds::new(
            VerticalLimit::Amsl(amsl(2500.0)),
            VerticalLimit::FlightLevel(FlightLevel::new(10))
        )
        .is_ok()
    );
}

// ---------------------------------------------------------------------------
// GEO-004 Schnitt Route–Luftraum: Randfälle und Stimmigkeit
// ---------------------------------------------------------------------------

/// GEO-004: Durch einen Kreis genau durch die Mitte: Ein- und Austritt liegen
/// einen Radius vor und hinter dem Mittelpunkt.
#[test]
fn geo_004_circle_through_centre() {
    let ring = Ring::circle(center(), nm(5.0)).unwrap();
    let start = offset(center(), 250.0, nm(12.0));
    let end = offset(center(), 70.0, nm(12.0));
    let traversals = ring.traversals(&[start, center(), end]).unwrap();
    assert_eq!(traversals.len(), 1);
    let only = traversals[0];
    assert_close(only.entry.distance.as_nm(), 7.0, 0.002, "Eintritt");
    assert_close(only.exit.distance.as_nm(), 17.0, 0.002, "Austritt");
    assert_close(only.length().as_nm(), 10.0, 0.002, "Länge");
    assert_eq!((only.entry.leg, only.exit.leg), (0, 1));
    assert!(only.entry.crosses_boundary && only.exit.crosses_boundary);
    assert_close(
        distance(center(), only.entry.position).unwrap().as_nm(),
        5.0,
        0.002,
        "Eintritt auf dem Kreis",
    );
    assert_close(
        distance(center(), only.exit.position).unwrap().as_nm(),
        5.0,
        0.002,
        "Austritt auf dem Kreis",
    );
}

/// GEO-004: Die Rückrichtung liefert dieselben Punkte in umgekehrter Folge.
#[test]
fn geo_004_reverse_route_mirrors_result() {
    let ring = Ring::polygon(&rectangle(center())).unwrap();
    let route = [
        offset(center(), 250.0, nm(15.0)),
        offset(center(), 10.0, nm(1.0)),
        offset(center(), 40.0, nm(15.0)),
        offset(center(), 100.0, nm(2.0)),
    ];
    let mut reversed = route;
    reversed.reverse();
    let forward = ring.traversals(&route).unwrap();
    let backward = ring.traversals(&reversed).unwrap();
    assert_eq!(forward.len(), 2);
    assert_eq!(backward.len(), 2);
    let total: f64 = route
        .windows(2)
        .map(|pair| distance(pair[0], pair[1]).unwrap().as_m())
        .sum();
    for (there, back) in forward.iter().zip(backward.iter().rev()) {
        assert!(
            distance(there.entry.position, back.exit.position)
                .unwrap()
                .as_m()
                < 0.01
        );
        assert!(
            distance(there.exit.position, back.entry.position)
                .unwrap()
                .as_m()
                < 0.01
        );
        assert_close(
            there.entry.distance.as_m(),
            total - back.exit.distance.as_m(),
            0.01,
            "Strecke",
        );
        assert_eq!(there.entry.crosses_boundary, back.exit.crosses_boundary);
        assert_eq!(there.exit.crosses_boundary, back.entry.crosses_boundary);
    }
    // Die Route endet im Luftraum.
    assert!(!forward[1].exit.crosses_boundary);
    assert_close(
        forward[1].exit.distance.as_m(),
        total,
        1e-6,
        "Ende der Route",
    );
    assert_eq!(forward[1].exit.leg, 2);
    assert!(!backward[0].entry.crosses_boundary);
    assert_eq!(backward[0].entry.distance.as_m(), 0.0);
}

/// GEO-004: Abschnitte passen zu „Punkt in Fläche“. Für zufällige Routen durch
/// zufällige Vielecke und Kreise liegt jeder Punkt der Route genau dann in
/// einem Abschnitt, wenn er in der Fläche liegt.
#[test]
fn geo_004_traversals_agree_with_contains() {
    let mut rng = Lcg(44);
    let mut checked = 0;
    let mut with_traversal = 0;
    for round in 0..150 {
        let middle = ll(rng.range(47.5, 54.5), rng.range(6.5, 14.5));
        let ring = if round % 3 == 0 {
            Ring::circle(middle, nm(rng.range(1.0, 15.0))).unwrap()
        } else {
            // Sternförmiges Vieleck mit zufälligen Radien, oft mit einspringenden Ecken.
            let corners: Vec<LatLon> = (0..9)
                .map(|index| offset(middle, 40.0 * f64::from(index), nm(rng.range(2.0, 18.0))))
                .collect();
            Ring::polygon(&corners).unwrap()
        };
        let route: Vec<LatLon> = (0..4)
            .map(|_| offset(middle, rng.range(0.0, 360.0), nm(rng.range(0.0, 30.0))))
            .collect();
        let traversals = ring.traversals(&route).unwrap();
        if !traversals.is_empty() {
            with_traversal += 1;
        }

        let mut walked = 0.0;
        for pair in route.windows(2) {
            let line = inverse(pair[0], pair[1]).unwrap();
            let length = line.distance.as_m();
            let mut along = 0.0;
            while along <= length {
                let probe = direct(pair[0], line.initial_course, m(along)).unwrap();
                let position = walked + along;
                let in_traversal = traversals.iter().any(|t| {
                    position >= t.entry.distance.as_m() && position <= t.exit.distance.as_m()
                });
                // Dicht an einem Ein- oder Austritt entscheidet die Rundung.
                let near_edge = traversals.iter().any(|t| {
                    (position - t.entry.distance.as_m()).abs() < 2.0
                        || (position - t.exit.distance.as_m()).abs() < 2.0
                });
                if !near_edge {
                    assert_eq!(
                        ring.contains(probe),
                        in_traversal,
                        "Runde {round}, Strecke {position:.1} m, {probe}"
                    );
                    checked += 1;
                }
                along += 137.0;
            }
            walked += length;
        }

        for traversal in &traversals {
            assert!(traversal.exit.distance > traversal.entry.distance);
            assert!(traversal.entry.leg <= traversal.exit.leg);
            assert!(ring.contains(traversal.entry.position));
            assert!(ring.contains(traversal.exit.position));
        }
        for pair in traversals.windows(2) {
            assert!(pair[1].entry.distance > pair[0].exit.distance);
        }
    }
    assert!(checked > 50_000, "{checked}");
    assert!(with_traversal > 100, "{with_traversal}");
}

/// GEO-004: Eine Route, die die Grenze nur berührt, ergibt keinen Abschnitt.
/// Eine Route genau auf der Grenze zählt als innen.
#[test]
fn geo_004_touching_and_running_along_the_boundary() {
    let corners = rectangle(center());
    let ring = Ring::polygon(&corners).unwrap();

    // Schräg an der Nordostecke vorbei, die Ecke liegt genau auf der Route.
    let corner = corners[0];
    let touching = [
        offset(corner, 315.0, nm(5.0)),
        corner,
        offset(corner, 135.0, nm(5.0)),
    ];
    assert!(ring.traversals(&touching).unwrap().is_empty());

    // Auf der Ostkante entlang, von außen kommend und nach außen weiter.
    let (north_east, south_east) = (corners[0], corners[1]);
    let heading = bearing(north_east, south_east).unwrap().as_degrees();
    let before = offset(north_east, heading + 180.0, nm(4.0));
    let after = offset(south_east, heading, nm(4.0));
    let along = ring
        .traversals(&[before, north_east, south_east, after])
        .unwrap();
    assert_eq!(along.len(), 1);
    assert_close(
        along[0].entry.distance.as_nm(),
        4.0,
        1e-4,
        "Eintritt an der Ecke",
    );
    assert_close(along[0].length().as_nm(), 7.0, 1e-3, "Länge der Ostkante");
    assert!(along[0].entry.crosses_boundary && along[0].exit.crosses_boundary);
}

/// GEO-004: Doppelte Wegpunkte stören nicht, zu kurze Routen sind ein Fehler.
#[test]
fn geo_004_degenerate_routes() {
    let ring = Ring::polygon(&rectangle(center())).unwrap();
    let west = offset(center(), 270.0, nm(15.0));
    let east = offset(center(), 90.0, nm(15.0));

    let plain = ring.traversals(&[west, east]).unwrap();
    let doubled = ring
        .traversals(&[west, west, center(), center(), east, east])
        .unwrap();
    assert_eq!(plain.len(), 1);
    assert_eq!(doubled.len(), 1);
    assert_close(
        doubled[0].entry.distance.as_m(),
        plain[0].entry.distance.as_m(),
        0.05,
        "Eintritt",
    );
    assert_close(
        doubled[0].exit.distance.as_m(),
        plain[0].exit.distance.as_m(),
        0.05,
        "Austritt",
    );
    assert_close(plain[0].length().as_nm(), 12.0, 0.01, "Länge");

    assert_eq!(ring.traversals(&[]), Err(GeoError::RouteTooShort));
    assert_eq!(ring.traversals(&[west]), Err(GeoError::RouteTooShort));
    // Eine Route aus zweimal demselben Punkt hat keine Länge und keinen Abschnitt.
    assert!(ring.traversals(&[center(), center()]).unwrap().is_empty());
    // Weit entfernt: kein Abschnitt, auch bei sehr langen Legs.
    assert!(
        ring.traversals(&[ll(40.0, -70.0), ll(35.0, 139.0)])
            .unwrap()
            .is_empty()
    );
    // Ein Leg um die halbe Erde, das durch den Luftraum führt.
    let far = ring
        .traversals(&[
            offset(center(), 270.0, nm(3000.0)),
            offset(center(), 90.0, nm(3000.0)),
        ])
        .unwrap();
    assert_eq!(far.len(), 1);
    assert_close(far[0].length().as_nm(), 12.0, 0.01, "Länge auf langem Leg");
}

// ---------------------------------------------------------------------------
// GEO-005 Vertikalprofil entlang Track
// ---------------------------------------------------------------------------

/// Erfundenes Gelände: steigt nach Osten gleichmäßig an, 300 ft bei 13° Ost,
/// 100 ft je Zehntelgrad.
fn ramp(position: LatLon) -> Option<AltitudeAmsl> {
    Some(amsl(300.0 + (position.lon() - 13.0) * 1000.0))
}

/// GEO-005: Profil durch zwei Lufträume über ansteigendem Gelände, mit
/// korrekten Abschnitten und Grenzen.
#[test]
fn geo_005_profile_with_airspaces_and_terrain() {
    // Kontrollzone GND bis 2500 ft AMSL, darüber und weiter reichend eine
    // Schicht 1000 ft AGL bis FL100.
    let zone = AirspaceVolume::new(
        Ring::polygon(&rectangle(center())).unwrap(),
        VerticalBounds::new(VerticalLimit::Ground, VerticalLimit::Amsl(amsl(2500.0))).unwrap(),
    );
    let layer = AirspaceVolume::new(
        Ring::circle(offset(center(), 90.0, nm(8.0)), nm(10.0)).unwrap(),
        VerticalBounds::new(
            VerticalLimit::Agl(agl(1000.0)),
            VerticalLimit::FlightLevel(FlightLevel::new(100)),
        )
        .unwrap(),
    );
    let start = offset(center(), 270.0, nm(20.0));
    let turn = offset(center(), 90.0, nm(2.0));
    let end = offset(center(), 80.0, nm(30.0));
    let route = [start, turn, end];
    let airspaces = [zone.clone(), layer.clone()];

    let profile = vertical_profile(&route, &airspaces, &ramp, nm(0.5)).unwrap();

    // Länge und Stützstellen.
    let leg_1 = distance(start, turn).unwrap();
    let leg_2 = distance(turn, end).unwrap();
    assert_close(
        profile.length().as_m(),
        (leg_1 + leg_2).as_m(),
        1e-6,
        "Länge",
    );
    let samples = profile.samples();
    assert_eq!(samples[0].distance.as_m(), 0.0);
    assert_eq!(samples[0].position, start);
    assert_eq!(samples[samples.len() - 1].position, end);
    assert_close(
        samples[samples.len() - 1].distance.as_m(),
        profile.length().as_m(),
        1e-6,
        "letzte Stützstelle",
    );
    assert!(
        samples.iter().any(|s| s.position == turn),
        "Wegpunkt ist Stützstelle"
    );
    for pair in samples.windows(2) {
        let gap = (pair[1].distance - pair[0].distance).as_nm();
        assert!(gap > 0.0 && gap <= 0.5 + 1e-9, "Abstand {gap} NM");
    }
    // Jede Stützstelle liegt auf der Route und trägt die Geländehöhe von dort.
    for sample in samples {
        assert_eq!(sample.terrain, ramp(sample.position));
        let from_start = distance(start, sample.position).unwrap().as_m();
        if sample.distance <= leg_1 {
            assert_close(from_start, sample.distance.as_m(), 1e-3, "auf Leg 1");
        } else {
            let from_turn = distance(turn, sample.position).unwrap().as_m();
            assert_close(
                from_turn,
                (sample.distance - leg_1).as_m(),
                1e-3,
                "auf Leg 2",
            );
        }
    }

    // Abschnitte: genau die Schnitte der Route mit den seitlichen Grenzen.
    let sections = profile.sections();
    assert_eq!(sections.len(), 2);
    for (index, volume) in airspaces.iter().enumerate() {
        let traversals = volume.boundary().traversals(&route).unwrap();
        assert_eq!(traversals.len(), 1);
        let section = sections.iter().find(|s| s.airspace == index).unwrap();
        assert_eq!(section.from, traversals[0].entry.distance);
        assert_eq!(section.to, traversals[0].exit.distance);
        assert_eq!(section.bounds, volume.vertical());
    }
    let (zone_section, layer_section) = (sections[0], sections[1]);
    // Die Kontrollzone ist 12 NM breit; das zweite Leg knickt leicht ab und
    // verlässt sie an der Ostkante.
    assert_close(
        zone_section.from.as_nm(),
        14.0,
        0.01,
        "Eintritt Kontrollzone",
    );
    assert!(zone_section.to.as_nm() > 26.0 && zone_section.to.as_nm() < 26.2);
    // Der Kreis beginnt 2 NM westlich der Mitte der Kontrollzone.
    assert_close(layer_section.from.as_nm(), 18.0, 0.01, "Eintritt Schicht");
    assert!(layer_section.to.as_nm() > 37.0 && layer_section.to.as_nm() < 38.5);

    // Grenzen auf AMSL an einer Stelle mitten in beiden Lufträumen.
    let qnh = Qnh::from_hpa(1003.0).unwrap();
    let at = nm(22.0);
    let terrain = profile.terrain_at(at).unwrap();
    assert!(
        terrain.as_ft() > 700.0 && terrain.as_ft() < 900.0,
        "{terrain}"
    );
    let zone_bounds = profile.resolved_bounds(&zone_section, at, qnh).unwrap();
    assert_eq!(zone_bounds.lower, None);
    assert_eq!(zone_bounds.upper, Some(amsl(2500.0)));
    let layer_bounds = profile.resolved_bounds(&layer_section, at, qnh).unwrap();
    assert_close(
        layer_bounds.lower.unwrap().as_ft(),
        terrain.as_ft() + 1000.0,
        1e-6,
        "1000 ft AGL",
    );
    assert_close(
        layer_bounds.upper.unwrap().as_ft(),
        FlightLevel::new(100).to_amsl(qnh).as_ft(),
        1e-9,
        "FL100",
    );
    // Die AGL-Untergrenze folgt dem ansteigenden Gelände.
    let later = profile
        .resolved_bounds(&layer_section, nm(30.0), qnh)
        .unwrap();
    assert!(later.lower.unwrap() > layer_bounds.lower.unwrap());
}

/// GEO-005: Geländehöhe zwischen den Stützstellen und außerhalb der Route.
#[test]
fn geo_005_terrain_interpolation() {
    let start = ll(52.0, 13.0);
    let end = ll(52.0, 13.5);
    let profile = vertical_profile(&[start, end], &[], &ramp, nm(1.0)).unwrap();
    assert!(profile.sections().is_empty());
    assert_close(
        profile.terrain_at(Distance::ZERO).unwrap().as_ft(),
        300.0,
        1e-9,
        "Anfang",
    );
    assert_close(
        profile.terrain_at(profile.length()).unwrap().as_ft(),
        800.0,
        1e-6,
        "Ende",
    );
    // Das Gelände ist linear in der Länge, die Stützstellen liegen dicht: In
    // der Mitte kommen 550 ft heraus.
    let half = profile.length().scaled(0.5).unwrap();
    assert_close(
        profile.terrain_at(half).unwrap().as_ft(),
        550.0,
        1.0,
        "Mitte",
    );
    // Zwischen zwei Stützstellen wird geradlinig gemittelt.
    let (a, b) = (profile.samples()[3], profile.samples()[4]);
    let between = (a.distance + b.distance).scaled(0.5).unwrap();
    let mean = (a.terrain.unwrap().as_ft() + b.terrain.unwrap().as_ft()) / 2.0;
    assert_close(
        profile.terrain_at(between).unwrap().as_ft(),
        mean,
        1e-6,
        "zwischen Stützstellen",
    );

    assert_eq!(profile.terrain_at(m(-1.0)), None);
    assert_eq!(profile.terrain_at(profile.length() + m(1.0)), None);
}

/// GEO-005: Fehlt das Gelände, bleibt die Lücke sichtbar; AGL-Grenzen lassen
/// sich dort nicht auflösen, AMSL-Grenzen schon.
#[test]
fn geo_005_missing_terrain_is_not_guessed() {
    // Daten nur westlich von 13,5° Ost.
    let partial = |position: LatLon| (position.lon() < 13.5).then(|| amsl(400.0));
    let agl_layer = AirspaceVolume::new(
        Ring::circle(center(), nm(40.0)).unwrap(),
        VerticalBounds::new(
            VerticalLimit::Agl(agl(1000.0)),
            VerticalLimit::Amsl(amsl(4500.0)),
        )
        .unwrap(),
    );
    let route = [ll(52.4, 13.2), ll(52.4, 13.8)];
    let profile = vertical_profile(&route, &[agl_layer], &partial, nm(1.0)).unwrap();
    let section = profile.sections()[0];
    assert!(!profile.samples().iter().all(|s| s.terrain.is_some()));
    assert!(!profile.samples().iter().all(|s| s.terrain.is_none()));

    let west = nm(2.0);
    let east = profile.length() - nm(2.0);
    assert_eq!(profile.terrain_at(west), Some(amsl(400.0)));
    assert_eq!(profile.terrain_at(east), None);
    let resolved = profile
        .resolved_bounds(&section, west, Qnh::STANDARD)
        .unwrap();
    assert_eq!(resolved.lower, Some(amsl(1400.0)));
    assert_eq!(resolved.upper, Some(amsl(4500.0)));
    assert_eq!(
        profile.resolved_bounds(&section, east, Qnh::STANDARD),
        Err(GeoError::MissingTerrainElevation)
    );
    // Die Route liegt ganz im Luftraum: Der Abschnitt reicht von Anfang bis Ende.
    assert_eq!(section.from.as_m(), 0.0);
    assert_close(
        section.to.as_m(),
        profile.length().as_m(),
        1e-6,
        "bis zum Ende",
    );
}

/// GEO-005: Ein Luftraum, den die Route zweimal durchfliegt, ergibt zwei
/// Abschnitte; unbrauchbare Eingaben sind Fehler.
#[test]
fn geo_005_repeated_sections_and_invalid_input() {
    let zone = AirspaceVolume::new(
        Ring::circle(center(), nm(4.0)).unwrap(),
        VerticalBounds::new(VerticalLimit::Ground, VerticalLimit::Amsl(amsl(2000.0))).unwrap(),
    );
    let route = [
        offset(center(), 270.0, nm(10.0)),
        offset(center(), 90.0, nm(10.0)),
        offset(center(), 45.0, nm(12.0)),
        offset(center(), 225.0, nm(10.0)),
    ];
    let no_terrain = |_: LatLon| None;
    let volumes = [zone];
    let profile = vertical_profile(&route, &volumes, &no_terrain, nm(2.0)).unwrap();
    assert_eq!(profile.sections().len(), 2);
    assert!(profile.sections()[0].to < profile.sections()[1].from);
    assert!(profile.samples().iter().all(|s| s.terrain.is_none()));
    for waypoint in route {
        assert!(profile.samples().iter().any(|s| s.position == waypoint));
    }

    assert_eq!(
        vertical_profile(&route[..1], &volumes, &no_terrain, nm(1.0)),
        Err(GeoError::RouteTooShort)
    );
    assert_eq!(
        vertical_profile(&route, &volumes, &no_terrain, Distance::ZERO),
        Err(GeoError::InvalidProfileStep)
    );
    assert_eq!(
        vertical_profile(&route, &volumes, &no_terrain, m(-10.0)),
        Err(GeoError::InvalidProfileStep)
    );
    // Eine Schrittweite, die Hunderttausende Stützstellen ergäbe, wird abgelehnt.
    assert_eq!(
        vertical_profile(&route, &volumes, &no_terrain, m(0.05)),
        Err(GeoError::InvalidProfileStep)
    );
}

/// Fehlermeldungen sind lesbar.
#[test]
fn geo_error_messages() {
    let errors = [
        GeoError::InvalidCoordinate {
            lat: 91.0,
            lon: 0.0,
        },
        GeoError::TooFewVertices { count: 2 },
        GeoError::InvalidRadius { meters: -1.0 },
        GeoError::ArcRadiusMismatch {
            start_m: 100.0,
            end_m: 900.0,
        },
        GeoError::DegenerateArc,
        GeoError::ZeroArea,
        GeoError::BoundaryTooLarge { extent_km: 5000.0 },
        GeoError::InvalidVerticalBounds { reason: "Test" },
        GeoError::MissingTerrainElevation,
        GeoError::RouteTooShort,
        GeoError::InvalidProfileStep,
        GeoError::MagneticModelOutOfDate {
            decimal_year: 2031.0,
            valid_from: 2025.0,
            valid_until: 2030.0,
        },
        GeoError::MagneticVariationUnreliable,
        GeoError::MagneticModelData { line: 7 },
        GeoError::InvalidDate,
    ];
    for error in errors {
        assert!(!error.to_string().is_empty());
        assert!(std::error::Error::source(&error).is_none());
    }
    let wrapped = GeoError::from(Distance::from_m(f64::NAN).unwrap_err());
    assert!(wrapped.to_string().contains("Distanz"));
    assert!(std::error::Error::source(&wrapped).is_some());
}
