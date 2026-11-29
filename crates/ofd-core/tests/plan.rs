//! Nachweise für M4 in `docs/parity.md`: CLI-001 (Route planen), CLI-002
//! (Commands), CLI-003 (Wegpunkte) und CLI-004 (Datenstand in jedem Ergebnis).
//!
//! Die Lufträume und Flugplätze sind der echte Export von openAIP für DE vom
//! 28.11.2026 aus `fixtures/openaip/` (CC BY-NC 4.0). Die Erwartungen in
//! `fixtures/cli/route-plan-de.json` sind unabhängig vom Kern gerechnet; kein
//! Mensch hat sie bisher gegen die ICAO-Karte geprüft.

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

use flate2::read::GzDecoder;
use ofd_core::{
    Command, Core, CoreError, DataStatus, NAVDATA_FILE, Outcome, PlanRoute, RoutePlan, WaypointRef,
};
use ofd_flight::RouteError;
use ofd_geo::VerticalLimit;
use ofd_navdata::{
    AirspaceClass, CalendarDate, Manifest, NavData, NavStore, PackageError, PackageSource, Source,
    openaip, public_key, sign_package,
};
use serde_json::Value;

/// Geforderte Genauigkeit der Ein- und Austrittspunkte (GEO-004, CLI-001).
const REQUIRED_M: f64 = 50.0;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn as_of() -> CalendarDate {
    CalendarDate::new(2026, 11, 28).unwrap()
}

fn export(kind: &str) -> String {
    let path = fixtures().join(format!("openaip/de-2026-11-28/de_{kind}.json.gz"));
    let mut text = String::new();
    GzDecoder::new(std::fs::File::open(path).unwrap())
        .read_to_string(&mut text)
        .unwrap();
    text
}

/// Lufträume und Flugplätze für DE; mehr braucht der Planer nicht.
fn germany() -> NavData {
    NavData {
        airspaces: openaip::airspaces(&export("asp"), as_of()).unwrap().records,
        airports: openaip::airports(&export("apt"), as_of()).unwrap().records,
        ..NavData::default()
    }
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

fn core() -> Core {
    Core::with_store(NavStore::in_memory(&germany()).unwrap(), status())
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

fn json(path: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(fixtures().join(path)).unwrap()).unwrap()
}

/// Höhengrenze in der Schreibweise der Fixture-Datei.
fn limit_text(limit: VerticalLimit) -> String {
    match limit {
        VerticalLimit::Ground => "GND".to_owned(),
        VerticalLimit::Agl(height) => format!("{:.0} ft AGL", height.as_ft()),
        VerticalLimit::Amsl(altitude) => format!("{:.0} ft AMSL", altitude.as_ft()),
        VerticalLimit::FlightLevel(level) => format!("FL{:03.0}", level.level()),
        VerticalLimit::Unlimited => "UNL".to_owned(),
    }
}

fn class_text(class: AirspaceClass) -> &'static str {
    match class {
        AirspaceClass::A => "A",
        AirspaceClass::B => "B",
        AirspaceClass::C => "C",
        AirspaceClass::D => "D",
        AirspaceClass::E => "E",
        AirspaceClass::F => "F",
        AirspaceClass::G => "G",
        AirspaceClass::Unclassified => "unclassified",
        AirspaceClass::Unknown => "unknown",
    }
}

/// Vergleicht die Abschnitte eines Luftraums mit der Erwartung und liefert
/// die größte Abweichung in Metern.
fn compare_traversals(what: &str, found: &[ofd_geo::Traversal], expected: &Value) -> f64 {
    let expected = expected.as_array().unwrap();
    assert_eq!(found.len(), expected.len(), "{what}: Zahl der Abschnitte");
    let mut worst: f64 = 0.0;
    for (got, want) in found.iter().zip(expected) {
        for (point, key) in [(got.entry, "entry"), (got.exit, "exit")] {
            let want = &want[key];
            let apart = (point.distance.as_m() - want["distance_m"].as_f64().unwrap()).abs();
            assert!(apart <= REQUIRED_M, "{what}: {key} weicht {apart:.1} m ab");
            worst = worst.max(apart);
            assert_eq!(
                point.crosses_boundary,
                want["crosses_boundary"].as_bool().unwrap(),
                "{what}: {key}"
            );
            assert_eq!(
                point.leg as u64,
                want["leg"].as_u64().unwrap(),
                "{what}: {key}"
            );
            let lat = want["position"][0].as_f64().unwrap();
            let lon = want["position"][1].as_f64().unwrap();
            assert!(
                (point.position.lat() - lat).abs() < 1e-3
                    && (point.position.lon() - lon).abs() < 1e-3,
                "{what}: {key} liegt woanders"
            );
        }
    }
    worst
}

