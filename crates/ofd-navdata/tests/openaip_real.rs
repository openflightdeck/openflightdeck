//! Nachweis für NAV-001 (openAIP-Import) mit echten Daten: der öffentliche
//! Export für Deutschland vom 28.11.2026 aus `fixtures/openaip/`.
//!
//! Die Daten stehen unter CC BY-NC 4.0, siehe `fixtures/openaip/README.md`.
//! Die Zahlen hier beschreiben diesen einen Stand; sie sind keine Aussage
//! über die Luftfahrt, nur darüber, dass der Import nichts verliert.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::io::Read;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use flate2::read::GzDecoder;
use ofd_geo::LatLon;
use ofd_navdata::{
    AirportKind, AirspaceClass, AirspaceKind, CalendarDate, CheckLimits, Import, Issue, NavData,
    NavStore, Source, check, is_publishable, openaip,
};
use ofd_units::Distance;

macro_rules! export {
    ($kind:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/openaip/de-2026-11-28/de_",
            $kind,
            ".json.gz"
        ))
    };
}

fn unpack(bytes: &[u8]) -> String {
    let mut text = String::new();
    GzDecoder::new(bytes).read_to_string(&mut text).unwrap();
    text
}

fn as_of() -> CalendarDate {
    CalendarDate::new(2026, 11, 28).unwrap()
}

/// Der ganze Export, einmal eingelesen, mit allen Mängeln des Imports.
fn germany() -> &'static (NavData, Vec<Issue>) {
    static DATA: OnceLock<(NavData, Vec<Issue>)> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut issues = Vec::new();
        fn take<T>(import: Import<T>, issues: &mut Vec<Issue>) -> Vec<T> {
            issues.extend(import.issues);
            import.records
        }
        let data = NavData {
            airspaces: take(
                openaip::airspaces(&unpack(export!("asp")), as_of()).unwrap(),
                &mut issues,
            ),
            airports: take(
                openaip::airports(&unpack(export!("apt")), as_of()).unwrap(),
                &mut issues,
            ),
            navaids: take(
                openaip::navaids(&unpack(export!("nav")), as_of()).unwrap(),
                &mut issues,
            ),
            obstacles: take(
                openaip::obstacles(&unpack(export!("obs")), as_of()).unwrap(),
                &mut issues,
            ),
            reporting_points: take(
                openaip::reporting_points(&unpack(export!("rpp")), as_of()).unwrap(),
                &mut issues,
            ),
        };
        (data, issues)
    })
}

/// NAV-001: Lufträume, Flugplätze, Navaids, Hindernisse und Meldepunkte für
/// Deutschland kommen vollständig ins gemeinsame Modell, ohne einen einzigen
/// Mangel, und jeder Datensatz trägt Quelle, Kennung und Datenstand.
#[test]
fn nav_001_germany_imports_completely() {
    let (data, issues) = germany();
    assert!(
        issues.is_empty(),
        "{} Mängel, z.B. {}",
        issues.len(),
        issues[0]
    );
    assert_eq!(data.airspaces.len(), 764);
    assert_eq!(data.airports.len(), 1369);
    assert_eq!(data.navaids.len(), 86);
    assert_eq!(data.obstacles.len(), 29_834);
    assert_eq!(data.reporting_points.len(), 336);

    let origins = data
        .airspaces
        .iter()
        .map(|a| &a.origin)
        .chain(data.airports.iter().map(|a| &a.origin))
        .chain(data.navaids.iter().map(|n| &n.origin))
        .chain(data.obstacles.iter().map(|o| &o.origin))
        .chain(data.reporting_points.iter().map(|p| &p.origin));
    let mut count = 0;
    for origin in origins {
        assert_eq!(origin.source, Source::OpenAip);
        assert_eq!(origin.as_of, as_of());
        assert_eq!(origin.record_id.len(), 24, "{}", origin.record_id);
        count += 1;
    }
    assert_eq!(count, 764 + 1369 + 86 + 29_834 + 336);

    // NAV-015: Jeder Meldepunkt nennt mindestens einen Flugplatz, und jeder
    // genannte Flugplatz steht im Bestand.
    let airports: std::collections::HashSet<&str> = data
        .airports
        .iter()
        .map(|a| a.origin.record_id.as_str())
        .collect();
    for point in &data.reporting_points {
        assert!(!point.airports.is_empty(), "{}", point.name);
        for airport in &point.airports {
            assert!(airports.contains(airport.as_str()), "{}", point.name);
        }
    }

    // Keine unbekannten Arten oder Klassen in diesem Stand.
    assert!(
        data.airspaces
            .iter()
            .all(|a| a.kind != AirspaceKind::Unknown)
    );
    assert!(
        data.airspaces
            .iter()
            .all(|a| a.class != AirspaceClass::Unknown)
    );
    assert!(data.airports.iter().all(|a| a.kind != AirportKind::Unknown));
}

