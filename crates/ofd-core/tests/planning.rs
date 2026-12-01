//! Nachweise für M6 in `docs/parity.md`, soweit sie im Kern liegen: FLT-001
//! (Navlog), FLT-002 (Direct-To und Nearest), FLT-005 (Führung), APT-001
//! (Flugplatzinfos) und PLN-001 bis PLN-004 (Suche, Route bearbeiten, Route
//! auf der Karte, Route sichern).
//!
//! Lufträume, Flugplätze, Funkfeuer und Meldepunkte sind der echte Export
//! von openAIP für DE vom 28.11.2026 aus `fixtures/openaip/` (CC BY-NC 4.0).
//! Die Erwartungen für das Navlog in `fixtures/flight/navlog-de.json` sind
//! unabhängig vom Kern gerechnet. Kein Mensch hat die Daten gegen die
//! ICAO-Karte oder das Luftfahrthandbuch geprüft.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::io::Read;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use flate2::read::GzDecoder;
use ofd_core::plan::{DEFAULT_RESERVE, ROUTE_LINE_STEP_M};
use ofd_core::points::landable;
use ofd_core::{
    Clock, Command, Core, CoreError, DataStatus, NamedPoint, NavlogState, Outcome, PlanRoute,
    PointKind, RouteEdit, RouteHit, RoutePlan, RouteStatus, SearchHit, WaypointKind, WaypointRef,
};
use ofd_flight::{
    AircraftProfile, FuelFlow, NavlogError, Performance, PositionFix, RouteError, Wind,
};
use ofd_geo::{LatLon, MagneticModel, direct, inverse};
use ofd_navdata::{
    AirportKind, CalendarDate, FrequencyKind, NavData, NavStore, PackageSource, RunwayStatus,
    Source, Surface, openaip,
};
use ofd_units::{AltitudeAmsl, Distance, Speed, TrueCourse};
use serde_json::Value;

/// Sekunden seit 1970 am 29.11.2026 um 10:33:52 UTC.
const UNIX_2026_11_29: f64 = 1_795_948_432.0;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn as_of() -> CalendarDate {
    CalendarDate::new(2026, 11, 28).unwrap()
}

fn ll(lat: f64, lon: f64) -> LatLon {
    LatLon::new(lat, lon).unwrap()
}

fn meters(value: f64) -> Distance {
    Distance::from_m(value).unwrap()
}

fn kt(value: f64) -> Speed {
    Speed::from_kt(value).unwrap()
}

fn export(kind: &str) -> String {
    let path = fixtures().join(format!("openaip/de-2026-11-28/de_{kind}.json.gz"));
    let mut text = String::new();
    GzDecoder::new(std::fs::File::open(path).unwrap())
        .read_to_string(&mut text)
        .unwrap();
    text
}

/// Der Bestand für DE ohne Hindernisse; die braucht das Planen nicht.
fn germany() -> &'static NavData {
    static DATA: OnceLock<NavData> = OnceLock::new();
    DATA.get_or_init(|| NavData {
        airspaces: openaip::airspaces(&export("asp"), as_of()).unwrap().records,
        airports: openaip::airports(&export("apt"), as_of()).unwrap().records,
        navaids: openaip::navaids(&export("nav"), as_of()).unwrap().records,
        reporting_points: openaip::reporting_points(&export("rpp"), as_of())
            .unwrap()
            .records,
        ..NavData::default()
    })
}

fn status() -> DataStatus {
    DataStatus {
        region: "DE".to_owned(),
        version: "test".to_owned(),
        created: CalendarDate::new(2026, 11, 29).unwrap(),
        sources: vec![PackageSource {
            name: "openAIP".to_owned(),
            as_of: as_of(),
            license: "CC BY-NC 4.0".to_owned(),
            attribution: "Daten: openAIP (https://www.openaip.net), CC BY-NC 4.0".to_owned(),
        }],
    }
}

fn core_with(data: &NavData) -> Core {
    Core::with_store(NavStore::in_memory(data).unwrap(), status())
}

fn core() -> Core {
    core_with(germany())
}

fn clock(monotonic_s: f64) -> Clock {
    Clock::from_seconds(monotonic_s, UNIX_2026_11_29 + monotonic_s).unwrap()
}

fn fix(position: LatLon, track: f64, speed_kt: f64, time_s: f64) -> PositionFix {
    PositionFix {
        position,
        gnss_altitude: Some(AltitudeAmsl::from_ft(2500.0).unwrap()),
        track: Some(TrueCourse::from_degrees(track).unwrap()),
        ground_speed: Some(kt(speed_kt)),
        horizontal_accuracy: meters(5.0),
        time: Duration::from_secs_f64(time_s),
    }
}

/// Legt fest, womit das Navlog rechnet. Seit M7c geht das über ein
/// Flugzeug: Aus `performance` wird ein Profil, das der offene Flug wählt;
/// ohne `performance` hat der Flug kein Flugzeug. Der Wind gehört zum Flug.
fn set_planning(
    core: &mut Core,
    performance: Option<Performance>,
    wind: Option<Wind>,
    clock: Clock,
) -> RouteStatus {
    let aircraft = performance.map(|performance| {
        let mut profile = AircraftProfile::named("Testflugzeug");
        profile.cruise_speed = Some(performance.true_airspeed);
        profile.fuel_flow = performance.fuel_flow;
        profile.reserve = performance.reserve;
        match core
            .execute(Command::CreateAircraft { profile, clock })
            .unwrap()
        {
            Outcome::Hangar(hangar) => hangar.changed.unwrap(),
            other => panic!("{other:?}"),
        }
    });
    core.execute(Command::SetFlightAircraft { aircraft, clock })
        .unwrap();
    match core.execute(Command::SetWind { wind, clock }).unwrap() {
        Outcome::Route(status) => *status,
        other => panic!("{other:?}"),
    }
}

fn airport(code: &str) -> WaypointRef {
    WaypointRef::Airport(code.to_owned())
}

fn edit(core: &mut Core, edit: RouteEdit) -> Result<RouteStatus, CoreError> {
    match core.execute(Command::EditRoute(edit))? {
        Outcome::Route(status) => Ok(*status),
        other => panic!("unerwartetes Ergebnis: {other:?}"),
    }
}

fn plan(core: &mut Core, waypoints: &[&str]) -> Result<RoutePlan, CoreError> {
    let waypoints = waypoints
        .iter()
        .map(|text| WaypointRef::parse(text))
        .collect::<Result<Vec<_>, _>>()?;
    match core.execute(Command::PlanRoute(PlanRoute { waypoints }))? {
        Outcome::RoutePlanned(plan) => Ok(*plan),
        other => panic!("unerwartetes Ergebnis: {other:?}"),
    }
}

fn search(core: &mut Core, text: &str, near: Option<LatLon>) -> Vec<SearchHit> {
    let command = Command::Search {
        text: text.to_owned(),
        near,
        clock: clock(0.0),
    };
    match core.execute(command).unwrap() {
        Outcome::Found { hits, data } => {
            assert_eq!(data, status());
            hits
        }
        other => panic!("unerwartetes Ergebnis: {other:?}"),
    }
}

fn names(status: &RouteStatus) -> Vec<&str> {
    status.waypoints.iter().map(|w| w.name.as_str()).collect()
}

fn overlay(core: &Core, at: Clock) -> Vec<Value> {
    let state = core.display(at);
    let json: Value = serde_json::from_str(&state.overlay_geojson).unwrap();
    json["features"].as_array().unwrap().clone()
}

fn of_kind<'a>(features: &'a [Value], kind: &str) -> Vec<&'a Value> {
    features
        .iter()
        .filter(|feature| feature["properties"]["kind"] == kind)
        .collect()
}

// ---------------------------------------------------------------------------
// FLT-001 Navlog
// ---------------------------------------------------------------------------