/// CLI-001: Für sieben Routen durch Deutschland nennt der Planer genau die
/// Lufträume, die eine unabhängige Rechnung über alle 764 Lufträume findet,
/// mit Klasse, Unter- und Obergrenze und mit Ein- und Austritt auf 50 m.
#[test]
fn cli_001_routes_through_germany_match_independent_reference() {
    let fixture = json("cli/route-plan-de.json");
    let mut core = core();
    let mut worst: f64 = 0.0;
    let mut airspaces = 0;
    for expected in fixture["routes"].as_array().unwrap() {
        let name = expected["name"].as_str().unwrap();
        let refs: Vec<&str> = expected["waypoints"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w["ref"].as_str().unwrap())
            .collect();
        let plan = plan(&mut core, &refs).unwrap();

        // Wegpunkte und Legs.
        let waypoints = plan.route.waypoints();
        assert_eq!(waypoints.len(), refs.len(), "{name}");
        for ((waypoint, airport), want) in waypoints
            .iter()
            .zip(&plan.airports)
            .zip(expected["waypoints"].as_array().unwrap())
        {
            assert!((waypoint.position.lat() - want["position"][0].as_f64().unwrap()).abs() < 1e-9);
            assert!((waypoint.position.lon() - want["position"][1].as_f64().unwrap()).abs() < 1e-9);
            assert_eq!(
                airport.as_ref().map(|a| a.name.as_str()),
                want["name"].as_str(),
                "{name}"
            );
        }
        for (leg, want) in plan
            .route
            .legs()
            .iter()
            .zip(expected["legs"].as_array().unwrap())
        {
            assert!((leg.distance.as_m() - want["distance_m"].as_f64().unwrap()).abs() < 0.001);
            assert!(
                (leg.initial_course.as_degrees() - want["initial_course_deg"].as_f64().unwrap())
                    .abs()
                    < 1e-6
            );
        }
        assert!(
            (plan.route.total_distance().as_m() - expected["length_m"].as_f64().unwrap()).abs()
                < 0.001
        );

        // Dieselben Lufträume, keiner zu viel und keiner zu wenig.
        let wanted = expected["airspaces"].as_array().unwrap();
        let mut found_ids: Vec<&str> = plan
            .airspaces
            .iter()
            .map(|c| c.airspace.origin.record_id.as_str())
            .collect();
        let mut wanted_ids: Vec<&str> = wanted
            .iter()
            .map(|a| a["openaip_id"].as_str().unwrap())
            .collect();
        found_ids.sort_unstable();
        wanted_ids.sort_unstable();
        assert_eq!(found_ids, wanted_ids, "{name}");

        for want in wanted {
            let id = want["openaip_id"].as_str().unwrap();
            let crossing = plan
                .airspaces
                .iter()
                .find(|c| c.airspace.origin.record_id == id)
                .unwrap();
            let airspace = &crossing.airspace;
            let what = format!("{name}: {}", airspace.name);
            assert_eq!(airspace.name, want["name"].as_str().unwrap(), "{what}");
            assert_eq!(
                class_text(airspace.class),
                want["class"].as_str().unwrap(),
                "{what}"
            );
            let vertical = airspace.shape.vertical();
            assert_eq!(
                limit_text(vertical.lower()),
                want["lower"].as_str().unwrap(),
                "{what}"
            );
            assert_eq!(
                limit_text(vertical.upper()),
                want["upper"].as_str().unwrap(),
                "{what}"
            );
            worst = worst.max(compare_traversals(
                &what,
                &crossing.traversals,
                &want["traversals"],
            ));
            airspaces += 1;
        }

        // Geordnet nach dem ersten Eintritt.
        let entries: Vec<f64> = plan
            .airspaces
            .iter()
            .map(|c| c.traversals[0].entry.distance.as_m())
            .collect();
        assert!(entries.windows(2).all(|pair| pair[0] <= pair[1]), "{name}");
    }
    assert_eq!(airspaces, 249);
    // Gefordert sind 50 m; tatsächlich stimmen beide Rechnungen viel genauer
    // (am 29.11.2026: größte Abweichung 0,12 m).
    assert!(worst < 1.0, "größte Abweichung {worst} m");
}