/// NAV-001 und NAV-004: Der echte Bestand besteht die Datenprüfungen.
#[test]
fn nav_001_germany_passes_the_checks() {
    let (data, issues) = germany();
    let checked = check(data, &CheckLimits::default());
    assert!(
        checked.is_empty(),
        "{} Mängel, z.B. {}",
        checked.len(),
        checked[0]
    );
    assert!(is_publishable(issues));
}

/// NAV-001: Stichproben aus dem Bestand. Sie halten fest, was dieser Stand
/// enthält, und fallen auf, wenn der Import etwas anders abbildet.
#[test]
fn nav_001_germany_samples() {
    let (data, _) = germany();

    let frankfurt = data
        .airports
        .iter()
        .find(|a| a.icao.as_deref() == Some("EDDF"))
        .unwrap();
    assert_eq!(frankfurt.name, "FRANKFURT MAIN");
    assert_eq!(frankfurt.kind, AirportKind::InternationalAirport);
    assert!((frankfurt.elevation.unwrap().as_m() - 110.0).abs() < 5.0);
    assert_eq!(frankfurt.runways.len(), 7);
    assert_eq!(frankfurt.frequencies.len(), 8);

    let ctr = data
        .airspaces
        .iter()
        .find(|a| a.name == "CTR FRANKFURT")
        .unwrap();
    assert_eq!(ctr.kind, AirspaceKind::Ctr);
    assert_eq!(ctr.class, AirspaceClass::D);
    assert_eq!(ctr.shape.vertical().to_string(), "GND bis 2500 ft AMSL");
    assert!(ctr.shape.volume().contains_lateral(frankfurt.position));

    // Was der Lauf mit echten Daten am Import geändert hat, bleibt abgedeckt:
    // Hindernisse ohne Höhe bleiben im Bestand, befristete Lufträume behalten
    // ihre Gültigkeit.
    let without_height = data.obstacles.iter().filter(|o| o.height.is_none()).count();
    assert_eq!(without_height, 24_667);
    let limited = data
        .airspaces
        .iter()
        .filter(|a| a.active_from.is_some() || a.active_until.is_some())
        .count();
    assert_eq!(limited, 8);
    assert_eq!(
        data.airports.iter().filter(|a| a.icao.is_some()).count(),
        501
    );
}

/// NAV-005 mit echten Daten: „Was ist hier“ über Frankfurt, und die Abfrage
/// bleibt über ganz Deutschland unter 5 ms.
#[test]
fn nav_005_germany_what_is_here() {
    let (data, _) = germany();
    let store = NavStore::in_memory(data).unwrap();
    assert_eq!(store.preload_airspaces().unwrap(), 764);

    let here = store
        .airspaces_at(LatLon::new(50.03, 8.57).unwrap())
        .unwrap();
    let names: Vec<&str> = here.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(here.len(), 7, "{names:?}");
    assert!(names.contains(&"CTR FRANKFURT"));
    assert!(names.contains(&"FIS LANGEN"));
    assert!(names.contains(&"EDGG"));

    let near = store
        .airports_near(
            LatLon::new(50.03, 8.57).unwrap(),
            Distance::from_nm(10.0).unwrap(),
        )
        .unwrap();
    assert_eq!(near[0].0.icao.as_deref(), Some("EDDF"));
    assert!(near.iter().any(|(a, _)| a.icao.as_deref() == Some("EDFE")));

    let mut times = Vec::new();
    for row in 0..30 {
        for column in 0..30 {
            let position = LatLon::new(
                47.4 + 7.6 * f64::from(row) / 30.0,
                6.0 + 9.0 * f64::from(column) / 30.0,
            )
            .unwrap();
            let start = Instant::now();
            let found = store.airspaces_at(position).unwrap();
            times.push(start.elapsed());
            // Stimmt mit der Prüfung jedes einzelnen Luftraums überein.
            let expected = data
                .airspaces
                .iter()
                .filter(|a| a.shape.volume().contains_lateral(position))
                .count();
            assert_eq!(found.len(), expected, "{position}");
        }
    }
    times.sort();
    let limit = Duration::from_millis(5);
    assert!(
        times[times.len() / 2] < limit,
        "Median {:?}",
        times[times.len() / 2]
    );
    assert!(
        times[times.len() - 1] < limit,
        "langsamste {:?}",
        times[times.len() - 1]
    );
}