/// FLT-001: Kurs, Luvwinkel, Steuerkurs, Geschwindigkeit über Grund, Zeit
/// und Kraftstoff je Leg stimmen mit der unabhängigen Rechnung überein.
/// Gefordert sind 1 Grad und 1 Minute; erreicht werden hundertstel Grad und
/// zehntel Sekunden.
#[test]
fn flt_001_navlog_matches_the_independent_calculation() {
    let text = std::fs::read_to_string(fixtures().join("flight/navlog-de.json")).unwrap();
    let fixture: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(fixture["id"], "FLT-001");
    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 7);
    let number = |value: &Value| value.as_f64().unwrap();
    let model = MagneticModel::wmm2025().unwrap();
    let now = clock(0.0);
    let (mut worst_deg, mut worst_s): (f64, f64) = (0.0, 0.0);
    let mut legs_checked = 0;

    for case in cases {
        let name = case["name"].as_str().unwrap();
        let mut core = core();
        let wind = case["wind_from_deg"].as_f64().map(|from| Wind {
            from: TrueCourse::from_degrees(from).unwrap(),
            speed: kt(number(&case["wind_speed_kt"])),
        });
        let performance = Performance {
            true_airspeed: kt(number(&case["true_airspeed_kt"])),
            fuel_flow: Some(
                FuelFlow::from_liters_per_hour(number(&case["fuel_flow_l_per_h"])).unwrap(),
            ),
            reserve: Duration::from_secs_f64(number(&case["reserve_min"]) * 60.0),
            climb: None,
            descent: None,
            taxi_fuel: None,
        };
        set_planning(&mut core, Some(performance), wind, now);
        let waypoints: Vec<&str> = case["waypoints"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w.as_str().unwrap())
            .collect();
        let plan = plan(&mut core, &waypoints).unwrap();
        let NavlogState::Computed(navlog) = &plan.navlog else {
            panic!("{name}: {:?}", plan.navlog);
        };
        let expected = case["legs"].as_array().unwrap();
        assert_eq!(navlog.legs.len(), expected.len(), "{name}");
        assert_eq!((navlog.performance, navlog.wind), (performance, wind));

        for ((leg, want), route_leg) in navlog.legs.iter().zip(expected).zip(plan.route.legs()) {
            legs_checked += 1;
            let what = format!("{name}, {} – {}", want["from"], want["to"]);
            assert!(
                (leg.distance.as_m() - number(&want["distance_m"])).abs() < 0.01,
                "{what}"
            );
            let course = (leg.true_course.as_degrees() - number(&want["true_course_deg"])).abs();
            let correction = (leg.wind_correction_deg - number(&want["wind_correction_deg"])).abs();
            let heading = (leg.true_heading.as_degrees() - number(&want["true_heading_deg"])).abs();
            let time = (leg.time.as_secs_f64() - number(&want["time_s"])).abs();
            worst_deg = worst_deg.max(course).max(correction).max(heading);
            worst_s = worst_s.max(time);
            assert!(
                course < 0.01 && correction < 0.01 && heading < 0.01,
                "{what}"
            );
            assert!(
                (leg.ground_speed.as_kt() - number(&want["ground_speed_kt"])).abs() < 0.001,
                "{what}"
            );
            assert!(time < 0.1, "{what}: {time} s");
            assert!(
                (leg.fuel.unwrap().as_liters() - number(&want["fuel_l"])).abs() < 0.001,
                "{what}"
            );

            // Missweisend: derselbe Kurs, um die Missweisung in der Mitte des
            // Legs gedreht. In Deutschland liegt sie 2026 zwischen 2 und
            // 6,5 Grad Ost (GEO-002 prüft das Modell selbst).
            let variation = model
                .variation(
                    route_leg.midpoint,
                    AltitudeAmsl::SEA_LEVEL,
                    now.decimal_year().unwrap(),
                )
                .unwrap();
            assert_eq!(leg.variation, Some(variation));
            let east = variation.as_degrees_east();
            assert!((2.0..6.5).contains(&east), "{what}: {east}");
            let magnetic = leg.magnetic_course.unwrap().as_degrees();
            let turned = (leg.true_course.as_degrees() - east).rem_euclid(360.0);
            assert!((magnetic - turned).abs() < 1e-9, "{what}");
            let steering = leg.magnetic_heading.unwrap().as_degrees();
            let turned = (leg.true_heading.as_degrees() - east).rem_euclid(360.0);
            assert!((steering - turned).abs() < 1e-9, "{what}");
        }

        let last = navlog.legs.last().unwrap();
        assert_eq!(last.elapsed, navlog.total_time);
        assert!(
            (navlog.total_distance.as_m() - number(&case["total_distance_m"])).abs() < 0.01,
            "{name}"
        );
        assert!(
            (navlog.total_time.as_secs_f64() - number(&case["total_time_s"])).abs() < 0.2,
            "{name}"
        );
        let liters = |fuel: Option<ofd_flight::FuelVolume>| fuel.unwrap().as_liters();
        assert!((liters(navlog.trip_fuel) - number(&case["trip_fuel_l"])).abs() < 0.002);
        assert!((liters(navlog.reserve_fuel) - number(&case["reserve_fuel_l"])).abs() < 1e-6);
        assert!((liters(navlog.required_fuel) - number(&case["required_fuel_l"])).abs() < 0.002);
    }
    assert_eq!(legs_checked, 10);
    // Weit innerhalb des Geforderten (1 Grad, 60 Sekunden).
    assert!(
        worst_deg < 0.01 && worst_s < 0.1,
        "{worst_deg}° {worst_s} s"
    );
}

/// FLT-001: Ohne Angaben gibt es kein Navlog; mit Wind, gegen den sich der
/// Kurs nicht halten lässt, steht der Grund da statt erfundener Zahlen. Die
/// Route und ihre Lufträume bleiben in beiden Fällen stehen.
#[test]
fn flt_001_navlog_needs_parameters_and_flyable_wind() {
    let mut core = core();
    let bare = plan(&mut core, &["EDAZ", "EDDC"]).unwrap();
    assert_eq!(bare.navlog, NavlogState::NotRequested);
    assert!(bare.navlog.computed().is_none());

    let slow = Performance {
        true_airspeed: kt(60.0),
        fuel_flow: None,
        reserve: DEFAULT_RESERVE,
        climb: None,
        descent: None,
        taxi_fuel: None,
    };
    let storm = Wind {
        from: TrueCourse::from_degrees(250.0).unwrap(),
        speed: kt(70.0),
    };
    let set =
        |core: &mut Core, performance, wind| set_planning(core, performance, wind, clock(0.0));
    // Neue Angaben rechnen die vorhandene Route neu.
    let status = set(&mut core, Some(slow), Some(storm));
    let plan = status.plan.unwrap();
    assert_eq!(
        plan.navlog,
        NavlogState::Failed(NavlogError::WindTooStrong { leg: 1 })
    );
    assert_eq!(plan.airspaces, bare.airspaces);
    assert_eq!(plan.route, bare.route);

    let status = set(&mut core, Some(slow), None);
    let navlog = status.plan.unwrap().navlog;
    let navlog = navlog.computed().unwrap();
    assert!((navlog.legs[0].ground_speed.as_kt() - 60.0).abs() < 1e-9);
    assert_eq!(navlog.trip_fuel, None);

    // Ohne Reisegeschwindigkeit wieder kein Navlog.
    let status = set(&mut core, None, Some(storm));
    assert_eq!(status.plan.unwrap().navlog, NavlogState::NotRequested);
    // Ohne Route sind die Angaben trotzdem angenommen.
    let mut empty = core_with(germany());
    let status = set(&mut empty, Some(slow), None);
    assert!(status.waypoints.is_empty() && status.plan.is_none());
    let later = plan_with(&mut empty, &["EDAZ", "EDDC"]);
    assert!(later.navlog.computed().is_some());
}

fn plan_with(core: &mut Core, waypoints: &[&str]) -> RoutePlan {
    plan(core, waypoints).unwrap()
}

// ---------------------------------------------------------------------------
// PLN-001 Suche
// ---------------------------------------------------------------------------