/// CLI-001: Die 20 Fälle, die ein Mensch für GEO-004 gegen die ICAO-Karte
/// prüft, findet auch der Planer, wenn man nur die beiden ICAO-Kennungen
/// angibt: denselben Luftraum mit denselben Punkten.
#[test]
fn cli_001_planner_finds_the_human_checked_cases() {
    let fixture = json("geo/route-airspace-de.json");
    let mut core = core();
    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 20);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let from = case["from"]["icao"].as_str().unwrap();
        let to = case["to"]["icao"].as_str().unwrap();
        let plan = plan(&mut core, &[from, to]).unwrap();
        let id = case["airspace"]["openaip_id"].as_str().unwrap();
        let crossing = plan
            .airspaces
            .iter()
            .find(|c| c.airspace.origin.record_id == id)
            .unwrap_or_else(|| panic!("{name}: Luftraum fehlt im Plan"));
        assert_eq!(
            crossing.airspace.name,
            case["airspace"]["name"].as_str().unwrap()
        );
        compare_traversals(name, &crossing.traversals, &case["traversals"]);
    }
}

/// CLI-002: Der Kern merkt sich die zuletzt geplante Route, und eine
/// abgelehnte Planung lässt sie stehen.
#[test]
fn cli_002_commands_change_the_state_of_the_core() {
    let mut core = core();
    assert!(core.route().is_none());
    let first = plan(&mut core, &["EDAZ", "EDDC"]).unwrap();
    assert_eq!(core.route(), Some(&first));
    assert!(plan(&mut core, &["EDAZ", "XXXX"]).is_err());
    assert_eq!(core.route(), Some(&first));
    let second = plan(&mut core, &["EDDC", "EDAZ"]).unwrap();
    assert_eq!(core.route(), Some(&second));
    assert_ne!(first, second);
}

/// CLI-003: Unbekannte Flugplätze und unbrauchbare Routen sind Fehler in
/// Klartext; geraten wird nicht.
#[test]
fn cli_003_unusable_requests_are_rejected() {
    let mut core = core();
    assert_eq!(
        plan(&mut core, &["EDAZ", "XXXX"]),
        Err(CoreError::UnknownAirport {
            code: "XXXX".to_owned()
        })
    );
    assert_eq!(
        plan(&mut core, &["EDAZ", "Dresden"]),
        Err(CoreError::InvalidWaypoint {
            text: "Dresden".to_owned()
        })
    );
    assert_eq!(
        plan(&mut core, &["EDAZ"]),
        Err(CoreError::Route(RouteError::TooFewWaypoints { count: 1 }))
    );
    assert_eq!(
        plan(&mut core, &[]),
        Err(CoreError::Route(RouteError::TooFewWaypoints { count: 0 }))
    );
    assert_eq!(
        plan(&mut core, &["EDAZ", "EDAZ"]),
        Err(CoreError::Route(RouteError::RepeatedWaypoint {
            name: "EDAZ".to_owned()
        }))
    );
    for error in [
        plan(&mut core, &["EDAZ", "XXXX"]).unwrap_err(),
        plan(&mut core, &["EDAZ"]).unwrap_err(),
    ] {
        assert!(!error.to_string().is_empty());
    }

    // Eine Kennung, die es zweimal gibt, wird nicht stillschweigend gewählt.
    let mut data = germany();
    let mut twin = data
        .airports
        .iter()
        .find(|a| a.icao.as_deref() == Some("EDAZ"))
        .unwrap()
        .clone();
    twin.origin.record_id = "zwilling".to_owned();
    data.airports.push(twin);
    let mut core = Core::with_store(NavStore::in_memory(&data).unwrap(), status());
    assert_eq!(
        plan(&mut core, &["EDAZ", "EDDC"]),
        Err(CoreError::AmbiguousAirport {
            code: "EDAZ".to_owned(),
            count: 2
        })
    );
}