/// PHASE-007: Der Import übernimmt die Frequenzen der Lufträume aus dem
/// echten Export: 349 von 764 Lufträumen tragen eine, zusammen 361; alle TMZ,
/// RMZ und FIS-Sektoren, aber nur vier Kontrollzonen. Durch die Datenbank
/// kommen sie unverändert zurück.
#[test]
fn phase_007_germany_airspace_frequencies() {
    let (data, _) = germany();
    let with = |kind: Option<AirspaceKind>| {
        data.airspaces
            .iter()
            .filter(|airspace| kind.is_none_or(|kind| airspace.kind == kind))
            .filter(|airspace| !airspace.frequencies.is_empty())
            .count()
    };
    let all = |kind: AirspaceKind| {
        data.airspaces
            .iter()
            .filter(|airspace| airspace.kind == kind)
            .count()
    };
    assert_eq!(with(None), 349);
    let total: usize = data.airspaces.iter().map(|a| a.frequencies.len()).sum();
    assert_eq!(total, 361);
    assert_eq!(
        (with(Some(AirspaceKind::Tmz)), all(AirspaceKind::Tmz)),
        (55, 55)
    );
    assert_eq!(
        (with(Some(AirspaceKind::Rmz)), all(AirspaceKind::Rmz)),
        (31, 31)
    );
    assert_eq!(
        (
            with(Some(AirspaceKind::FisSector)),
            all(AirspaceKind::FisSector)
        ),
        (13, 13)
    );
    assert_eq!(
        (with(Some(AirspaceKind::Tma)), all(AirspaceKind::Tma)),
        (59, 158)
    );
    assert_eq!(
        (with(Some(AirspaceKind::Ctr)), all(AirspaceKind::Ctr)),
        (4, 63)
    );

    let named = |name: &str| {
        data.airspaces
            .iter()
            .find(|airspace| airspace.name == name && !airspace.frequencies.is_empty())
            .unwrap_or_else(|| panic!("{name} ohne Frequenz"))
    };
    let tmz = named("TMZ-EDDC");
    assert_eq!(tmz.frequencies.len(), 1);
    assert_eq!(tmz.frequencies[0].name, "MUENCHEN RADAR");
    assert_eq!(tmz.frequencies[0].frequency.as_khz(), 125_875);
    assert!(tmz.frequencies[0].primary);
    let fis = named("FIS LANGEN");
    assert_eq!(fis.frequencies[0].name, "LANGEN INFORMATION");
    assert_eq!(fis.frequencies[0].frequency.as_khz(), 132_650);
    let rmz = named("RMZ EDAZ");
    assert_eq!(rmz.frequencies[0].name, "SCHOENHAGEN INFORMATION");
    assert_eq!(rmz.frequencies[0].frequency.as_khz(), 131_155);

    let store = NavStore::in_memory(data).unwrap();
    let loaded = store.load_all().unwrap();
    assert_eq!(loaded.airspaces, data.airspaces);
}