/// PLN-001: Eine Kennung findet zuerst genau diesen Platz, danach seine
/// Meldepunkte. Jeder Treffer trägt seine Herkunft.
#[test]
fn pln_001_search_by_identifier() {
    let mut core = core();
    let hits = search(&mut core, "EDDB", None);
    let NamedPoint::Airport(first) = &hits[0].point else {
        panic!("{:?}", hits[0]);
    };
    assert_eq!(first.icao.as_deref(), Some("EDDB"));
    assert_eq!(first.name, "BERLIN-BRANDENBURG");
    assert_eq!(hits[0].point.label(), "EDDB");
    assert_eq!(
        hits[0].point.description(),
        "BERLIN-BRANDENBURG · Internationaler Flughafen"
    );
    // Danach die beiden Meldepunkte des Platzes.
    let labels: Vec<String> = hits.iter().skip(1).map(|h| h.point.label()).collect();
    assert_eq!(labels, ["EDDB MIKE", "EDDB NOVEMBER"]);
    assert_eq!(
        hits[1].point.description(),
        "Pflichtmeldepunkt · EDDB BERLIN-BRANDENBURG"
    );
    for hit in &hits {
        let origin = hit.point.origin();
        assert_eq!(origin.source, Source::OpenAip);
        assert_eq!(origin.as_of, as_of());
        assert_eq!(origin.record_id.len(), 24);
        assert_eq!(hit.distance, None);
        assert_eq!(hit.point.key().record_id, origin.record_id);
    }

    // Kleinschreibung, Leerraum und ein Anfang der Kennung.
    assert_eq!(search(&mut core, "  eddb ", None), hits);
    let prefix = search(&mut core, "EDDB", None);
    assert_eq!(prefix[0].point.ident(), Some("EDDB"));
    let several = search(&mut core, "EDA", None);
    assert!(several.len() > 5);
    assert!(several.iter().take(5).all(|hit| {
        hit.point
            .ident()
            .is_some_and(|ident| ident.starts_with("EDA"))
    }));

    // Ein Funkfeuer über seine Kennung.
    let hits = search(&mut core, "fwe", None);
    let NamedPoint::Navaid(navaid) = &hits[0].point else {
        panic!("{:?}", hits[0]);
    };
    assert_eq!(navaid.identifier, "FWE");
    assert_eq!(hits[0].point.kind(), PointKind::Navaid);
    assert_eq!(
        hits[0].point.description(),
        "FUERSTENWALDE · DME · 113.300 MHz"
    );

    // Nichts eingegeben, nichts gefunden; Unsinn findet nichts.
    assert!(search(&mut core, "", None).is_empty());
    assert!(search(&mut core, " - ", None).is_empty());
    assert!(search(&mut core, "xyzzy", None).is_empty());
}

/// PLN-001: Namen werden unabhängig von Groß- und Kleinschreibung und von
/// der Schreibweise der Umlaute gefunden, auch über ihren Anfang.
#[test]
fn pln_001_search_by_name() {
    let mut core = core();
    for text in ["Schönhagen", "SCHOENHAGEN", "schoenh", "schönha"] {
        let hits = search(&mut core, text, None);
        assert_eq!(hits[0].point.ident(), Some("EDAZ"), "{text}");
    }
    // Die Quelle schreibt den Ort einmal mit Ü und einmal mit UE; beide
    // Schreibweisen der Eingabe finden beide Plätze.
    for text in ["Gütersloh", "guetersloh"] {
        let found: Vec<String> = search(&mut core, text, None)
            .iter()
            .map(|hit| hit.point.name().to_owned())
            .collect();
        assert_eq!(found, ["GUETERSLOH", "GÜTERSLOH"], "{text}");
    }
    // Ohne Umlaut getippt findet den Platz, den die Quelle mit Umlaut schreibt.
    let found = search(&mut core, "gutersloh", None);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].point.name(), "GÜTERSLOH");

    // Ein Wort mitten im Namen: der Anfang eines Wortes geht vor.
    let hits = search(&mut core, "brandenburg", None);
    assert!(hits.iter().any(|hit| hit.point.ident() == Some("EDDB")));
    assert!(hits.len() <= 30);
}

/// PLN-001: „NOVEMBER“ gibt es an vielen Plätzen. Bei Gleichstand kommt das
/// Nähere zuerst, und jeder Meldepunkt nennt seinen Flugplatz. Mit der
/// Kennung des Platzes dazu bleibt nur dessen Punkt.
#[test]
fn pln_001_reporting_points_are_told_apart() {
    let mut core = core();
    let berlin = ll(52.35228, 13.49726);
    let hits = search(&mut core, "november", Some(berlin));
    assert_eq!(hits.len(), 30);
    assert_eq!(hits[0].point.label(), "EDDB NOVEMBER");
    let mut last = 0.0;
    for hit in &hits {
        let NamedPoint::ReportingPoint { point, airports } = &hit.point else {
            panic!("{hit:?}");
        };
        assert!(point.name.starts_with("NOVEMBER"), "{}", point.name);
        assert_eq!(airports.len(), point.airports.len());
        assert!(!airports.is_empty());
        assert!(hit.point.description().contains(&airports[0].name));
        // Entfernung vom Bezugsort, aufsteigend, und richtig gerechnet.
        let distance = hit.distance.unwrap().as_m();
        assert!(distance >= last);
        last = distance;
        let expected = inverse(berlin, point.position).unwrap().distance.as_m();
        assert!((distance - expected).abs() < 1e-6);
    }
    // Rund 10 km vom Bezugspunkt des Flughafens.
    assert!((hits[0].distance.unwrap().as_m() - 10_300.0).abs() < 400.0);

    let exact = search(&mut core, "EDDB nov", None);
    assert_eq!(exact.len(), 1);
    assert_eq!(exact[0].point.label(), "EDDB NOVEMBER");
    let dresden = search(&mut core, "dresden tango", None);
    assert_eq!(dresden.len(), 1);
    assert_eq!(dresden[0].point.label(), "EDDC TANGO");

    // Ohne Bezugsort gilt die eigene Position, wenn es eine gibt.
    core.execute(Command::ReportPosition(fix(berlin, 90.0, 100.0, 1.0)))
        .unwrap();
    let command = Command::Search {
        text: "november".to_owned(),
        near: None,
        clock: clock(1.2),
    };
    let Outcome::Found { hits: own, .. } = core.execute(command).unwrap() else {
        panic!();
    };
    assert_eq!(own[0].point.label(), "EDDB NOVEMBER");
    assert!(own[0].distance.is_some());
}

// ---------------------------------------------------------------------------
// PLN-002 Route bearbeiten
// ---------------------------------------------------------------------------

/// PLN-002: Die Route entsteht Schritt für Schritt über Commands, und nach
/// jedem Schritt stehen Legs, Lufträume und Navlog neu da. Am Ende ist sie
/// dieselbe, die `route.plan` in einem Zug baut.
#[test]
fn pln_002_route_is_built_step_by_step() {
    let mut core = core();
    set_planning(
        &mut core,
        Some(Performance {
            true_airspeed: kt(100.0),
            fuel_flow: Some(FuelFlow::from_liters_per_hour(20.0).unwrap()),
            reserve: DEFAULT_RESERVE,
            climb: None,
            descent: None,
            taxi_fuel: None,
        }),
        None,
        clock(0.0),
    );
    assert_eq!(
        core.execute(Command::DescribeRoute).unwrap(),
        Outcome::Route(Box::default())
    );

    // Ein Wegpunkt allein ist noch keine Route.
    let status = edit(&mut core, RouteEdit::Append(airport("EDAZ"))).unwrap();
    assert_eq!(names(&status), ["EDAZ"]);
    assert_eq!((status.plan.is_none(), status.target), (true, None));
    assert_eq!(status.waypoints[0].kind, WaypointKind::Airport);
    assert_eq!(
        status.waypoints[0].description,
        "SCHOENHAGEN · Flugplatz mit IFR-Verfahren"
    );
    assert_eq!(
        status.waypoints[0].origin.as_ref().unwrap().source,
        Source::OpenAip
    );

    let status = edit(&mut core, RouteEdit::Append(airport("EDDC"))).unwrap();
    assert_eq!(names(&status), ["EDAZ", "EDDC"]);
    let direct_plan = status.plan.clone().unwrap();
    assert_eq!(direct_plan.route.legs().len(), 1);
    assert_eq!(direct_plan.navlog.computed().unwrap().legs.len(), 1);
    assert_eq!(status.target, Some(1));
    assert!(!direct_plan.airspaces.is_empty());

    // Einfügen über die Suche: das Funkfeuer Klasdorf zwischen beide.
    let klasdorf = search(&mut core, "KLF", None)[0].point.key();
    let status = edit(
        &mut core,
        RouteEdit::Insert {
            index: 1,
            waypoint: WaypointRef::Record(klasdorf.clone()),
        },
    )
    .unwrap();
    assert_eq!(names(&status), ["EDAZ", "KLF", "EDDC"]);
    assert_eq!(status.waypoints[1].kind, WaypointKind::Navaid);
    assert_eq!(status.waypoints[1].key.as_ref(), Some(&klasdorf));
    let via = status.plan.clone().unwrap();
    assert_eq!(via.route.legs().len(), 2);
    assert_eq!(via.navlog.computed().unwrap().legs.len(), 2);
    assert!(via.route.total_distance() > direct_plan.route.total_distance());

    // Dieselbe Route in einem Zug: dieselben Legs, Lufträume und Zeiten.
    let mut other = core_with(germany());
    set_planning(
        &mut other,
        via.navlog.computed().map(|navlog| navlog.performance),
        None,
        clock(0.0),
    );
    let at_once = match other
        .execute(Command::PlanRoute(PlanRoute {
            waypoints: vec![
                airport("EDAZ"),
                WaypointRef::Record(klasdorf),
                airport("EDDC"),
            ],
        }))
        .unwrap()
    {
        Outcome::RoutePlanned(plan) => *plan,
        other => panic!("{other:?}"),
    };
    assert_eq!(at_once, via);
    assert_eq!(core.route(), Some(&via));

    // Ersetzen, Verschieben, Umkehren, Entfernen, Leeren.
    let status = edit(
        &mut core,
        RouteEdit::Replace {
            index: 2,
            waypoint: airport("EDDP"),
        },
    )
    .unwrap();
    assert_eq!(names(&status), ["EDAZ", "KLF", "EDDP"]);
    let status = edit(&mut core, RouteEdit::Append(airport("EDDC"))).unwrap();
    let status_moved = edit(&mut core, RouteEdit::Move { from: 3, to: 1 }).unwrap();
    assert_eq!(names(&status_moved), ["EDAZ", "EDDC", "KLF", "EDDP"]);
    assert_ne!(status_moved.plan, status.plan);
    let status = edit(&mut core, RouteEdit::Reverse).unwrap();
    assert_eq!(names(&status), ["EDDP", "KLF", "EDDC", "EDAZ"]);
    let status = edit(&mut core, RouteEdit::Remove { index: 1 }).unwrap();
    assert_eq!(names(&status), ["EDDP", "EDDC", "EDAZ"]);
    assert_eq!(status.plan.as_ref().unwrap().route.legs().len(), 2);
    let status = edit(
        &mut core,
        RouteEdit::Insert {
            index: 3,
            waypoint: airport("EDDB"),
        },
    )
    .unwrap();
    assert_eq!(names(&status), ["EDDP", "EDDC", "EDAZ", "EDDB"]);
    let status = edit(&mut core, RouteEdit::Clear).unwrap();
    assert_eq!(status, RouteStatus::default());
    assert_eq!(core.route(), None);
}