/// CLI-004: Jedes Ergebnis sagt, aus welchen Daten es stammt, und jeder
/// Luftraum und jeder Flugplatz darin trägt Quelle und Datenstand.
#[test]
fn cli_004_results_carry_source_and_age_of_data() {
    let mut core = core();
    assert_eq!(
        core.execute(Command::DescribeData).unwrap(),
        Outcome::Data(status())
    );
    assert_eq!(core.data(), Some(&status()));
    assert_eq!(status().oldest_data(), Some(as_of()));

    let plan = plan(&mut core, &["EDAZ", "52.0,12.0", "EDDP"]).unwrap();
    assert_eq!(plan.data, status());
    assert!(!plan.airspaces.is_empty());
    for crossing in &plan.airspaces {
        assert_eq!(crossing.airspace.origin.source, Source::OpenAip);
        assert_eq!(crossing.airspace.origin.as_of, as_of());
        assert!(!crossing.airspace.origin.record_id.is_empty());
    }
    let sources: Vec<Option<Source>> = plan
        .airports
        .iter()
        .map(|a| a.as_ref().map(|a| a.origin.source))
        .collect();
    assert_eq!(
        sources,
        [Some(Source::OpenAip), None, Some(Source::OpenAip)]
    );
}

/// Ein Testpaket mit dem Testschlüssel `key`; `with_navdata` legt die
/// Datenbank hinein, sonst nur eine andere Datei.
fn package(name: &str, key: &[u8; 32], with_navdata: bool) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    let file = if with_navdata {
        NavStore::create(&directory.join(NAVDATA_FILE), &germany()).unwrap();
        NAVDATA_FILE
    } else {
        std::fs::write(directory.join("karte.bin"), b"keine Navigationsdaten").unwrap();
        "karte.bin"
    };
    let status = status();
    let manifest = Manifest::describe(
        &directory,
        &status.region,
        &status.version,
        status.created,
        status.sources,
        &[file],
    )
    .unwrap();
    sign_package(&directory, &manifest, key).unwrap();
    directory
}

/// NAV-006 im Kern: Geöffnet wird nur ein Paket mit gültiger Signatur eines
/// vertrauten Schlüssels, und nur eines mit Navigationsdaten.
#[test]
fn nav_006_core_opens_only_trusted_navdata_packages() {
    const TEST_KEY: [u8; 32] = [11; 32];
    let directory = package("nav-006-kern", &TEST_KEY, true);

    // Ohne den Testschlüssel: abgelehnt, denn die App kennt nur ihren eigenen.
    assert_eq!(
        Core::open(&directory).err(),
        Some(CoreError::Package(PackageError::SignatureInvalid))
    );
    // Mit dem Testschlüssel: geöffnet, Datenstand aus dem Manifest.
    let mut core = Core::open_trusting(&directory, &[public_key(&TEST_KEY)]).unwrap();
    assert_eq!(core.data(), Some(&status()));
    let plan = plan(&mut core, &["EDAZ", "EDDC"]).unwrap();
    assert_eq!(plan.airspaces.len(), 17);

    // Nach einer Änderung an der Datenbank: abgelehnt.
    let database = directory.join(NAVDATA_FILE);
    let mut bytes = std::fs::read(&database).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0x01;
    std::fs::write(&database, bytes).unwrap();
    assert!(matches!(
        Core::open_trusting(&directory, &[public_key(&TEST_KEY)]).err(),
        Some(CoreError::Package(PackageError::ChecksumMismatch { .. }))
    ));

    let other = package("nav-006-kern-karte", &TEST_KEY, false);
    assert_eq!(
        Core::open_trusting(&other, &[public_key(&TEST_KEY)]).err(),
        Some(CoreError::NotNavdata)
    );
}