/// NAV-013: Die Abfrage „Lufträume entlang der Route“ findet genau die
/// Lufträume, die auch der direkte Schnitt der Route mit jedem einzelnen der
/// 764 Lufträume findet. Die Vorauswahl über den Index verliert keinen, auch
/// nicht bei langen Legs, deren Geodäte sich nach Norden wölbt.
#[test]
fn nav_013_airspaces_along_route_match_brute_force() {
    let (data, _) = germany();
    let store = NavStore::in_memory(data).unwrap();
    let at = |lat: f64, lon: f64| LatLon::new(lat, lon).unwrap();
    let routes: Vec<Vec<LatLon>> = vec![
        // Kurz, im Osten.
        vec![at(52.2036, 13.1586), at(51.1343, 13.7680)],
        // Lang von West nach Ost auf gleicher Breite: die Geodäte liegt bis
        // zu einige Kilometer nördlich der geraden Linie in Breite und Länge.
        vec![at(51.0, 6.2), at(51.0, 14.8)],
        vec![at(53.9, 7.0), at(53.9, 14.0)],
        // Lang von Nord nach Süd.
        vec![at(54.8, 9.5), at(47.6, 10.3)],
        // Schräg durch das ganze Land.
        vec![at(54.3, 13.4), at(47.7, 7.7)],
        // Mehrere Legs mit Richtungswechsel, Start in einer Kontrollzone.
        vec![
            at(50.0333, 8.5706),
            at(49.2, 9.5),
            at(48.3538, 11.7861),
            at(49.5, 11.08),
            at(50.98, 10.96),
        ],
        // Hin und zurück über denselben Punkt.
        vec![at(48.0, 11.0), at(48.7, 9.2), at(48.0, 11.0)],
        // Ganz außerhalb aller Lufträume der Daten (Nordsee, weit draußen).
        vec![at(57.5, 2.0), at(57.6, 2.4)],
    ];

    let mut total = 0;
    for route in &routes {
        let found = store.airspaces_along(route).unwrap();
        let mut found_ids: Vec<&str> = found
            .iter()
            .map(|crossing| crossing.airspace.origin.record_id.as_str())
            .collect();
        found_ids.sort_unstable();

        let mut expected_ids = Vec::new();
        for airspace in &data.airspaces {
            let traversals = airspace
                .shape
                .volume()
                .boundary()
                .traversals(route)
                .unwrap();
            if !traversals.is_empty() {
                expected_ids.push(airspace.origin.record_id.as_str());
                let crossing = found
                    .iter()
                    .find(|c| c.airspace.origin.record_id == airspace.origin.record_id)
                    .unwrap_or_else(|| panic!("{} fehlt in der Abfrage", airspace.name));
                assert_eq!(crossing.traversals, traversals, "{}", airspace.name);
            }
        }
        expected_ids.sort_unstable();
        assert_eq!(found_ids, expected_ids);

        // Mit einer Auswahl kommen genau die gewählten, unverändert und in
        // derselben Reihenfolge.
        let only_zones =
            |airspace: &ofd_navdata::Airspace| airspace.kind == ofd_navdata::AirspaceKind::Ctr;
        let chosen = store.airspaces_along_where(route, &only_zones).unwrap();
        let filtered: Vec<_> = found
            .iter()
            .filter(|crossing| only_zones(&crossing.airspace))
            .cloned()
            .collect();
        assert_eq!(chosen, filtered);

        // Geordnet nach dem ersten Eintritt.
        let entries: Vec<f64> = found
            .iter()
            .map(|c| c.traversals[0].entry.distance.as_m())
            .collect();
        assert!(entries.windows(2).all(|pair| pair[0] <= pair[1]));
        total += found.len();
    }
    // Die letzte Route liegt über offener See.
    assert!(
        store
            .airspaces_along(routes.last().unwrap())
            .unwrap()
            .is_empty()
    );
    assert!(total > 100, "nur {total} Lufträume auf allen Routen");

    assert!(matches!(
        store.airspaces_along(&[at(52.0, 13.0)]),
        Err(ofd_navdata::NavdataError::Route { .. })
    ));
}

/// NAV-014: Ein Flugplatz lässt sich über seine ICAO-Ortskennung finden,
/// unabhängig von Groß- und Kleinschreibung; eine unbekannte Kennung ergibt
/// nichts.
#[test]
fn nav_014_airport_by_icao_code() {
    let (data, _) = germany();
    let store = NavStore::in_memory(data).unwrap();
    for code in ["EDAZ", "edaz", " EDAZ "] {
        let found = store.airports_by_icao(code).unwrap();
        assert_eq!(found.len(), 1, "{code}");
        assert_eq!(found[0].icao.as_deref(), Some("EDAZ"));
        assert_eq!(found[0].origin.source, Source::OpenAip);
        assert!(!found[0].runways.is_empty());
    }
    assert!(store.airports_by_icao("XXXX").unwrap().is_empty());
    assert!(store.airports_by_icao("").unwrap().is_empty());
    // Im Export für DE ist keine Kennung doppelt vergeben.
    for airport in &data.airports {
        if let Some(code) = &airport.icao {
            assert_eq!(store.airports_by_icao(code).unwrap().len(), 1, "{code}");
        }
    }
}