/// PLN-002: Ein Schritt, der nicht geht, ändert nichts und sagt warum. Wird
/// zwischen zwei gleichen Wegpunkten einer entfernt, bleibt der doppelte
/// nicht stehen.
#[test]
fn pln_002_impossible_steps_change_nothing() {
    let mut core = core();
    for code in ["EDAZ", "EDDC", "EDAZ"] {
        edit(&mut core, RouteEdit::Append(airport(code))).unwrap();
    }
    let before = core.route_status();
    assert_eq!(names(&before), ["EDAZ", "EDDC", "EDAZ"]);

    let failures = [
        (
            RouteEdit::Append(airport("EDAZ")),
            CoreError::Route(RouteError::RepeatedWaypoint {
                name: "EDAZ".to_owned(),
            }),
        ),
        (
            RouteEdit::Insert {
                index: 4,
                waypoint: airport("EDDP"),
            },
            CoreError::WaypointIndex { index: 4, count: 3 },
        ),
        (
            RouteEdit::Replace {
                index: 3,
                waypoint: airport("EDDP"),
            },
            CoreError::WaypointIndex { index: 3, count: 3 },
        ),
        (
            RouteEdit::Remove { index: 3 },
            CoreError::WaypointIndex { index: 3, count: 3 },
        ),
        (
            RouteEdit::Move { from: 0, to: 3 },
            CoreError::WaypointIndex { index: 3, count: 3 },
        ),
        (
            RouteEdit::Append(airport("EDZZ")),
            CoreError::UnknownAirport {
                code: "EDZZ".to_owned(),
            },
        ),
        (
            RouteEdit::SetTarget { index: 0 },
            CoreError::WaypointIndex { index: 0, count: 3 },
        ),
        (
            RouteEdit::SetTarget { index: 3 },
            CoreError::WaypointIndex { index: 3, count: 3 },
        ),
        (RouteEdit::Resume, CoreError::NothingToResume),
        (
            RouteEdit::DirectTo {
                target: airport("EDDP"),
                clock: clock(5.0),
            },
            CoreError::NoPosition,
        ),
    ];
    for (step, expected) in failures {
        assert_eq!(edit(&mut core, step.clone()), Err(expected), "{step:?}");
        assert_eq!(core.route_status(), before, "{step:?}");
    }
    assert!(
        CoreError::WaypointIndex { index: 3, count: 3 }
            .to_string()
            .contains("Wegpunkt 4")
    );

    // EDDC heraus: Aus EDAZ, EDAZ wird ein einzelner Wegpunkt.
    let status = edit(&mut core, RouteEdit::Remove { index: 1 }).unwrap();
    assert_eq!(names(&status), ["EDAZ"]);
    assert!(status.plan.is_none());
}

/// PLN-002: Ein Ort auf der Karte wird zum benannten Punkt, wenn einer unter
/// dem Finger liegt, und zwar zum nächsten; sonst zur Koordinate.
#[test]
fn pln_002_a_place_on_the_map_snaps_to_a_named_point() {
    let mut core = core();
    edit(&mut core, RouteEdit::Append(airport("EDAZ"))).unwrap();

    // 400 m neben dem Funkfeuer Klasdorf, Finger 1 km breit.
    let klasdorf = ll(52.01917, 13.56333);
    let beside = direct(
        klasdorf,
        TrueCourse::from_degrees(40.0).unwrap(),
        meters(400.0),
    )
    .unwrap();
    let near = |position: LatLon, radius: f64| WaypointRef::Near {
        position,
        radius: meters(radius),
    };
    let status = edit(&mut core, RouteEdit::Append(near(beside, 1000.0))).unwrap();
    assert_eq!(names(&status), ["EDAZ", "KLF"]);
    assert_eq!(status.waypoints[1].kind, WaypointKind::Navaid);
    assert_eq!(status.waypoints[1].position, klasdorf);

    // Derselbe Ort mit schmalem Finger: nur die Koordinate.
    let status = edit(
        &mut core,
        RouteEdit::Replace {
            index: 1,
            waypoint: near(beside, 300.0),
        },
    )
    .unwrap();
    let free = &status.waypoints[1];
    assert_eq!(free.kind, WaypointKind::Position);
    assert_eq!(free.position, beside);
    assert_eq!((free.key.as_ref(), free.origin.as_ref()), (None, None));
    assert_eq!(free.name, beside.to_string());

    // Zwischen dem Meldepunkt NOVEMBER (EDDB) und einem freien Ort: Es
    // gewinnt der nähere benannte Punkt, nicht der zuerst gefundene.
    let november = ll(52.43167, 13.42);
    let airport_reference = ll(52.35228, 13.49726);
    let closer_to_november = direct(
        november,
        TrueCourse::from_degrees(150.0).unwrap(),
        meters(2000.0),
    )
    .unwrap();
    assert!(
        inverse(closer_to_november, airport_reference)
            .unwrap()
            .distance
            .as_m()
            > 2000.0
    );
    let status = edit(
        &mut core,
        RouteEdit::Append(near(closer_to_november, 15_000.0)),
    )
    .unwrap();
    assert_eq!(status.waypoints[2].name, "EDDB NOVEMBER");
    assert_eq!(status.waypoints[2].kind, WaypointKind::ReportingPoint);
    assert_eq!(
        status.waypoints[2].description,
        "Pflichtmeldepunkt · EDDB BERLIN-BRANDENBURG"
    );
}

// ---------------------------------------------------------------------------
// PLN-003 Route auf der Karte
// ---------------------------------------------------------------------------

/// Mitte zweier Punkte auf der Karte: Die Karte verbindet zwei Stützpunkte
/// gerade in der Mercator-Projektion.
fn mercator_middle(a: LatLon, b: LatLon) -> LatLon {
    let y = |lat: f64| {
        (std::f64::consts::FRAC_PI_4 + lat.to_radians() / 2.0)
            .tan()
            .ln()
    };
    let middle = (y(a.lat()) + y(b.lat())) / 2.0;
    let lat = (2.0 * middle.exp().atan() - std::f64::consts::FRAC_PI_2).to_degrees();
    ll(lat, (a.lon() + b.lon()) / 2.0)
}

/// PLN-003: Die Linie der Route folgt der gerechneten Verbindung. Geprüft an
/// der längsten Strecke durch Deutschland: Zwischen zwei Stützpunkten weicht
/// die gerade Linie der Karte höchstens wenige Meter ab (gefordert 50 m).
/// Die Wegpunkte stehen mit ihrem Namen im Overlay.
#[test]
fn pln_003_route_line_follows_the_geodesic() {
    let mut core = core();
    let plan = plan(&mut core, &["EDXW", "EDNY", "EDDM"]).unwrap();
    let features = overlay(&core, clock(0.0));
    let lines = of_kind(&features, "route");
    assert_eq!(lines.len(), 2);

    let mut worst: f64 = 0.0;
    for ((line, leg), ends) in lines
        .iter()
        .zip(plan.route.legs())
        .zip(plan.route.waypoints().windows(2))
    {
        assert_eq!(line["geometry"]["type"], "LineString");
        let vertices: Vec<LatLon> = line["geometry"]["coordinates"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| ll(c[1].as_f64().unwrap(), c[0].as_f64().unwrap()))
            .collect();
        assert_eq!(vertices[0], ends[0].position);
        assert_eq!(*vertices.last().unwrap(), ends[1].position);
        let pieces = (leg.distance.as_m() / ROUTE_LINE_STEP_M).ceil();
        assert_eq!(vertices.len() as f64, pieces + 1.0);

        for pair in vertices.windows(2) {
            let piece = inverse(pair[0], pair[1]).unwrap();
            assert!(piece.distance.as_m() <= ROUTE_LINE_STEP_M + 1.0);
            // Abstand der Kartenmitte des Stücks von der Verbindung: der
            // kleinste Abstand zu dicht gesetzten Punkten darauf.
            let middle = mercator_middle(pair[0], pair[1]);
            let apart = (0..=200)
                .map(|step| {
                    let along = meters(piece.distance.as_m() * f64::from(step) / 200.0);
                    let on_line = direct(pair[0], piece.initial_course, along).unwrap();
                    inverse(middle, on_line).unwrap().distance.as_m()
                })
                .fold(f64::INFINITY, f64::min);
            worst = worst.max(apart);
        }
    }
    assert!(worst < 5.0, "{worst} m");

    // Das erste Leg führt zum nächsten Wegpunkt.
    assert_eq!(lines[0]["properties"]["active"], true);
    assert_eq!(lines[1]["properties"]["active"], false);
    assert_eq!(lines[0]["properties"]["passed"], false);
    let waypoints = of_kind(&features, "route-waypoint");
    let labels: Vec<&str> = waypoints
        .iter()
        .map(|w| w["properties"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(labels, ["EDXW", "EDNY", "EDDM"]);
    assert_eq!(waypoints[1]["properties"]["active"], true);
    assert_eq!(waypoints[0]["properties"]["passed"], true);
    assert_eq!(waypoints[2]["properties"]["passed"], false);
    let at = &waypoints[2]["geometry"]["coordinates"];
    let munich = plan.route.waypoints()[2].position;
    assert_eq!(
        (at[1].as_f64(), at[0].as_f64()),
        (Some(munich.lat()), Some(munich.lon()))
    );

    // Ein einzelner Wegpunkt steht schon auf der Karte, bevor es eine Linie gibt.
    edit(&mut core, RouteEdit::Clear).unwrap();
    assert!(of_kind(&overlay(&core, clock(0.0)), "route-waypoint").is_empty());
    edit(&mut core, RouteEdit::Append(airport("EDAZ"))).unwrap();
    let features = overlay(&core, clock(0.0));
    assert_eq!(of_kind(&features, "route-waypoint").len(), 1);
    assert!(of_kind(&features, "route").is_empty());
    assert_eq!(core.display(clock(0.0)).route, None);
}

/// PLN-003: Ein Tipp nahe der Route trifft den richtigen Wegpunkt oder das
/// richtige Leg; daneben trifft er nichts. So beginnt das Ziehen am
/// Gummiband.
#[test]
fn pln_003_taps_hit_the_right_waypoint_or_leg() {
    let mut core = core();
    let hit = |core: &mut Core, position: LatLon, radius: f64| {
        let command = Command::HitRoute {
            position,
            radius: meters(radius),
        };
        match core.execute(command).unwrap() {
            Outcome::RouteHit(hit) => hit,
            other => panic!("{other:?}"),
        }
    };
    let schoenhagen = ll(52.20389, 13.16);
    assert_eq!(hit(&mut core, schoenhagen, 1000.0), None);

    let plan = plan(&mut core, &["EDAZ", "EDDC", "EDDP"]).unwrap();
    let legs = plan.route.legs();
    let right = |course: TrueCourse| TrueCourse::from_degrees(course.as_degrees() + 90.0).unwrap();
    let beside = |leg: usize, share: f64, offset: f64| {
        let leg = &legs[leg];
        let start = plan.route.waypoints()[if leg.start_distance.as_m() > 0.0 {
            1
        } else {
            0
        }]
        .position;
        let on_line = direct(
            start,
            leg.initial_course,
            meters(leg.distance.as_m() * share),
        )
        .unwrap();
        let course = inverse(
            on_line,
            direct(start, leg.initial_course, leg.distance).unwrap(),
        )
        .unwrap()
        .initial_course;
        direct(on_line, right(course), meters(offset)).unwrap()
    };

    // Auf dem Wegpunkt und knapp daneben.
    assert_eq!(
        hit(&mut core, schoenhagen, 500.0),
        Some(RouteHit::Waypoint(0))
    );
    let dresden = plan.route.waypoints()[1].position;
    let near_dresden = direct(dresden, TrueCourse::NORTH, meters(700.0)).unwrap();
    assert_eq!(
        hit(&mut core, near_dresden, 1000.0),
        Some(RouteHit::Waypoint(1))
    );
    // Außerhalb des Fingers vom Wegpunkt, aber nahe an keinem Leg: nichts.
    let off = direct(
        dresden,
        TrueCourse::from_degrees(130.0).unwrap(),
        meters(5000.0),
    )
    .unwrap();
    assert_eq!(hit(&mut core, off, 1000.0), None);

    // 300 m neben der Mitte eines Legs: mit 500 m Finger getroffen, mit
    // 200 m nicht. Das gilt auch weit vom Anfang des Legs.
    for (leg, share) in [(0, 0.5), (0, 0.93), (1, 0.31), (1, 0.5)] {
        let position = beside(leg, share, 300.0);
        assert_eq!(
            hit(&mut core, position, 500.0),
            Some(RouteHit::Leg(leg)),
            "{leg} {share}"
        );
        assert_eq!(hit(&mut core, position, 200.0), None, "{leg} {share}");
        let other_side = beside(leg, share, -300.0);
        assert_eq!(hit(&mut core, other_side, 500.0), Some(RouteHit::Leg(leg)));
    }
    // In der Verlängerung eines Legs über seinen Anfang hinaus liegt nichts.
    let before_start = direct(
        schoenhagen,
        legs[0].initial_course.reciprocal(),
        meters(3000.0),
    )
    .unwrap();
    assert_eq!(hit(&mut core, before_start, 1000.0), None);
}

// ---------------------------------------------------------------------------
// PLN-004 Route bleibt erhalten
// ---------------------------------------------------------------------------

fn sample_route(core: &mut Core) -> RouteStatus {
    let klasdorf = search(core, "KLF", None)[0].point.key();
    let november = search(core, "EDDB november", None)[0].point.key();
    edit(core, RouteEdit::Append(airport("EDAZ"))).unwrap();
    edit(core, RouteEdit::Append(WaypointRef::Record(klasdorf))).unwrap();
    edit(
        core,
        RouteEdit::Append(WaypointRef::Position(ll(52.2, 13.9))),
    )
    .unwrap();
    edit(core, RouteEdit::Append(WaypointRef::Record(november))).unwrap()
}

/// PLN-004: Die gesicherte Route kommt nach einem Neustart unverändert
/// zurück: dieselben Punkte aus den Daten, dieselbe Koordinate, dieselben
/// Legs und Lufträume.
#[test]
fn pln_004_route_survives_a_restart() {
    let mut core = core();
    assert_eq!(core.route_snapshot(), None);
    let saved_status = sample_route(&mut core);
    assert_eq!(
        names(&saved_status),
        ["EDAZ", "KLF", "52.20000°N 13.90000°E", "EDDB NOVEMBER"]
    );
    let snapshot = core.route_snapshot().unwrap();
    // Der Text ist JSON mit Namen und Lage jedes Wegpunkts.
    let json: Value = serde_json::from_str(&snapshot).unwrap();
    assert_eq!(json["format"], 1);
    assert_eq!(json["waypoints"].as_array().unwrap().len(), 4);
    assert_eq!(json["waypoints"][1]["kind"], "navaid");
    assert_eq!(json["waypoints"][1]["source"], "openaip");
    assert!(json["waypoints"][2].get("kind").is_none());

    let mut restarted = core_with(germany());
    let restored = edit(
        &mut restarted,
        RouteEdit::Restore {
            snapshot: snapshot.clone(),
        },
    )
    .unwrap();
    assert_eq!(restored, saved_status);
    assert!(restored.notices.is_empty());
    assert_eq!(restarted.route_snapshot().unwrap(), snapshot);

    // Wiederherstellen ersetzt, was da war.
    let mut busy = core_with(germany());
    plan(&mut busy, &["EDDH", "EDDM"]).unwrap();
    let replaced = edit(&mut busy, RouteEdit::Restore { snapshot }).unwrap();
    assert_eq!(replaced, saved_status);

    // Unlesbares wird abgelehnt, und die vorhandene Route bleibt.
    for bad in [
        "",
        "kein json",
        r#"{"format":2,"waypoints":[]}"#,
        r#"{"format":1,"waypoints":[{"name":"X","lat":95.0,"lon":13.0}]}"#,
        r#"{"format":1,"waypoints":[{"name":"X","lat":52.0,"lon":13.0,"kind":"wolke","source":"openaip","record":"1"}]}"#,
        r#"{"format":1,"waypoints":[{"name":"X","lat":52.0,"lon":13.0,"kind":"airport","source":"irgendwer","record":"1"}]}"#,
    ] {
        let result = edit(
            &mut busy,
            RouteEdit::Restore {
                snapshot: bad.to_owned(),
            },
        );
        assert!(
            matches!(result, Err(CoreError::Snapshot { .. })),
            "{bad}: {result:?}"
        );
        assert_eq!(busy.route_status(), saved_status, "{bad}");
    }
    // Eine gesicherte Route ohne Wegpunkte leert die Route.
    let empty = edit(
        &mut busy,
        RouteEdit::Restore {
            snapshot: r#"{"format":1,"waypoints":[]}"#.to_owned(),
        },
    )
    .unwrap();
    assert_eq!(empty, RouteStatus::default());
}

/// PLN-004: Fehlt ein Punkt in neuen Daten, bleibt er als Koordinate mit
/// seinem Namen stehen; liegt er woanders, gilt die neue Lage. Beides wird
/// gemeldet.
#[test]
fn pln_004_changed_data_is_reported_not_hidden() {
    let mut core = core();
    let saved = sample_route(&mut core);
    let snapshot = core.route_snapshot().unwrap();

    // Neue Daten: Klasdorf gibt es nicht mehr, Schönhagen liegt 1,5 km
    // weiter nördlich, und der Meldepunkt ist um 60 m verschoben.
    let mut changed = germany().clone();
    changed.navaids.retain(|navaid| navaid.identifier != "KLF");
    let moved_to = ll(52.2174, 13.16);
    for place in &mut changed.airports {
        if place.icao.as_deref() == Some("EDAZ") {
            place.position = moved_to;
        }
    }
    let november = saved.waypoints[3].position;
    let nudged = direct(november, TrueCourse::NORTH, meters(60.0)).unwrap();
    for point in &mut changed.reporting_points {
        if point.position == november {
            point.position = nudged;
        }
    }

    let mut updated = core_with(&changed);
    let restored = edit(&mut updated, RouteEdit::Restore { snapshot }).unwrap();
    assert_eq!(names(&restored), names(&saved));
    assert_eq!(
        restored.notices,
        [
            "EDAZ liegt in den aktuellen Daten 1,5 km von der Stelle entfernt, \
             für die die Route geplant wurde",
            "KLF steht nicht mehr in den Daten und ist als Koordinate übernommen",
        ]
    );
    // Schönhagen: der Datensatz der neuen Daten mit seiner neuen Lage.
    assert_eq!(restored.waypoints[0].position, moved_to);
    assert_eq!(restored.waypoints[0].kind, WaypointKind::Airport);
    // Klasdorf: nur noch eine Koordinate an der alten Stelle, mit Namen.
    let lost = &restored.waypoints[1];
    assert_eq!(lost.kind, WaypointKind::Position);
    assert_eq!(lost.position, saved.waypoints[1].position);
    assert_eq!((lost.key.as_ref(), lost.origin.as_ref()), (None, None));
    assert_eq!(
        lost.description,
        "Koordinate, früher ein Punkt aus den Daten"
    );
    // Der Meldepunkt: stillschweigend die neue Lage, weil unter 100 m.
    assert_eq!(restored.waypoints[3].position, nudged);
    assert_eq!(restored.plan.unwrap().route.legs().len(), 3);

    // Ein weiterer Schritt an der Route nimmt die Hinweise weg.
    let status = edit(&mut updated, RouteEdit::Remove { index: 2 }).unwrap();
    assert!(status.notices.is_empty());
}

// ---------------------------------------------------------------------------
// FLT-002 Direct-To und Nearest
// ---------------------------------------------------------------------------

fn nearest(core: &mut Core, from: Option<LatLon>, at: Clock) -> Result<Outcome, CoreError> {
    core.execute(Command::NearestAirports { from, clock: at })
}

/// FLT-002: Die nächsten Flugplätze sind genau die, die eine einfache
/// Rechnung über alle Plätze findet, der nächste zuerst, mit Entfernung und
/// Peilung. Geschlossene Plätze und Hubschrauberlandeplätze fehlen.
#[test]
fn flt_002_nearest_airports() {
    let mut core = core();
    // Über der Stadt Brandenburg an der Havel.
    let here = ll(52.41, 12.56);
    assert_eq!(
        nearest(&mut core, None, clock(0.0)),
        Err(CoreError::NoPosition)
    );
    let Outcome::Nearest {
        airports,
        from,
        data,
    } = nearest(&mut core, Some(here), clock(0.0)).unwrap()
    else {
        panic!();
    };
    assert_eq!((from, data), (here, status()));
    assert_eq!(airports.len(), 15);
    // Von einem genannten Ort aus gibt es keine Flugzeit.
    assert!(airports.iter().all(|entry| entry.time.is_none()));
    assert!(
        airports
            .iter()
            .all(|entry| entry.magnetic_bearing.is_some())
    );

    let mut expected: Vec<(f64, f64, &str)> = germany()
        .airports
        .iter()
        .filter(|a| {
            !matches!(
                a.kind,
                AirportKind::Closed
                    | AirportKind::HeliportCivil
                    | AirportKind::HeliportMilitary
                    | AirportKind::AirfieldWater
            )
        })
        .map(|a| {
            let line = inverse(here, a.position).unwrap();
            (
                line.distance.as_m(),
                line.initial_course.as_degrees(),
                a.origin.record_id.as_str(),
            )
        })
        .collect();
    expected.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (found, (distance, bearing, record)) in airports.iter().zip(&expected) {
        assert_eq!(found.airport.origin.record_id, *record);
        assert!((found.distance.as_m() - distance).abs() < 1e-6);
        assert!((found.bearing.as_degrees() - bearing).abs() < 1e-9);
        assert!(landable(&found.airport));
        assert_eq!(found.airport.origin.source, Source::OpenAip);
    }
    // In den Daten gibt es beides: Plätze, die fehlen müssen, liegen näher
    // als der fünfzehnte genannte.
    let fifteenth = airports[14].distance.as_m();
    let left_out = germany()
        .airports
        .iter()
        .filter(|a| !landable(a))
        .filter(|a| inverse(here, a.position).unwrap().distance.as_m() < fifteenth)
        .count();
    assert!(left_out > 0);

    // Ohne Bezugsort gilt die eigene Position.
    core.execute(Command::ReportPosition(fix(
        ll(52.21, 13.15),
        90.0,
        100.0,
        1.0,
    )))
    .unwrap();
    let Outcome::Nearest { airports, .. } = nearest(&mut core, None, clock(1.5)).unwrap() else {
        panic!();
    };
    assert_eq!(airports[0].airport.icao.as_deref(), Some("EDAZ"));
    // Von der eigenen Position aus kommen die missweisende Peilung (in
    // Deutschland 2 bis 6,5 Grad weniger) und die Flugzeit bei 100 kt dazu.
    for entry in &airports {
        let magnetic = entry.magnetic_bearing.unwrap().as_degrees();
        let east = (entry.bearing.as_degrees() - magnetic).rem_euclid(360.0);
        assert!((2.0..6.5).contains(&east), "{east}");
        let expected = entry.distance.as_nm() / 100.0 * 3600.0;
        assert!((entry.time.unwrap().as_secs_f64() - expected).abs() < 0.01);
    }
    // 2,8 s nach dem letzten Fix gilt die Position nicht mehr.
    assert_eq!(
        nearest(&mut core, None, clock(3.9)),
        Err(CoreError::NoPosition)
    );
}

/// FLT-002: Direct-To führt von der eigenen Position geradewegs zum Ziel;
/// mit dem nächsten Flugplatz aus der Liste sind das zwei Schritte. Eine
/// geplante Route bleibt dahinter erhalten.
#[test]
fn flt_002_direct_to_the_nearest_airport() {
    let mut core = core();
    let planned = plan(&mut core, &["EDAZ", "EDDC", "EDDP"]).unwrap();
    let here = ll(51.9, 13.4);
    core.execute(Command::ReportPosition(fix(here, 160.0, 100.0, 10.0)))
        .unwrap();
    let now = clock(10.5);

    // Schritt 1: die Liste. Schritt 2: der erste Eintrag als Ziel.
    let Outcome::Nearest { airports, .. } = nearest(&mut core, None, now).unwrap() else {
        panic!();
    };
    let target = NamedPoint::Airport(airports[0].airport.clone());
    let status = edit(
        &mut core,
        RouteEdit::DirectTo {
            target: WaypointRef::Record(target.key()),
            clock: now,
        },
    )
    .unwrap();
    assert!(status.direct_to && status.can_resume);
    assert_eq!(names(&status), ["Position", target.label().as_str()]);
    assert_eq!(status.waypoints[0].kind, WaypointKind::Ownship);
    assert_eq!(status.target, Some(1));
    let direct_plan = status.plan.unwrap();
    assert_eq!(direct_plan.route.legs().len(), 1);
    // Von der hochgerechneten eigenen Position (0,5 s nach dem Fix).
    let start = direct_plan.route.waypoints()[0].position;
    let moved = inverse(here, start).unwrap().distance.as_m();
    assert!((moved - 25.7).abs() < 0.1, "{moved}");
    let display = core.display(now);
    let route = display.route.unwrap();
    assert!(route.direct_to && route.can_resume && route.target_is_last);
    assert_eq!(route.target_name, target.label());
    let guidance = route.guidance.unwrap();
    assert!((guidance.distance.as_m() - airports[0].distance.as_m()).abs() < 0.01);
    assert!((guidance.bearing.as_degrees() - airports[0].bearing.as_degrees()).abs() < 1e-6);
    // Auf der Karte: die Linie von der Stelle des Flugzeugs zum Ziel und nur
    // das Ziel als Wegpunkt.
    let features: Value = serde_json::from_str(&display.overlay_geojson).unwrap();
    let features = features["features"].as_array().unwrap();
    assert_eq!(of_kind(features, "route").len(), 1);
    let marked = of_kind(features, "route-waypoint");
    assert_eq!(marked.len(), 1);
    assert_eq!(marked[0]["properties"]["name"], target.label().as_str());
    assert_eq!(marked[0]["properties"]["active"], true);
    // Gesichert wird die geplante Route, nicht das Direct-To.
    let saved: Value = serde_json::from_str(&core.route_snapshot().unwrap()).unwrap();
    assert_eq!(saved["waypoints"].as_array().unwrap().len(), 3);

    // Ein zweites Direct-To ersetzt das erste; die geplante Route wartet weiter.
    let status = edit(
        &mut core,
        RouteEdit::DirectTo {
            target: airport("EDDB"),
            clock: now,
        },
    )
    .unwrap();
    assert_eq!(names(&status), ["Position", "EDDB"]);
    assert!(status.can_resume);

    // Zurück zur geplanten Route.
    let status = edit(&mut core, RouteEdit::Resume).unwrap();
    assert!(!status.direct_to && !status.can_resume);
    assert_eq!(status.plan.as_ref(), Some(&planned));
    assert_eq!(names(&status), ["EDAZ", "EDDC", "EDDP"]);

    // Direct-To zu einem Wegpunkt der Route: Dahinter geht es auf der Route
    // weiter.
    let status = edit(
        &mut core,
        RouteEdit::DirectTo {
            target: airport("EDDC"),
            clock: now,
        },
    )
    .unwrap();
    assert_eq!(names(&status), ["Position", "EDDC", "EDDP"]);
    edit(&mut core, RouteEdit::Resume).unwrap();
    let status = edit(
        &mut core,
        RouteEdit::DirectTo {
            target: airport("EDDP"),
            clock: now,
        },
    )
    .unwrap();
    assert_eq!(names(&status), ["Position", "EDDP"]);

    // Ohne geplante Route gibt es nichts, wohin man zurückkehren könnte, und
    // nichts zu sichern.
    let mut bare = core_with(germany());
    bare.execute(Command::ReportPosition(fix(here, 160.0, 100.0, 10.0)))
        .unwrap();
    let status = edit(
        &mut bare,
        RouteEdit::DirectTo {
            target: WaypointRef::Position(ll(52.0, 13.5)),
            clock: now,
        },
    )
    .unwrap();
    assert!(status.direct_to && !status.can_resume);
    assert_eq!(bare.route_snapshot(), None);
    assert_eq!(
        edit(&mut bare, RouteEdit::Resume),
        Err(CoreError::NothingToResume)
    );
    // Leeren beendet auch ein Direct-To samt wartender Route.
    edit(&mut core, RouteEdit::Clear).unwrap();
    assert_eq!(core.route_status(), RouteStatus::default());
}

// ---------------------------------------------------------------------------
// FLT-005 Führung
// ---------------------------------------------------------------------------

/// FLT-005: Die Anzeige nennt den nächsten Wegpunkt mit Entfernung, Peilung
/// und Zeit. Ohne gültige Position gibt es keine Führung, im Stand keine
/// Zeit, und weitergeschaltet wird nur in Bewegung.
#[test]
fn flt_005_guidance_in_the_display() {
    let mut core = core();
    assert_eq!(core.display(clock(0.0)).route, None);
    let plan = plan(&mut core, &["EDAZ", "EDDC", "EDDP"]).unwrap();
    let dresden = plan.route.waypoints()[1].position;

    // Ohne Position: der nächste Wegpunkt steht da, Führung gibt es keine.
    let route = core.display(clock(0.0)).route.unwrap();
    assert_eq!((route.waypoints, route.target), (3, 1));
    assert_eq!(route.target_name, "EDDC");
    assert!(!route.target_is_last && !route.direct_to && !route.can_resume);
    assert_eq!(route.guidance, None);

    // 20 km vor Dresden auf dem Leg, 120 kt über Grund.
    let leg = plan.route.legs()[0];
    let on_leg = direct(
        plan.route.waypoints()[0].position,
        leg.initial_course,
        meters(leg.distance.as_m() - 20_000.0),
    )
    .unwrap();
    core.execute(Command::ReportPosition(fix(on_leg, 160.0, 120.0, 10.0)))
        .unwrap();
    let route = core.display(clock(10.0)).route.unwrap();
    let guidance = route.guidance.unwrap();
    assert!((guidance.distance.as_m() - 20_000.0).abs() < 0.01);
    assert!((guidance.bearing.as_degrees() - leg.final_course.as_degrees()).abs() < 0.2);
    // 20 km bei 120 kt: 324,0 s.
    assert!((guidance.time.unwrap().as_secs_f64() - 324.0).abs() < 0.1);
    let beyond = plan.route.legs()[1].distance.as_m();
    assert!((guidance.remaining_distance.as_m() - 20_000.0 - beyond).abs() < 0.01);
    assert!(guidance.remaining_time.unwrap() > guidance.time.unwrap());
    // Missweisend um die Missweisung am Ort gedreht (rund 5 Grad Ost).
    let turned = guidance.bearing.turn_to(
        TrueCourse::from_degrees(guidance.magnetic_bearing.unwrap().as_degrees()).unwrap(),
    );
    assert!((-6.5..-2.0).contains(&turned), "{turned}");

    // Im Stand hinter Dresden: keine Zeit, und es wird nicht weitergeschaltet.
    let past = direct(dresden, leg.final_course, meters(3000.0)).unwrap();
    let mut parked = fix(past, 0.0, 0.0, 12.0);
    parked.track = None;
    core.execute(Command::ReportPosition(parked)).unwrap();
    let route = core.display(clock(12.0)).route.unwrap();
    assert_eq!(route.target, 1);
    assert_eq!(route.guidance.unwrap().time, None);

    // In Bewegung an derselben Stelle: Dresden ist passiert, Leipzig gilt.
    core.execute(Command::ReportPosition(fix(past, 160.0, 120.0, 13.0)))
        .unwrap();
    let display = core.display(clock(13.0));
    let route = display.route.unwrap();
    assert_eq!((route.target, route.target_name.as_str()), (2, "EDDP"));
    assert!(route.target_is_last);
    assert_eq!(core.route_status().target, Some(2));
    let features: Value = serde_json::from_str(&display.overlay_geojson).unwrap();
    let features = features["features"].as_array().unwrap();
    let lines = of_kind(features, "route");
    assert_eq!(lines[0]["properties"]["passed"], true);
    assert_eq!(lines[1]["properties"]["active"], true);

    // Position verloren: keine Führung, der nächste Wegpunkt bleibt.
    let route = core.display(clock(20.0)).route.unwrap();
    assert_eq!((route.target, route.guidance), (2, None));

    // Der Pilot wählt selbst einen Wegpunkt.
    let status = edit(&mut core, RouteEdit::SetTarget { index: 1 }).unwrap();
    assert_eq!(status.target, Some(1));
    // Hängt er einen Wegpunkt an, bleibt der nächste Wegpunkt der nächste.
    edit(&mut core, RouteEdit::SetTarget { index: 2 }).unwrap();
    let status = edit(&mut core, RouteEdit::Append(airport("EDDB"))).unwrap();
    assert_eq!(status.target, Some(2));
    assert_eq!(status.waypoints[2].name, "EDDP");
    // Fügt er einen Wegpunkt in das Leg zum nächsten ein (Gummiband), geht
    // es zuerst dorthin; in ein Leg davor eingefügt, ändert sich das Ziel
    // nicht.
    let status = edit(
        &mut core,
        RouteEdit::Insert {
            index: 2,
            waypoint: WaypointRef::Position(ll(51.3, 13.0)),
        },
    )
    .unwrap();
    assert_eq!(status.target, Some(2));
    assert_eq!(status.waypoints[2].kind, WaypointKind::Position);
    let status = edit(
        &mut core,
        RouteEdit::Insert {
            index: 1,
            waypoint: WaypointRef::Position(ll(51.8, 13.4)),
        },
    )
    .unwrap();
    assert_eq!(status.target, Some(3));
    assert_eq!(status.waypoints[3].kind, WaypointKind::Position);
    edit(&mut core, RouteEdit::Remove { index: 1 }).unwrap();
    edit(&mut core, RouteEdit::Remove { index: 2 }).unwrap();
    let status = edit(&mut core, RouteEdit::SetTarget { index: 2 }).unwrap();
    assert_eq!(status.waypoints[2].name, "EDDP");
    // Fällt der nächste Wegpunkt weg, beginnt die Führung von vorn.
    let status = edit(&mut core, RouteEdit::Remove { index: 2 }).unwrap();
    assert_eq!(status.target, Some(1));
}

// ---------------------------------------------------------------------------
// APT-001 Flugplatzinfos
// ---------------------------------------------------------------------------

fn describe(core: &mut Core, reference: WaypointRef) -> Result<Outcome, CoreError> {
    core.execute(Command::DescribeAirport(reference))
}

/// APT-001: Pisten, Frequenzen und Platzhöhe von Schönhagen, wie der Export
/// von openAIP sie nennt, mit Herkunft.
#[test]
fn apt_001_airport_information() {
    let mut core = core();
    let Outcome::Airport {
        airport: field,
        data,
    } = describe(&mut core, airport("edaz")).unwrap()
    else {
        panic!();
    };
    assert_eq!(data, status());
    assert_eq!(field.name, "SCHOENHAGEN");
    assert_eq!(field.kind, AirportKind::AirfieldIfr);
    // 41 m über dem Meer.
    assert!((field.elevation.unwrap().as_m() - 41.0).abs() < 1e-9);
    assert_eq!((field.ppr, field.private_use), (false, false));
    assert_eq!(field.origin.source, Source::OpenAip);
    assert_eq!(field.origin.record_id, "62614aa95e9ded5710445641");

    let runways: Vec<(&str, f64, f64, f64, Surface, RunwayStatus)> = field
        .runways
        .iter()
        .map(|r| {
            (
                r.designator.as_str(),
                r.true_heading.unwrap().as_degrees(),
                r.length.unwrap().as_m(),
                r.width.unwrap().as_m(),
                r.surface,
                r.status,
            )
        })
        .collect();
    assert_eq!(
        runways[0],
        (
            "07",
            72.0,
            1510.0,
            23.0,
            Surface::Asphalt,
            RunwayStatus::Active
        )
    );
    assert_eq!(
        runways[1],
        (
            "25",
            252.0,
            1510.0,
            23.0,
            Surface::Asphalt,
            RunwayStatus::Active
        )
    );

    let frequencies: Vec<(String, FrequencyKind, &str, bool)> = field
        .frequencies
        .iter()
        .map(|f| (f.frequency.to_string(), f.kind, f.name.as_str(), f.primary))
        .collect();
    assert_eq!(
        frequencies,
        [
            (
                "131.155 MHz".to_owned(),
                FrequencyKind::Information,
                "SCHÖNHAGEN INFORMATION",
                true
            ),
            (
                "118.490 MHz".to_owned(),
                FrequencyKind::Atis,
                "SCHÖNHAGEN ATIS",
                false
            ),
        ]
    );

    // Über die Kennung des Datensatzes, wie die Suche sie liefert.
    let key = search(&mut core, "EDAZ", None)[0].point.key();
    let Outcome::Airport { airport: again, .. } =
        describe(&mut core, WaypointRef::Record(key)).unwrap()
    else {
        panic!();
    };
    assert_eq!(again, field);

    // Was kein Flugplatz ist, wird nicht als einer ausgegeben.
    let klasdorf = search(&mut core, "KLF", None)[0].point.key();
    assert_eq!(
        describe(&mut core, WaypointRef::Record(klasdorf)),
        Err(CoreError::NotAnAirport)
    );
    assert_eq!(
        describe(&mut core, WaypointRef::Position(ll(52.0, 13.0))),
        Err(CoreError::NotAnAirport)
    );
    assert_eq!(
        describe(&mut core, airport("EDZZ")),
        Err(CoreError::UnknownAirport {
            code: "EDZZ".to_owned()
        })
    );
}

/// APT-001: Für jeden Flugplatz des Exports mit Ortskennung liefert die
/// Auskunft so viele Pisten und Frequenzen, wie die rohe Datei nennt, und
/// dieselbe Platzhöhe.
#[test]
fn apt_001_matches_the_raw_export() {
    let raw: Value = serde_json::from_str(&export("apt")).unwrap();
    let mut core = core();
    let (mut checked, mut runways, mut frequencies) = (0, 0, 0);
    for record in raw.as_array().unwrap() {
        let Some(code) = record["icaoCode"].as_str() else {
            continue;
        };
        let Outcome::Airport { airport: field, .. } = describe(&mut core, airport(code)).unwrap()
        else {
            panic!("{code}");
        };
        let count = |key: &str| record[key].as_array().map_or(0, Vec::len);
        assert_eq!(field.runways.len(), count("runways"), "{code}");
        assert_eq!(field.frequencies.len(), count("frequencies"), "{code}");
        assert_eq!(field.origin.record_id, record["_id"].as_str().unwrap());
        // Die Datei nennt die Höhe in Metern über dem Meer.
        assert_eq!(record["elevation"]["unit"], 0, "{code}");
        assert_eq!(record["elevation"]["referenceDatum"], 1, "{code}");
        let elevation = record["elevation"]["value"].as_f64().unwrap();
        assert!(
            (field.elevation.unwrap().as_m() - elevation).abs() < 1e-6,
            "{code}"
        );
        for (runway, raw_runway) in field
            .runways
            .iter()
            .zip(record["runways"].as_array().into_iter().flatten())
        {
            assert_eq!(
                runway.designator,
                raw_runway["designator"].as_str().unwrap()
            );
        }
        checked += 1;
        runways += field.runways.len();
        frequencies += field.frequencies.len();
    }
    assert_eq!(checked, 501);
    assert!(
        runways > 900 && frequencies > 600,
        "{runways} {frequencies}"
    );
}
